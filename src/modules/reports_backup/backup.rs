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
    files: Vec<BackupFileItem>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/backup", get(backup_page))
        .route("/admin/backup/now", post(backup_now_handler))
        .route("/admin/backup/download/{filename}", get(download_backup))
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
    let files = tokio::task::spawn_blocking(move || list_backup_files(&dir_for_list))
        .await
        .map_err(|e| AppError::Internal(format!("Gagal memuat daftar file backup: {e}")))??;

    let flash_message = match query.msg.as_deref() {
        Some("created") => Some(FlashMessage {
            kind: "success",
            text: "Cadangan data berhasil dibuat dan disimpan.".to_string(),
        }),
        _ => None,
    };

    Ok(HtmlTemplate(BackupPageTemplate {
        shell,
        flash_message,
        backup_dir_display,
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
