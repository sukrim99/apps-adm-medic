use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

use crate::error::AppError;

pub async fn init_pool(db_path: &Path) -> Result<SqlitePool, AppError> {
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                AppError::Internal(format!("Gagal membuat folder database lokal: {e}"))
            })?;
        }
    }

    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_millis(5000))
        .synchronous(SqliteSynchronous::Normal);

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| AppError::Internal(format!("Gagal menjalankan migrasi database: {e}")))?;

    Ok(pool)
}

/// Applies a staged database restore file before opening the SQLite pool on startup.
/// Returns `Ok(true)` if a pending restore was applied, `Ok(false)` if none was staged.
pub fn apply_pending_restore(db_path: &Path) -> Result<bool, AppError> {
    let pending_path = PathBuf::from(format!("{}.restore_pending", db_path.display()));
    let meta_path = PathBuf::from(format!("{}.restore_pending.meta", db_path.display()));
    let bak_path = PathBuf::from(format!("{}.before_restore.bak", db_path.display()));

    let pending_meta = match fs::symlink_metadata(&pending_path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => {
            return Err(AppError::Internal(format!(
                "Gagal memeriksa file pemulihan database: {e}"
            )));
        }
    };
    if !pending_meta.file_type().is_file() {
        return Err(AppError::Internal(
            "File pemulihan database bukan file reguler yang aman.".to_string(),
        ));
    }

    // Back up current DB and any uncheckpointed WAL/SHM sidecars BEFORE mutating anything.
    if db_path.exists() {
        fs::copy(db_path, &bak_path).map_err(|e| {
            AppError::Internal(format!(
                "Gagal membuat cadangan pengaman sebelum pemulihan: {e}"
            ))
        })?;
    }
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", db_path.display()));
        let bak_sidecar = PathBuf::from(format!("{}{suffix}", bak_path.display()));
        match fs::symlink_metadata(&sidecar) {
            Ok(meta) if meta.file_type().is_file() => {
                fs::copy(&sidecar, &bak_sidecar).map_err(|e| {
                    AppError::Internal(format!(
                        "Gagal mencadangkan file pendamping database ({suffix}): {e}"
                    ))
                })?;
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(AppError::Internal(format!(
                    "Gagal memeriksa file pendamping database ({suffix}): {e}"
                )));
            }
        }
    }

    // Atomic replacement only; never overwrite active db_path via direct fs::copy.
    if let Err(rename_err) = fs::rename(&pending_path, db_path) {
        tracing::error!(
            error = %rename_err,
            "gagal melakukan rename atomik saat pemulihan database"
        );
        return Err(AppError::Internal(format!(
            "Gagal menerapkan file pemulihan database secara atomik: {rename_err}"
        )));
    }

    // Clean up old WAL/SHM sidecars belonging to the previous database file.
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", db_path.display()));
        match fs::remove_file(&sidecar) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(AppError::Internal(format!(
                    "Gagal membersihkan file sementara database ({}): {e}",
                    sidecar.display()
                )));
            }
        }
    }

    // Best-effort cleanup of metadata file; DB has already been safely replaced.
    if let Err(e) = fs::remove_file(&meta_path) {
        if e.kind() != ErrorKind::NotFound {
            tracing::warn!(
                error = %e,
                "gagal menghapus metadata pemulihan setelah database berhasil diganti"
            );
        }
    }

    Ok(true)
}

pub async fn init_memory_pool() -> Result<SqlitePool, AppError> {
    let options = SqliteConnectOptions::new()
        .filename(":memory:")
        .foreign_keys(true)
        .busy_timeout(Duration::from_millis(5000));

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| AppError::Internal(format!("Gagal menjalankan migrasi database: {e}")))?;

    Ok(pool)
}
