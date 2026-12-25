# Todo Eksekusi — Audit UX & Operasional Klinis (`v1.7`)

> Mengacu pada [PLAN_UX_AUDIT_V1_7.md](file:///D:/CODE-REPO/apps-adm-medic/docs/PLAN_UX_AUDIT_V1_7.md).
> **Aturan:** Jalankan `.\scripts\check.ps1 -Mode task` setelah setiap fase selesai, dan `.\scripts\check.ps1 -Mode full` di akhir.

## Fase A — Prioritas P0 (Keselamatan, Data, & Pencegah Salah Klik)

- [x] **A1. Peringatan alergi inline di baris resep (`/emr/:id`)** — *Owner: `clinical-ui`*
  - Tambah `data-allergies="{{ allergies }}"` di `#rx-rows` (`templates/emr/detail.html`).
  - Cek token alergi (case-insensitive, min. 3 huruf) di `static/js/htmx.min.js` saat memilih obat dan tampilkan peringatan `.field-error` non-blocking.
- [x] **A2. Rekonsiliasi diskon, hitungan batal, & label ekspor di Laporan (`/reports`)** — *Owner: `rust-backend` + `clinical-ui`*
  - Kirim `discount_sum` ke `ReportsIndexTemplate` (`src/modules/reports_backup/reports.rs`) dan tampilkan baris `Potongan Diskon` bila `> 0` di `templates/reports/index.html`.
  - Selaraskan subjudul kunjungan (`selesai · batal`), catatan `(tidak termasuk batal)` di Rekap Harian, dan label tombol ekspor kanan atas.
  - Verify: tambah/update test di `tests/reports.rs`.
- [x] **A3. Konfirmasi `Nonaktifkan` akun staf (`/admin/users`)** — *Owner: `clinical-ui`*
  - Tambah `data-confirm` pada form `/admin/users/{{ u.id }}/toggle` saat `u.is_active` (`templates/auth/users.html`).

## Fase B — Prioritas P1 (Alur Jam Ramai)

- [x] **B1. Kunjungan kedua pasien `PAID` hari ini & `Riwayat Kunjungan` di atas lipatan** — *Owner: `rust-backend` + `clinical-ui`*
  - Ubah filter subquery `today_queue_number` ke `status NOT IN ('CANCELLED', 'PAID')` (`src/modules/patients_queue/repo.rs`).
  - Perbarui subjudul pencarian `/patients` agar sesuai jumlah hasil aktual.
  - Pindahkan kartu `Riwayat Kunjungan` ke atas `Biodata Pasien` di `templates/patients/detail.html`.
  - Verify: tambah test kunjungan ulang hari sama di `tests/patients_queue.rs`.
- [x] **B2. Filter `Dibatalkan` & pembeda warna badge di Beranda Antrean (`/`)** — *Owner: `rust-backend` + `clinical-ui`*
  - Tambah `stats_cancelled` di `QueueStats`, pill `Dibatalkan ({{ stats_cancelled }})` di `templates/partials/queue_table.html`, dan selaraskan label kartu atas vs `"Semua"`.
  - Ubah `VisitStatus::Examined.badge_class()` ke `badge-info` (beda dari `Siap Bayar` yang tetap `badge-warning`) di `src/domain.rs`.
- [x] **B3. Seragamkan label wajib/opsional & rapatkan `/vitals/:id` + `/patients/new`** — *Owner: `clinical-ui`*
  - Hapus `(Opsional)` berulang di `templates/vitals/form.html`, ganti 1 petunjuk tegas di atas form, rapatkan ke `form-grid-3` agar `Alergi` + `Simpan` terlihat di `1366x768`.
  - Seragamkan tanda `*` hanya pada 3 field wajib di `templates/patients/new.html` & form inline `templates/patients/index.html`.
- [x] **B4. Rapikan urutan detail obat & istilah Farmasi** — *Owner: `clinical-ui`*
  - Di `templates/pharmacy/detail.html`, naikkan `Daftar Batch Obat` + `Stok Masuk/Opname` ke atas; bungkus `Ubah Master Obat` + `Nonaktifkan` dalam `<details>` di bawah.
  - Seragamkan istilah **`ED` / `Segera ED (≤ 60 hari)`** dan label tab **`Antrean Resep` / `Stok & Master Obat`**.
  - Tambah anchor `"← Kembali ke tabel"` pada panel inline `+ Stok`/`Ubah` di `templates/pharmacy/index.html`.
- [x] **B5. Form surat dinamis, bingkai cetak A5, header resep, & `BB / TB`** — *Owner: `rust-backend` + `clinical-ui`*
  - Kembalikan `"print-a5 print-letter"` di `src/modules/billing_print/letters.rs` + tambah `.print-a5` di `static/css/app.css`.
  - Toggle seksi surat sesuai dropdown `Jenis Surat` di `templates/letters/form.html` & `static/js/htmx.min.js`.
  - Tambah baris header label (`Obat`, `Qty`, `Aturan Pakai`) di atas `#rx-rows` (`templates/emr/detail.html`).
  - Lengkapi format `BB / TB` di `src/modules/emr_rx/handlers.rs` (`{w:.1} kg / - cm`).
- [x] **B6. Riwayat Rekam Medis Lengkap Mode Baca (Dokter & Asisten)** — *Owner: `rust-backend` + `clinical-ui`*
  - Tambah `can_view_emr_history()` di `src/domain.rs` (`Admin`/`Doctor`/`Assistant` = `true`; `Receptionist` = `false`).
  - Tambah route read-only `GET /emr/history/{visit_id}` + template `templates/emr/history_detail.html` (header kunjungan & dokter, tanda vital, SOAP lengkap, tindakan, resep obat, tautan cetak surat/struk, aman untuk data parsial, `0 B` CSS baru).
  - Di `templates/patients/detail.html`: tambah tombol **`Lihat RM`** pada tabel *Riwayat Kunjungan* (khusus `can_view_emr_history()` dan kunjungan yang sudah punya data vital/EMR).
  - Di `templates/emr/detail.html`: muat detail 5 kunjungan terakhir langsung ke dalam lipatan `<details>` di panel kanan (tanpa `hx-trigger="toggle once"`) + link *Buka Layar Penuh* (`target="_blank"`).
  - Di `templates/vitals/form.html`: tambah tombol ringkas **`Riwayat RM`** di banner identitas pasien (tanpa mendorong form ke bawah pada `1366x768`) + tombol *Kembali* sesuai asal halaman.
  - Verify: tambah integration test RBAC (`Admin`/`Doctor`/`Assistant` `200 OK`, `Receptionist` `403 Forbidden`), data lengkap & parsial, serta mode read-only.

## Fase C — Prioritas P2 (Login Sederhana, Unggah `.db`, LAN, Tanggal, & Tablet)

- [x] **C1. Sederhanakan `/login` jadi 1 form standar** — *Owner: `clinical-ui`*
  - Hapus 2 kartu peran kosmetik & teks statis `"Shift Hari Ini"` dari `templates/auth/login.html` dan hapus JS `selectLoginRole` dari `static/js/htmx.min.js`.
- [x] **C2. Fitur Unggah File Backup `.db` dari Flashdisk (`/admin/backup`)** — *Owner: `rust-backend` + `clinical-ui`*
  - Tambah `features = ["multipart"]` pada `axum` di `Cargo.toml`.
  - Tambah route `POST /admin/backup/upload` (RBAC Admin/Dokter, CSRF, batas `50 MB` khusus route ini, streaming temp file, cek header `"SQLite format 3\0"` + `validate_sqlite_backup` 18 tabel + snapshot pengaman `pre-restore-*.db` + staging atomik + rollback temp file saat gagal + audit `DB_RESTORE_UPLOAD_STAGE`).
  - Tambah form unggah `.db` di `templates/reports/backup.html`.
  - Verify: tambah integration test unggah valid, file korup, non-SQLite, & RBAC `403` di `tests/backup.rs`.
- [x] **C3. LAN Onboarding, Sinkronisasi Versi `v1.7`, & Kebijakan Diagnosa Farmasi** — *Owner: `clinical-ui` + `medic-orchestrator`*
  - Tampilkan `http://{{ shell.lan_address }}` + tombol **`Salin`** + petunjuk 1 baris di `templates/auth/settings.html`.
  - Samakan versi ke `v1.7` (`settings.html`, `login.html`) dan bump `?v=6` (`base.html`, `auth_base.html`, `receipt.html`, `print.html`).
  - Catat kebijakan eksplisit di `docs/PRD.md`: `mr.assessment` (diagnosa) tetap ditampilkan kepada `ASSISTANT` di layar Farmasi untuk konseling penyerahan obat.
- [x] **C4. Penyeragaman format tanggal & waktu Indonesia** — *Owner: `rust-backend`*
  - Pakai `format_date_short_id()` / `format_time_wib()` pada profil/riwayat pasien, detail obat/kartu stok, struk kasir, surat medis, dan laporan kunjungan.
- [x] **C5. Perbaikan responsivitas Tablet `768x1024`** — *Owner: `clinical-ui`*
  - Sembunyikan/lipat kolom `No. HP & Alamat` dengan `.col-tablet-hide` di `/patients` agar kolom `AKSI` tidak terpotong di `768px`.
  - Rapikan `.quick-actions` di `@media(max-width:960px)` agar tombol aksi `/` dan `/pharmacy?tab=stok` kompak (tidak menumpuk 3 baris tinggi).

## Fase D — Audit, Uji Browser Ulang, & Gate Penuh

- [x] **D1.** Audit paralel *read-only*: `qa-auditor`, `silent-failure-hunter`, dan `a11y-architect` -> perbaiki seluruh temuan `CRITICAL`/`HIGH` (termasuk RBAC `403` Resepsionis di `/emr/history/{visit_id}`).
- [x] **D2.** Uji `browser` nyata di Desktop (`1366x768`) & Tablet (`768x1024`) untuk seluruh skenario A1–C5 termasuk B6 Riwayat RM (0 console error, 0 request CDN).
- [x] **D3.** Jalankan `.\scripts\check.ps1 -Mode full`, pastikan `PASS`, CSS `<= 25 KB`, JS `<= 20 KB`, dan verifikasi timestamp terbaru `target\release\apps-adm-medic.exe`.
