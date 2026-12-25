# Rencana Perbaikan UX & Operasional Klinis (`v1.7`)

- **Proyek:** `apps-adm-medic` (`D:\CODE-REPO\apps-adm-medic`)
- **Sumber:** Audit QA Browser nyata 4 persona (Desktop `1366x768` & Tablet `768x1024`) + Analisa `ux-clinic-analyst` pada branch `v1.6`
- **Tanggal:** 24 Desember 2026
- **Status:** Selesai & Terverifikasi (25 Desember 2026 — branch `v1.7`, cadangan `v1.6` terkunci di `backup/v1.6` & tag `v1.6-backup`)

---

## 1. Keputusan Pengguna yang Dikunci

| No | Topik | Keputusan Final |
| --- | --- | --- |
| 1 | Diagnosa dokter (`mr.assessment`) di layar Farmasi untuk Asisten | **Tetap ditampilkan** (membantu konseling penyerahan obat; dicatat resmi di `docs/PRD.md`). |
| 2 | Pulihkan backup dari flashdisk (`/admin/backup`) | **Tambah fitur unggah file `.db` lewat browser** (validasi ketat integritas SQLite + 18 tabel wajib + snapshot pengaman). |
| 3 | 2 kartu peran di `/login` | **Sederhanakan jadi 1 form login standar** (hapus kartu peran kosmetik & teks statis `"Shift Hari Ini"`). |
| 4 | Riwayat rekam medis kunjungan sebelumnya | **Mode baca saja (*read-only*) untuk Dokter, Admin, & Asisten** (Resepsionis diblokir `403`); tanpa migrasi DB baru dan `0 B` CSS tambahan. |
| 5 | Ruang lingkup eksekusi | **Seluruh temuan (P0 + P1 + P2) + Riwayat RM Mode Baca (P1.6)**. |

*(Tahap 3 Supabase tetap di luar ruang lingkup rencana ini.)*

---

## 2. Target & Batasan Kualitas

- **Nol regresi kontrak:** Tetap patuh [CONSTRAINTS.md](file:///D:/CODE-REPO/apps-adm-medic/CONSTRAINTS.md):
  - Total CSS `<= 25,600 B` *(saat ini `25,185 B` / `24,59 KB` pasca-font & logo lokal; P1.6 memakai `0 B` CSS baru, dan penghapusan `.role-grid`/`.role-card` di P2.1 membebaskan ruang untuk `.print-a5` & tablet — aman).*
  - Total JS `<= 20,480 B` *(saat ini `14,780 B`, estimasi akhir `~15,600 B` — aman).*
  - `0` URL eksternal / CDN, `0` `#[allow]`, `0` `todo!()`, `0` `#[ignore]`, `0` `std::thread::sleep`.
- **Nol migrasi SQLite baru:** Seluruh perbaikan memakai skema `0001_init.sql` yang sudah berjalan.
- **Catatan Cargo feature (`multipart`):** Fitur unggah file `.db` memakai fitur bawaan Axum (`axum = { version = "0.8", features = ["multipart"] }`, tanpa crate pihak ketiga baru) dengan batas ukuran khusus **50 MB hanya pada route `/admin/backup/upload`** (batas global tetap `1 MB`).

---

## 3. Pembagian Paket Kerja (4 Fase Berurutan, *Zero-Collision*)

### Fase A — Keselamatan Klinis, Akurasi Laporan, & Pencegah Salah Klik (P0)
- **P0.1 — Peringatan Alergi Langsung di Baris Resep (`/emr/:id`):**
  - Kirim `data-allergies="{{ allergies }}"` pada `#rx-rows` (`templates/emr/detail.html`).
  - Saat dokter memilih obat (`change` pada `select[name="medicine_id"]`), cek kecocokan token alergi pasien (dipisah koma/spasi, case-insensitive, abaikan `< 3` huruf) di `static/js/htmx.min.js`.
  - Tampilkan peringatan inline **non-blocking** `.field-error` (`"Peringatan: obat ini cocok dengan catatan alergi pasien (...)."`) agar dokter tetap bisa mengambil keputusan klinis.
- **P0.2 — Rekonsiliasi Diskon & Hitungan Batal di Laporan (`/reports`):**
  - Kirim `revenue.discount_sum` ke `ReportsIndexTemplate` (`src/modules/reports_backup/reports.rs`) dan tampilkan baris `Potongan Diskon: -Rp ...` di `templates/reports/index.html` bila `> 0`.
  - Tampilkan rincian `"{visits_paid} selesai · {visits_cancelled} batal"` pada kartu kunjungan dan catatan `(tidak termasuk batal)` di *Rekap Harian*.
  - Perjelas label tombol ekspor kanan atas sesuai `primary_export_type` (mis. `Ekspor Pendapatan (CSV/Excel)`).
- **P0.3 — Konfirmasi `Nonaktifkan` Akun Staf (`/admin/users`):**
  - Tambah `data-confirm="Nonaktifkan akun {{ u.full_name }}? Sesi staf yang sedang aktif akan langsung berakhir."` pada form toggle saat `u.is_active` (`templates/auth/users.html`).

### Fase B — Alur Jam Ramai Resepsionis, Asisten, & Dokter (P1)
- **P1.1 — Kunjungan Kedua Pasien `PAID` & Posisi `Riwayat Kunjungan` (`/patients`, `/patients/:id`):**
  - Ubah subquery `today_queue_number` (`src/modules/patients_queue/repo.rs`) menjadi `status NOT IN ('CANCELLED', 'PAID')` sehingga pasien yang sudah selesai hari ini bisa langsung didaftarkan kunjungan ulang.
  - Perbarui subjudul pencarian `/patients` agar sinkron dengan hasil pencarian (via `hx-swap-oob` atau label dinamis).
  - Pindahkan kartu **`Riwayat Kunjungan`** (tombol `Cetak Struk` & `Cetak Surat`) ke **atas** `Biodata Pasien` di `templates/patients/detail.html` agar langsung terlihat di `1366x768`.
- **P1.2 — Konsistensi Angka & Warna Status di Beranda Antrean (`/`):**
  - Tambah `stats_cancelled` pada `QueueStats` (`src/modules/patients_queue/repo.rs`), tampilkan pill filter `Dibatalkan ({{ stats_cancelled }})` di `templates/partials/queue_table.html`, dan selaraskan label kartu atas agar tidak membingungkan dengan `"Semua"`.
  - Bedakan `VisitStatus::Examined` (`Ambil Obat`) ke `badge-info` (atau `badge-brand`) agar tidak sama kuningnya dengan `VisitStatus::Dispensed` (`Siap Bayar`, tetap `badge-warning`) di `src/domain.rs`.
- **P1.3 — Kejelasan Wajib/Opsional & Kepadatan `/vitals/:id` + `/patients/new`:**
  - Di `templates/vitals/form.html`: hapus label `(Opsional)` berulang pada 6 input, ganti 1 banner/hint tegas di atas form (*"Semua kolom boleh dikosongkan — isi minimal 1 data vital, keluhan awal, atau catatan"*), dan rapatkan layout ke `form-grid-3` agar `Alergi` + tombol `Simpan` terlihat di layar `1366x768`.
  - Di `templates/patients/new.html` & form inline `templates/patients/index.html`: hanya tandai `*` pada 3 field wajib (`Nama`, `Tanggal Lahir`, `Jenis Kelamin`) + 1 hint `"Kolom tanpa tanda * bersifat opsional."`.
- **P1.4 — Tata Letak & Istilah Farmasi (`/pharmacy`, `/pharmacy/medicines/:id`):**
  - Di `templates/pharmacy/detail.html`: pindahkan **`Daftar Batch Obat`** + **`Stok Masuk / Opname`** ke **atas**, dan bungkus **`Ubah Master Obat`** + `Nonaktifkan Obat` di dalam `<details>` di bagian bawah.
  - Seragamkan istilah menjadi **`ED` (Kedaluwarsa)** dan **`Segera ED (≤ 60 hari)`** di seluruh layar farmasi (`index.html`, `detail.html`, `dispense.html`, `dispense_list.html`).
  - Samakan label tab menjadi **`Antrean Resep`** dan **`Stok & Master Obat`**, dan beri tombol/anchor `"Kembali ke daftar"` yang jelas saat panel `+ Stok`/`Ubah` terbuka.
- **P1.5 — Form Surat Dinamis, Bingkai Cetak A5, Header Baris Resep, & `BB / TB`:**
  - Di `src/modules/billing_print/letters.rs`: ubah `parse_paper_mode("a5")` agar mengembalikan `"print-a5 print-letter"` + tambah `.print-a5` di `static/css/app.css` agar pratinjau A5 terpusat rapi seperti A4.
  - Di `templates/letters/form.html` + `static/js/htmx.min.js`: tampilkan hanya seksi surat sesuai pilihan dropdown `Jenis Surat` (`data-letter-section`).
  - Di `templates/emr/detail.html`: tambah 1 baris header label mini (`Obat`, `Qty`, `Aturan Pakai`) di atas `#rx-rows` (disembunyikan di `<=960px`).
  - Di `src/modules/emr_rx/handlers.rs`: tampilkan `"{w:.1} kg / - cm"` atau `"- kg / {h:.0} cm"` secara konsisten saat salah satu kosong.
- **P1.6 — Riwayat Rekam Medis Lengkap Mode Baca untuk Dokter & Asisten (Hasil Uji Alur / Dry-Run):**
  - **RBAC (`src/domain.rs`):** Tambah `can_view_emr_history()` (`Admin`, `Doctor`, `Assistant` = `true`; `Receptionist` = `false`). `can_write_emr()` tetap khusus `Admin` & `Doctor`.
  - **Route Read-Only Terpusat:** Tambah `GET /emr/history/{visit_id}` (dilindungi `can_view_emr_history()`) yang memuat 1 paket lengkap kunjungan lampau: header kunjungan & dokter pemeriksa, tanda vital, SOAP lengkap (S/O/A/P), daftar tindakan, resep obat beserta aturan pakai & status serah, serta tautan cetak surat/struk bila ada. Tangani kondisi data parsial secara rapi (mis. vital ada tetapi SOAP belum diisi).
  - **3 Titik Masuk Tanpa Bentrok Alur:**
    1. **Profil Pasien (`/patients/:id`):** Tambah tombol **`Lihat RM`** pada tabel *Riwayat Kunjungan* (sinergis dengan P1.1 yang menaikkan tabel ke atas) — hanya tampil untuk role `can_view_emr_history()` dan hanya pada kunjungan yang sudah punya data vital atau catatan dokter.
    2. **Ruang Dokter (`/emr/:id`):** Muat detail **5 kunjungan terakhir langsung dari server** ke dalam lipatan `<details>` pada panel kanan (bukan `hx-trigger="toggle once"` yang tidak didukung mini-HTMX) sehingga dokter bisa membaca S/O/A/P, vital, dan resep lama di tempat tanpa kehilangan ketikan SOAP aktif; sediakan tautan *Buka Layar Penuh* (`target="_blank"`) ke `/emr/history/{visit_id}`.
    3. **Pemeriksaan Awal (`/vitals/:id`):** Tambah tombol ringkas **`Riwayat RM`** di banner identitas pasien (atau `<details>` terlipat di bawah form) agar **tidak mendorong form ke bawah** dan tetap memenuhi target P1.3 di layar `1366x768`.
  - **Navigasi Kembali & Budget CSS:** Arahkan tombol *Kembali* sesuai asal halaman (`?from=vitals` / default `/patients/{id}`), dan pakai ulang 100% class `app.css` yang ada (`.card`, `.vitals-grid-2`, `.vital-tile`, `.details-summary`, `.data-table`, `.badge`) — **`0 B` CSS baru**.

### Fase C — Penyederhanaan Login, Unggah Backup `.db`, LAN Onboarding, Tanggal ID, & Tablet `768px` (P2)
- **P2.1 — Sederhanakan `/login`:**
  - Hapus 2 kartu peran kosmetik (`Admin / Dokter` & `Asisten / Resepsionis`) dan teks statis `"Shift Hari Ini"` dari `templates/auth/login.html` beserta handler JS `selectLoginRole` di `static/js/htmx.min.js` (hemat ukuran JS & CSS!).
  - Tombol utama menjadi 1 label tegas: **`Masuk`**.
- **P2.2 — Fitur Unggah File Backup `.db` dari Flashdisk (`/admin/backup`):**
  - Aktifkan `axum = { version = "0.8", features = ["multipart"] }` di `Cargo.toml`.
  - Tambah `POST /admin/backup/upload` (RBAC `Admin`/`Doctor`, verifikasi CSRF via header/field multipart, batas ukuran **50 MB** khusus route ini, streaming ke file temp `.upload.tmp.<nonce>` dengan `MAX_UPLOAD_BYTES` guard).
  - Validasi wajib **sebelum** diterima:
    1. Ekstensi `.db` dan cek magic header SQLite (`"SQLite format 3\0"`).
    2. Panggil `validate_sqlite_backup()` (integrity check + seluruh 18 tabel wajib & `_sqlx_migrations`).
    3. Buat snapshot pengaman `pre-restore-*.db`, lalu stage atomik ke `.restore_pending` + `.meta` (atau simpan ke folder backup sebagai `clinic-YYYYMMDD.db` terverifikasi lalu stage — pilih **langsung stage via `stage_backup_restore` dari file terverifikasi** agar 1 langkah jelas dan tidak menimpa backup harian otomatis!).
    4. Hapus file temp bila validasi gagal dan catat `audit_logs` (`DB_RESTORE_UPLOAD_STAGE`) tanpa PHI.
  - Tambah form **Unggah File Cadangan (`.db`)** di `templates/reports/backup.html` dengan petunjuk singkat bahasa awam.
- **P2.3 — First-Run LAN Onboarding & Sinkronisasi Versi:**
  - Di `templates/auth/settings.html`: tampilkan `http://{{ shell.lan_address }}` + tombol **`Salin`** (`navigator.clipboard` dengan fallback ringan) + petunjuk 1 baris *"Buka alamat ini di browser PC/tablet yang terhubung WiFi sama."*
  - Perbarui label versi di `settings.html` menjadi **`adm-medic v1.7`** (dan `login.html` **`v1.7 LAN`**), serta bump cache-bust `?v=6` pada `base.html`, `auth_base.html`, `receipt.html`, dan `print.html`.
  - Perbarui `docs/PRD.md` untuk mencatat secara eksplisit bahwa Asisten boleh melihat `mr.assessment` di Farmasi untuk konseling penyerahan obat.
- **P2.4 — Penyeragaman Format Tanggal & Waktu Indonesia:**
  - Gunakan helper `format_date_short_id()` dan `format_time_wib()` yang sudah ada di `src/domain.rs` pada:
    - profil pasien & riwayat kunjungan (`patients_queue/handlers.rs`)
    - kartu stok & daftar batch (`pharmacy_stock/handlers.rs`)
    - struk pembayaran (`billing_print/handlers.rs`)
    - surat medis (`billing_print/letters.rs`)
    - laporan kunjungan (`reports_backup/reports.rs`)
- **P2.5 — Responsivitas Tablet `768x1024`:**
  - Beri `.col-tablet-hide` pada kolom `No. HP & Alamat` di `/patients` (pindahkan No. HP ke sub-baris nama di `<=960px` bila perlu) agar kolom `AKSI` **tidak terpotong** di `768px`.
  - Rapikan `.quick-actions` di `@media(max-width:960px)` (padding/gap kompak, `flex-wrap`) agar tombol aksi di `/` dan `/pharmacy?tab=stok` tidak menumpuk 3 baris tinggi.

### Fase D — Audit, Uji Browser Ulang, & Gate Penuh
1. Jalankan `cargo test` + `scripts/check.ps1 -Mode task`.
2. Audit paralel read-only: **`qa-auditor`** (keamanan upload `.db` / path traversal / multipart limit / alergi / RBAC `403` Resepsionis di `/emr/history/{visit_id}`), **`silent-failure-hunter`** (error tertelan pada upload/cleanup/alergi/diskon/riwayat parsial), dan **`a11y-architect`** (login sederhana, form vital padat, lipatan `<details>` riwayat RM, tab & tablet `768px`).
3. Uji **`browser`** nyata pada `1366x768` & `768x1024` untuk seluruh 14 skenario perubahan (termasuk Riwayat RM mode baca untuk Dokter & Asisten serta blokir Resepsionis, unggah file `.db` valid & file korup yang ditolak, peringatan alergi `Amoxicillin`, A5 terpusat, `/patients` tanpa overflow tablet, dan diskon laporan).
4. Jalankan **`scripts/check.ps1 -Mode full`** dan verifikasi timestamp binary rilis terbaru `target\release\apps-adm-medic.exe`.

---

## 4. Kriteria Selesai (Acceptance Criteria)
- [x] Memilih obat yang cocok dengan alergi pasien di `/emr/:id` langsung menampilkan peringatan merah inline (non-blocking).
- [x] Diskon tampil di ringkasan omzet `/reports`, hitungan batal sinkron antara `/` dan `/reports`, dan tombol ekspor jelas.
- [x] Tombol `Nonaktifkan` staf meminta konfirmasi sebelum memutus akses.
- [x] Pasien `PAID` hari ini bisa didaftarkan kunjungan ulang dari `/patients`, dan tombol `Cetak Struk`/`Cetak Surat`/`Lihat RM` terlihat di atas lipatan `/patients/:id`.
- [x] Dokter & Asisten bisa membaca riwayat RM lengkap (vital, SOAP, tindakan, resep) secara *read-only* dari Profil Pasien, Ruang Dokter (lipatan langsung tanpa pindah halaman), dan Pemeriksaan Awal tanpa merusak layout `1366x768`; Resepsionis mendapat `403 Forbidden`.
- [x] Login bersih 1 form standar tanpa kartu peran kosmetik.
- [x] Unggah file `.db` valid dari browser berhasil diverifikasi & dijadwalkan untuk dipulihkan; file korup/bukan SQLite/kebesaran ditolak aman.
- [x] Pratinjau cetak A5 terpusat rapi; form surat hanya menampilkan seksi jenis surat aktif; seluruh tanggal memakai format Indonesia.
- [x] Tabel `/patients` di Tablet `768x1024` bebas overflow horizontal.
- [x] `scripts/check.ps1 -Mode full` keluar `PASS` (CSS `<= 25 KB`, JS `<= 20 KB`, nol CDN, seluruh test lulus, `.exe` rilis terbaru terverifikasi).
