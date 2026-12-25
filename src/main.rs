#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::process::ExitCode;
use std::sync::Mutex;

use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::{apply_pending_restore, init_pool};
use apps_adm_medic::launcher::{
    detect_lan_ipv4_offline, is_browser_disabled, is_headless_mode, open_url_in_browser,
    probe_existing_server,
};
use apps_adm_medic::modules::reports_backup::backup::spawn_daily_backup_task;
use apps_adm_medic::web::{build_router, AppState};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

fn init_logging() {
    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log_result = fs::create_dir_all("logs").and_then(|()| {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("logs/apps-adm-medic.log")
    });

    match log_result {
        Ok(file) => {
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_ansi(false)
                .with_writer(Mutex::new(file))
                .init();
        }
        Err(err) => {
            eprintln!("Peringatan: gagal membuka logs/apps-adm-medic.log: {err}");
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_ansi(false)
                .init();
        }
    }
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

fn log_startup_banner(cfg: &AppConfig, local_url: &str, lan_ip: Option<&str>, headless: bool) {
    tracing::info!(
        local_url,
        lan_ip = lan_ip.unwrap_or("-"),
        db = %cfg.database_path.display(),
        backup_dir = %cfg.backup_dir.display(),
        headless,
        "apps-adm-medic siap dijalankan (mode lokal LAN)"
    );

    println!("============================================================");
    println!("  apps-adm-medic siap dijalankan (mode lokal LAN)");
    println!("  Akses dari komputer ini : {local_url}");
    if let Some(ip) = lan_ip {
        println!("  Akses dari WiFi/LAN lain: http://{ip}:{}", cfg.port);
    }
    println!(
        "  Database SQLite         : {}",
        cfg.database_path.display()
    );
    println!("  Folder Backup           : {}", cfg.backup_dir.display());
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
        spawn_daily_backup_task(pool.clone(), cfg.backup_dir.clone());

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
                spawn_daily_backup_task(pool.clone(), cfg.backup_dir.clone());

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

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = AppConfig::load()?;

    let args: Vec<String> = std::env::args().collect();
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

    let lan_ip = detect_lan_ipv4_offline();
    let display_ip = lan_ip.as_deref().unwrap_or(&cfg.host);
    let display_host = if display_ip == "0.0.0.0" {
        "127.0.0.1"
    } else {
        display_ip
    };
    let lan_addr = format!("{display_host}:{}", cfg.port);
    let lan_url = format!("http://{lan_addr}");
    apps_adm_medic::web::set_lan_address(lan_addr);

    log_startup_banner(&cfg, &local_url, lan_ip.as_deref(), headless);

    #[cfg(windows)]
    if !headless {
        return run_windows_desktop_mode(std_listener, cfg, local_url, lan_url, browser_disabled);
    }

    run_headless_mode(std_listener, cfg)
}

fn main() -> ExitCode {
    init_logging();

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "aplikasi gagal dimulai");
            ExitCode::FAILURE
        }
    }
}
