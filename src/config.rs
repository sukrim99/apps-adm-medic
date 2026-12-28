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
    pub log_dir: PathBuf,
    pub secondary_backup_dir: Option<PathBuf>,
    pub session_ttl_hours: i64,
    pub timezone_offset_hours: i32,
}

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    host: Option<String>,
    port: Option<u16>,
    database_path: Option<String>,
    backup_dir: Option<String>,
    log_dir: Option<String>,
    secondary_backup_dir: Option<String>,
    session_ttl_hours: Option<i64>,
    timezone_offset_hours: Option<i32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8080,
            database_path: PathBuf::from("data/clinic.db"),
            backup_dir: PathBuf::from("backups"),
            log_dir: PathBuf::from("logs"),
            secondary_backup_dir: None,
            session_ttl_hours: 12,
            timezone_offset_hours: 7,
        }
    }
}

fn non_empty_trimmed_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

#[cfg(debug_assertions)]
fn is_cargo_debug_dir(exe_dir: &Path) -> bool {
    let components: Vec<&str> = exe_dir
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .collect();
    let len = components.len();
    if len >= 2
        && components[len - 2].eq_ignore_ascii_case("target")
        && components[len - 1].eq_ignore_ascii_case("debug")
    {
        return true;
    }
    len >= 3
        && components[len - 3].eq_ignore_ascii_case("target")
        && components[len - 2].eq_ignore_ascii_case("debug")
        && components[len - 1].eq_ignore_ascii_case("deps")
}

#[cfg(debug_assertions)]
fn select_debug_base_dir(exe_dir: &Path, cwd: Option<&Path>) -> PathBuf {
    if is_cargo_debug_dir(exe_dir) {
        if let Some(dir) = cwd {
            if dir.join("Cargo.toml").is_file() {
                return dir.to_path_buf();
            }
        }
    }
    exe_dir.to_path_buf()
}

impl AppConfig {
    /// Menentukan direktori dasar aplikasi untuk menyelesaikan path relatif.
    /// Pada rilis (`not(debug_assertions)`), selalu menggunakan folder induk executable.
    /// Pada mode debug (`cargo run`), fallback ke `current_dir()` jika berada di `target/debug`.
    pub fn resolve_base_dir() -> Result<PathBuf, AppError> {
        let exe_path = env::current_exe().map_err(|e| {
            AppError::Internal(format!("Gagal menentukan lokasi file aplikasi: {e}"))
        })?;
        let exe_dir = exe_path.parent().ok_or_else(|| {
            AppError::Internal("Folder induk file aplikasi tidak ditemukan.".to_string())
        })?;

        #[cfg(debug_assertions)]
        {
            let cwd = env::current_dir().ok();
            Ok(select_debug_base_dir(exe_dir, cwd.as_deref()))
        }

        #[cfg(not(debug_assertions))]
        {
            Ok(exe_dir.to_path_buf())
        }
    }

    /// Menyelesaikan path relatif terhadap `base_dir`; path absolut dipertahankan apa adanya.
    pub fn resolve_path(base_dir: &Path, path: PathBuf) -> PathBuf {
        if path.is_absolute() {
            path
        } else {
            base_dir.join(path)
        }
    }

    pub fn load() -> Result<Self, AppError> {
        let base_dir = Self::resolve_base_dir()?;
        let _ = dotenvy::from_path(base_dir.join(".env"));
        Self::load_from_base(&base_dir)
    }

    pub fn load_from_base(base_dir: &Path) -> Result<Self, AppError> {
        Self::load_from_base_with_env(base_dir, |key| env::var(key).ok())
    }

    fn load_from_base_with_env<F>(base_dir: &Path, get_env: F) -> Result<Self, AppError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut cfg = Self::default();
        let config_path = base_dir.join("config.toml");
        if config_path.exists() {
            let content = fs::read_to_string(&config_path)
                .map_err(|e| AppError::Internal(format!("Gagal membaca config.toml: {e}")))?;
            let parsed: FileConfig = toml::from_str(&content)
                .map_err(|e| AppError::Internal(format!("Format config.toml tidak valid: {e}")))?;
            if let Some(host) = parsed.host {
                cfg.host = host;
            }
            if let Some(port) = parsed.port {
                cfg.port = port;
            }
            if let Some(database_path) = parsed
                .database_path
                .as_deref()
                .and_then(non_empty_trimmed_path)
            {
                cfg.database_path = database_path;
            }
            if let Some(backup_dir) = parsed
                .backup_dir
                .as_deref()
                .and_then(non_empty_trimmed_path)
            {
                cfg.backup_dir = backup_dir;
            }
            if let Some(log_dir) = parsed.log_dir.as_deref().and_then(non_empty_trimmed_path) {
                cfg.log_dir = log_dir;
            }
            if let Some(secondary_backup_dir) = parsed
                .secondary_backup_dir
                .as_deref()
                .and_then(non_empty_trimmed_path)
            {
                cfg.secondary_backup_dir = Some(secondary_backup_dir);
            }
            if let Some(session_ttl_hours) = parsed.session_ttl_hours {
                cfg.session_ttl_hours = session_ttl_hours;
            }
            if let Some(timezone_offset_hours) = parsed.timezone_offset_hours {
                cfg.timezone_offset_hours = timezone_offset_hours;
            }
        }

        if let Some(host) = get_env("APP_HOST") {
            if !host.trim().is_empty() {
                cfg.host = host;
            }
        }
        if let Some(port_str) = get_env("APP_PORT") {
            cfg.port = port_str.trim().parse::<u16>().map_err(|_| {
                AppError::Validation("Nilai APP_PORT harus berupa angka 1-65535.".to_string())
            })?;
        }
        if let Some(db_path) = get_env("APP_DB_PATH")
            .as_deref()
            .and_then(non_empty_trimmed_path)
        {
            cfg.database_path = db_path;
        }
        if let Some(backup_dir) = get_env("APP_BACKUP_DIR")
            .as_deref()
            .and_then(non_empty_trimmed_path)
        {
            cfg.backup_dir = backup_dir;
        }
        if let Some(log_dir) = get_env("APP_LOG_DIR")
            .as_deref()
            .and_then(non_empty_trimmed_path)
        {
            cfg.log_dir = log_dir;
        }
        if let Some(secondary_backup_dir) = get_env("APP_SECONDARY_BACKUP_DIR")
            .as_deref()
            .and_then(non_empty_trimmed_path)
        {
            cfg.secondary_backup_dir = Some(secondary_backup_dir);
        }
        if let Some(ttl_str) = get_env("APP_SESSION_TTL_HOURS") {
            cfg.session_ttl_hours = ttl_str.trim().parse::<i64>().map_err(|_| {
                AppError::Validation(
                    "Nilai APP_SESSION_TTL_HOURS harus berupa angka bulat positif.".to_string(),
                )
            })?;
        }
        if let Some(tz_str) = get_env("APP_TIMEZONE_OFFSET_HOURS") {
            cfg.timezone_offset_hours = tz_str.trim().parse::<i32>().map_err(|_| {
                AppError::Validation(
                    "Nilai APP_TIMEZONE_OFFSET_HOURS harus berupa angka bulat antara -12 sampai 14."
                        .to_string(),
                )
            })?;
        }

        cfg.database_path = Self::resolve_path(base_dir, cfg.database_path);
        cfg.backup_dir = Self::resolve_path(base_dir, cfg.backup_dir);
        cfg.log_dir = Self::resolve_path(base_dir, cfg.log_dir);
        cfg.secondary_backup_dir = cfg
            .secondary_backup_dir
            .map(|dir| Self::resolve_path(base_dir, dir));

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
        if !(-12..=14).contains(&self.timezone_offset_hours) {
            return Err(AppError::Validation(
                "Offset zona waktu harus berada di antara -12 sampai +14 jam.".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let dir = env::temp_dir().join(format!("apps-adm-medic-cfg-{label}-{pid}-{seq}"));
            fs::create_dir_all(&dir).expect("gagal membuat folder sementara pengujian");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolve_path_joins_relative_and_preserves_absolute() {
        let base_dir = TempDirGuard::new("resolve");
        let abs_target = env::temp_dir().join("klinik-abs-target.db");

        assert_eq!(
            AppConfig::resolve_path(base_dir.path(), PathBuf::from("data/clinic.db")),
            base_dir.path().join("data/clinic.db")
        );
        assert_eq!(
            AppConfig::resolve_path(base_dir.path(), abs_target.clone()),
            abs_target
        );
    }

    #[test]
    fn load_from_base_resolves_defaults_relative_to_base_dir() {
        let base_dir = TempDirGuard::new("defaults");

        let cfg = AppConfig::load_from_base_with_env(base_dir.path(), |_| None)
            .expect("config default seharusnya valid");

        assert_eq!(cfg.host, "0.0.0.0");
        assert_eq!(cfg.port, 8080);
        assert_eq!(cfg.database_path, base_dir.path().join("data/clinic.db"));
        assert_eq!(cfg.backup_dir, base_dir.path().join("backups"));
        assert_eq!(cfg.log_dir, base_dir.path().join("logs"));
        assert_eq!(cfg.secondary_backup_dir, None);
        assert_eq!(cfg.session_ttl_hours, 12);
        assert_eq!(cfg.timezone_offset_hours, 7);
    }

    #[test]
    fn load_from_base_reads_config_toml_and_handles_relative_vs_absolute_paths() {
        let base_dir = TempDirGuard::new("toml");
        let abs_backup = TempDirGuard::new("abs-backup");
        let abs_backup_toml = abs_backup.path().to_string_lossy().replace('\\', "\\\\");

        let toml_content = format!(
            r#"
host = "127.0.0.1"
port = 9090
database_path = "custom_data/klinik.db"
backup_dir = "{abs_backup_toml}"
log_dir = "custom_logs"
secondary_backup_dir = "mirror_backups"
session_ttl_hours = 24
timezone_offset_hours = 8
"#
        );
        fs::write(base_dir.path().join("config.toml"), toml_content)
            .expect("gagal menulis config.toml pengujian");

        let cfg = AppConfig::load_from_base_with_env(base_dir.path(), |_| None)
            .expect("config.toml seharusnya termuat");

        assert_eq!(cfg.host, "127.0.0.1");
        assert_eq!(cfg.port, 9090);
        assert_eq!(
            cfg.database_path,
            base_dir.path().join("custom_data/klinik.db")
        );
        assert_eq!(cfg.backup_dir, abs_backup.path());
        assert_eq!(cfg.log_dir, base_dir.path().join("custom_logs"));
        assert_eq!(
            cfg.secondary_backup_dir,
            Some(base_dir.path().join("mirror_backups"))
        );
        assert_eq!(cfg.session_ttl_hours, 24);
        assert_eq!(cfg.timezone_offset_hours, 8);
    }

    #[test]
    fn load_from_base_applies_env_overrides_and_ignores_blank_secondary_backup_dir() {
        let base_dir = TempDirGuard::new("env");
        let abs_db = env::temp_dir().join("env-override-clinic.db");
        let abs_secondary = env::temp_dir().join("env-secondary-backup");

        let mut env_map = HashMap::new();
        env_map.insert("APP_DB_PATH", abs_db.to_string_lossy().into_owned());
        env_map.insert("APP_BACKUP_DIR", "env_backups".to_string());
        env_map.insert("APP_LOG_DIR", "env_logs".to_string());
        env_map.insert(
            "APP_SECONDARY_BACKUP_DIR",
            abs_secondary.to_string_lossy().into_owned(),
        );
        env_map.insert("APP_TIMEZONE_OFFSET_HOURS", "9".to_string());

        let cfg =
            AppConfig::load_from_base_with_env(base_dir.path(), |key| env_map.get(key).cloned())
                .expect("override env seharusnya valid");

        assert_eq!(cfg.database_path, abs_db);
        assert_eq!(cfg.backup_dir, base_dir.path().join("env_backups"));
        assert_eq!(cfg.log_dir, base_dir.path().join("env_logs"));
        assert_eq!(cfg.secondary_backup_dir, Some(abs_secondary));
        assert_eq!(cfg.timezone_offset_hours, 9);

        // Whitespace-only APP_SECONDARY_BACKUP_DIR must be ignored.
        let cfg_blank = AppConfig::load_from_base_with_env(base_dir.path(), |key| {
            if key == "APP_SECONDARY_BACKUP_DIR" {
                Some("   \t ".to_string())
            } else {
                None
            }
        })
        .expect("env secondary kosong seharusnya diabaikan");
        assert_eq!(cfg_blank.secondary_backup_dir, None);
    }

    #[test]
    fn load_from_base_public_api_reads_config_in_base_dir() {
        let base_dir = TempDirGuard::new("public-api");
        fs::write(
            base_dir.path().join("config.toml"),
            "port = 8123\nlog_dir = \"klinik_logs\"\n",
        )
        .expect("gagal menulis config.toml");

        let cfg =
            AppConfig::load_from_base(base_dir.path()).expect("load_from_base seharusnya berhasil");
        assert_eq!(cfg.port, 8123);
        assert_eq!(cfg.log_dir, base_dir.path().join("klinik_logs"));
        assert_eq!(cfg.database_path, base_dir.path().join("data/clinic.db"));
    }

    #[test]
    fn validate_checks_timezone_offset_bounds() {
        let valid_min = AppConfig {
            timezone_offset_hours: -12,
            ..AppConfig::default()
        };
        assert!(valid_min.validate().is_ok());

        let valid_max = AppConfig {
            timezone_offset_hours: 14,
            ..AppConfig::default()
        };
        assert!(valid_max.validate().is_ok());

        let too_low = AppConfig {
            timezone_offset_hours: -13,
            ..AppConfig::default()
        };
        assert!(too_low.validate().is_err());

        let too_high = AppConfig {
            timezone_offset_hours: 15,
            ..AppConfig::default()
        };
        assert!(too_high.validate().is_err());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn select_debug_base_dir_falls_back_to_cwd_only_for_cargo_target_debug() {
        let workspace = TempDirGuard::new("cargo-ws");
        fs::write(
            workspace.path().join("Cargo.toml"),
            "[package]\nname = \"x\"\n",
        )
        .expect("gagal menulis Cargo.toml tiruan");
        let empty_dir = TempDirGuard::new("no-cargo");

        let target_debug = workspace.path().join("target").join("debug");
        let target_debug_deps = target_debug.join("deps");
        let installed_dir = workspace.path().join("ProgramFiles").join("Klinik");

        assert_eq!(
            select_debug_base_dir(&target_debug, Some(workspace.path())),
            workspace.path()
        );
        assert_eq!(
            select_debug_base_dir(&target_debug_deps, Some(workspace.path())),
            workspace.path()
        );
        assert_eq!(
            select_debug_base_dir(&target_debug, Some(empty_dir.path())),
            target_debug
        );
        assert_eq!(
            select_debug_base_dir(&installed_dir, Some(workspace.path())),
            installed_dir
        );
    }
}
