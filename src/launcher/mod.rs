use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Memilih alamat IPv4 privat LAN non-loopback dari daftar antarmuka jaringan.
/// Prioritas: `192.168.*` -> `10.*` -> `172.16.0.0/12`.
pub fn pick_private_ipv4(interfaces: &[(String, IpAddr)]) -> Option<String> {
    let mut best: Option<(u8, String)> = None;

    for (_name, addr) in interfaces {
        let IpAddr::V4(ipv4) = addr else {
            continue;
        };

        if ipv4.is_loopback() || ipv4.is_link_local() || ipv4.is_unspecified() {
            continue;
        }

        let octets = ipv4.octets();
        let priority = match octets {
            [192, 168, _, _] => 0,
            [10, _, _, _] => 1,
            [172, second, _, _] if (16..=31).contains(&second) => 2,
            _ => continue,
        };

        let should_replace = match &best {
            None => true,
            Some((best_priority, _)) => priority < *best_priority,
        };

        if should_replace {
            let ip_str = ipv4.to_string();
            if priority == 0 {
                return Some(ip_str);
            }
            best = Some((priority, ip_str));
        }
    }

    best.map(|(_, ip)| ip)
}

/// Mendeteksi IPv4 LAN secara 100% offline tanpa melakukan koneksi ke internet.
pub fn detect_lan_ipv4_offline() -> Option<String> {
    match local_ip_address::list_afinet_netifas() {
        Ok(interfaces) => pick_private_ipv4(&interfaces),
        Err(err) => {
            tracing::warn!(error = %err, "gagal membaca daftar antarmuka jaringan lokal");
            None
        }
    }
}

fn is_truthy_env(value: Option<&str>) -> bool {
    value
        .map(str::trim)
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Mengembalikan `true` jika mode headless aktif lewat `--headless` atau `APP_NO_TRAY`.
pub fn is_headless_mode(args: &[String], env_no_tray: Option<&str>) -> bool {
    args.iter().any(|arg| arg == "--headless") || is_truthy_env(env_no_tray)
}

/// Mengembalikan `true` jika pembukaan browser otomatis dinonaktifkan lewat `APP_NO_BROWSER`.
pub fn is_browser_disabled(env_no_browser: Option<&str>) -> bool {
    is_truthy_env(env_no_browser)
}

/// Membuat buffer RGBA `32x32` ikon tray berwarna teal `#0F766E` bersudut lembut dengan palang medis putih.
pub fn build_tray_icon_rgba() -> (Vec<u8>, u32, u32) {
    const SIZE: u32 = 32;
    const RADIUS: f32 = 6.0;
    const MARGIN: f32 = 1.0;

    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let min = MARGIN;
            let max = SIZE as f32 - MARGIN;

            let inside_rounded_rect = if px < min || px > max || py < min || py > max {
                false
            } else {
                let cx = if px < min + RADIUS {
                    min + RADIUS
                } else if px > max - RADIUS {
                    max - RADIUS
                } else {
                    px
                };
                let cy = if py < min + RADIUS {
                    min + RADIUS
                } else if py > max - RADIUS {
                    max - RADIUS
                } else {
                    py
                };
                let dx = px - cx;
                let dy = py - cy;
                (dx * dx + dy * dy) <= (RADIUS * RADIUS)
            };

            if !inside_rounded_rect {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            let in_vertical_bar = (13..=18).contains(&x) && (7..=24).contains(&y);
            let in_horizontal_bar = (7..=24).contains(&x) && (13..=18).contains(&y);

            if in_vertical_bar || in_horizontal_bar {
                rgba.extend_from_slice(&[255, 255, 255, 255]);
            } else {
                rgba.extend_from_slice(&[15, 118, 110, 255]);
            }
        }
    }

    (rgba, SIZE, SIZE)
}

/// Membuka URL di browser default pengguna tanpa menampilkan jendela konsol di Windows.
pub fn open_url_in_browser(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        if let Err(err) = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            tracing::warn!(url = %url, error = %err, "gagal membuka browser default");
        }
    }

    #[cfg(not(windows))]
    {
        tracing::info!(url = %url, "auto-buka browser hanya diaktifkan pada Windows");
    }
}

/// Menyalin teks ke clipboard sistem tanpa jendela konsol di Windows.
pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        let mut child = Command::new("cmd")
            .args(["/C", "clip"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| format!("gagal menjalankan perintah clip: {err}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            if let Err(err) = stdin.write_all(text.as_bytes()) {
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("gagal menulis teks ke clipboard: {err}"));
            }
        } else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stdin perintah clip tidak tersedia".to_string());
        }

        let status = child
            .wait()
            .map_err(|err| format!("gagal menunggu hasil perintah clip: {err}"))?;

        if status.success() {
            Ok(())
        } else {
            Err(format!("perintah clip gagal dengan status {status}"))
        }
    }

    #[cfg(not(windows))]
    {
        let _ = text;
        Err("Salin alamat LAN ke clipboard hanya didukung pada Windows.".to_string())
    }
}

/// Mengecek apakah sudah ada server lokal aktif yang mendengarkan di `127.0.0.1:<port>`.
pub fn probe_existing_server(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

#[cfg(windows)]
#[derive(Debug)]
enum TrayUserEvent {
    TrayIcon(tray_icon::TrayIconEvent),
    Menu(tray_icon::menu::MenuEvent),
}

/// Menjalankan event loop system tray Windows secara non-blocking dengan `tao` + `tray-icon`.
#[cfg(windows)]
pub fn run_windows_tray(
    local_url: String,
    lan_url: String,
    shutdown_tx: tokio::sync::oneshot::Sender<()>,
) {
    use std::sync::Arc;

    use tao::event::Event;
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::platform::run_return::EventLoopExtRunReturn;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let mut shutdown_tx = Some(shutdown_tx);
    let mut event_loop = EventLoopBuilder::<TrayUserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let tray_proxy = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let Err(err) = tray_proxy.send_event(TrayUserEvent::TrayIcon(event)) {
            tracing::warn!(error = %err, "gagal mengirim event ikon tray ke event loop");
        }
    }));

    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        if let Err(err) = proxy.send_event(TrayUserEvent::Menu(event)) {
            tracing::warn!(error = %err, "gagal mengirim event menu tray ke event loop");
        }
    })));

    let open_item = MenuItem::new("Buka Aplikasi", true, None);
    let copy_lan_item = MenuItem::new("Salin Alamat LAN", true, None);
    let quit_item = MenuItem::new("Tutup Server Klinik", true, None);

    let open_id = open_item.id().clone();
    let copy_lan_id = copy_lan_item.id().clone();
    let quit_id = quit_item.id().clone();

    let tray_menu = Menu::new();
    if let Err(err) = tray_menu
        .append(&open_item)
        .and_then(|()| tray_menu.append(&copy_lan_item))
        .and_then(|()| tray_menu.append(&PredefinedMenuItem::separator()))
        .and_then(|()| tray_menu.append(&quit_item))
    {
        tracing::error!(error = %err, "gagal menyusun menu system tray");
        if let Some(tx) = shutdown_tx.take() {
            if tx.send(()).is_err() {
                tracing::warn!("gagal mengirim sinyal berhenti setelah menu tray gagal dibuat");
            }
        }
        return;
    }

    let (rgba, width, height) = build_tray_icon_rgba();
    let icon = match Icon::from_rgba(rgba, width, height) {
        Ok(icon) => icon,
        Err(err) => {
            tracing::error!(error = %err, "gagal membuat ikon system tray");
            if let Some(tx) = shutdown_tx.take() {
                if tx.send(()).is_err() {
                    tracing::warn!("gagal mengirim sinyal berhenti setelah ikon tray gagal dibuat");
                }
            }
            return;
        }
    };

    let _tray_icon = match TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("apps-adm-medic — Server Klinik Aktif")
        .with_icon(icon)
        .build()
    {
        Ok(tray_icon) => tray_icon,
        Err(err) => {
            tracing::error!(error = %err, "gagal menampilkan ikon system tray");
            if let Some(tx) = shutdown_tx.take() {
                if tx.send(()).is_err() {
                    tracing::warn!(
                        "gagal mengirim sinyal berhenti setelah tampilan ikon tray gagal"
                    );
                }
            }
            return;
        }
    };

    let exit_code = event_loop.run_return(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::UserEvent(TrayUserEvent::Menu(menu_event)) => {
                if menu_event.id == open_id {
                    open_url_in_browser(&local_url);
                } else if menu_event.id == copy_lan_id {
                    match copy_text_to_clipboard(&lan_url) {
                        Ok(()) => {
                            tracing::info!(lan_url = %lan_url, "alamat LAN disalin ke clipboard");
                        }
                        Err(err) => {
                            tracing::warn!(lan_url = %lan_url, error = %err, "gagal menyalin alamat LAN ke clipboard");
                        }
                    }
                } else if menu_event.id == quit_id {
                    tracing::info!("menu tutup server dipilih dari system tray");
                    if let Some(tx) = shutdown_tx.take() {
                        if tx.send(()).is_err() {
                            tracing::warn!(
                                "channel shutdown server sudah tertutup saat keluar dari tray"
                            );
                        }
                    }
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(TrayUserEvent::TrayIcon(TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            })) => {
                open_url_in_browser(&local_url);
            }
            _ => {}
        }
    });

    if exit_code != 0 {
        tracing::warn!(
            exit_code,
            "event loop system tray selesai dengan kode non-nol"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    #[test]
    fn pick_private_ipv4_prefers_lan_ranges() {
        let interfaces = vec![
            ("lo".to_string(), IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))),
            (
                "apipa".to_string(),
                IpAddr::V4(Ipv4Addr::new(169, 254, 12, 34)),
            ),
            ("public".to_string(), IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))),
            (
                "ipv6".to_string(),
                IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)),
            ),
            (
                "docker".to_string(),
                IpAddr::V4(Ipv4Addr::new(172, 17, 0, 1)),
            ),
            ("corp".to_string(), IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5))),
            (
                "wifi".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
            ),
        ];
        assert_eq!(
            pick_private_ipv4(&interfaces),
            Some("192.168.1.20".to_string())
        );

        let only_10_and_172 = vec![
            (
                "docker".to_string(),
                IpAddr::V4(Ipv4Addr::new(172, 20, 10, 2)),
            ),
            ("corp".to_string(), IpAddr::V4(Ipv4Addr::new(10, 1, 2, 3))),
        ];
        assert_eq!(
            pick_private_ipv4(&only_10_and_172),
            Some("10.1.2.3".to_string())
        );

        let only_172 = vec![
            (
                "out_of_range".to_string(),
                IpAddr::V4(Ipv4Addr::new(172, 32, 0, 1)),
            ),
            (
                "valid_172".to_string(),
                IpAddr::V4(Ipv4Addr::new(172, 16, 4, 8)),
            ),
        ];
        assert_eq!(pick_private_ipv4(&only_172), Some("172.16.4.8".to_string()));

        let no_private = vec![
            ("lo".to_string(), IpAddr::V4(Ipv4Addr::LOCALHOST)),
            ("pub".to_string(), IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))),
        ];
        assert_eq!(pick_private_ipv4(&no_private), None);
    }

    #[test]
    fn is_headless_mode_parses_flags_and_env() {
        assert!(!is_headless_mode(&["app.exe".to_string()], None));
        assert!(!is_headless_mode(&["app.exe".to_string()], Some("0")));
        assert!(!is_headless_mode(&["app.exe".to_string()], Some("false")));
        assert!(is_headless_mode(
            &["app.exe".to_string(), "--headless".to_string()],
            None
        ));
        assert!(is_headless_mode(&["app.exe".to_string()], Some("1")));
        assert!(is_headless_mode(&["app.exe".to_string()], Some("TRUE")));
        assert!(is_headless_mode(&["app.exe".to_string()], Some(" true ")));

        assert!(!is_browser_disabled(None));
        assert!(!is_browser_disabled(Some("0")));
        assert!(is_browser_disabled(Some("1")));
        assert!(is_browser_disabled(Some("True")));
    }

    #[test]
    fn build_tray_icon_rgba_has_expected_size() {
        let (rgba, width, height) = build_tray_icon_rgba();
        assert_eq!(width, 32);
        assert_eq!(height, 32);
        assert_eq!(rgba.len(), 32 * 32 * 4);

        let corner_alpha = rgba[3];
        assert_eq!(corner_alpha, 0);

        let center_idx = ((15 * 32) + 15) * 4;
        assert_eq!(&rgba[center_idx..center_idx + 4], &[255, 255, 255, 255]);

        let teal_idx = ((5 * 32) + 10) * 4;
        assert_eq!(&rgba[teal_idx..teal_idx + 4], &[15, 118, 110, 255]);
    }
}
