use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use askama::Template;
use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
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

use crate::domain::{today_wib, Role, UserId};
use crate::error::AppError;
use crate::modules::core_auth::audit::record_audit;
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, parse_form_pairs, AppState, FlashMessage, ShellContext};

const DEFAULT_RETAIN_COUNT: usize = 30;
const DAILY_CHECK_INTERVAL_SECS: u64 = 3600;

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

fn pending_restore_paths(db_path: &Path) -> (PathBuf, PathBuf) {
    let pending = PathBuf::from(format!("{}.restore_pending", db_path.display()));
    let meta = PathBuf::from(format!("{}.restore_pending.meta", db_path.display()));
    (pending, meta)
}

fn read_pending_restore_name(db_path: &Path) -> Option<String> {
    let (pending, meta) = pending_restore_paths(db_path);
    if !pending.exists() {
        return None;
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
        Err(_) => Some("file backup terpilih".to_string()),
    }
}

pub async fn validate_sqlite_backup(path: &Path) -> Result<(), AppError> {
    let opts = SqliteConnectOptions::new().filename(path).read_only(true);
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

    validate_sqlite_backup(&full_path).await?;

    tokio::fs::create_dir_all(backup_dir)
        .await
        .map_err(|e| AppError::Internal(format!("Gagal membuat folder backup: {e}")))?;

    let ts = (Utc::now() + ChronoDuration::hours(7)).format("%Y%m%d-%H%M%S");
    let unique_nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pre_restore_tmp = backup_dir.join(format!("pre-restore-{ts}-{unique_nonce}.tmp.db"));
    let pre_restore_final = backup_dir.join(format!("pre-restore-{ts}-{unique_nonce}.db"));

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

    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| {
                AppError::Internal(format!("Gagal menyiapkan folder database: {e}"))
            })?;
        }
    }

    let (pending_path, meta_path) = pending_restore_paths(db_path);
    let pending_tmp = PathBuf::from(format!(
        "{}.restore_pending.tmp.{unique_nonce}",
        db_path.display()
    ));
    let meta_tmp = PathBuf::from(format!(
        "{}.restore_pending.meta.tmp.{unique_nonce}",
        db_path.display()
    ));

    if let Err(err) = tokio::fs::copy(&full_path, &pending_tmp).await {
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

    if let Err(err) = tokio::fs::write(&meta_tmp, filename.as_bytes()).await {
        remove_file_warn(&meta_tmp, "gagal membersihkan file meta sementara").await;
        remove_file_warn(
            &pending_path,
            "gagal membersihkan file pending setelah gagal menulis meta",
        )
        .await;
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
        remove_file_warn(
            &pending_path,
            "gagal membersihkan file pending setelah gagal rename meta",
        )
        .await;
        return Err(err);
    }

    if let Err(audit_err) = record_audit(
        pool,
        Some(actor_id),
        "DB_RESTORE_STAGE",
        "backup",
        None,
        &format!("Pemulihan database dari {filename} dijadwalkan"),
    )
    .await
    {
        remove_file_warn(
            &pending_path,
            "gagal rollback file pending setelah audit gagal",
        )
        .await;
        remove_file_warn(&meta_path, "gagal rollback file meta setelah audit gagal").await;
        return Err(audit_err);
    }

    Ok(())
}

pub async fn cancel_pending_restore(
    pool: &SqlitePool,
    db_path: &Path,
    actor_id: UserId,
) -> Result<(), AppError> {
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

pub fn spawn_daily_backup_task(pool: SqlitePool, backup_dir: PathBuf) {
    tokio::spawn(async move {
        loop {
            let today_compact = today_wib().replace('-', "");
            let target = backup_dir.join(format!("clinic-{today_compact}.db"));
            match tokio::fs::try_exists(&target).await {
                Ok(true) => {}
                Ok(false) => {
                    if let Err(err) = run_backup_now(&pool, &backup_dir, None).await {
                        tracing::error!(error = %err, "auto-backup harian gagal dijalankan");
                    }
                }
                Err(err) => {
                    tracing::error!(error = %err, "gagal memeriksa keberadaan file backup harian");
                }
            }
            tokio::time::sleep(Duration::from_secs(DAILY_CHECK_INTERVAL_SECS)).await;
        }
    });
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
                let dt = DateTime::<Utc>::from(st) + ChronoDuration::hours(7);
                dt.format("%d-%m-%Y %H:%M WIB").to_string()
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
        Some("restore_staged") => Some(FlashMessage {
            kind: "success",
            text: "File cadangan lolos pemeriksaan dan siap dipulihkan. Tutup lalu buka kembali aplikasi untuk menerapkan.".to_string(),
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

    let _filename =
        run_backup_now(&state.pool, &state.config.backup_dir, Some(auth.user_id)).await?;
    Ok(Redirect::to("/admin/backup?msg=created").into_response())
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
}
