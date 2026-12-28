#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs::{self, File};
use std::io::{self, BufRead, ErrorKind, Write};
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, MutexGuard};

use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::{apply_pending_restore, init_pool};
use apps_adm_medic::domain::set_timezone_offset_hours;
use apps_adm_medic::launcher::{
    detect_lan_ipv4_candidates_offline, is_browser_disabled, is_headless_mode, open_url_in_browser,
    probe_existing_server,
};
use apps_adm_medic::modules::core_auth::password::hash_password;
use apps_adm_medic::modules::core_auth::repo::reset_admin_password_cli;
use apps_adm_medic::modules::reports_backup::backup::spawn_daily_maintenance_task;
use apps_adm_medic::web::{build_router, AppState};
use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use tokio::net::TcpListener;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::EnvFilter;

const LOG_FILE_PREFIX: &str = "apps-adm-medic-";
const LOG_FILE_SUFFIX: &str = ".log";
const MAX_DAILY_LOG_FILES: usize = 30;

fn current_date_with_offset(offset_hours: i32) -> NaiveDate {
    (Utc::now() + ChronoDuration::hours(i64::from(offset_hours))).date_naive()
}

fn daily_log_filename(date: NaiveDate) -> String {
    format!(
        "{LOG_FILE_PREFIX}{}{LOG_FILE_SUFFIX}",
        date.format("%Y-%m-%d")
    )
}

fn parse_daily_log_date(filename: &str) -> Option<NaiveDate> {
    let date_part = filename
        .strip_prefix(LOG_FILE_PREFIX)?
        .strip_suffix(LOG_FILE_SUFFIX)?;
    let bytes = date_part.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[0..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    NaiveDate::parse_from_str(date_part, "%Y-%m-%d").ok()
}

fn prune_old_daily_logs(log_dir: &Path, max_files: usize) -> io::Result<usize> {
    let entries = match fs::read_dir(log_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err),
    };

    let mut dated_files: Vec<(NaiveDate, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        if let Some(date) = parse_daily_log_date(name_str) {
            dated_files.push((date, entry.path()));
        }
    }

    if dated_files.len() <= max_files {
        return Ok(0);
    }

    dated_files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let excess = dated_files.len() - max_files;
    let mut removed = 0;
    for (_, path) in dated_files.into_iter().take(excess) {
        match fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                eprintln!(
                    "Peringatan: gagal menghapus log harian lama {}: {err}",
                    path.display()
                );
            }
        }
    }
    Ok(removed)
}

fn open_daily_log_file(log_dir: &Path, date: NaiveDate) -> io::Result<File> {
    fs::create_dir_all(log_dir)?;
    let path = log_dir.join(daily_log_filename(date));
    fs::OpenOptions::new().create(true).append(true).open(path)
}

struct DailyLogState {
    current_date: NaiveDate,
    file: Option<File>,
}

struct DailyLogWriter {
    log_dir: PathBuf,
    timezone_offset_hours: i32,
    max_files: usize,
    state: Mutex<DailyLogState>,
}

impl DailyLogWriter {
    fn try_new(log_dir: PathBuf, timezone_offset_hours: i32, max_files: usize) -> io::Result<Self> {
        let today = current_date_with_offset(timezone_offset_hours);
        Self::try_new_for_date(log_dir, today, timezone_offset_hours, max_files)
    }

    fn try_new_for_date(
        log_dir: PathBuf,
        date: NaiveDate,
        timezone_offset_hours: i32,
        max_files: usize,
    ) -> io::Result<Self> {
        let file = open_daily_log_file(&log_dir, date)?;
        if let Err(err) = prune_old_daily_logs(&log_dir, max_files) {
            eprintln!(
                "Peringatan: gagal membersihkan log harian lama di {}: {err}",
                log_dir.display()
            );
        }
        Ok(Self {
            log_dir,
            timezone_offset_hours,
            max_files,
            state: Mutex::new(DailyLogState {
                current_date: date,
                file: Some(file),
            }),
        })
    }

    fn make_writer_for_date(&self, date: NaiveDate) -> DailyLogGuard<'_> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if guard.file.is_none() || guard.current_date != date {
            // Tutup handle lama sebelum membuka file hari baru atau menghapus log lama.
            guard.file = None;
            match open_daily_log_file(&self.log_dir, date) {
                Ok(file) => {
                    guard.file = Some(file);
                    guard.current_date = date;
                    if let Err(err) = prune_old_daily_logs(&self.log_dir, self.max_files) {
                        eprintln!(
                            "Peringatan: gagal membersihkan log harian lama di {}: {err}",
                            self.log_dir.display()
                        );
                    }
                }
                Err(err) => {
                    eprintln!(
                        "Peringatan: gagal membuka log harian di {}: {err}",
                        self.log_dir.display()
                    );
                }
            }
        }

        DailyLogGuard(guard)
    }
}

struct DailyLogGuard<'a>(MutexGuard<'a, DailyLogState>);

impl Write for DailyLogGuard<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(file) = self.0.file.as_mut() {
            file.write(buf)
        } else {
            io::stderr().write(buf)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = self.0.file.as_mut() {
            file.flush()
        } else {
            io::stderr().flush()
        }
    }
}

impl<'a> MakeWriter<'a> for DailyLogWriter {
    type Writer = DailyLogGuard<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        let today = current_date_with_offset(self.timezone_offset_hours);
        self.make_writer_for_date(today)
    }
}

fn init_logging(log_dir: &Path, timezone_offset_hours: i32) {
    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    match DailyLogWriter::try_new(
        log_dir.to_path_buf(),
        timezone_offset_hours,
        MAX_DAILY_LOG_FILES,
    ) {
        Ok(writer) => {
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_ansi(false)
                .with_writer(writer)
                .init();
        }
        Err(err) => {
            eprintln!(
                "Peringatan: gagal menyiapkan log harian di {}: {err}",
                log_dir.display()
            );
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_ansi(false)
                .init();
        }
    }
}

fn fallback_log_dir() -> PathBuf {
    AppConfig::resolve_base_dir()
        .map(|base| base.join("logs"))
        .unwrap_or_else(|_| PathBuf::from("logs"))
}

async fn shutdown_signal() {
    match tokio::signal::ctrl_c().await {
        Ok(()) => tracing::info!("sinyal berhenti diterima, menutup server"),
        Err(err) => {
            tracing::error!(error = %err, "gagal mendaftarkan listener Ctrl+C");
            std::future::pending::<()>().await;
        }
    }
}

fn bind_server_socket(
    addr: SocketAddr,
    port: u16,
    local_url: &str,
    headless: bool,
    browser_disabled: bool,
) -> Result<Option<StdTcpListener>, Box<dyn std::error::Error>> {
    match StdTcpListener::bind(addr) {
        Ok(listener) => {
            listener.set_nonblocking(true)?;
            Ok(Some(listener))
        }
        Err(err) if err.kind() == ErrorKind::AddrInUse && probe_existing_server(port) => {
            tracing::info!(
                port,
                "instance server apps-adm-medic sudah berjalan; menggunakan instance aktif"
            );
            if !headless && !browser_disabled {
                open_url_in_browser(local_url);
            }
            Ok(None)
        }
        Err(err) => Err(err.into()),
    }
}

fn log_startup_banner(
    cfg: &AppConfig,
    local_url: &str,
    lan_candidates: &[(String, String)],
    headless: bool,
) {
    let primary_lan_ip = lan_candidates.first().map(|(_, ip)| ip.as_str());
    let extra_candidates: Vec<String> = lan_candidates
        .iter()
        .skip(1)
        .map(|(iface, ip)| format!("{iface}=http://{ip}:{}", cfg.port))
        .collect();

    tracing::info!(
        local_url,
        lan_ip = primary_lan_ip.unwrap_or("-"),
        lan_candidates_count = lan_candidates.len(),
        db = %cfg.database_path.display(),
        backup_dir = %cfg.backup_dir.display(),
        log_dir = %cfg.log_dir.display(),
        headless,
        "apps-adm-medic siap dijalankan (mode lokal LAN)"
    );
    if !extra_candidates.is_empty() {
        tracing::info!(
            alt_lan_urls = %extra_candidates.join(", "),
            "kandidat alamat IP LAN alternatif terdeteksi"
        );
    }

    println!("============================================================");
    println!("  apps-adm-medic siap dijalankan (mode lokal LAN)");
    println!("  Akses dari komputer ini : {local_url}");
    if let Some((iface, ip)) = lan_candidates.first() {
        println!(
            "  Akses dari WiFi/LAN lain: http://{ip}:{} ({iface})",
            cfg.port
        );
    }
    if lan_candidates.len() > 1 {
        println!("  Kandidat IP LAN lain    :");
        for (iface, ip) in lan_candidates.iter().skip(1) {
            println!("    - http://{ip}:{} ({iface})", cfg.port);
        }
    }
    println!(
        "  Database SQLite         : {}",
        cfg.database_path.display()
    );
    println!("  Folder Backup           : {}", cfg.backup_dir.display());
    println!("  Folder Log              : {}", cfg.log_dir.display());
    if headless {
        println!("  Tekan Ctrl+C untuk mematikan server dengan aman.");
    } else {
        println!("  Gunakan ikon system tray untuk membuka atau menutup server.");
    }
    println!("============================================================");
}

fn run_headless_mode(
    std_listener: StdTcpListener,
    cfg: AppConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let pool = init_pool(&cfg.database_path).await?;
        spawn_daily_maintenance_task(
            pool.clone(),
            cfg.backup_dir.clone(),
            cfg.secondary_backup_dir.clone(),
        );

        let listener = TcpListener::from_std(std_listener)?;
        let state = AppState::new(pool.clone(), cfg);
        let app = build_router(state);

        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown_signal())
            .await?;

        pool.close().await;
        Ok::<(), Box<dyn std::error::Error>>(())
    })
}

#[cfg(windows)]
fn send_ready_signal(
    ready_tx: &std::sync::mpsc::SyncSender<Result<(), String>>,
    result: Result<(), String>,
) -> bool {
    if let Err(err) = ready_tx.send(result) {
        tracing::error!(error = %err, "gagal mengirim status kesiapan server ke thread utama");
        return false;
    }
    true
}

#[cfg(windows)]
fn run_windows_desktop_mode(
    std_listener: StdTcpListener,
    cfg: AppConfig,
    local_url: String,
    lan_url: String,
    browser_disabled: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

    let server_thread = std::thread::Builder::new()
        .name("medic-http".to_string())
        .spawn(move || {
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(err) => {
                    let msg = format!("gagal membuat runtime Tokio: {err}");
                    tracing::error!(error = %msg);
                    let _ = send_ready_signal(&ready_tx, Err(msg));
                    return;
                }
            };

            rt.block_on(async move {
                let pool = match init_pool(&cfg.database_path).await {
                    Ok(pool) => pool,
                    Err(err) => {
                        let msg = format!("gagal inisialisasi database: {err}");
                        tracing::error!(error = %msg);
                        let _ = send_ready_signal(&ready_tx, Err(msg));
                        return;
                    }
                };
                spawn_daily_maintenance_task(
                    pool.clone(),
                    cfg.backup_dir.clone(),
                    cfg.secondary_backup_dir.clone(),
                );

                let listener = match TcpListener::from_std(std_listener) {
                    Ok(listener) => listener,
                    Err(err) => {
                        let msg = format!("gagal menyiapkan socket HTTP: {err}");
                        tracing::error!(error = %msg);
                        let _ = send_ready_signal(&ready_tx, Err(msg));
                        pool.close().await;
                        return;
                    }
                };

                let state = AppState::new(pool.clone(), cfg);
                let app = build_router(state);

                if !send_ready_signal(&ready_tx, Ok(())) {
                    pool.close().await;
                    return;
                }

                let serve_result = axum::serve(listener, app)
                    .with_graceful_shutdown(async move {
                        match shutdown_rx.await {
                            Ok(()) => {
                                tracing::info!(
                                    "sinyal berhenti dari system tray diterima, menutup server"
                                );
                            }
                            Err(_) => {
                                tracing::warn!(
                                    "channel shutdown tray tertutup tanpa sinyal eksplisit"
                                );
                            }
                        }
                    })
                    .await;

                if let Err(err) = serve_result {
                    tracing::error!(error = %err, "server HTTP berhenti dengan kesalahan");
                }

                pool.close().await;
                tracing::info!("server HTTP dan koneksi database SQLite telah ditutup");
            });
        })?;

    match ready_rx.recv() {
        Ok(Ok(())) => {
            if !browser_disabled {
                open_url_in_browser(&local_url);
            }
            apps_adm_medic::launcher::run_windows_tray(local_url, lan_url, shutdown_tx);
            if let Err(err) = server_thread.join() {
                tracing::error!(error = ?err, "thread server HTTP berakhir tidak normal");
            }
            Ok(())
        }
        Ok(Err(msg)) => {
            tracing::error!(error = %msg, "gagal memulai server desktop");
            if shutdown_tx.send(()).is_err() {
                tracing::warn!(
                    "channel shutdown sudah tertutup saat membersihkan kegagalan startup server"
                );
            }
            if let Err(err) = server_thread.join() {
                tracing::error!(error = ?err, "thread server HTTP berakhir tidak normal");
            }
            Err(msg.into())
        }
        Err(err) => {
            tracing::error!(error = %err, "thread server berhenti sebelum siap");
            if let Err(join_err) = server_thread.join() {
                tracing::error!(error = ?join_err, "thread server HTTP berakhir tidak normal");
            }
            Err("Server HTTP berhenti sebelum siap menerima koneksi.".into())
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ResetAdminCliArgs {
    username: Option<String>,
    password: Option<String>,
}

impl std::fmt::Debug for ResetAdminCliArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResetAdminCliArgs")
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}

fn parse_reset_admin_cli(args: &[String]) -> Result<Option<ResetAdminCliArgs>, String> {
    let slice = match args.first() {
        Some(first) if !first.starts_with('-') => &args[1..],
        _ => args,
    };

    if !slice.iter().any(|arg| arg == "--reset-admin-password") {
        return Ok(None);
    }

    let mut username: Option<String> = None;
    let mut password: Option<String> = None;
    let mut i = 0;

    while i < slice.len() {
        let arg = slice[i].as_str();
        match arg {
            "--reset-admin-password" | "--headless" => {
                i += 1;
            }
            "--username" => {
                let Some(val) = slice.get(i + 1) else {
                    return Err("Flag --username memerlukan nilai nama pengguna Admin.".to_string());
                };
                let trimmed = val.trim();
                if trimmed.is_empty() || trimmed.starts_with("--") {
                    return Err("Flag --username memerlukan nilai nama pengguna Admin.".to_string());
                }
                username = Some(trimmed.to_string());
                i += 2;
            }
            "--password" => {
                let Some(val) = slice.get(i + 1) else {
                    return Err("Flag --password memerlukan nilai kata sandi baru.".to_string());
                };
                if val.is_empty()
                    || val == "--reset-admin-password"
                    || val == "--username"
                    || val.starts_with("--username=")
                    || val == "--headless"
                {
                    return Err("Flag --password memerlukan nilai kata sandi baru.".to_string());
                }
                password = Some(val.clone());
                i += 2;
            }
            _ => {
                if let Some(val) = arg.strip_prefix("--username=") {
                    let trimmed = val.trim();
                    if trimmed.is_empty() {
                        return Err(
                            "Flag --username memerlukan nilai nama pengguna Admin.".to_string()
                        );
                    }
                    username = Some(trimmed.to_string());
                    i += 1;
                } else if let Some(val) = arg.strip_prefix("--password=") {
                    if val.is_empty() {
                        return Err("Flag --password memerlukan nilai kata sandi baru.".to_string());
                    }
                    password = Some(val.to_string());
                    i += 1;
                } else {
                    let flag_label = arg.split('=').next().unwrap_or(arg);
                    return Err(format!(
                        "Argumen tidak dikenal untuk --reset-admin-password: {flag_label}"
                    ));
                }
            }
        }
    }

    Ok(Some(ResetAdminCliArgs { username, password }))
}

const NO_CONSOLE_RESET_PASSWORD_MSG: &str = "Mode rilis Windows tidak menerima input interaktif konsol. Jalankan dengan --password=\"SandiBaru123\" atau atur variabel lingkungan APP_RESET_PASSWORD sebelum menjalankan --reset-admin-password.";

fn validate_reset_password(password: &str) -> Result<(), &'static str> {
    if !password.is_empty() && password.trim().is_empty() {
        return Err("Kata sandi baru tidak boleh hanya berisi spasi.");
    }
    if password.chars().count() < 8 {
        return Err("Kata sandi Admin baru minimal 8 karakter.");
    }
    Ok(())
}

fn resolve_reset_password<R: BufRead, W: Write>(
    cli_password: Option<String>,
    env_password: Option<String>,
    mut reader: R,
    mut writer: W,
) -> Result<String, Box<dyn std::error::Error>> {
    let raw_password = if let Some(password) = cli_password.filter(|p| !p.is_empty()) {
        password
    } else if let Some(password) = env_password.filter(|p| !p.is_empty()) {
        password
    } else {
        write!(
            writer,
            "Masukkan kata sandi Admin baru (minimal 8 karakter): "
        )?;
        writer.flush()?;
        let mut line = String::new();
        let bytes_read = reader.read_line(&mut line)?;
        if bytes_read == 0 {
            return Err(NO_CONSOLE_RESET_PASSWORD_MSG.into());
        }
        line.trim_end_matches(['\r', '\n']).to_string()
    };

    validate_reset_password(&raw_password)?;

    Ok(raw_password)
}

fn execute_reset_admin_password(
    db_path: &Path,
    username: Option<&str>,
    new_password: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    validate_reset_password(new_password)?;

    let password_hash = hash_password(new_password)?;
    let rt = tokio::runtime::Runtime::new()?;
    let updated_user = rt.block_on(async move {
        let pool = init_pool(db_path).await?;
        let res = reset_admin_password_cli(&pool, username, &password_hash).await;
        pool.close().await;
        res
    })?;

    Ok(updated_user)
}

fn run(cfg: AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(reset_cli) = parse_reset_admin_cli(&args).map_err(|msg| {
        eprintln!("{msg}");
        io::Error::new(ErrorKind::InvalidInput, msg)
    })? {
        let env_password = std::env::var("APP_RESET_PASSWORD").ok();
        let password = resolve_reset_password(
            reset_cli.password,
            env_password,
            io::stdin().lock(),
            io::stdout(),
        )
        .inspect_err(|err| eprintln!("Gagal mereset kata sandi Admin: {err}"))?;
        let updated_user = execute_reset_admin_password(
            &cfg.database_path,
            reset_cli.username.as_deref(),
            &password,
        )
        .inspect_err(|err| eprintln!("Gagal mereset kata sandi Admin: {err}"))?;
        tracing::info!(
            username = %updated_user,
            "kata sandi admin direset melalui CLI lokal"
        );
        println!(
            "Kata sandi akun Admin '{updated_user}' berhasil diperbarui dan semua sesi lama telah dikeluarkan."
        );
        return Ok(());
    }

    let env_no_tray = std::env::var("APP_NO_TRAY").ok();
    let env_no_browser = std::env::var("APP_NO_BROWSER").ok();
    let headless = is_headless_mode(&args, env_no_tray.as_deref());
    let browser_disabled = is_browser_disabled(env_no_browser.as_deref());

    let local_url = format!("http://127.0.0.1:{}", cfg.port);
    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port).parse()?;

    let Some(std_listener) =
        bind_server_socket(addr, cfg.port, &local_url, headless, browser_disabled)?
    else {
        return Ok(());
    };

    fs::create_dir_all(&cfg.backup_dir)?;

    if apply_pending_restore(&cfg.database_path)? {
        tracing::info!(
            db = %cfg.database_path.display(),
            "restore database tertunda berhasil diterapkan"
        );
    }

    let lan_candidates = detect_lan_ipv4_candidates_offline();
    let lan_ip = lan_candidates.first().map(|(_, ip)| ip.as_str());
    let display_ip = lan_ip.unwrap_or(&cfg.host);
    let display_host = if display_ip == "0.0.0.0" {
        "127.0.0.1"
    } else {
        display_ip
    };
    let lan_addr = format!("{display_host}:{}", cfg.port);
    let lan_url = format!("http://{lan_addr}");
    apps_adm_medic::web::set_lan_address(lan_addr);

    log_startup_banner(&cfg, &local_url, &lan_candidates, headless);

    #[cfg(windows)]
    if !headless {
        return run_windows_desktop_mode(std_listener, cfg, local_url, lan_url, browser_disabled);
    }

    run_headless_mode(std_listener, cfg)
}

fn main() -> ExitCode {
    match AppConfig::load() {
        Ok(cfg) => {
            set_timezone_offset_hours(cfg.timezone_offset_hours);
            init_logging(&cfg.log_dir, cfg.timezone_offset_hours);
            match run(cfg) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    tracing::error!(error = %err, "aplikasi gagal dimulai");
                    ExitCode::FAILURE
                }
            }
        }
        Err(err) => {
            let log_dir = fallback_log_dir();
            init_logging(&log_dir, AppConfig::default().timezone_offset_hours);
            tracing::error!(error = %err, "gagal memuat konfigurasi aplikasi");
            eprintln!("Gagal memuat konfigurasi aplikasi: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static LOG_TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempLogDir(PathBuf);

    impl TempLogDir {
        fn new(label: &str) -> Self {
            let seq = LOG_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let dir = std::env::temp_dir().join(format!("apps-adm-medic-log-{label}-{pid}-{seq}"));
            fs::create_dir_all(&dir).expect("gagal membuat folder log sementara");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempLogDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn daily_log_filename_and_parser_validate_strict_format() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 27).expect("tanggal valid");
        let name = daily_log_filename(date);
        assert_eq!(name, "apps-adm-medic-2026-12-27.log");
        assert_eq!(parse_daily_log_date(&name), Some(date));

        for invalid in [
            "apps-adm-medic.log",
            "apps-adm-medic-2026-2-27.log",
            "apps-adm-medic-2026-02-30.log",
            "apps-adm-medic-2026-12-27.log.bak",
            "other-2026-12-27.log",
            "apps-adm-medic-20261227.log",
            "readme.txt",
        ] {
            assert_eq!(
                parse_daily_log_date(invalid),
                None,
                "seharusnya tidak cocok sebagai log harian: {invalid}"
            );
        }
    }

    #[test]
    fn prune_old_daily_logs_keeps_30_newest_and_preserves_other_files() {
        let dir = TempLogDir::new("prune-30");
        let start = NaiveDate::from_ymd_opt(2026, 1, 1).expect("tanggal awal valid");

        for offset in 0..35_i64 {
            let date = start + ChronoDuration::days(offset);
            let path = dir.path().join(daily_log_filename(date));
            fs::write(path, "log entry\n").expect("gagal menulis file log tiruan");
        }

        let legacy_log = dir.path().join("apps-adm-medic.log");
        let other_file = dir.path().join("catatan.txt");
        let fake_dir = dir.path().join("apps-adm-medic-2020-01-01.log");
        fs::write(&legacy_log, "legacy\n").expect("gagal menulis file log lama");
        fs::write(&other_file, "catatan\n").expect("gagal menulis file lain");
        fs::create_dir(&fake_dir).expect("gagal membuat folder tiruan");

        let removed = prune_old_daily_logs(dir.path(), MAX_DAILY_LOG_FILES)
            .expect("pruning log harian seharusnya berhasil");
        assert_eq!(removed, 5);

        for offset in 0..5_i64 {
            let date = start + ChronoDuration::days(offset);
            assert!(
                !dir.path().join(daily_log_filename(date)).exists(),
                "file log terlama ke-{offset} seharusnya sudah dihapus"
            );
        }
        for offset in 5..35_i64 {
            let date = start + ChronoDuration::days(offset);
            assert!(
                dir.path().join(daily_log_filename(date)).exists(),
                "file log terbaru ke-{offset} seharusnya dipertahankan"
            );
        }

        assert!(legacy_log.is_file());
        assert!(other_file.is_file());
        assert!(fake_dir.is_dir());

        let removed_again = prune_old_daily_logs(dir.path(), MAX_DAILY_LOG_FILES)
            .expect("pruning kedua seharusnya berhasil");
        assert_eq!(removed_again, 0);
    }

    #[test]
    fn daily_log_writer_rotates_by_date_and_prunes_beyond_limit() {
        let dir = TempLogDir::new("rotate");
        let day1 = NaiveDate::from_ymd_opt(2026, 5, 1).expect("tanggal valid");
        let day2 = NaiveDate::from_ymd_opt(2026, 5, 2).expect("tanggal valid");
        let day3 = NaiveDate::from_ymd_opt(2026, 5, 3).expect("tanggal valid");

        let writer = DailyLogWriter::try_new_for_date(dir.path().to_path_buf(), day1, 7, 2)
            .expect("inisialisasi writer harian seharusnya berhasil");

        {
            let mut guard = writer.make_writer_for_date(day1);
            writeln!(guard, "event hari 1").expect("gagal tulis hari 1");
            guard.flush().expect("gagal flush hari 1");
        }
        {
            let mut guard = writer.make_writer_for_date(day2);
            writeln!(guard, "event hari 2").expect("gagal tulis hari 2");
            guard.flush().expect("gagal flush hari 2");
        }
        {
            let mut guard = writer.make_writer_for_date(day3);
            writeln!(guard, "event hari 3").expect("gagal tulis hari 3");
            guard.flush().expect("gagal flush hari 3");
        }

        assert!(!dir.path().join(daily_log_filename(day1)).exists());
        let day2_content = fs::read_to_string(dir.path().join(daily_log_filename(day2)))
            .expect("file hari 2 seharusnya ada");
        let day3_content = fs::read_to_string(dir.path().join(daily_log_filename(day3)))
            .expect("file hari 3 seharusnya ada");

        assert!(day2_content.contains("event hari 2"));
        assert!(day3_content.contains("event hari 3"));
    }

    fn str_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parse_reset_admin_cli_handles_absent_bare_spaced_equals_and_invalid_flags() {
        assert_eq!(parse_reset_admin_cli(&str_args(&[])), Ok(None));
        assert_eq!(
            parse_reset_admin_cli(&str_args(&["apps-adm-medic.exe", "--headless"])),
            Ok(None)
        );

        assert_eq!(
            parse_reset_admin_cli(&str_args(&["apps-adm-medic.exe", "--reset-admin-password"])),
            Ok(Some(ResetAdminCliArgs {
                username: None,
                password: None,
            }))
        );
        assert_eq!(
            parse_reset_admin_cli(&str_args(&["--reset-admin-password"])),
            Ok(Some(ResetAdminCliArgs {
                username: None,
                password: None,
            }))
        );

        let spaced = parse_reset_admin_cli(&str_args(&[
            "apps-adm-medic.exe",
            "--reset-admin-password",
            "--username",
            " admin1 ",
            "--password",
            " Sandi Baru 1 ",
        ]))
        .expect("parsing bentuk spasi seharusnya berhasil");
        assert_eq!(
            spaced,
            Some(ResetAdminCliArgs {
                username: Some("admin1".to_string()),
                password: Some(" Sandi Baru 1 ".to_string()),
            })
        );
        let debug_output = format!("{spaced:?}");
        assert!(
            !debug_output.contains("Sandi Baru 1"),
            "Debug output tidak boleh membocorkan password plaintext"
        );

        assert_eq!(
            parse_reset_admin_cli(&str_args(&[
                "apps-adm-medic.exe",
                "--username=admin2",
                "--reset-admin-password",
                "--password= Rahasia9 ",
            ])),
            Ok(Some(ResetAdminCliArgs {
                username: Some("admin2".to_string()),
                password: Some(" Rahasia9 ".to_string()),
            }))
        );

        for invalid in [
            vec!["apps-adm-medic.exe", "--reset-admin-password", "--username"],
            vec![
                "apps-adm-medic.exe",
                "--reset-admin-password",
                "--username=",
            ],
            vec![
                "apps-adm-medic.exe",
                "--reset-admin-password",
                "--username",
                "   ",
            ],
            vec![
                "apps-adm-medic.exe",
                "--reset-admin-password",
                "--username",
                "--password",
                "Rahasia123",
            ],
            vec!["apps-adm-medic.exe", "--reset-admin-password", "--password"],
            vec![
                "apps-adm-medic.exe",
                "--reset-admin-password",
                "--password=",
            ],
            vec![
                "apps-adm-medic.exe",
                "--reset-admin-password",
                "--password",
                "--username",
                "admin",
            ],
        ] {
            assert!(
                parse_reset_admin_cli(&str_args(&invalid)).is_err(),
                "flag tanpa nilai seharusnya ditolak: {invalid:?}"
            );
        }

        let typo_err = parse_reset_admin_cli(&str_args(&[
            "apps-adm-medic.exe",
            "--reset-admin-password",
            "--pasword=SecretLeak99",
        ]))
        .expect_err("argumen salah ketik seharusnya ditolak");
        assert!(
            !typo_err.contains("SecretLeak99"),
            "pesan error tidak boleh mengandung nilai di belakang '='"
        );
    }

    #[test]
    fn resolve_reset_password_prefers_flag_then_env_then_stdin_without_trimming_spaces() {
        let mut prompt_buf = Vec::new();
        let from_flag = resolve_reset_password(
            Some(" FlagPass1 ".to_string()),
            Some("EnvPass123".to_string()),
            io::Cursor::new("StdinPass123\r\n"),
            &mut prompt_buf,
        )
        .expect("flag password valid");
        assert_eq!(from_flag, " FlagPass1 ");
        assert!(prompt_buf.is_empty());

        let from_env = resolve_reset_password(
            None,
            Some(" EnvPass12 ".to_string()),
            io::Cursor::new("StdinPass123\r\n"),
            &mut prompt_buf,
        )
        .expect("env password valid");
        assert_eq!(from_env, " EnvPass12 ");
        assert!(prompt_buf.is_empty());

        let from_stdin = resolve_reset_password(
            None,
            Some(String::new()),
            io::Cursor::new("  Sandi 9  \r\n"),
            &mut prompt_buf,
        )
        .expect("stdin password valid");
        assert_eq!(from_stdin, "  Sandi 9  ");
        assert_eq!(
            String::from_utf8(prompt_buf).expect("prompt UTF-8"),
            "Masukkan kata sandi Admin baru (minimal 8 karakter): "
        );

        let mut err_buf = Vec::new();
        assert!(
            resolve_reset_password(None, None, io::Cursor::new("1234567\r\n"), &mut err_buf,)
                .is_err()
        );
        assert!(resolve_reset_password(None, None, io::Cursor::new("\r\n"), &mut err_buf).is_err());
    }

    #[test]
    fn resolve_reset_password_rejects_whitespace_only_passwords() {
        let mut prompt_buf = Vec::new();
        for (cli, env, stdin) in [
            (Some("        ".to_string()), None, ""),
            (None, Some("        ".to_string()), ""),
            (None, None, "        \r\n"),
        ] {
            let err = resolve_reset_password(cli, env, io::Cursor::new(stdin), &mut prompt_buf)
                .expect_err("kata sandi hanya spasi harus ditolak");
            assert_eq!(
                err.to_string(),
                "Kata sandi baru tidak boleh hanya berisi spasi."
            );
        }
    }

    #[test]
    fn resolve_reset_password_returns_guidance_on_eof_without_console_input() {
        let mut prompt_buf = Vec::new();
        let err = resolve_reset_password(None, None, io::Cursor::new(""), &mut prompt_buf)
            .expect_err("EOF stdin tanpa flag/env harus ditolak dengan panduan");
        let msg = err.to_string();
        assert_eq!(msg, NO_CONSOLE_RESET_PASSWORD_MSG);
        assert!(msg.contains("--password"));
        assert!(msg.contains("APP_RESET_PASSWORD"));
    }

    #[test]
    fn execute_reset_admin_password_updates_hash_and_revokes_sessions_on_temp_db() {
        use apps_adm_medic::modules::core_auth::password::verify_password;
        use apps_adm_medic::modules::core_auth::repo::{
            create_initial_setup, create_session, find_user_by_username,
            find_valid_session_by_hash, SetupData,
        };

        let dir = TempLogDir::new("reset-admin");
        let db_path = dir.path().join("clinic.db");
        let token_hash = "cli-reset-test-session-hash";

        let rt = tokio::runtime::Runtime::new().expect("runtime Tokio untuk setup test");
        rt.block_on(async {
            let pool = init_pool(&db_path).await.expect("init temp DB");
            let initial_hash = hash_password("SandiLama123").expect("hash awal");
            let admin_id = create_initial_setup(
                &pool,
                SetupData {
                    clinic_name: "Klinik Uji Reset",
                    doctor_name: "dr. Uji",
                    doctor_sip: "SIP-001",
                    address: "Jl. Uji No. 1",
                    phone: "08123456789",
                    thermal_width_mm: 80,
                    admin_username: "adminklinik",
                    admin_full_name: "Admin Klinik",
                    admin_password_hash: &initial_hash,
                },
            )
            .await
            .expect("setup awal DB sementara");
            create_session(
                &pool,
                admin_id,
                token_hash,
                "csrf-token-test",
                "2099-01-01T00:00:00+07:00",
            )
            .await
            .expect("buat sesi aktif admin");
            pool.close().await;
        });

        assert!(
            execute_reset_admin_password(&db_path, Some("adminklinik"), "pendek7").is_err(),
            "kata sandi kurang dari 8 karakter harus ditolak"
        );
        let spaces_err = execute_reset_admin_password(&db_path, Some("adminklinik"), "        ")
            .expect_err("kata sandi 8 spasi harus ditolak");
        assert_eq!(
            spaces_err.to_string(),
            "Kata sandi baru tidak boleh hanya berisi spasi."
        );
        assert!(
            execute_reset_admin_password(&db_path, Some("bukanadmin"), "SandiBaru 99").is_err(),
            "username Admin yang tidak ada harus ditolak"
        );

        let updated = execute_reset_admin_password(&db_path, Some("adminklinik"), "SandiBaru 99")
            .expect("reset password Admin spesifik seharusnya berhasil");
        assert_eq!(updated, "adminklinik");

        rt.block_on(async {
            let pool = init_pool(&db_path).await.expect("buka ulang temp DB");
            let user = find_user_by_username(&pool, "adminklinik")
                .await
                .expect("query admin")
                .expect("admin harus ada");
            assert!(verify_password("SandiBaru 99", &user.password_hash));
            assert!(!verify_password("SandiLama123", &user.password_hash));

            let active_session =
                find_valid_session_by_hash(&pool, token_hash, "2026-01-01T00:00:00+07:00")
                    .await
                    .expect("cek sesi lama");
            assert!(
                active_session.is_none(),
                "semua sesi lama Admin harus sudah dihapus"
            );
            pool.close().await;
        });

        let updated_default = execute_reset_admin_password(&db_path, None, "DefaultBaru88")
            .expect("reset Admin default tanpa --username seharusnya berhasil");
        assert_eq!(updated_default, "adminklinik");

        rt.block_on(async {
            let pool = init_pool(&db_path).await.expect("buka ulang temp DB kedua");
            let user = find_user_by_username(&pool, "adminklinik")
                .await
                .expect("query admin")
                .expect("admin harus ada");
            assert!(verify_password("DefaultBaru88", &user.password_hash));
            pool.close().await;
        });
    }
}
