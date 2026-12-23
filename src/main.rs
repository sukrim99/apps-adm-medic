use std::fs;
use std::net::{SocketAddr, UdpSocket};

use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_pool;
use apps_adm_medic::web::{build_router, AppState};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

fn detect_lan_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = AppConfig::load()?;
    fs::create_dir_all(&cfg.backup_dir)?;

    let pool = init_pool(&cfg.database_path).await?;
    apps_adm_medic::modules::reports_backup::backup::spawn_daily_backup_task(
        pool.clone(),
        cfg.backup_dir.clone(),
    );
    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port).parse()?;
    let listener = TcpListener::bind(addr).await?;

    let lan_ip = detect_lan_ip();
    let display_ip = lan_ip.as_deref().unwrap_or(&cfg.host);
    let display_host = if display_ip == "0.0.0.0" {
        "127.0.0.1"
    } else {
        display_ip
    };
    apps_adm_medic::web::set_lan_address(format!("{display_host}:{}", cfg.port));

    println!("============================================================");
    println!("  apps-adm-medic siap dijalankan (mode lokal LAN)");
    println!("  Akses dari komputer ini : http://127.0.0.1:{}", cfg.port);
    if let Some(ip) = lan_ip {
        println!("  Akses dari WiFi/LAN lain: http://{ip}:{}", cfg.port);
    }
    println!(
        "  Database SQLite         : {}",
        cfg.database_path.display()
    );
    println!("  Folder Backup           : {}", cfg.backup_dir.display());
    println!("  Tekan Ctrl+C untuk mematikan server dengan aman.");
    println!("============================================================");

    let state = AppState::new(pool, cfg);
    let app = build_router(state);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}
