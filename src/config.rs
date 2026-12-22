use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::AppError;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_path: PathBuf,
    pub backup_dir: PathBuf,
    pub session_ttl_hours: i64,
}

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    host: Option<String>,
    port: Option<u16>,
    database_path: Option<PathBuf>,
    backup_dir: Option<PathBuf>,
    session_ttl_hours: Option<i64>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8080,
            database_path: PathBuf::from("data/clinic.db"),
            backup_dir: PathBuf::from("backups"),
            session_ttl_hours: 12,
        }
    }
}

impl AppConfig {
    pub fn load() -> Result<Self, AppError> {
        let _ = dotenvy::dotenv();

        let mut cfg = Self::default();
        let config_path = Path::new("config.toml");
        if config_path.exists() {
            let content = fs::read_to_string(config_path)
                .map_err(|e| AppError::Internal(format!("Gagal membaca config.toml: {e}")))?;
            let parsed: FileConfig = toml::from_str(&content)
                .map_err(|e| AppError::Internal(format!("Format config.toml tidak valid: {e}")))?;
            if let Some(host) = parsed.host {
                cfg.host = host;
            }
            if let Some(port) = parsed.port {
                cfg.port = port;
            }
            if let Some(database_path) = parsed.database_path {
                cfg.database_path = database_path;
            }
            if let Some(backup_dir) = parsed.backup_dir {
                cfg.backup_dir = backup_dir;
            }
            if let Some(session_ttl_hours) = parsed.session_ttl_hours {
                cfg.session_ttl_hours = session_ttl_hours;
            }
        }

        if let Ok(host) = env::var("APP_HOST") {
            if !host.trim().is_empty() {
                cfg.host = host;
            }
        }
        if let Ok(port_str) = env::var("APP_PORT") {
            cfg.port = port_str.parse::<u16>().map_err(|_| {
                AppError::Validation("Nilai APP_PORT harus berupa angka 1-65535.".to_string())
            })?;
        }
        if let Ok(db_path) = env::var("APP_DB_PATH") {
            if !db_path.trim().is_empty() {
                cfg.database_path = PathBuf::from(db_path);
            }
        }
        if let Ok(backup_dir) = env::var("APP_BACKUP_DIR") {
            if !backup_dir.trim().is_empty() {
                cfg.backup_dir = PathBuf::from(backup_dir);
            }
        }
        if let Ok(ttl_str) = env::var("APP_SESSION_TTL_HOURS") {
            cfg.session_ttl_hours = ttl_str.parse::<i64>().map_err(|_| {
                AppError::Validation(
                    "Nilai APP_SESSION_TTL_HOURS harus berupa angka bulat positif.".to_string(),
                )
            })?;
        }

        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if self.port == 0 {
            return Err(AppError::Validation(
                "Port server tidak boleh bernilai 0.".to_string(),
            ));
        }
        if self.session_ttl_hours <= 0 {
            return Err(AppError::Validation(
                "Masa berlaku sesi harus lebih dari 0 jam.".to_string(),
            ));
        }
        Ok(())
    }
}
