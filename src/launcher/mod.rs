use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn matches_numbered_prefix(token: &str, prefix: &str) -> bool {
    token == prefix
        || token
            .strip_prefix(prefix)
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

fn is_en_interface_token(token: &str) -> bool {
    if token == "en" {
        return true;
    }
    let Some(rest) = token.strip_prefix("en") else {
        return false;
    };
    let mut chars = rest.chars();
    match chars.next() {
        Some(c) if c.is_ascii_digit() => rest.chars().all(|ch| ch.is_ascii_digit()),
        Some('o' | 'p' | 's') => chars.next().is_some_and(|ch| ch.is_ascii_digit()),
        Some('x') => {
            let tail = &rest[1..];
            !tail.is_empty() && tail.chars().all(|ch| ch.is_ascii_hexdigit())
        }
        _ => false,
    }
}

/// Mendeteksi nama antarmuka virtual atau non-LAN (WSL, Hyper-V, VM, Docker, VPN, dll.).
pub fn is_virtual_interface_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }

    const VIRTUAL_SUBSTRINGS: &[&str] = &[
        "vethernet",
        "hyper-v",
        "wsl",
        "virtualbox",
        "vbox",
        "vmware",
        "vmnet",
        "docker",
        "br-",
        "veth",
        "vpn",
        "wireguard",
        "tailscale",
        "zerotier",
        "hamachi",
        "radmin",
        "loopback",
        "teredo",
        "isatap",
        "bluetooth",
        "npcap",
        "virtual",
        "pseudo",
        "wintun",
        "tunnel",
    ];

    if VIRTUAL_SUBSTRINGS.iter().any(|kw| lower.contains(kw)) {
        return true;
    }

    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| {
            matches_numbered_prefix(token, "wg")
                || matches_numbered_prefix(token, "tap")
                || matches_numbered_prefix(token, "tun")
                || matches_numbered_prefix(token, "utun")
        })
}

fn is_preferred_lan_interface_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }

    const PREFERRED_SUBSTRINGS: &[&str] = &["wi-fi", "wifi", "wlan", "wireless", "ethernet"];
    if PREFERRED_SUBSTRINGS.iter().any(|kw| lower.contains(kw)) {
        return true;
    }

    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| matches_numbered_prefix(token, "eth") || is_en_interface_token(token))
}

fn private_ipv4_range_rank(ipv4: Ipv4Addr) -> Option<u8> {
    if ipv4.is_loopback() || ipv4.is_link_local() || ipv4.is_unspecified() {
        return None;
    }

    match ipv4.octets() {
        [192, 168, _, _] => Some(0),
        [10, _, _, _] => Some(1),
        [172, second, _, _] if (16..=31).contains(&second) => Some(2),
        _ => None,
    }
}

/// Mengembalikan seluruh kandidat IPv4 privat LAN terurut berdasarkan prioritas.
///
/// Prioritas:
/// 1. Non-virtual sebelum virtual (adapter virtual disaring keluar bila minimal ada 1 adapter fisik).
/// 2. Adapter Wi-Fi / Ethernet (`wi-fi`, `wifi`, `wlan`, `wireless`, `ethernet`, `eth`, `en`) sebelum nama lain.
/// 3. Rentang `192.168.*` -> `10.*` -> `172.16-31.*`.
pub fn list_private_ipv4_candidates(interfaces: &[(String, IpAddr)]) -> Vec<(String, String)> {
    struct Candidate<'a> {
        name: &'a str,
        ipv4: Ipv4Addr,
        is_virtual: bool,
        is_preferred_lan: bool,
        range_rank: u8,
    }

    let mut candidates = Vec::new();
    for (name, addr) in interfaces {
        let IpAddr::V4(ipv4) = *addr else {
            continue;
        };
        let Some(range_rank) = private_ipv4_range_rank(ipv4) else {
            continue;
        };

        let is_virtual = is_virtual_interface_name(name);
        let is_preferred_lan = !is_virtual && is_preferred_lan_interface_name(name);
        candidates.push(Candidate {
            name: name.as_str(),
            ipv4,
            is_virtual,
            is_preferred_lan,
            range_rank,
        });
    }

    if candidates.iter().any(|c| !c.is_virtual) {
        candidates.retain(|c| !c.is_virtual);
    }

    candidates.sort_by_key(|c| (c.is_virtual, !c.is_preferred_lan, c.range_rank));

    let mut seen_ips = HashSet::new();
    let mut result = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        if seen_ips.insert(candidate.ipv4) {
            result.push((candidate.name.to_string(), candidate.ipv4.to_string()));
        }
    }

    result
}

/// Memilih alamat IPv4 privat LAN non-loopback dari daftar antarmuka jaringan.
/// Prioritas: adapter fisik Wi-Fi/Ethernet lalu rentang `192.168.*` -> `10.*` -> `172.16.0.0/12`.
pub fn pick_private_ipv4(interfaces: &[(String, IpAddr)]) -> Option<String> {
    list_private_ipv4_candidates(interfaces)
        .into_iter()
        .next()
        .map(|(_, ip)| ip)
}

/// Mendeteksi seluruh kandidat IPv4 LAN secara 100% offline tanpa melakukan koneksi ke internet.
pub fn detect_lan_ipv4_candidates_offline() -> Vec<(String, String)> {
    match local_ip_address::list_afinet_netifas() {
        Ok(interfaces) => list_private_ipv4_candidates(&interfaces),
        Err(err) => {
            tracing::warn!(error = %err, "gagal membaca daftar antarmuka jaringan lokal");
            Vec::new()
        }
    }
}

/// Mendeteksi IPv4 LAN secara 100% offline tanpa melakukan koneksi ke internet.
pub fn detect_lan_ipv4_offline() -> Option<String> {
    detect_lan_ipv4_candidates_offline()
        .into_iter()
        .next()
        .map(|(_, ip)| ip)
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
    use std::net::Ipv6Addr;

    #[test]
    fn is_virtual_interface_name_detects_virtual_and_preserves_physical() {
        for virtual_name in [
            "vEthernet (WSL)",
            "vEthernet (Default Switch)",
            "Hyper-V Virtual Ethernet Adapter",
            "VirtualBox Host-Only Network",
            "vboxnet0",
            "VMware Network Adapter VMnet8",
            "vmnet1",
            "docker0",
            "br-a1b2c3d4",
            "veth9a8b7c",
            "Radmin VPN",
            "WireGuard Tunnel",
            "wg0",
            "wg-clinic",
            "Tailscale",
            "ZeroTier One [8056c2e21c000001]",
            "Hamachi",
            "OpenVPN TAP-Windows6",
            "tap0",
            "tun0",
            "utun0",
            "Wintun Userspace Tunnel",
            "Loopback Pseudo-Interface 1",
            "Teredo Tunneling Pseudo-Interface",
            "isatap.{1234}",
            "Bluetooth Network Connection",
            "Npcap Loopback Adapter",
            "Microsoft Wi-Fi Direct Virtual Adapter",
        ] {
            assert!(
                is_virtual_interface_name(virtual_name),
                "seharusnya dianggap virtual: {virtual_name}"
            );
        }

        for physical_name in [
            "Wi-Fi",
            "Wi-Fi 2",
            "WLAN",
            "Ethernet",
            "Ethernet 2",
            "Local Area Connection",
            "eth0",
            "en0",
            "enp3s0",
            "Wi-Fi Klinik Tunas",
        ] {
            assert!(
                !is_virtual_interface_name(physical_name),
                "seharusnya dianggap fisik: {physical_name}"
            );
        }
    }

    #[test]
    fn list_private_ipv4_candidates_skips_windows_virtual_adapters() {
        let interfaces = vec![
            (
                "vEthernet (WSL)".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 128, 1)),
            ),
            (
                "VMware Network Adapter VMnet8".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 56, 1)),
            ),
            (
                "Wi-Fi".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 11)),
            ),
        ];

        assert_eq!(
            list_private_ipv4_candidates(&interfaces),
            vec![("Wi-Fi".to_string(), "192.168.1.11".to_string())]
        );
        assert_eq!(
            pick_private_ipv4(&interfaces),
            Some("192.168.1.11".to_string())
        );
    }

    #[test]
    fn list_private_ipv4_candidates_orders_multi_adapter_and_deduplicates() {
        let interfaces = vec![
            (
                "vEthernet (WSL)".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 128, 1)),
            ),
            (
                "Enterprise LAN".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)),
            ),
            (
                "Ethernet".to_string(),
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 15)),
            ),
            (
                "Wi-Fi".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 11)),
            ),
            (
                "Wi-Fi".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 11)),
            ),
            (
                "Ethernet 2".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 12)),
            ),
            ("en0".to_string(), IpAddr::V4(Ipv4Addr::new(172, 16, 0, 9))),
        ];

        assert_eq!(
            list_private_ipv4_candidates(&interfaces),
            vec![
                ("Wi-Fi".to_string(), "192.168.1.11".to_string()),
                ("Ethernet 2".to_string(), "192.168.1.12".to_string()),
                ("Ethernet".to_string(), "10.0.0.15".to_string()),
                ("en0".to_string(), "172.16.0.9".to_string()),
                ("Enterprise LAN".to_string(), "192.168.1.50".to_string()),
            ]
        );
        assert_eq!(
            pick_private_ipv4(&interfaces),
            Some("192.168.1.11".to_string())
        );

        let duplicate_ip_prefers_physical_name = vec![
            (
                "Local Area Connection".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 99)),
            ),
            (
                "Ethernet".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 99)),
            ),
        ];
        assert_eq!(
            list_private_ipv4_candidates(&duplicate_ip_prefers_physical_name),
            vec![("Ethernet".to_string(), "192.168.1.99".to_string())]
        );
    }

    #[test]
    fn list_private_ipv4_candidates_falls_back_when_only_virtual_exist() {
        let interfaces = vec![
            (
                "vEthernet (WSL)".to_string(),
                IpAddr::V4(Ipv4Addr::new(172, 24, 0, 1)),
            ),
            (
                "Tailscale".to_string(),
                IpAddr::V4(Ipv4Addr::new(10, 10, 0, 5)),
            ),
            (
                "VMware Network Adapter VMnet8".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 56, 1)),
            ),
        ];

        assert_eq!(
            list_private_ipv4_candidates(&interfaces),
            vec![
                (
                    "VMware Network Adapter VMnet8".to_string(),
                    "192.168.56.1".to_string(),
                ),
                ("Tailscale".to_string(), "10.10.0.5".to_string()),
                ("vEthernet (WSL)".to_string(), "172.24.0.1".to_string()),
            ]
        );
        assert_eq!(
            pick_private_ipv4(&interfaces),
            Some("192.168.56.1".to_string())
        );
    }

    #[test]
    fn list_private_ipv4_candidates_returns_empty_without_private_ipv4() {
        let interfaces = vec![
            ("lo".to_string(), IpAddr::V4(Ipv4Addr::LOCALHOST)),
            ("zero".to_string(), IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
            (
                "apipa".to_string(),
                IpAddr::V4(Ipv4Addr::new(169, 254, 12, 34)),
            ),
            ("public".to_string(), IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))),
            (
                "out_of_range_172".to_string(),
                IpAddr::V4(Ipv4Addr::new(172, 32, 0, 1)),
            ),
            (
                "ipv6".to_string(),
                IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)),
            ),
        ];

        assert!(list_private_ipv4_candidates(&interfaces).is_empty());
        assert_eq!(pick_private_ipv4(&interfaces), None);
    }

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
