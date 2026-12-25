# Daftar Tugas Aktif — `apps-adm-medic` V1

> Ikuti urutan dari atas ke bawah. Jalankan `cargo test` dan `cargo clippy --all-targets -- -D warnings` sebelum mencentang setiap tugas.

## Fase 1: Fondasi, Autentikasi & UI Shell

### Task 1: Scaffold Cargo, Config, SQLite Pool & Migrasi Awal
- **Scope:** Medium (4–5 file) | **Depends on:** None
- **Files:** `Cargo.toml`, `src/main.rs`, `src/config.rs`, `src/db.rs`, `migrations/0001_init.sql`
- **Acceptance:**
  - [x] `Cargo.toml` memuat crate sesuai `docs/ARCHITECTURE.md` dan kompilasi bersih.
  - [x] Pool SQLite mengaktifkan `WAL`, `foreign_keys = ON`, `busy_timeout = 5000`, dan menjalankan migrasi `0001_init.sql` otomatis saat startup.
  - [x] Seluruh tabel dan indeks dari `docs/DATA_MODEL.md` terbuat valid.
- **Verify:** `cargo test` (test inisialisasi SQLite in-memory + cek pragma WAL/FK).

### Task 2: Embedded Static Assets & Base Layout Shell
- **Scope:** Medium (4–5 file) | **Depends on:** Task 1
- **Files:** `static/css/app.css`, `static/css/print.css`, `static/js/htmx.min.js`, `templates/layouts/base.html`, `src/web/static_files.rs`
- **Acceptance:**
  - [x] Aset CSS dan HTMX tersaji dari `rust-embed` (nol request eksternal/CDN).
  - [x] Design tokens klinis modern dan layout sidebar/topbar sesuai `docs/UI_UX_SPEC.md`.
  - [x] Ukuran CSS total ≤ 25 KB dan JS lokal ≤ 20 KB.
- **Verify:** `cargo test` (route `/static/css/app.css` & `/static/js/htmx.min.js` mengembalikan `200 OK`).

### Task 3: Setup Awal, Auth (Argon2id + Session + CSRF), RBAC & Manajemen User
- **Scope:** Medium (5 file) | **Depends on:** Task 2
- **Files:** `src/modules/core_auth/`, `src/web/auth.rs`, `templates/auth/`, `src/error.rs`, `tests/auth_rbac.rs`
- **Acceptance:**
  - [x] Jika tabel `users` kosong, server mengarahkan ke halaman Setup Awal (buat Admin + profil klinik).
  - [x] Login menyimpan sesi ter-hash di DB + cookie `HttpOnly; SameSite=Lax` + validasi CSRF pada POST.
  - [x] Admin dapat menambah/nonaktifkan user dengan 4 role (`ADMIN`, `RECEPTIONIST`, `ASSISTANT`, `DOCTOR`) dan mencatat `audit_logs`.
- **Verify:** `cargo test --test auth_rbac` (login sukses/gagal, RBAC `403`, CSRF ditolak tanpa token).

### Checkpoint 1: Fondasi
- [x] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan `cargo test` lulus 100%.
- [x] Login 4 role & tampilan navigasi sesuai hak akses diverifikasi manual di browser.

## Fase 2: Alur Operasional Inti

### Task 4: Master Pasien & Pendaftaran Antrean Harian (`REGISTERED`)
- **Scope:** Medium (4–5 file) | **Depends on:** Task 3
- **Files:** `src/modules/patients_queue/`, `templates/patients/`, `templates/partials/queue_table.html`, `tests/patients_queue.rs`
- **Acceptance:**
  - [x] Tambah pasien otomatis menghasilkan `RM-XXXXXX` unik; pencarian HTMX real-time berdasarkan Nama/RM/HP/NIK.
  - [x] Daftar kunjungan menghasilkan nomor antrean harian (`A-001`, reset per tanggal) berstatus `REGISTERED`.
  - [x] Beranda menampilkan 4 kartu ringkas + papan antrean auto-refresh HTMX tiap 15 detik.
- **Verify:** `cargo test --test patients_queue`.

### Task 5: Master Obat, Batch Kedaluwarsa & Peringatan Stok
- **Scope:** Medium (4–5 file) | **Depends on:** Task 3
- **Files:** `src/modules/pharmacy_stock/`, `templates/pharmacy/`, `tests/pharmacy_stock.rs`
- **Acceptance:**
  - [x] Admin/Asisten dapat mengelola master obat, input stok masuk (nomor batch + tanggal kedaluwarsa), dan penyesuaian stok opname berjejak `stock_movements`.
  - [x] Dashboard menampilkan peringatan obat stok ≤ `min_stock` dan kedaluwarsa ≤ 60 hari.
- **Verify:** `cargo test --test pharmacy_stock`.

### Task 6: Pemeriksaan Awal & Tanda Vital Asisten (`VITALS_DONE`)
- **Scope:** Small-Medium (3–4 file) | **Depends on:** Task 4
- **Files:** `src/modules/vitals_triage/`, `templates/vitals/`, `tests/vitals_triage.rs`
- **Acceptance:**
  - [x] Asisten/Dokter/Admin dapat menginput tanda vital lengkap; Resepsionis ditolak `403`.
  - [x] Input alergi obat langsung memperbarui `patients.allergies`.
  - [x] Status kunjungan berpindah valid `REGISTERED` → `VITALS_DONE`.
- **Verify:** `cargo test --test vitals_triage`.

### Task 7: Ruang Dokter — Rekam Medis SOAP, Riwayat & Resep (`EXAMINED`)
- **Scope:** Medium (5 file) | **Depends on:** Task 5, Task 6
- **Files:** `src/modules/emr_rx/`, `templates/emr/`, `templates/partials/rx_row.html`, `tests/emr_rx.rs`
- **Acceptance:**
  - [x] Hanya role `DOCTOR` yang bisa menyimpan/revisi SOAP (append-only `revision_no`, tanpa hard-delete).
  - [x] Panel samping menampilkan banner alergi merah, tanda vital hari ini, dan riwayat kunjungan sebelumnya.
  - [x] Dokter dapat memilih jasa/tindakan dan menambah baris resep dinamis via HTMX sambil melihat sisa stok real-time; tanpa resep langsung berpindah ke `DISPENSED`.
- **Verify:** `cargo test --test emr_rx`.

### Task 8: Penyerahan Obat FEFO & Kartu Stok (`DISPENSED`)
- **Scope:** Medium (3–4 file) | **Depends on:** Task 5, Task 7
- **Files:** `src/modules/pharmacy_stock/dispense.rs`, `templates/pharmacy/dispense.html`, `tests/fefo_dispense.rs`
- **Acceptance:**
  - [x] Pemotongan stok berjalan atomik (`BEGIN IMMEDIATE`), mendahulukan batch dengan `expiry_date` terdekat dan melewati batch sudah kedaluwarsa.
  - [x] Jika total stok tidak cukup, seluruh transaksi rollback dan menampilkan nama obat serta sisa stok.
  - [x] Mutasi keluar tercatat di `stock_movements` dan status pindah `EXAMINED` → `DISPENSED`.
- **Verify:** `cargo test --test fefo_dispense` (kasus multi-batch, stok kurang, batch kedaluwarsa).

### Task 9: Kasir Pembayaran & Cetak Struk Thermal/A4 (`PAID`)
- **Scope:** Medium (4–5 file) | **Depends on:** Task 7, Task 8
- **Files:** `src/modules/billing_print/`, `templates/billing/`, `tests/billing.rs`
- **Acceptance:**
  - [x] Tagihan otomatis merangkum seluruh tindakan/jasa + item obat kunjungan; mendukung diskon dan metode `CASH`/`QRIS`/`TRANSFER`.
  - [x] Kembalian terhitung otomatis; transaksi lunas mengubah status `DISPENSED` → `PAID` dan menulis `audit_logs`.
  - [x] Halaman cetak struk mendukung mode Thermal 58mm/80mm dan A4 via `print.css`.
- **Verify:** `cargo test --test billing` + uji print preview browser.

### Checkpoint 2: Alur Inti End-to-End
- [x] Test integrasi end-to-end 1 pasien penuh (`REGISTERED` → `PAID`) lulus 100%.
- [x] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan `cargo test` hijau.

## Fase 3: Surat Medis, Laporan, Backup & Rilis LAN

### Task 10: Surat Keterangan Sakit, Surat Sehat & Surat Rujukan
- **Scope:** Small-Medium (3–4 file) | **Depends on:** Task 7
- **Files:** `src/modules/billing_print/letters.rs`, `templates/letters/`, `tests/letters.rs`
- **Acceptance:**
  - [x] Dokter dapat membuat 3 jenis surat dengan nomor surat otomatis; Resepsionis/Asisten/Dokter dapat mencetaknya.
  - [x] Layout cetak A4/A5 rapi dengan kop klinik dan blok tanda tangan + SIP dokter.
- **Verify:** `cargo test --test letters` + uji print preview A4.

### Task 11: Laporan Harian/Bulanan & Ekspor Excel (`.xlsx`) / CSV
- **Scope:** Medium (4 file) | **Depends on:** Task 5, Task 9
- **Files:** `src/modules/reports_backup/reports.rs`, `src/modules/reports_backup/export.rs`, `templates/reports/`, `tests/reports.rs`
- **Acceptance:**
  - [x] Filter rentang tanggal untuk laporan kunjungan, omzet per metode bayar, dan stok kritis/kedaluwarsa.
  - [x] Unduhan `.xlsx` (`rust_xlsxwriter`) dan `.csv` valid dan terbuka rapi di Excel.
- **Verify:** `cargo test --test reports`.

### Task 12: Auto-Backup Harian SQLite & Build Rilis Single `.exe` LAN
- **Scope:** Small-Medium (3–4 file) | **Depends on:** Task 11
- **Files:** `src/modules/reports_backup/backup.rs`, `src/main.rs`, `README.md`
- **Acceptance:**
  - [x] Background task harian menjalankan `VACUUM INTO backups/clinic-YYYYMMDD.db` dengan retensi 30 hari + tombol "Backup Sekarang" untuk Admin.
  - [x] Startup menampilkan alamat IP LAN lokal di konsol; `cargo build --release` menghasilkan single `.exe` mandiri.
  - [x] `README.md` memuat panduan instalasi 3 langkah di PC klinik & pengaturan Windows Firewall LAN.
- **Verify:** `cargo build --release`, jalankan `.exe` di folder terpisah tanpa internet, akses dari browser lokal/LAN.

### Checkpoint 3: Rilis V1
- [x] Semua acceptance criteria di `docs/PRD.md` terverifikasi dan seluruh test suite hijau.

## Pembaruan Branch `v1.6` (Tanpa Tahap 3 Supabase)

- [x] **RBAC V2 & Stitch UI** (selaras `docs/PLAN_V2_PATCH_CLOUD_DESKTOP.md` Tahap 1–2): Admin & Dokter akses penuh; Asisten farmasi penuh; Resepsionis dibatasi `403`.
- [x] **Reset Kata Sandi Staf** (`/admin/users/{id}/reset-password`) dengan cabut sesi lama + audit `USER_PASSWORD_RESET`.
- [x] **Rate Limit Login** (`LoginRateLimiter`: maks. 5 gagal / 15 menit -> HTTP `429` + audit `LOGIN_RATE_LIMITED`).
- [x] **Koreksi / Void Pembayaran Kasir** (`/billing/{visit_id}/void`) berjejak audit `INVOICE_VOID` dan mendukung pembayaran ulang.
- [x] **Safe Backup Restore** (`/admin/backup/restore/{filename}` & `/cancel`): uji integritas read-only, snapshot `pre-restore-*.db`, diterapkan aman saat startup via `apply_pending_restore`.
- [x] **Pencarian Cepat Master Obat** di `/pharmacy?tab=stok` & **Cetak Ulang Struk/Surat** di `/patients/{id}`.
- [x] **System Tray Launcher Desktop Windows** (`src/launcher/mod.rs`, `src/main.rs`): tanpa jendela terminal di rilis, tray menu Bahasa Indonesia, auto-buka browser, *single-instance guard*, deteksi IPv4 LAN offline.
- [x] **Pemadatan Aset:** Total CSS `23.09 KB / 25 KB`, Total JS `14.30 KB / 20 KB` (`CONSTRAINTS.md` tidak dilonggarkan).
- [x] **Identitas Visual Brand:** 3 font lokal variable `.woff2`, logo ikon saja (`logo-adm-medic.png`, `favicon.png`, `logo-paper-cop.png`), MIME `font/woff2`, cache-buster seragam, dan test aset embed (`tests/static_assets.rs`).
- [x] **Dokumentasi & Peta Kode:** seluruh `docs/` dan `README.md` diselaraskan ke `v1.6`; knowledge graph Graphify dibangun di `graphify-out/` (lokal, tidak di-commit).
- [x] **Static CRT Standalone Build:** `.cargo/config.toml` mengaktifkan `+crt-static` (`x86_64-pc-windows-msvc`) sehingga `target\release\apps-adm-medic.exe` bebas dependensi `VCRUNTIME140.dll`.
- [ ] **Berikutnya (opsional):** ikon System Tray / file `.exe` memakai logo brand (butuh `.ico` + `build.rs`), halaman 404 rute tak dikenal memakai `error.html`.

## Pembaruan Branch `v1.7` (Audit UX & Operasional Klinis)

- [x] **Cadangan `v1.6`:** Terkunci di branch `v1.6`, branch `backup/v1.6`, dan tag `v1.6-backup` (`42790ea`).
- [x] **Fase A (P0):** Peringatan alergi inline non-blocking di baris resep `/emr/:id`, rekonsiliasi potongan diskon & kunjungan batal + label ekspor jelas di `/reports`, konfirmasi `Nonaktifkan` akun staf di `/admin/users`.
- [x] **Fase B (P1 + B6):** Kunjungan ulang pasien `PAID` hari sama + `Riwayat Kunjungan` di atas lipatan `/patients/:id`; pill filter `Dibatalkan` & pembeda badge `Ambil Obat` (`badge-info`) vs `Siap Bayar` (`badge-warning`); kepadatan `/vitals/:id` & tanda wajib seragam; urutan detail obat & istilah seragam `ED`/`Segera ED`/`Stok & Master Obat`; form surat dinamis + `.print-a5` + header resep `.rx-head`/`.rx-lbl` + format `BB / TB`; **Riwayat Rekam Medis Mode Baca (`GET /emr/history/{visit_id}`)** untuk Admin/Dokter/Asisten (Resepsionis `403`).
- [x] **Fase C (P2):** Login 1 form standar (`v1.7 LAN`); unggah file backup `.db` dari flashdisk (`POST /admin/backup/upload`, 50 MB khusus route, CSRF pra-stream, magic header + validasi 18 tabel + snapshot `pre-restore-*.db` + mutex staging + RAII Drop guard); LAN onboarding + tombol `Salin` + `v1.7` + `?v=7` + kebijakan diagnosa Farmasi di `docs/PRD.md`; penyeragaman tanggal/waktu Indonesia; responsivitas Tablet `768x1024` bebas horizontal overflow.
- [x] **Fase D (Audit, Browser QA, & Rilis):** Audit paralel `qa-auditor` (`PASS` / `SAFE TO DEPLOY`), `silent-failure-hunter`, `a11y-architect` (seluruh `HIGH` & `MEDIUM` berdampak ditutup); 14/14 skenario browser nyata `PASS` (`VERDICT: SHIP`, Desktop `1366x768` & Tablet `768x1024`, 0 console error, 0 CDN); `scripts/check.ps1 -Mode full` `PASS` (CSS `24.13 KB / 25 KB`, JS `16.67 KB / 20 KB`, `target\release\apps-adm-medic.exe` terbaru terverifikasi).
