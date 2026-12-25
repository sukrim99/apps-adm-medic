# apps-adm-medic (`v1.6`)

Aplikasi web lokal (**100% offline-first LAN**) untuk operasional **klinik praktik mandiri dokter umum** (pasien umum/non-BPJS pada V1). Dibangun dengan Rust sebagai **single executable (`.exe`)** mandiri yang ringan untuk komputer klinik ber-RAM rendah, tanpa ketergantungan internet maupun CDN eksternal.

## Fitur Utama (V1)

- **Alur Klinis 5 Tahap:** `REGISTERED` (pendaftaran & antrean harian `A-001`) → `VITALS_DONE` (tanda vital & alergi oleh asisten) → `EXAMINED` (rekam medis SOAP *append-only* & resep dokter) → `DISPENSED` (penyerahan obat FEFO atomik) → `PAID` (kasir & cetak struk).
- **Kontrol Akses 4 Role (RBAC Server-Side):** `ADMIN`, `RECEPTIONIST`, `ASSISTANT`, dan `DOCTOR` dengan autentikasi `Argon2id`, sesi `HttpOnly; SameSite=Lax`, proteksi CSRF, dan jejak `audit_logs`.
- **Keselamatan Klinis:** Banner alergi pasien *non-dismissable*, rekam medis SOAP *append-only* (tanpa *hard-delete*), serta pemotongan stok obat FEFO berbasis transaksi SQLite atomik (`BEGIN IMMEDIATE`).
- **Cetak Siap Pakai (`@media print`):** Struk pembayaran mode Thermal 58mm/80mm atau A4, serta Surat Keterangan Sakit, Surat Sehat, dan Surat Rujukan (A4/A5) dengan penomoran otomatis.
- **Laporan & Auto-Backup:** Laporan kunjungan, omzet per metode pembayaran (`CASH`/`QRIS`/`TRANSFER`), peringatan stok menipis/kedaluwarsa, ekspor Excel (`.xlsx`) & `.csv`, serta auto-backup harian SQLite (`VACUUM INTO`, retensi 30 hari) plus tombol *Backup Sekarang* dan **restore aman** (validasi 18 tabel, snapshot `pre-restore`, diterapkan atomik saat startup).
- **Desktop Launcher Windows (`v1.6`):** rilis tanpa jendela terminal, ikon System Tray (Buka Aplikasi / Salin Alamat LAN / Tutup Server), auto-buka browser, *single-instance guard*, dan deteksi IPv4 LAN offline. Mode headless: `--headless` atau `APP_NO_TRAY=1`.
- **Keamanan & Koreksi (`v1.6`):** rate limit login (`429` setelah 5 gagal/15 menit), reset kata sandi staf dengan pencabutan sesi, void & bayar ulang invoice, pencarian cepat master obat, dan cetak ulang struk/surat dari detail pasien.
- **Identitas Visual:** font lokal `Wix Madefor Display`, `Radio Canada Big`, `Spline Sans Mono` serta logo ikon saja, semua dibundel offline (lihat [docs/brand](docs/brand/README.md)).

## Tech Stack

- **Backend:** Rust 2021, `axum` 0.8, `tokio`, `tower-http`, `thiserror`, `tracing`
- **Database:** SQLite (`sqlx` 0.8) dengan mode `WAL`, `foreign_keys = ON`, dan migrasi otomatis saat startup
- **Frontend:** `askama` 0.13 (SSR), `htmx` lokal, CSS ringan — seluruh aset statis dibundel ke binary via `rust-embed` (CSS ≤ 25 KB, JS ≤ 20 KB, nol CDN)
- **Keamanan & Ekspor:** `argon2`, `sha2`, `rust_xlsxwriter`, `csv`
- **Desktop (Windows):** `tray-icon`, `tao`, `local-ip-address`

## Menjalankan Aplikasi

### Prasyarat
- Rust toolchain (`rustup` / `cargo` stable)

### Mode Pengembangan
```powershell
git clone https://github.com/<username>/apps-adm-medic.git
cd apps-adm-medic
cargo run
```
Saat pertama kali dijalankan dengan database kosong, buka alamat LAN yang ditampilkan di konsol untuk menyelesaikan halaman **Setup Awal** (membuat akun Admin dan profil klinik).

### Build Rilis (Single `.exe`)
```powershell
cargo build --release
```
Hasil kompilasi tersedia di `target\release\apps-adm-medic.exe` dan dapat langsung dijalankan di komputer server klinik pada jaringan LAN lokal. Berkat `.cargo/config.toml` yang mengaktifkan *static CRT* (`+crt-static`), file `.exe` ini berjalan mandiri di Windows 10/11 64-bit tanpa perlu menginstal Visual C++ Redistributable (`VCRUNTIME140.dll`).

### Pengujian & Quality Gate
```powershell
cargo test
.\scripts\check.ps1 -Mode full
```

## Struktur Proyek

- `src/` — Aplikasi Rust (`launcher`, `core_auth`, `patients_queue`, `vitals_triage`, `emr_rx`, `pharmacy_stock`, `billing_print`, `reports_backup`)
- `migrations/` — Skema migrasi SQLite *forward-only*
- `templates/` & `static/` — Template HTML Askama, HTMX lokal, `app.css`, `print.css`, font `.woff2`, dan logo
- `tests/` — Integration test SQLite in-memory (RBAC, alur 5 tahap, FEFO, kasir, surat, laporan, backup)
- `docs/` — Spesifikasi lengkap ([PRD](docs/PRD.md), [Arsitektur](docs/ARCHITECTURE.md), [Data Model](docs/DATA_MODEL.md), [UI/UX Spec](docs/UI_UX_SPEC.md), [Brand](docs/brand/README.md))
- `CONSTRAINTS.md` — Kontrak kualitas, batas ukuran aset, dan guard keselamatan klinis

## Ruang Lingkup V1 & Rencana V2

V1 berfokus pada operasional mandiri 100% offline di LAN klinik. Integrasi eksternal seperti **SATUSEHAT Kemenkes**, **PCare BPJS**, sinkronisasi cloud, dan multi-cabang sengaja ditunda ke **V2** (kolom nullable pendukung seperti `nik` dan `satusehat_id` sudah disiapkan di skema database).
