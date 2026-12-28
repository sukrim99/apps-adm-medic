# Todo Eksekusi — Patch `v1.9` (`03_problem-patch`, `05_problem_patch`, Stitch UI-UX, & `04_problem_and_patch`)

> Mengacu pada [PLAN_PATCH_V1_9_STITCH_AND_HARDENING.md](file:///D:/CODE-REPO/apps-adm-medic/docs/PLAN_PATCH_V1_9_STITCH_AND_HARDENING.md) dan peta desain [catatan_perubahan_ui_ux_stich_26_des_2026.md](file:///D:/CODE-REPO/apps-adm-medic/docs/catatan_perubahan_ui_ux_stich_26_des_2026.md).
> **Aturan Gate:** Jalankan `.\scripts\check.ps1 -Mode task` setelah setiap fase selesai, dan `.\scripts\check.ps1 -Mode full` sebelum rilis akhir.
> **Aturan Desain Stitch (WAJIB):** Baca dulu `docs/catatan_perubahan_ui_ux_stich_26_des_2026.md` untuk langsung mengetahui daftar perubahan & layar terdampak secara efektif, lalu **cek langsung layar spesifik tersebut di Stitch (`3288076523331388581`) via Stitch MCP** sebelum mengedit kode/CSS agar detail visualnya akurat.
> **Pengujian Browser:** Ikuti `.agents/rules/browser-testing-policy.md` (`/browser` untuk visual/persona/alur E2E; `chrome-devtools` untuk audit teknis A11y/Network/Console/Print).

---

## Persiapan Branch

- [x] **P0. Buat branch kerja baru dari `v1.7`** — *Owner: `medic-orchestrator`*
  - Pastikan working tree bersih, buat tag/backup titik aman `v1.7`, lalu buat branch kerja `v1.9`.

---

## Fase 1 — Perbaikan Lapangan Kritis (`03_problem-patch.md` & `05_problem_patch.md`)

- [x] **1.1 Kop surat medis rata kiri (*left-aligned*)** — *Owner: `clinical-ui`*
  - Files: `templates/letters/print.html`, `static/css/print.css` (dan `static/css/app.css` bila perlu)
  - Ubah tata letak kop surat dari rata tengah menjadi rata kiri (logo + nama klinik/dokter/SIP/alamat sejajar rapi).
  - Verify: cek visual pratinjau A4/A5 via `/browser` + `@media print` via `chrome-devtools`.

- [x] **1.2 Sembunyikan tombol `Cek Tensi & Vital` setelah pemeriksaan vital selesai** — *Owner: `clinical-ui` (+ `rust-backend` bila perlu field status)*
  - Files: `templates/partials/queue_table.html` (cek juga `src/modules/patients_queue/` bila ada tombol serupa)
  - Pastikan tombol `Cek Tensi & Vital` hanya muncul saat status kunjungan masih `REGISTERED` dan otomatis hilang begitu status `VITALS_DONE` ke atas.
  - Verify: `cargo test --test patients_queue` + cek visual antrean via `/browser`.

- [x] **1.3 Stok minimum obat (`min_stock`) hanya peringatan, tidak memblokir serah terima** — *Owner: `rust-backend` + `clinical-ui`*
  - Files: `src/modules/pharmacy_stock/dispense.rs`, `src/modules/pharmacy_stock/handlers.rs`, `templates/pharmacy/index.html`, `templates/pharmacy/dispense.html`, `tests/fefo_dispense.rs`
  - Pastikan tombol & handler `Serahkan Obat` tetap berjalan normal selama stok aktif `>= qty` resep, walaupun stok menyentuh/di bawah `min_stock`.
  - Turunkan default `min_stock` pada form obat baru agar realistis dan tampilkan badge kuning peringatan stok menipis (non-blocking).
  - Verify: tambah/update test di `tests/fefo_dispense.rs` untuk kasus `qty <= active_stock <= min_stock` (wajib berhasil `DISPENSED`).

- [x] **1.4 Perbaiki deteksi IP LAN & konektivitas browser HP** — *Owner: `desktop-launcher` + `lan-release` + `clinical-ui`*
  - Files: `src/launcher/mod.rs`, `templates/auth/settings.html`, `scripts/setup-lan-firewall.ps1`, `README.md`
  - Filter adapter virtual (WSL, Hyper-V, VirtualBox, VMware, VPN, Loopback) di `pick_private_ipv4()` dan prioritaskan adapter fisik `Wi-Fi` / `Ethernet`.
  - Tampilkan alamat IP LAN utama (dan kandidat IP lain bila ada > 1 adapter aktif) di `Informasi Server & Mode Koneksi`.
  - Buat skrip 1-klik `scripts/setup-lan-firewall.ps1` untuk membuka inbound TCP port `8080` pada profil jaringan *Private*.
  - Verify: unit test `pick_private_ipv4` dengan simulasi adapter virtual + uji koneksi nyata dari browser HP di WiFi yang sama.

- [x] **1.5 Dokter dapat mengisi/mengedit tanda vital langsung di Ruang Dokter (`/emr/{visit_id}`)** *(`05_problem_patch.md`)* — *Owner: `rust-backend` + `clinical-ui`*
  - Files: `templates/emr/detail.html`, `src/modules/emr_rx/handlers.rs`, `src/modules/emr_rx/repo.rs`, `tests/emr_rx.rs`
  - Sediakan input tanda vital (TD, suhu, nadi, napas, BB, TB, SpO2, catatan) yang bisa diisi/dikoreksi langsung oleh dokter di Ruang Dokter dan tersimpan ke `vitals` tanpa menghilangkan ketikan SOAP.
  - Verify: tambah test simpan/update vital dari Ruang Dokter di `tests/emr_rx.rs`.

- [x] **1.6 Samakan otoritas & informasi `Laporan` Asisten dengan Dokter** *(`05_problem_patch.md`)* — *Owner: `rust-backend`*
  - Files: `src/domain.rs`, `src/modules/reports_backup/reports.rs`, `docs/PRD.md`, `tests/auth_rbac.rs`, `tests/reports.rs`
  - Ubah `can_view_visits_report()` dan `can_view_revenue_report()` di `src/domain.rs` agar `Role::Assistant => true` sehingga Asisten melihat seluruh tab Laporan (Kunjungan, Pendapatan, Stok, Rekap Harian) & ekspor CSV/Excel sama seperti Dokter.
  - Verify: perbarui test RBAC Asisten pada laporan di `tests/auth_rbac.rs` dan `tests/reports.rs`.

- [x] **1.7 Ganti input & tampilan Tanggal Lahir menjadi Umur (`tahun`)** *(`05_problem_patch.md`)* — *Owner: `rust-backend` + `clinical-ui`*
  - Files: `templates/patients/index.html`, `templates/patients/new.html`, `templates/patients/detail.html`, `templates/letters/print.html`, `src/modules/patients_queue/handlers.rs`, `src/modules/patients_queue/repo.rs`, `tests/patients_queue.rs`
  - Ganti input `Tanggal Lahir` menjadi `Umur (Tahun)` (`0–150`), konversi otomatis ke estimasi `birth_date` (`YYYY-01-01`) saat simpan agar **0 migrasi DB baru** dan kompatibel mundur, serta tampilkan `Umur` di profil pasien & surat medis.
  - Verify: tambah/update test pendaftaran & edit umur pasien di `tests/patients_queue.rs`.

- [x] **1.8 Format mata uang Rupiah pada input `Uang Diterima` di Kasir (`/billing/{visit_id}`)** *(`05_problem_patch.md`)* — *Owner: `clinical-ui` + `rust-backend`*
  - Files: `templates/billing/pay.html`, `static/js/htmx.min.js`, `src/modules/billing_print/handlers.rs`, `tests/billing_print.rs`
  - Format otomatis pemisah ribuan (`50.000`, `150.000`) saat mengetik di `Uang Diterima (Rp)` dengan `inputmode="numeric"`, jaga kalkulasi kembalian real-time, dan bersihkan titik/spasi saat parsing nominal di backend.
  - Verify: tambah test submit nominal berformat ribuan (mis. `"100.000"`) di `tests/billing_print.rs` + cek input live via `/browser`.

- [x] **1.9 Hapus pasien batal mendadak dari tabel antrean di Beranda (`/`)** *(`05_problem_patch.md`)* — *Owner: `rust-backend` + `clinical-ui`*
  - Files: `src/modules/patients_queue/mod.rs`, `src/modules/patients_queue/handlers.rs`, `src/modules/patients_queue/repo.rs`, `src/web/dashboard.rs`, `templates/partials/queue_table.html`, `tests/patients_queue.rs`
  - Tambah aksi `Hapus` (dengan `data-confirm` + CSRF) pada baris antrean batal di Beranda (`/`), dengan guardrail ketat: hanya hapus permanen kunjungan berstatus `CANCELLED`/`REGISTERED` yang belum punya `medical_records`, `prescriptions`, maupun `payments`, serta catat `audit_logs` tanpa PHI.
  - Verify: tambah test hapus kunjungan batal kosong (berhasil) & tolak hapus kunjungan yang sudah punya EMR/pembayaran (`tests/patients_queue.rs`).

- [x] **Gate Fase 1:** Jalankan `.\scripts\check.ps1 -Mode task` -> wajib `PASS`.

---

## Fase 2 — Penerapan Perubahan Desain UI-UX dari Stitch (`Project ID: 3288076523331388581`)

> **NOTE WAJIB AGEN (Efektif & Akurat):**  
> 1. **Baca peta perubahan dulu:** Gunakan [docs/catatan_perubahan_ui_ux_stich_26_des_2026.md](file:///D:/CODE-REPO/apps-adm-medic/docs/catatan_perubahan_ui_ux_stich_26_des_2026.md) untuk langsung tahu layar & fitur mana saja yang berubah/ditambah (tanpa perlu memindai seluruh canvas Stitch dari nol).  
> 2. **Cek langsung ke Stitch MCP:** Buka layar & komponen spesifik yang tercantum di catatan tersebut langsung di **Stitch (`Project ID: 3288076523331388581`)** agar detail visual, spasi, dan tokennya 100% jelas sebelum diterapkan ke `templates/**` dan `static/css/**`.  
> 3. **Tetap 100% Produksi Offline:** Ganti simulasi `localStorage`/CDN prototipe Stitch dengan data backend Rust/SQLite + Askama + HTMX + `app.css` lokal.

- [x] **2.1 Petakan target dari `catatan_perubahan_ui_ux_stich_26_des_2026.md` & inspeksi layar terkait di Stitch MCP** — *Owner: `clinical-ui` + `a11y-architect`*
  - Baca `docs/catatan_perubahan_ui_ux_stich_26_des_2026.md`, lalu tarik hanya layar & komponen yang berubah di Stitch MCP (`3288076523331388581`) untuk verifikasi visual.

- [x] **2.2 Pemadatan CSS agar aman di bawah budget `<= 25 KB`** — *Owner: `clinical-ui`*
  - Files: `static/css/app.css`, `static/css/print.css`
  - Audit & hapus rule mati/duplikat (budget saat ini `24,710 B / 25,600 B`, sisa hanya `890 B`) sehingga penambahan gaya Stitch tetap `<= 25 KB` dan `0` CDN.

- [x] **2.3 Terapkan perubahan UI-UX & alur per modul sesuai catatan Stitch 26 Des 2026** — *Owner: `clinical-ui` + `rust-backend`*
  - Files: `templates/layouts/base.html`, `templates/emr/`, `templates/pharmacy/`, `templates/billing/`, `templates/reports/`, `static/css/app.css`, `static/js/htmx.min.js`, serta handler terkait di `src/modules/`.
  - **Ruang Dokter:** Tindakan/jasa medis fleksibel (preset opsional + input bebas + tarif editable + subtotal otomatis), posisi **Riwayat Kunjungan** di atas pada Tablet Portrait + tombol pintas `Riwayat (N)`.
  - **Farmasi:** Daftar **Antrean Resep** interaktif (klik pindah cepat + auto-pindah ke resep berikutnya setelah `Serahkan Obat`).
  - **Kasir:** Chip **Antrean Menunggu Bayar** + auto-pindah setelah `Bayar & Selesai`, modal **Riwayat Transaksi Selesai** (`Riwayat (N)`) di Tablet Portrait, dan validasi uang tunai kurang (`CASH`).
  - **Laporan:** Bagian **Detail Transaksi** + pencarian invoice/pasien + modal rincian item (`#tx-detail-modal`) + tombol **Ekspor Excel** (Desktop & Tablet Portrait).
  - **Global:** Penyelarasan token/komponen Stitch, drawer `#app-sidebar` Tablet Portrait, target sentuh `44px`/`48px`, dan bump cache-buster (`?v=8`).
  - Verify: cek visual seluruh layar terdampak via **`/browser`** (`clinical-ui`) & audit WCAG 2.2 AA via **`chrome-devtools`** (`a11y-architect`).

- [x] **Gate Fase 2:** Jalankan `.\scripts\check.ps1 -Mode task` -> pastikan CSS `<= 25 KB`, JS `<= 20 KB`, `0` CDN, `PASS`.

---

## Fase 3 — Penguatan Operasional & Skalabilitas Jangka Panjang (`04_problem_and_patch.md`)

- [x] **3.1 Resolve seluruh path relatif terhadap folder lokasi `.exe`** — *Owner: `desktop-launcher` + `rust-backend`*
  - Files: `src/config.rs`, `src/main.rs`, `templates/auth/settings.html`
  - Resolusi `data/clinic.db`, `backups/`, `logs/`, dan `config.toml` relatif ke `std::env::current_exe()?.parent()` agar shortcut/Startup Windows tidak pernah membuat DB kosong baru.
  - Tampilkan path absolut database aktif di halaman `Informasi Server & Mode Koneksi`.
  - Verify: unit test resolusi path + uji jalankan binary dari direktori kerja berbeda (`C:\Temp`).

- [x] **3.2 Rotasi file log harian & auto-cleanup tabel `sessions`** — *Owner: `rust-backend` + `desktop-launcher`*
  - Files: `src/main.rs`, `src/modules/core_auth/repo.rs`, `src/modules/reports_backup/backup.rs`
  - Terapkan file log harian `logs/apps-adm-medic-YYYY-MM-DD.log` dengan retensi otomatis 14–30 file terbaru.
  - Jalankan `DELETE FROM sessions WHERE expires_at < ?1;` saat startup dan di dalam task latar harian.
  - Verify: tambah test pembersihan sesi kedaluwarsa di `tests/auth_rbac.rs`.

- [x] **3.3 Naikkan batas upload restore (`250 MB`) & tambah opsi `secondary_backup_dir`** — *Owner: `rust-backend` + `lan-release`*
  - Files: `src/modules/reports_backup/backup.rs`, `src/config.rs`, `tests/backup.rs`
  - Naikkan `MAX_UPLOAD_BYTES` ke `250 MB` (tetap streaming ke disk), dan dukung `secondary_backup_dir` opsional di `config.toml` untuk salinan otomatis ke flashdisk/drive eksternal saat terpasang.
  - Verify: `cargo test --test backup`.

- [x] **3.4 Tab/Filter antrean menggantung lintas hari (`Belum Selesai`)** — *Owner: `rust-backend` + `clinical-ui`*
  - Files: `src/modules/patients_queue/repo.rs`, `src/modules/patients_queue/handlers.rs`, `templates/partials/queue_table.html`
  - Tampilkan tab/filter opsional untuk kunjungan hari sebelumnya yang statusnya belum `PAID`/`CANCELLED` agar pasien lintas tengah malam tidak hilang.
  - Verify: tambah test kunjungan lintas tanggal di `tests/patients_queue.rs`.

- [x] **3.5 Indeks pencarian pasien SQLite FTS5** *(Human Approval Gate — Migrasi Baru)* — *Owner: `database-reviewer` + `rust-backend`*
  - Files: `migrations/0002_patients_fts5.sql`, `src/modules/patients_queue/repo.rs`, `tests/patients_queue.rs`
  - Buat tabel virtual `patients_fts` + trigger `INSERT/UPDATE/DELETE` otomatis, lalu arahkan pencarian pasien ke FTS5 agar tetap `< 50 ms` di puluhan ribu data.
  - Verify: `cargo test --test db_init` & `cargo test --test patients_queue`.

- [x] **Gate Fase 3:** Jalankan `.\scripts\check.ps1 -Mode task` -> wajib `PASS`.

---

## Fase 4 — Edge Case Klinis, Recovery, & Keamanan PC Bersama (`04_problem_and_patch.md`)

- [x] **4.1 Deteksi duplikat pasien & fitur Admin *Merge RM*** — *Owner: `rust-backend` + `clinical-ui`*
  - Peringatan non-blocking saat daftar pasien baru dengan nama mirip + tanggal lahir sama atau nomor HP sama.
  - Endpoint & UI khusus Admin untuk menggabungkan 2 RM secara atomik (`visits`, `medical_records`, `allergies`, `audit_logs`).

- [x] **4.2 Retur obat (`RETURN_IN`) terhubung ke batch asal saat `VOID` invoice** — *Owner: `database-reviewer` + `rust-backend` + `clinical-ui`*
  - Tambahkan opsi pengembalian stok ke `batch_id` asal saat `VOID` invoice yang resepnya sudah `DISPENSED` (atomik `BEGIN IMMEDIATE`, tercatat di `stock_movements` via `ADJUSTMENT_IN` + `reference_type = 'invoice_void_return'`, nol migrasi DB baru).

- [x] **4.3 CLI `--reset-admin-password`, `timezone_offset_hours`, & opsi sesi singkat PC bersama** — *Owner: `rust-backend` + `desktop-launcher` + `clinical-ui`*
  - Flag CLI lokal `--reset-admin-password` (khusus dijalankan langsung di PC server).
  - Konfigurasi `timezone_offset_hours` di `config.toml` (default `7` / WIB).
  - Tambah opsi *idle timeout* atau centang *"Perangkat bersama (keluar otomatis 1 jam)"* di `/login`.

- [x] **Gate Fase 4:** Jalankan `.\scripts\check.ps1 -Mode task` -> wajib `PASS`.

---

## Fase 5 — Audit Paralel, Browser QA, & Rilis Single `.exe` (`v1.9`)

- [x] **5.1 Audit kode & keselamatan paralel** — *Owner: `qa-auditor` + `silent-failure-hunter`*
  - Cek PHI, RBAC `403`, transaksi atomik, `CONSTRAINTS.md`, dan `/ponytail-review`.

- [x] **5.2 Browser QA Hibrida (`.agents/rules/browser-testing-policy.md`)** — *Owner: `ux-clinic-analyst` + `e2e-runner` + `a11y-architect`*
  - `ux-clinic-analyst` via **`/browser`**: simulasi 4 persona di `1366x768` & `768x1024` + `recording.webm`.
  - `e2e-runner` via **`/browser`** (alur 5 tahap) + **`chrome-devtools`** (`--isolated`: 0 CDN, cookie `HttpOnly`/`SameSite=Lax`, `403`, console error, `@media print` kop rata kiri).
  - `a11y-architect` via **`chrome-devtools`**: verifikasi akhir WCAG 2.2 AA setelah integrasi Stitch.

- [x] **5.3 Gate penuh, build `.exe` rilis, & dokumentasi SOP** — *Owner: `lan-release` + `medic-orchestrator`*
  - Jalankan `.\scripts\check.ps1 -Mode full` -> wajib `PASS`.
  - Verifikasi `target\release\apps-adm-medic.exe`, lengkapi panduan SOP LAN (IP statis, pisah WiFi tamu, backup flashdisk, UPS) di `README.md`, dan perbarui ringkasan `tasks/todo.md`.
