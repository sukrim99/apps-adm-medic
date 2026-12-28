use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use askama::Template;
use axum::body::Bytes;
use axum::extract::multipart::{Field, MultipartError, MultipartRejection};
use axum::extract::{DefaultBodyLimit, Multipart, Path as AxumPath, Query, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::Deserialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use tokio::io::AsyncWriteExt;

use crate::domain::{
    format_date_short_id, format_offset_suffix, format_time_wib, timezone_offset_hours, today_wib,
    Role, UserId,
};
use crate::error::AppError;
use crate::modules::core_auth::audit::record_audit;
use crate::modules::core_auth::repo::delete_expired_sessions;
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, parse_form_pairs, AppState, FlashMessage, ShellContext};

const DEFAULT_RETAIN_COUNT: usize = 30;
const DAILY_CHECK_INTERVAL_SECS: u64 = 3600;
pub const MAX_UPLOAD_BYTES: u64 = 250 * 1024 * 1024;
const MAX_UPLOAD_BODY_BYTES: usize = MAX_UPLOAD_BYTES as usize + 64 * 1024;
const MAX_UPLOAD_SIZE_ERROR: &str = "Ukuran file cadangan melebihi batas maksimal 250 MB.";
const MAX_CSRF_FIELD_BYTES: usize = 512;
const SQLITE_MAGIC_HEADER: &[u8; 16] = b"SQLite format 3\0";

static NONCE_SEQ: AtomicU64 = AtomicU64::new(0);
static RESTORE_STAGE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn restore_stage_lock() -> &'static tokio::sync::Mutex<()> {
    RESTORE_STAGE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

#[derive(Deserialize)]
pub struct MsgQuery {
    msg: Option<String>,
}

struct BackupFileItem {
    filename: String,
    size_kb: u64,
    modified_display: String,
}

#[derive(Template)]
#[template(path = "reports/backup.html")]
struct BackupPageTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    backup_dir_display: String,
    secondary_backup_dir_display: Option<String>,
    pending_restore_file: Option<String>,
    files: Vec<BackupFileItem>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/backup", get(backup_page))
        .route("/admin/backup/now", post(backup_now_handler))
        .route("/admin/backup/restore/cancel", post(restore_cancel_handler))
        .route(
            "/admin/backup/restore/{filename}",
            post(restore_stage_handler),
        )
        .route("/admin/backup/download/{filename}", get(download_backup))
}

pub fn upload_router() -> Router<AppState> {
    Router::new()
        .route("/admin/backup/upload", post(backup_upload_handler))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BODY_BYTES))
}

fn next_unique_nonce() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = NONCE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{nanos}-{seq}")
}

fn extract_basename(raw_filename: &str) -> &str {
    raw_filename.rsplit(['/', '\\']).next().unwrap_or("")
}

fn has_db_extension(raw_filename: &str) -> bool {
    let base = extract_basename(raw_filename).trim();
    base.len() > 3 && base.to_ascii_lowercase().ends_with(".db")
}

fn sanitize_upload_label(raw_filename: &str) -> String {
    let base = extract_basename(raw_filename).trim();
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    let trimmed = cleaned.trim_start_matches('.');
    let mut safe = String::with_capacity(trimmed.len().min(64));
    let mut prev_dot = false;
    for ch in trimmed.chars() {
        if ch == '.' && prev_dot {
            continue;
        }
        if safe.len() >= 64 {
            break;
        }
        safe.push(ch);
        prev_dot = ch == '.';
    }
    if safe.is_empty() || !safe.chars().any(|c| c.is_ascii_alphanumeric()) {
        "file-unggah.db".to_string()
    } else {
        safe
    }
}

fn pending_restore_paths(db_path: &Path) -> (PathBuf, PathBuf) {
    let pending = PathBuf::from(format!("{}.restore_pending", db_path.display()));
    let meta = PathBuf::from(format!("{}.restore_pending.meta", db_path.display()));
    (pending, meta)
}

fn read_pending_restore_name(db_path: &Path) -> Option<String> {
    let (pending, meta) = pending_restore_paths(db_path);
    match std::fs::symlink_metadata(&pending) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => return None,
        Err(err) => {
            tracing::warn!(
                error = %err,
                "gagal memeriksa status file jadwal pemulihan database"
            );
            return None;
        }
    }
    match std::fs::read_to_string(&meta) {
        Ok(s) => {
            let trimmed = s.trim().to_string();
            if trimmed.is_empty() {
                Some("file backup terpilih".to_string())
            } else {
                Some(trimmed)
            }
        }
        Err(err) => {
            if err.kind() != ErrorKind::NotFound {
                tracing::warn!(
                    error = %err,
                    "gagal membaca metadata jadwal pemulihan database"
                );
            }
            Some("file backup terpilih".to_string())
        }
    }
}

pub async fn validate_sqlite_backup(path: &Path) -> Result<(), AppError> {
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .immutable(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .map_err(|err| {
            tracing::warn!(error_kind = ?err, "gagal membuka file backup sqlite untuk validasi");
            AppError::Validation(
                "File cadangan rusak atau bukan database SQLite yang valid.".to_string(),
            )
        })?;

    let integrity_res: Result<String, sqlx::Error> = sqlx::query_scalar("PRAGMA integrity_check;")
        .fetch_one(&pool)
        .await;
    let integrity = match integrity_res {
        Ok(val) => val,
        Err(err) => {
            tracing::warn!(error_kind = ?err, "gagal menjalankan PRAGMA integrity_check pada backup");
            pool.close().await;
            return Err(AppError::Validation(
                "Pemeriksaan integritas file cadangan gagal.".to_string(),
            ));
        }
    };
    if !integrity.eq_ignore_ascii_case("ok") {
        tracing::warn!(integrity_result = %integrity, "file backup gagal PRAGMA integrity_check");
        pool.close().await;
        return Err(AppError::Validation(
            "File cadangan gagal pemeriksaan integritas SQLite.".to_string(),
        ));
    }

    const REQUIRED_TABLES: &[&str] = &[
        "_sqlx_migrations",
        "clinic_settings",
        "users",
        "sessions",
        "audit_logs",
        "patients",
        "visits",
        "vitals",
        "medical_records",
        "medicines",
        "medicine_batches",
        "prescriptions",
        "prescription_items",
        "stock_movements",
        "service_tariffs",
        "invoices",
        "invoice_items",
        "medical_letters",
    ];
    for table in REQUIRED_TABLES {
        let exists_res: Result<Option<i64>, sqlx::Error> = sqlx::query_scalar(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 LIMIT 1;",
        )
        .bind(*table)
        .fetch_optional(&pool)
        .await;
        match exists_res {
            Ok(Some(_)) => {}
            Ok(None) => {
                tracing::warn!(
                    missing_table = *table,
                    "tabel wajib tidak ditemukan di file backup"
                );
                pool.close().await;
                return Err(AppError::Validation(format!(
                    "Struktur database cadangan tidak lengkap (tabel {table} tidak ditemukan)."
                )));
            }
            Err(err) => {
                tracing::warn!(error_kind = ?err, table = *table, "gagal memeriksa tabel sqlite_master pada backup");
                pool.close().await;
                return Err(AppError::Validation(
                    "Gagal memverifikasi struktur tabel pada file cadangan.".to_string(),
                ));
            }
        }
    }

    pool.close().await;
    Ok(())
}

async fn sync_and_rename_file(src_tmp: &Path, dst: &Path) -> Result<(), AppError> {
    let tmp_path = src_tmp.to_path_buf();
    let dst_path = dst.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&tmp_path)
            .map_err(|e| {
                AppError::Internal(format!(
                    "Gagal membuka file sementara untuk sinkronisasi: {e}"
                ))
            })?;
        file.sync_all().map_err(|e| {
            AppError::Internal(format!("Gagal menyinkronkan file sementara ke disk: {e}"))
        })?;
        drop(file);
        std::fs::rename(&tmp_path, &dst_path).map_err(|e| {
            AppError::Internal(format!(
                "Gagal memindahkan file sementara ke tujuan akhir: {e}"
            ))
        })?;
        Ok::<(), AppError>(())
    })
    .await
    .map_err(|e| AppError::Internal(format!("Task sinkronisasi file gagal: {e}")))??;
    Ok(())
}

async fn remove_file_warn(path: &Path, context: &str) {
    if let Err(rm_err) = tokio::fs::remove_file(path).await {
        if rm_err.kind() != ErrorKind::NotFound {
            tracing::warn!(error = %rm_err, "{context}");
        }
    }
}

struct StageRestoreParams<'a> {
    backup_dir: &'a Path,
    db_path: &'a Path,
    source_path: &'a Path,
    meta_label: &'a str,
    actor_id: UserId,
    audit_action: &'a str,
    audit_summary: &'a str,
}

async fn rollback_staged_restore(pending_path: &Path, meta_path: &Path, reason: &str) {
    remove_file_with_retry_warn(
        pending_path,
        "gagal rollback file jadwal pemulihan database",
    )
    .await;
    if tokio::fs::try_exists(pending_path).await.unwrap_or(true) {
        tracing::error!(
            reason,
            "file jadwal pemulihan (.restore_pending) masih ada setelah rollback gagal"
        );
    }
    remove_file_with_retry_warn(meta_path, "gagal rollback file metadata pemulihan database").await;
}

async fn stage_verified_backup_file(
    pool: &SqlitePool,
    params: StageRestoreParams<'_>,
) -> Result<(), AppError> {
    let _guard = restore_stage_lock().lock().await;
    validate_sqlite_backup(params.source_path).await?;

    tokio::fs::create_dir_all(params.backup_dir)
        .await
        .map_err(|e| AppError::Internal(format!("Gagal membuat folder backup: {e}")))?;

    let offset = timezone_offset_hours();
    let ts = (Utc::now() + ChronoDuration::hours(i64::from(offset))).format("%Y%m%d-%H%M%S");
    let unique_nonce = next_unique_nonce();
    let pre_restore_tmp = params
        .backup_dir
        .join(format!("pre-restore-{ts}-{unique_nonce}.tmp.db"));
    let pre_restore_final = params
        .backup_dir
        .join(format!("pre-restore-{ts}-{unique_nonce}.db"));

    let tmp_str = pre_restore_tmp
        .to_str()
        .ok_or_else(|| AppError::Internal("Lokasi folder backup tidak valid.".to_string()))?;

    if let Err(err) = sqlx::query("VACUUM INTO ?1;")
        .bind(tmp_str)
        .execute(pool)
        .await
    {
        remove_file_warn(&pre_restore_tmp, "gagal membersihkan snapshot sementara").await;
        return Err(AppError::Database(err));
    }

    if let Err(sync_err) = sync_and_rename_file(&pre_restore_tmp, &pre_restore_final).await {
        remove_file_warn(
            &pre_restore_tmp,
            "gagal membersihkan snapshot sementara setelah rename gagal",
        )
        .await;
        return Err(sync_err);
    }

    if let Some(parent) = params.db_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| {
                AppError::Internal(format!("Gagal menyiapkan folder database: {e}"))
            })?;
        }
    }

    let (pending_path, meta_path) = pending_restore_paths(params.db_path);
    let pending_tmp = PathBuf::from(format!(
        "{}.restore_pending.tmp.{unique_nonce}",
        params.db_path.display()
    ));
    let meta_tmp = PathBuf::from(format!(
        "{}.restore_pending.meta.tmp.{unique_nonce}",
        params.db_path.display()
    ));

    if let Err(err) = tokio::fs::copy(params.source_path, &pending_tmp).await {
        remove_file_warn(&pending_tmp, "gagal membersihkan file pending sementara").await;
        return Err(AppError::Internal(format!(
            "Gagal menyiapkan file pemulihan database: {err}"
        )));
    }
    if let Err(err) = sync_and_rename_file(&pending_tmp, &pending_path).await {
        remove_file_warn(
            &pending_tmp,
            "gagal membersihkan file pending sementara setelah gagal rename",
        )
        .await;
        return Err(err);
    }

    if let Err(err) = tokio::fs::write(&meta_tmp, params.meta_label.as_bytes()).await {
        remove_file_warn(&meta_tmp, "gagal membersihkan file meta sementara").await;
        rollback_staged_restore(&pending_path, &meta_path, "write_meta_failed").await;
        return Err(AppError::Internal(format!(
            "Gagal menyimpan informasi pemulihan database: {err}"
        )));
    }
    if let Err(err) = sync_and_rename_file(&meta_tmp, &meta_path).await {
        remove_file_warn(
            &meta_tmp,
            "gagal membersihkan file meta sementara setelah gagal rename",
        )
        .await;
        rollback_staged_restore(&pending_path, &meta_path, "rename_meta_failed").await;
        return Err(err);
    }

    if let Err(audit_err) = record_audit(
        pool,
        Some(params.actor_id),
        params.audit_action,
        "backup",
        None,
        params.audit_summary,
    )
    .await
    {
        rollback_staged_restore(&pending_path, &meta_path, "audit_failed").await;
        return Err(audit_err);
    }

    Ok(())
}

pub async fn stage_backup_restore(
    pool: &SqlitePool,
    backup_dir: &Path,
    db_path: &Path,
    filename: &str,
    actor_id: UserId,
) -> Result<(), AppError> {
    if !is_valid_backup_filename(filename) {
        return Err(AppError::Validation(
            "Nama file backup tidak valid.".to_string(),
        ));
    }

    let full_path = backup_dir.join(filename);
    let meta = tokio::fs::symlink_metadata(&full_path)
        .await
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => AppError::NotFound("File backup tidak ditemukan.".to_string()),
            _ => AppError::Internal(format!("Gagal memeriksa file backup: {e}")),
        })?;
    if !meta.file_type().is_file() {
        return Err(AppError::NotFound(
            "File backup tidak ditemukan.".to_string(),
        ));
    }

    let audit_summary = format!("Pemulihan database dari {filename} dijadwalkan");
    stage_verified_backup_file(
        pool,
        StageRestoreParams {
            backup_dir,
            db_path,
            source_path: &full_path,
            meta_label: filename,
            actor_id,
            audit_action: "DB_RESTORE_STAGE",
            audit_summary: &audit_summary,
        },
    )
    .await
}

pub async fn cancel_pending_restore(
    pool: &SqlitePool,
    db_path: &Path,
    actor_id: UserId,
) -> Result<(), AppError> {
    let _guard = restore_stage_lock().lock().await;
    let (pending_path, meta_path) = pending_restore_paths(db_path);
    match tokio::fs::remove_file(&pending_path).await {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(AppError::Internal(format!(
                "Gagal menghapus file jadwal pemulihan database: {e}"
            )));
        }
    }
    if let Err(e) = tokio::fs::remove_file(&meta_path).await {
        if e.kind() != ErrorKind::NotFound {
            tracing::warn!(
                error = %e,
                "gagal menghapus metadata pemulihan setelah file pending terhapus"
            );
        }
    }

    record_audit(
        pool,
        Some(actor_id),
        "DB_RESTORE_CANCEL",
        "backup",
        None,
        "Jadwal pemulihan database dibatalkan",
    )
    .await?;

    Ok(())
}

/// Strictly validates backup filenames matching exact `clinic-YYYYMMDD.db`.
pub fn is_valid_backup_filename(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 18
        && bytes.starts_with(b"clinic-")
        && bytes.ends_with(b".db")
        && bytes[7..15].iter().all(u8::is_ascii_digit)
        && chrono::NaiveDate::parse_from_str(&name[7..15], "%Y%m%d").is_ok()
}

pub async fn run_backup_now(
    pool: &SqlitePool,
    backup_dir: &Path,
    actor_id: Option<UserId>,
) -> Result<String, AppError> {
    tokio::fs::create_dir_all(backup_dir)
        .await
        .map_err(|e| AppError::Internal(format!("Gagal membuat folder backup: {e}")))?;

    let today_compact = today_wib().replace('-', "");
    let filename = format!("clinic-{today_compact}.db");
    let unique_nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = backup_dir.join(format!("clinic-{today_compact}-{unique_nonce}.tmp.db"));
    let final_path = backup_dir.join(&filename);

    let tmp_str = tmp_path
        .to_str()
        .ok_or_else(|| AppError::Internal("Lokasi folder backup tidak valid.".to_string()))?;

    if let Err(err) = sqlx::query("VACUUM INTO ?1;")
        .bind(tmp_str)
        .execute(pool)
        .await
    {
        if let Err(rm_err) = tokio::fs::remove_file(&tmp_path).await {
            if rm_err.kind() != ErrorKind::NotFound {
                tracing::warn!(error = %rm_err, "gagal membersihkan file backup sementara");
            }
        }
        return Err(AppError::Database(err));
    }

    if let Err(rename_err) = tokio::fs::rename(&tmp_path, &final_path).await {
        if let Err(rm_err) = tokio::fs::remove_file(&tmp_path).await {
            if rm_err.kind() != ErrorKind::NotFound {
                tracing::warn!(error = %rm_err, "gagal membersihkan file backup sementara setelah rename gagal");
            }
        }
        return Err(AppError::Internal(format!(
            "Gagal menyimpan file backup akhir: {rename_err}"
        )));
    }

    let dir_for_prune = backup_dir.to_path_buf();
    let pruned = match tokio::task::spawn_blocking(move || {
        prune_old_backups(&dir_for_prune, DEFAULT_RETAIN_COUNT)
    })
    .await
    {
        Ok(Ok(count)) => count,
        Ok(Err(prune_err)) => {
            tracing::error!(error = %prune_err, "gagal membersihkan backup lama");
            0
        }
        Err(join_err) => {
            tracing::error!(error = %join_err, "task pembersihan backup gagal");
            0
        }
    };

    let summary = if pruned > 0 {
        format!("Backup database {filename} dibuat ({pruned} file lama dibersihkan)")
    } else {
        format!("Backup database {filename} dibuat")
    };
    record_audit(pool, actor_id, "DB_BACKUP", "backup", None, &summary).await?;

    Ok(filename)
}

pub fn prune_old_backups(backup_dir: &Path, retain_count: usize) -> Result<usize, AppError> {
    let entries = match std::fs::read_dir(backup_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(0),
        Err(e) => {
            return Err(AppError::Internal(format!(
                "Gagal membaca folder backup: {e}"
            )));
        }
    };

    let mut valid_files = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| AppError::Internal(format!("Gagal membaca entri folder backup: {e}")))?;
        let file_type = entry
            .file_type()
            .map_err(|e| AppError::Internal(format!("Gagal memeriksa jenis file backup: {e}")))?;
        if !file_type.is_file() {
            continue;
        }
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        if is_valid_backup_filename(name) {
            valid_files.push(name.to_string());
        }
    }

    valid_files.sort();
    if valid_files.len() <= retain_count {
        return Ok(0);
    }

    let delete_count = valid_files.len() - retain_count;
    for name in &valid_files[..delete_count] {
        std::fs::remove_file(backup_dir.join(name))
            .map_err(|e| AppError::Internal(format!("Gagal menghapus file backup lama: {e}")))?;
    }

    Ok(delete_count)
}

pub async fn mirror_backup_to_secondary(
    source_file: &Path,
    secondary_dir: &Path,
    retain_count: usize,
) -> Result<PathBuf, AppError> {
    if secondary_dir.as_os_str().is_empty() {
        return Err(AppError::Validation(
            "Lokasi folder cadangan sekunder tidak valid.".to_string(),
        ));
    }

    let filename = source_file
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_valid_backup_filename(n))
        .ok_or_else(|| {
            AppError::Validation("Nama file cadangan sumber tidak valid.".to_string())
        })?;

    tokio::fs::create_dir_all(secondary_dir)
        .await
        .map_err(|e| {
            AppError::Internal(format!("Gagal menyiapkan folder cadangan sekunder: {e}"))
        })?;

    if let (Ok(src_canon), Ok(sec_canon)) = (
        tokio::fs::canonicalize(source_file).await,
        tokio::fs::canonicalize(secondary_dir).await,
    ) {
        if src_canon.parent() == Some(sec_canon.as_path()) {
            return Ok(secondary_dir.join(filename));
        }
    }

    let unique_nonce = next_unique_nonce();
    let tmp_path = secondary_dir.join(format!(".{filename}.{unique_nonce}.tmp"));
    let final_path = secondary_dir.join(filename);
    let mut tmp_guard = TempFileGuard::new(tmp_path.clone());

    if let Err(err) = tokio::fs::copy(source_file, &tmp_path).await {
        remove_file_warn(&tmp_path, "gagal membersihkan file mirror backup sementara").await;
        tmp_guard.disarm();
        return Err(AppError::Internal(format!(
            "Gagal menyalin file cadangan ke folder sekunder: {err}"
        )));
    }

    if let Err(err) = sync_and_rename_file(&tmp_path, &final_path).await {
        remove_file_warn(
            &tmp_path,
            "gagal membersihkan file mirror backup sementara setelah rename gagal",
        )
        .await;
        tmp_guard.disarm();
        return Err(err);
    }
    tmp_guard.disarm();

    let dir_for_prune = secondary_dir.to_path_buf();
    match tokio::task::spawn_blocking(move || prune_old_backups(&dir_for_prune, retain_count)).await
    {
        Ok(Ok(pruned)) => {
            if pruned > 0 {
                tracing::info!(
                    pruned_count = pruned,
                    "backup lama di folder cadangan sekunder dibersihkan"
                );
            }
        }
        Ok(Err(prune_err)) => {
            tracing::warn!(
                error = %prune_err,
                "gagal membersihkan backup lama di folder cadangan sekunder"
            );
        }
        Err(join_err) => {
            tracing::warn!(
                error = %join_err,
                "task pembersihan backup di folder cadangan sekunder gagal"
            );
        }
    }

    Ok(final_path)
}

async fn mirror_backup_non_fatal(
    source_file: &Path,
    secondary_backup_dir: Option<&Path>,
    retain_count: usize,
) -> bool {
    let Some(secondary_dir) = secondary_backup_dir else {
        return true;
    };
    match mirror_backup_to_secondary(source_file, secondary_dir, retain_count).await {
        Ok(_) => {
            tracing::info!("salinan cadangan berhasil disalin ke folder cadangan sekunder");
            true
        }
        Err(err) => {
            tracing::warn!(
                error = %err,
                "gagal menyalin cadangan ke folder cadangan sekunder; cadangan lokal utama tetap tersimpan"
            );
            false
        }
    }
}

async fn ensure_daily_backup(
    pool: &SqlitePool,
    backup_dir: &Path,
    secondary_backup_dir: Option<&Path>,
) {
    let today_compact = today_wib().replace('-', "");
    let filename = format!("clinic-{today_compact}.db");
    let target = backup_dir.join(&filename);
    match tokio::fs::try_exists(&target).await {
        Ok(true) => {
            if let Some(sec_dir) = secondary_backup_dir {
                let sec_target = sec_dir.join(&filename);
                if !matches!(tokio::fs::try_exists(&sec_target).await, Ok(true)) {
                    mirror_backup_non_fatal(&target, Some(sec_dir), DEFAULT_RETAIN_COUNT).await;
                }
            }
        }
        Ok(false) => match run_backup_now(pool, backup_dir, None).await {
            Ok(created_name) => {
                let created_path = backup_dir.join(created_name);
                mirror_backup_non_fatal(&created_path, secondary_backup_dir, DEFAULT_RETAIN_COUNT)
                    .await;
            }
            Err(err) => {
                tracing::error!(error = %err, "auto-backup harian gagal dijalankan");
            }
        },
        Err(err) => {
            tracing::error!(error = %err, "gagal memeriksa keberadaan file backup harian");
        }
    }
}

async fn run_daily_maintenance_once(
    pool: &SqlitePool,
    backup_dir: &Path,
    secondary_backup_dir: Option<&Path>,
) {
    if let Err(err) = delete_expired_sessions(pool).await {
        tracing::error!(error = %err, "gagal membersihkan sesi kedaluwarsa");
    }
    ensure_daily_backup(pool, backup_dir, secondary_backup_dir).await;
}

pub fn spawn_daily_maintenance_task(
    pool: SqlitePool,
    backup_dir: PathBuf,
    secondary_backup_dir: Option<PathBuf>,
) {
    tokio::spawn(async move {
        loop {
            run_daily_maintenance_once(&pool, &backup_dir, secondary_backup_dir.as_deref()).await;
            tokio::time::sleep(Duration::from_secs(DAILY_CHECK_INTERVAL_SECS)).await;
        }
    });
}

pub fn spawn_daily_backup_task(pool: SqlitePool, backup_dir: PathBuf) {
    spawn_daily_maintenance_task(pool, backup_dir, None);
}

fn list_backup_files(backup_dir: &Path) -> Result<Vec<BackupFileItem>, AppError> {
    let entries = match std::fs::read_dir(backup_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(AppError::Internal(format!(
                "Gagal membaca folder backup: {e}"
            )));
        }
    };

    let offset = timezone_offset_hours();
    let offset_suffix = format_offset_suffix(offset);
    let mut items = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| AppError::Internal(format!("Gagal membaca entri folder backup: {e}")))?;
        let file_type = entry
            .file_type()
            .map_err(|e| AppError::Internal(format!("Gagal memeriksa jenis file backup: {e}")))?;
        if !file_type.is_file() {
            continue;
        }
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        if !is_valid_backup_filename(name) {
            continue;
        }
        let metadata = entry
            .metadata()
            .map_err(|e| AppError::Internal(format!("Gagal membaca ukuran file backup: {e}")))?;
        let modified_display = metadata
            .modified()
            .map(|st| {
                let dt = DateTime::<Utc>::from(st) + ChronoDuration::hours(i64::from(offset));
                let iso = format!("{}{}", dt.format("%Y-%m-%dT%H:%M:%S"), offset_suffix);
                format!("{} {}", format_date_short_id(&iso), format_time_wib(&iso))
            })
            .unwrap_or_else(|_| "-".to_string());

        items.push(BackupFileItem {
            filename: name.to_string(),
            size_kb: metadata.len().div_ceil(1024),
            modified_display,
        });
    }

    items.sort_by(|a, b| b.filename.cmp(&a.filename));
    Ok(items)
}

async fn backup_page(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<MsgQuery>,
) -> Result<Response, AppError> {
    require_role(&auth, &[Role::Admin, Role::Doctor])?;

    let clinic_name = load_clinic_name(&state.pool).await?;
    let shell = ShellContext::from_user(clinic_name, &auth, "backup");
    let backup_dir_display = state.config.backup_dir.display().to_string();
    let secondary_backup_dir_display = state
        .config
        .secondary_backup_dir
        .as_ref()
        .map(|p| p.display().to_string());

    let dir_for_list = state.config.backup_dir.clone();
    let db_path_for_pending = state.config.database_path.clone();
    let (files, pending_restore_file) = tokio::task::spawn_blocking(move || {
        let files = list_backup_files(&dir_for_list)?;
        let pending = read_pending_restore_name(&db_path_for_pending);
        Ok::<_, AppError>((files, pending))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Gagal memuat daftar file backup: {e}")))??;

    let flash_message = match query.msg.as_deref() {
        Some("created") => Some(FlashMessage {
            kind: "success",
            text: "Cadangan data berhasil dibuat dan disimpan.".to_string(),
        }),
        Some("created_mirror_warn") => Some(FlashMessage {
            kind: "warning",
            text: "Cadangan lokal berhasil disimpan, tetapi salinan ke folder cadangan sekunder gagal. Periksa apakah flashdisk/drive terpasang.".to_string(),
        }),
        Some("restore_staged") => Some(FlashMessage {
            kind: "success",
            text: "File cadangan lolos pemeriksaan dan siap dipulihkan. Tutup lalu buka kembali aplikasi untuk menerapkan.".to_string(),
        }),
        Some("restore_uploaded") => Some(FlashMessage {
            kind: "success",
            text: "File cadangan unggahan lolos pemeriksaan dan siap dipulihkan. Tutup lalu buka kembali aplikasi untuk menerapkan.".to_string(),
        }),
        Some("restore_cancelled") => Some(FlashMessage {
            kind: "success",
            text: "Jadwal pemulihan database berhasil dibatalkan.".to_string(),
        }),
        _ => None,
    };

    Ok(HtmlTemplate(BackupPageTemplate {
        shell,
        flash_message,
        backup_dir_display,
        secondary_backup_dir_display,
        pending_restore_file,
        files,
    })
    .into_response())
}

async fn backup_now_handler(
    auth: AuthUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, AppError> {
    require_role(&auth, &[Role::Admin, Role::Doctor])?;

    let form_csrf = parse_form_pairs(&body)
        .into_iter()
        .find(|(k, _)| k == "_csrf")
        .map(|(_, v)| v);
    verify_csrf(&auth, &headers, form_csrf.as_deref())?;

    let filename =
        run_backup_now(&state.pool, &state.config.backup_dir, Some(auth.user_id)).await?;
    let source_file = state.config.backup_dir.join(&filename);
    let mirrored_ok = mirror_backup_non_fatal(
        &source_file,
        state.config.secondary_backup_dir.as_deref(),
        DEFAULT_RETAIN_COUNT,
    )
    .await;
    let redirect_url = if mirrored_ok {
        "/admin/backup?msg=created"
    } else {
        "/admin/backup?msg=created_mirror_warn"
    };
    Ok(Redirect::to(redirect_url).into_response())
}

async fn restore_stage_handler(
    auth: AuthUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(filename): AxumPath<String>,
    body: Bytes,
) -> Result<Response, AppError> {
    require_role(&auth, &[Role::Admin, Role::Doctor])?;

    let form_csrf = parse_form_pairs(&body)
        .into_iter()
        .find(|(k, _)| k == "_csrf")
        .map(|(_, v)| v);
    verify_csrf(&auth, &headers, form_csrf.as_deref())?;

    stage_backup_restore(
        &state.pool,
        &state.config.backup_dir,
        &state.config.database_path,
        &filename,
        auth.user_id,
    )
    .await?;

    Ok(Redirect::to("/admin/backup?msg=restore_staged").into_response())
}

async fn restore_cancel_handler(
    auth: AuthUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, AppError> {
    require_role(&auth, &[Role::Admin, Role::Doctor])?;

    let form_csrf = parse_form_pairs(&body)
        .into_iter()
        .find(|(k, _)| k == "_csrf")
        .map(|(_, v)| v);
    verify_csrf(&auth, &headers, form_csrf.as_deref())?;

    cancel_pending_restore(&state.pool, &state.config.database_path, auth.user_id).await?;

    Ok(Redirect::to("/admin/backup?msg=restore_cancelled").into_response())
}

pub fn validate_upload_size(total_bytes: u64) -> Result<(), AppError> {
    if total_bytes > MAX_UPLOAD_BYTES {
        return Err(AppError::Validation(MAX_UPLOAD_SIZE_ERROR.to_string()));
    }
    Ok(())
}

fn map_multipart_error(err: MultipartError) -> AppError {
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return AppError::Validation(MAX_UPLOAD_SIZE_ERROR.to_string());
    }
    tracing::warn!(status = %err.status(), "gagal membaca data unggahan multipart backup");
    AppError::Validation(
        "Permintaan unggahan file cadangan tidak valid. Pilih file cadangan (.db) lalu coba lagi."
            .to_string(),
    )
}

async fn read_bounded_csrf_field(field: &mut Field<'_>) -> Result<String, AppError> {
    let mut buf = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(map_multipart_error)? {
        if buf.len().saturating_add(chunk.len()) > MAX_CSRF_FIELD_BYTES {
            return Err(AppError::CsrfInvalid);
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| AppError::CsrfInvalid)
}

struct UploadedFileInfo {
    display_label: String,
    byte_len: u64,
}

async fn stream_backup_file_to_temp(
    field: &mut Field<'_>,
    backup_dir: &Path,
    upload_tmp_path: &Path,
) -> Result<UploadedFileInfo, AppError> {
    let raw_name = field.file_name().unwrap_or("");
    let base_name = extract_basename(raw_name).trim();
    if base_name.is_empty() {
        return Err(AppError::Validation(
            "Pilih file cadangan (.db) yang valid terlebih dahulu.".to_string(),
        ));
    }
    if !has_db_extension(base_name) {
        return Err(AppError::Validation(
            "File cadangan harus berekstensi .db.".to_string(),
        ));
    }
    let display_label = sanitize_upload_label(base_name);

    tokio::fs::create_dir_all(backup_dir)
        .await
        .map_err(|e| AppError::Internal(format!("Gagal menyiapkan folder backup: {e}")))?;

    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(upload_tmp_path)
        .await
        .map_err(|e| AppError::Internal(format!("Gagal membuat file sementara unggahan: {e}")))?;

    let mut total_bytes: u64 = 0;
    let mut header_buf = Vec::with_capacity(SQLITE_MAGIC_HEADER.len());
    let mut header_verified = false;

    while let Some(chunk) = field.chunk().await.map_err(map_multipart_error)? {
        if chunk.is_empty() {
            continue;
        }
        total_bytes = total_bytes.saturating_add(chunk.len() as u64);
        if let Err(err) = validate_upload_size(total_bytes) {
            drop(file);
            return Err(err);
        }

        if !header_verified {
            let need = SQLITE_MAGIC_HEADER.len().saturating_sub(header_buf.len());
            let take = need.min(chunk.len());
            header_buf.extend_from_slice(&chunk[..take]);
            if header_buf.len() == SQLITE_MAGIC_HEADER.len() {
                if header_buf.as_slice() != SQLITE_MAGIC_HEADER {
                    drop(file);
                    return Err(AppError::Validation(
                        "File yang diunggah bukan database SQLite yang valid.".to_string(),
                    ));
                }
                header_verified = true;
            }
        }

        file.write_all(&chunk).await.map_err(|e| {
            AppError::Internal(format!("Gagal menulis file cadangan sementara: {e}"))
        })?;
    }

    file.flush().await.map_err(|e| {
        AppError::Internal(format!(
            "Gagal menyelesaikan penulisan file cadangan sementara: {e}"
        ))
    })?;
    file.sync_all().await.map_err(|e| {
        AppError::Internal(format!(
            "Gagal menyinkronkan file cadangan sementara ke disk: {e}"
        ))
    })?;
    drop(file);

    Ok(UploadedFileInfo {
        display_label,
        byte_len: total_bytes,
    })
}

async fn process_upload_staging(
    state: &AppState,
    auth: &AuthUser,
    headers: &HeaderMap,
    mut multipart: Multipart,
    upload_tmp_path: &Path,
) -> Result<(), AppError> {
    let mut form_csrf: Option<String> = None;
    let mut uploaded: Option<UploadedFileInfo> = None;

    while let Some(mut field) = multipart.next_field().await.map_err(map_multipart_error)? {
        match field.name() {
            Some("_csrf") => {
                let token = read_bounded_csrf_field(&mut field).await?;
                verify_csrf(auth, headers, Some(&token))?;
                form_csrf = Some(token);
            }
            Some("backup_file") => {
                verify_csrf(auth, headers, form_csrf.as_deref())?;
                if uploaded.is_some() {
                    return Err(AppError::Validation(
                        "Unggah satu file cadangan (.db) saja dalam satu waktu.".to_string(),
                    ));
                }
                let info = stream_backup_file_to_temp(
                    &mut field,
                    &state.config.backup_dir,
                    upload_tmp_path,
                )
                .await?;
                uploaded = Some(info);
            }
            _ => {}
        }
    }

    verify_csrf(auth, headers, form_csrf.as_deref())?;

    let Some(info) = uploaded else {
        return Err(AppError::Validation(
            "Pilih file cadangan (.db) yang valid terlebih dahulu.".to_string(),
        ));
    };
    if info.byte_len < SQLITE_MAGIC_HEADER.len() as u64 {
        return Err(AppError::Validation(
            "Pilih file cadangan (.db) yang valid terlebih dahulu.".to_string(),
        ));
    }

    stage_verified_backup_file(
        &state.pool,
        StageRestoreParams {
            backup_dir: &state.config.backup_dir,
            db_path: &state.config.database_path,
            source_path: upload_tmp_path,
            meta_label: &info.display_label,
            actor_id: auth.user_id,
            audit_action: "DB_RESTORE_UPLOAD_STAGE",
            audit_summary: "Pemulihan database dari file unggahan dijadwalkan",
        },
    )
    .await
}

async fn remove_file_with_retry_warn(path: &Path, context: &str) {
    for attempt in 0..10 {
        match tokio::fs::remove_file(path).await {
            Ok(()) => return,
            Err(rm_err) if rm_err.kind() == ErrorKind::NotFound => return,
            Err(rm_err) if rm_err.kind() == ErrorKind::PermissionDenied && attempt < 9 => {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Err(rm_err) => {
                tracing::warn!(error = %rm_err, "{context}");
                return;
            }
        }
    }
}

async fn cleanup_upload_temp(upload_tmp_path: &Path) {
    remove_file_with_retry_warn(
        upload_tmp_path,
        "gagal membersihkan file unggahan sementara",
    )
    .await;
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", upload_tmp_path.display()));
        remove_file_with_retry_warn(&sidecar, "gagal membersihkan sidecar unggahan sementara")
            .await;
    }
}

struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Err(err) = std::fs::remove_file(&self.path) {
            if err.kind() != ErrorKind::NotFound {
                tracing::warn!(
                    error = %err,
                    "gagal membersihkan file unggahan sementara saat drop"
                );
            }
        }
        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{suffix}", self.path.display()));
            if let Err(err) = std::fs::remove_file(&sidecar) {
                if err.kind() != ErrorKind::NotFound {
                    tracing::warn!(
                        error = %err,
                        "gagal membersihkan sidecar unggahan sementara saat drop"
                    );
                }
            }
        }
    }
}

async fn backup_upload_handler(
    auth: AuthUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Response, AppError> {
    require_role(&auth, &[Role::Admin, Role::Doctor])?;

    let multipart = multipart.map_err(|err| {
        tracing::warn!(
            status = %err.status(),
            "format permintaan unggahan backup multipart ditolak"
        );
        AppError::Validation(
            "Format unggahan tidak valid. Gunakan formulir unggah file cadangan (.db).".to_string(),
        )
    })?;

    let upload_tmp_path = state
        .config
        .backup_dir
        .join(format!(".upload.tmp.{}", next_unique_nonce()));
    let mut temp_guard = TempFileGuard::new(upload_tmp_path.clone());

    let outcome =
        process_upload_staging(&state, &auth, &headers, multipart, &upload_tmp_path).await;
    cleanup_upload_temp(&upload_tmp_path).await;
    temp_guard.disarm();
    outcome?;

    Ok(Redirect::to("/admin/backup?msg=restore_uploaded").into_response())
}

async fn download_backup(
    auth: AuthUser,
    State(state): State<AppState>,
    AxumPath(filename): AxumPath<String>,
) -> Result<Response, AppError> {
    require_role(&auth, &[Role::Admin, Role::Doctor])?;

    if !is_valid_backup_filename(&filename) {
        return Err(AppError::Validation(
            "Nama file backup tidak valid.".to_string(),
        ));
    }

    let full_path = state.config.backup_dir.join(&filename);
    let meta = tokio::fs::symlink_metadata(&full_path)
        .await
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => AppError::NotFound("File backup tidak ditemukan.".to_string()),
            _ => AppError::Internal(format!("Gagal memeriksa file backup: {e}")),
        })?;
    if !meta.file_type().is_file() {
        return Err(AppError::NotFound(
            "File backup tidak ditemukan.".to_string(),
        ));
    }

    let bytes = tokio::fs::read(&full_path)
        .await
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => AppError::NotFound("File backup tidak ditemukan.".to_string()),
            _ => AppError::Internal(format!("Gagal membaca file backup: {e}")),
        })?;

    record_audit(
        &state.pool,
        Some(auth.user_id),
        "DB_BACKUP_DOWNLOAD",
        "backup",
        None,
        &format!("Backup database {filename} diunduh"),
    )
    .await?;

    let mut headers = HeaderMap::new();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .map_err(|_| AppError::Internal("Gagal menyusun header unduhan backup.".to_string()))?;
    headers.insert(CONTENT_DISPOSITION, disposition);
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));

    Ok((StatusCode::OK, headers, bytes).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    fn make_temp_dir(label: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "apps-adm-medic-backup-unit-{label}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn validates_exact_backup_filename_format() {
        assert!(is_valid_backup_filename("clinic-20261222.db"));
        assert!(!is_valid_backup_filename("../clinic.db"));
        assert!(!is_valid_backup_filename("..\\clinic-20261222.db"));
        assert!(!is_valid_backup_filename("clinic-20261222.tmp.db"));
        assert!(!is_valid_backup_filename("clinic-2026122.db"));
        assert!(!is_valid_backup_filename("clinic-2026122a.db"));
        assert!(!is_valid_backup_filename("bad.db"));
        assert!(!is_valid_backup_filename("sub/clinic-20261222.db"));
    }

    #[test]
    fn validates_upload_extension_and_sanitizes_display_label() {
        assert!(has_db_extension("clinic-20261225.db"));
        assert!(has_db_extension("C:\\flashdisk\\BACKUP.DB"));
        assert!(!has_db_extension(".db"));
        assert!(!has_db_extension("backup.txt"));
        assert!(!has_db_extension("clinic.db.exe"));

        assert_eq!(
            sanitize_upload_label("C:\\flashdisk\\..\\backup klinik (2026).DB"),
            "backupklinik2026.DB"
        );
        assert_eq!(sanitize_upload_label("../..db"), "db");
        assert_eq!(sanitize_upload_label("...."), "file-unggah.db");
        assert_eq!(sanitize_upload_label(""), "file-unggah.db");
        assert!(sanitize_upload_label(&format!("{}.db", "a".repeat(100))).len() <= 64);
    }

    #[test]
    fn prune_keeps_newest_and_ignores_unrelated_files() -> Result<(), Box<dyn std::error::Error>> {
        let dir = make_temp_dir("prune")?;

        for day in 1..=31 {
            std::fs::write(dir.join(format!("clinic-202601{day:02}.db")), b"x")?;
        }
        for day in 1..=4 {
            std::fs::write(dir.join(format!("clinic-202602{day:02}.db")), b"x")?;
        }
        std::fs::write(dir.join("catatan.txt"), b"keep")?;

        let deleted = prune_old_backups(&dir, 30)?;
        assert_eq!(deleted, 5);
        assert!(!dir.join("clinic-20260101.db").exists());
        assert!(!dir.join("clinic-20260105.db").exists());
        assert!(dir.join("clinic-20260106.db").exists());
        assert!(dir.join("clinic-20260204.db").exists());
        assert!(dir.join("catatan.txt").exists());

        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn temp_file_guard_removes_files_when_armed_and_keeps_when_disarmed(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = make_temp_dir("temp-guard")?;
        let armed_path = dir.join(".upload.tmp.armed");
        let armed_wal = PathBuf::from(format!("{}-wal", armed_path.display()));
        let armed_shm = PathBuf::from(format!("{}-shm", armed_path.display()));
        std::fs::write(&armed_path, b"tmp")?;
        std::fs::write(&armed_wal, b"wal")?;
        std::fs::write(&armed_shm, b"shm")?;
        {
            let _guard = TempFileGuard::new(armed_path.clone());
        }
        assert!(!armed_path.exists());
        assert!(!armed_wal.exists());
        assert!(!armed_shm.exists());

        let disarmed_path = dir.join(".upload.tmp.disarmed");
        std::fs::write(&disarmed_path, b"keep")?;
        {
            let mut guard = TempFileGuard::new(disarmed_path.clone());
            guard.disarm();
        }
        assert!(disarmed_path.exists());

        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn upload_limit_constants_and_error_match_250_mb() {
        assert_eq!(MAX_UPLOAD_BYTES, 250 * 1024 * 1024);
        assert_eq!(MAX_UPLOAD_BODY_BYTES, (250 * 1024 * 1024) + 64 * 1024);
        assert!(MAX_UPLOAD_SIZE_ERROR.contains("250 MB"));
        assert!(!MAX_UPLOAD_SIZE_ERROR.contains(" 50 MB"));
    }
}
