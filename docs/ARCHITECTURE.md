# Arsitektur Teknis — `apps-adm-medic` V1 (Selaras `v1.6`)

## 1. Gambaran Umum Arsitektur

`apps-adm-medic` dirancang sebagai **monolit modular tunggal (single binary)** berbahasa **Rust** yang melayani HTML server-side dan fragmen interaktif HTMX melalui jaringan lokal (LAN) dengan penyimpanan **SQLite**.

```text
[Browser PC Jadul / Tablet / HP di WiFi Klinik]
        │  HTTP (HTML + HTMX + CSS lokal, tanpa CDN)
        ▼
┌──────────────────────────────────────────────────────────┐
│                apps-adm-medic.exe (Rust)                 │
│  ┌──────────────┐  ┌───────────────┐  ┌───────────────┐  │
│  │ Axum Router  │─▶│ Middleware    │─▶│ Domain Modules│  │
│  │ & Static     │  │ Auth/RBAC/CSRF│  │ (7 modules)   │  │
│  │ (rust-embed) │  └───────────────┘  └───────┬───────┘  │
│  └──────────────┘                             │          │
│                                               ▼          │
│                                       ┌───────────────┐  │
│                                       │ SQLite (sqlx) │  │
│                                       │ WAL Mode      │  │
│                                       └───────┬───────┘  │
└───────────────────────────────────────────────┼──────────┘
                                                ▼
                      data/clinic.db  +  backups/clinic-YYYYMMDD.db
```

## 2. Pemilihan Tech Stack & Alasan

| Komponen | Pilihan Crate / Teknologi | Alasan |
|---|---|---|
| Bahasa | Rust (Edition 2021+, stable) | Binary tunggal kecil, konsumsi RAM sangat rendah (~15–30 MB), aman memori, nol runtime dependency di PC klinik. |
| HTTP Server | `axum` + `tokio` + `tower-http` | Idiomatik, cepat, middleware RBAC/logging/timeout bersih dan mudah diuji. |
| Template HTML | `askama` (compile-time checked) | Tipe template dicek saat kompilasi (zero runtime template error), rendering sangat cepat untuk PC jadul. |
| Interaktivitas | `htmx` (file lokal di-embed) | Pencarian pasien real-time, tambah baris resep, dan refresh antrean tanpa SPA berat atau build pipeline Node.js. |
| Aset Statis | `rust-embed` | Menyematkan seluruh file CSS, HTMX, font `.woff2` (3 font brand), logo `.png`, dan ikon SVG ke dalam 1 file `.exe`. MIME `font/woff2` & `image/png` dilayani `src/web/static_files.rs`. |
| Desktop Launcher (Windows) | `tray-icon` + `tao` + `local-ip-address` | Rilis tanpa jendela terminal (`windows_subsystem = "windows"`), ikon System Tray, auto-buka browser, *single-instance guard*, dan deteksi IPv4 LAN secara offline. Mode headless via `--headless` / `APP_NO_TRAY=1`. |
| Database | `sqlx` (SQLite, `runtime-tokio`) | 1 file database lokal, migrasi otomatis saat startup via `sqlx::migrate!()`, query terparameterisasi. |
| Password Hash | `argon2` + `rand` | Standar industri tahan brute-force untuk kredensial lokal. |
| Ekspor Excel/CSV | `rust_xlsxwriter` + `csv` | Generate `.xlsx` native murni di Rust tanpa butuh Microsoft Excel terpasang di server. |
| Logging & Waktu | `tracing` + `tracing-subscriber` + `chrono` (WIB/lokal) | Log terstruktur ke file & konsol; format tanggal/jam Indonesia konsisten. |
| Konfigurasi | `dotenvy` / file `config.toml` opsional | Default zero-config (langsung jalan saat diklik dua kali), tetap bisa dikustomisasi port/path-nya. |

## 3. Struktur Direktori Repositori

```text
apps-adm-medic/
├── AGENTS.md                  # Panduan utama AI coding agent
├── Cargo.toml
├── Cargo.lock
├── docs/
│   ├── intent/apps-adm-medic.md
│   ├── PRD.md
│   ├── ARCHITECTURE.md
│   ├── DATA_MODEL.md
│   ├── UI_UX_SPEC.md
│   ├── brand/                 # Brand guidelines, token visual, aset logo sumber
│   └── PLAN_*.md              # Rencana V2 patch & audit UX
├── tasks/
│   ├── plan.md                # Peta rencana implementasi bertahap
│   └── todo.md                # Checklist tugas aktif per vertical slice
├── migrations/                # Migrasi SQLite berurutan (0001_init.sql, dst.)
├── static/                    # Di-embed ke binary via rust-embed
│   ├── css/
│   │   ├── app.css            # Design tokens & komponen modern ringan
│   │   └── print.css          # Layout cetak struk thermal 58/80mm & surat A4
│   ├── js/
│   │   └── htmx.min.js        # Lokal, tanpa CDN
│   ├── fonts/                 # Wix Madefor Display, Radio Canada Big, Spline Sans Mono (.woff2 variable)
│   └── img/                   # logo-adm-medic.png, favicon.png, logo-paper-cop.png (ikon saja)
├── templates/                 # Template HTML Askama
│   ├── layouts/base.html
│   ├── partials/              # Fragmen HTMX (tabel antrean, baris resep, toast)
│   ├── auth/
│   ├── patients/
│   ├── vitals/
│   ├── emr/
│   ├── pharmacy/
│   ├── billing/
│   ├── letters/
│   └── reports/
├── src/
│   ├── main.rs                # Entrypoint: single-instance guard, apply_pending_restore, init DB, migrasi, backup job, server + tray
│   ├── launcher/              # System Tray, buka browser, salin alamat LAN, deteksi IPv4 LAN offline
│   ├── config.rs              # Konfigurasi port, host LAN, path data & backup
│   ├── db.rs                  # Pool SQLite (WAL, foreign_keys=ON, busy_timeout)
│   ├── error.rs               # AppError terpusat (HTML/HTMX friendly)
│   ├── web/                   # Middleware auth, RBAC guard, CSRF, embedded static
│   └── modules/               # 7 modul domain sesuai Capability Map
│       ├── core_auth/
│       ├── patients_queue/
│       ├── vitals_triage/
│       ├── emr_rx/
│       ├── pharmacy_stock/
│       ├── billing_print/
│       └── reports_backup/
└── tests/                     # Test integrasi end-to-end dengan SQLite in-memory
```

## 4. Konfigurasi SQLite & Keandalan Data

Setiap koneksi SQLite wajib mengaktifkan pragma berikut saat inisialisasi pool:
- `PRAGMA journal_mode = WAL;` — memungkinkan baca bersamaan oleh 4 role (Resepsionis, Asisten, Dokter, Admin) tanpa saling blokir.
- `PRAGMA foreign_keys = ON;` — menjamin integritas relasi.
- `PRAGMA busy_timeout = 5000;` — mencegah error `database is locked` saat ada tulis bersamaan.
- `PRAGMA synchronous = NORMAL;` — keseimbangan aman & cepat pada mode WAL.

**Backup Otomatis:**
- Background task di `tokio::spawn` menjalankan `VACUUM INTO 'backups/clinic-YYYYMMDD.db'` sekali setiap hari (dan tersedia tombol "Backup Sekarang" di menu Admin).
- Retensi default: simpan 30 file backup harian terakhir secara otomatis agar disk tidak penuh.

**Restore Aman (`v1.6`):** Admin memilih file di `/admin/backup`; file divalidasi read-only (18 tabel wajib), lalu dijadwalkan sebagai *pending restore*. Penerapan terjadi saat startup berikutnya lewat `apply_pending_restore` (snapshot `pre-restore-*.db`, tulis temp + `sync_all` + rename atomik, aman terhadap WAL) sebelum pool database dibuka. Aksi dicatat di `audit_logs`.

## 5. Pengoperasian di Jaringan LAN Klinik

1. Server bind ke `0.0.0.0:8080` (port bisa diubah di `config.toml` atau env `APP_PORT`).
2. Saat `apps-adm-medic.exe` dijalankan di PC server klinik:
   - Membuat folder `data/` dan `backups/` jika belum ada.
   - Menjalankan migrasi SQLite otomatis.
   - Jika belum ada user di database, menampilkan halaman **Setup Awal** di browser untuk membuat akun Admin pertama & profil klinik (nama klinik, alamat, SIP dokter).
   - Menampilkan ikon System Tray (menu: Buka Aplikasi, Salin Alamat LAN, Tutup Server Klinik) dan membuka browser otomatis; alamat IPv4 LAN terdeteksi offline agar perangkat lain di WiFi yang sama tinggal membuka alamat tersebut. Log ditulis ke `logs/apps-adm-medic.log`. Instance kedua hanya membuka browser ke server yang sudah berjalan.
   - Variabel env: `APP_PORT`, `APP_HOST`, `APP_DB_PATH`, `APP_BACKUP_DIR`, `APP_SESSION_TTL_HOURS`, `APP_NO_TRAY`, `APP_NO_BROWSER`.
   - Build rilis `x86_64-pc-windows-msvc` memakai `.cargo/config.toml` (`+crt-static`) agar `.exe` tertaut statis tanpa ketergantungan `VCRUNTIME140.dll` di Windows 10/11 64-bit bersih.
3. Di Windows Firewall, cukup izinkan port `8080` untuk jaringan **Private (LAN)**.

## 6. Keamanan & Kontrol Akses

- **Autentikasi:** Session token acak 32-byte disimpan di tabel `sessions` (hash SHA-256) dan dikirim via cookie `HttpOnly; SameSite=Lax; Path=/`. Masa berlaku sesi default 12 jam (1 shift kerja).
- **RBAC Server-Side:** Setiap handler dilindungi extractor/middleware role (mis. `RequireRole([Role::Doctor])`). Menyembunyikan tombol di UI hanyalah kenyamanan visual, bukan mekanisme keamanan.
- **Rate Limit Login (`v1.6`):** Maks. 5 percobaan gagal per 15 menit per kunci (username/IP) → HTTP `429` + audit `LOGIN_RATE_LIMITED`; entri dibatasi ukuran memori.
- **Reset Kata Sandi Staf (`v1.6`):** Admin mereset sandi staf; seluruh sesi lama dicabut + audit `USER_PASSWORD_RESET`.
- **Void Pembayaran (`v1.6`):** Admin/Dokter membatalkan invoice `PAID` dengan alasan wajib → status `VOID`, kunjungan dibuka kembali untuk bayar ulang, audit `INVOICE_VOID`.
- **Proteksi CSRF:** Token CSRF per sesi disisipkan pada form POST/PUT/DELETE dan header `HX-Headers` untuk permintaan HTMX.
- **Audit Trail:** Aksi sensitif (login gagal/berhasil, buat/revisi rekam medis, penyesuaian stok obat, pembatalan kunjungan, transaksi pembayaran, perubahan user) dicatat ke `audit_logs`.

## 7. Cetak Dokumen & Ekspor

- **Cetak Struk & Surat:** Menggunakan halaman HTML khusus cetak dengan `@media print` di `static/css/print.css`:
  - Mode **Thermal 58mm / 80mm** (`@page { size: 80mm auto; margin: 2mm; }`).
  - Mode **Surat Medis A4 / A5** (kop klinik otomatis dari `clinic_settings`, nomor surat otomatis, tempat tanda tangan + SIP dokter).
  - Tidak perlu driver printer khusus di server karena dicetak langsung dari dialog print browser klien (`window.print()`).
- **Ekspor Data:** Endpoint `/reports/export?type=visits|revenue|stock&format=xlsx|csv` menghasilkan file langsung di memori dengan header `Content-Disposition: attachment`.

## 8. Strategi Pengujian

- **Unit Test:** Logika murni (penomoran RM & antrean, alokasi potong stok FEFO, kalkulasi diskon/kembalian kasir, validasi transisi status kunjungan).
- **Integration Test (`tests/`):** Menjalankan router Axum terhadap SQLite in-memory (`sqlite::memory:`) untuk menguji alur lengkap 5 tahap, penolakan RBAC (`403`), stok tidak cukup, dan integritas transaksi.
- **Verification Gate:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan `cargo test` wajib lulus sebelum setiap checkpoint.