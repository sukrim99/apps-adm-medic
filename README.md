# apps-adm-medic (`v1.9`)

Aplikasi web lokal (**100% offline-first LAN**) untuk operasional **klinik praktik mandiri dokter umum** (pasien umum/non-BPJS pada V1). Dibangun dengan Rust sebagai **single executable (`.exe`)** mandiri yang ringan untuk komputer klinik ber-RAM rendah, tanpa ketergantungan internet maupun CDN eksternal.

## Fitur Utama (V1 — `v1.9`)

- **Alur Klinis 5 Tahap + Lintas Hari:** `REGISTERED` (pendaftaran & antrean harian `A-001`) → `VITALS_DONE` (tanda vital & alergi oleh asisten atau langsung di Ruang Dokter) → `EXAMINED` (rekam medis SOAP *append-only*, tindakan fleksibel & resep dokter) → `DISPENSED` (penyerahan obat FEFO atomik dengan auto-pindah antrean) → `PAID` (kasir berformat Rupiah, auto-pindah antrean, & cetak struk). Kunjungan hari sebelumnya yang belum selesai tetap tampil pada bagian **Belum Selesai (Hari Sebelumnya)**.
- **Kontrol Akses 4 Role (RBAC Server-Side):** `ADMIN`, `RECEPTIONIST`, `ASSISTANT`, dan `DOCTOR` dengan autentikasi `Argon2id`, sesi `HttpOnly; SameSite=Lax`, opsi **Perangkat Bersama (keluar otomatis 1 jam)**, proteksi CSRF, dan jejak `audit_logs` tanpa PHI.
- **Keselamatan Klinis & Integritas Data:** Banner alergi pasien *non-dismissable*, rekam medis SOAP *append-only*, deteksi duplikat pasien non-blocking, fitur khusus Admin **Gabung RM Duplikat** secara atomik, indeks pencarian cepat **SQLite FTS5** (`patients_fts`), penghapusan aman antrean batal bersih, serta **retur stok obat atomik ke batch asal** saat `VOID` pembayaran.
- **Cetak Siap Pakai (`@media print`):** Struk pembayaran mode Thermal 58mm/80mm atau A4, serta Surat Keterangan Sakit, Surat Sehat, dan Surat Rujukan (A4/A5) dengan **kop surat rata kiri** dan penomoran otomatis.
- **Laporan & Auto-Backup (`v1.9`):** Laporan kunjungan, omzet per metode pembayaran (`CASH`/`QRIS`/`TRANSFER`), **Detail Transaksi** dengan pencarian & modal rincian item, peringatan stok menipis/kedaluwarsa, ekspor Excel (`.xlsx`) & `.csv` (otoritas Asisten setara Dokter), auto-backup harian SQLite (`VACUUM INTO`, retensi 30 hari) + **salinan otomatis ke flashdisk/drive sekunder (`secondary_backup_dir`)**, batas unggah restore hingga **250 MB**, auto-cleanup sesi kedaluwarsa, dan rotasi log harian (30 file).
- **Desktop Launcher Windows & Multi-Device (`v1.9`):** rilis tanpa jendela terminal, ikon System Tray, auto-buka browser, *single-instance guard*, resolusi seluruh path relatif terhadap folder `.exe` (aman dibuka dari Shortcut/Startup), filter adapter virtual pada deteksi IPv4 LAN offline + daftar kandidat IP LAN, serta konfigurasi `timezone_offset_hours` (`WIB`/`WITA`/`WIT`). Mode headless: `--headless` atau `APP_NO_TRAY=1`.
- **Identitas Visual & UX Klinik:** Desain *Modern Clinical Minimalism* (Desktop & Tablet Portrait `768×1024`), target sentuh minimal `44px`/`48px`, font lokal `Wix Madefor Display`, `Radio Canada Big`, `Spline Sans Mono`, serta logo resmi dibundel offline (lihat [docs/brand](docs/brand/README.md)).

## Tech Stack

- **Backend:** Rust 2021, `axum` 0.8, `tokio`, `tower-http`, `thiserror`, `tracing`
- **Database:** SQLite (`sqlx` 0.8) dengan mode `WAL`, `foreign_keys = ON`, `FTS5`, dan migrasi otomatis saat startup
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

## Panduan SOP Operasional Klinik LAN (`v1.9`)

1. **Penempatan Folder Server (Anti-DB Kosong):**
   - Letakkan `apps-adm-medic.exe` di folder tetap (mis. `D:\KlinikServer\apps-adm-medic.exe`). Seluruh path relatif (`config.toml`, `data\clinic.db`, `backups\`, `logs\`) otomatis diselesaikan terhadap folder lokasi `.exe`, sehingga aman dibuka melalui Shortcut Desktop maupun Windows Startup.
2. **Jaringan WiFi Klinik, IP Statis, & Firewall HP/Tablet:**
   - **Pisahkan WiFi staf dari WiFi tamu/pasien** agar perangkat tamu tidak berada di segmen LAN yang sama dengan server EMR.
   - Atur **DHCP Reservation / IP Statis** untuk PC server pada router WiFi klinik agar alamat `http://<IP-SERVER>:8080` tidak berubah saat router restart.
   - Pastikan profil jaringan WiFi di Windows PC server disetel ke **Private** (bukan *Public*).
   - Buka aturan firewall Windows (port TCP `8080` khusus profil *Private*) dengan menjalankan skrip 1-klik berikut sebagai **Administrator**:
     ```powershell
     powershell -ExecutionPolicy Bypass -File .\scripts\setup-lan-firewall.ps1
     ```
     *(Gunakan `-Port 8080` bila port diubah, atau `-Remove` untuk mencabut aturan.)*
3. **Konfigurasi Opsional (`config.toml` di samping `.exe`):**
   ```toml
   host = "0.0.0.0"
   port = 8080
   database_path = "data/clinic.db"
   backup_dir = "backups"
   secondary_backup_dir = "E:/BackupKlinik" # opsional: flashdisk / drive eksternal
   log_dir = "logs"
   session_ttl_hours = 12
   timezone_offset_hours = 7                # 7=WIB, 8=WITA, 9=WIT
   ```
   - Jika `secondary_backup_dir` diatur, setiap backup otomatis harian maupun tombol **Backup Sekarang** akan menyalin file `.db` secara atomik ke flashdisk/drive eksternal saat terpasang (bila flashdisk sedang dicabut, backup lokal utama tetap tersimpan aman dan halaman menampilkan peringatan ringan).
4. **Pemulihan Lupa Kata Sandi Admin (Khusus di PC Server):**
   - Tutup aplikasi terlebih dahulu (atau jalankan langsung di PC server), lalu jalankan di PowerShell:
     ```powershell
     $env:APP_RESET_PASSWORD = "SandiBaruMinimal8Karakter"
     .\apps-adm-medic.exe --reset-admin-password
     Remove-Item Env:APP_RESET_PASSWORD
     ```
     *(Opsional tambahkan `--username nama_admin` bila ada lebih dari satu akun Admin. Seluruh sesi lama Admin otomatis dikeluarkan dan tercatat di `audit_logs` tanpa menyimpan sandi di log.)*
5. **Keamanan Perangkat & Daya Listrik:**
   - Untuk komputer/tablet yang dipakai bergantian oleh beberapa staf, centang **"Perangkat bersama (keluar otomatis dalam 1 jam)"** pada halaman login.
   - Gunakan **UPS** pada PC server klinik untuk mencegah pemadaman listrik mendadak saat penulisan database dan menjaga stabilitas mode WAL SQLite.

## Struktur Proyek

- `src/` — Aplikasi Rust (`launcher`, `core_auth`, `patients_queue`, `vitals_triage`, `emr_rx`, `pharmacy_stock`, `billing_print`, `reports_backup`)
- `migrations/` — Skema migrasi SQLite *forward-only* (`0001_init.sql`, `0002_patients_fts5.sql`)
- `templates/` & `static/` — Template HTML Askama, HTMX lokal, `app.css`, `print.css`, font `.woff2`, dan logo
- `scripts/` — Quality gate (`check.ps1`) & setup firewall LAN (`setup-lan-firewall.ps1`)
- `tests/` — Integration test SQLite in-memory (RBAC, alur 5 tahap, FEFO, FTS5, kasir, retur `VOID`, surat, laporan, backup)
- `docs/` — Spesifikasi lengkap ([PRD](docs/PRD.md), [Arsitektur](docs/ARCHITECTURE.md), [Data Model](docs/DATA_MODEL.md), [UI/UX Spec](docs/UI_UX_SPEC.md), [Brand](docs/brand/README.md))
- `CONSTRAINTS.md` — Kontrak kualitas, batas ukuran aset, dan guard keselamatan klinis

## Ruang Lingkup V1 & Rencana V2

V1 berfokus pada operasional mandiri 100% offline di LAN klinik. Integrasi eksternal seperti **SATUSEHAT Kemenkes**, **PCare BPJS**, sinkronisasi cloud, dan multi-cabang sengaja ditunda ke **V2** (kolom nullable pendukung seperti `nik` dan `satusehat_id` sudah disiapkan di skema database).
