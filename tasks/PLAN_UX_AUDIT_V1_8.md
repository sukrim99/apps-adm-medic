# Rencana Perbaikan UX & Laporan Operasional (`apps-adm-medic` v1.8)

**Tanggal Audit:** 24 Desember 2026  
**Auditor:** `ux-clinic-analyst` (Read-Only Code, Template & JS Inspection)  
**Verdict:** `NEEDS_UX_IMPROVEMENT`  
**Cakupan:** 4 Persona Klinik (Resepsionis, Asisten Klinik, Dokter, Admin) + Audit Integritas Data Laporan Kunjungan & Pendapatan.

> **Catatan Metodologi:** Audit dilakukan lewat inspeksi langsung template Askama, handler Rust (`src/main.rs`, `src/modules/reports_backup/`), dan runtime klien (`static/js/htmx.min.js`). Verifikasi visual pada viewport nyata (`1366x768` PC & `768x1024` tablet) perlu dijalankan via MCP `chrome-devtools` di Antigravity CLI setelah implementasi selesai.

---

## 1. Kondisi Positif yang Sudah Terverifikasi (Jangan Diubah/Regresi)

- Launcher Windows sudah memakai `windows_subsystem = "windows"` (tanpa jendela terminal di release build), deteksi IP LAN offline (`detect_lan_ipv4_offline`), dan Windows system tray (`src/main.rs`).
- Auto-refresh antrean 15 detik (`static/js/htmx.min.js`) sudah menjaga state filter tab + pencarian (`qs={f, s}`) dan menunda polling saat input sedang fokus.
- Kasir (`templates/billing/pay.html`) sudah memiliki kalkulator kembalian langsung, auto-fill nominal tepat untuk QRIS/Transfer, cetak struk 80mm/58mm/A4, dan fitur koreksi/pembatalan pembayaran (*void*).
- Banner alergi merah di Ruang Dokter (`templates/emr/detail.html`) sudah non-dismissable dan sticky.

---

## 2. Daftar Lengkap Temuan Audit (7 Temuan Terprioritas)

1. **`[IMPACT: HIGH]` [Dokter] `templates/emr/detail.html` — Risiko Hilang Data SOAP & Dropdown Obat Resep Panjang**
   - **Friksi:** Tautan `Buat Surat (Sakit / Sehat / Rujukan)` di kanan atas langsung berpindah halaman tanpa peringatan jika form SOAP/resep sudah diubah tetapi belum disimpan. Selain itu, pemilih obat resep masih memakai `<select name="medicine_id">` mentah yang lambat digulir saat stok mencapai puluhan/ratusan item.
   - **Solusi:** Tambahkan *dirty-form guard* / opsi `Simpan & Buat Surat` pada tautan surat, serta ubah pemilih obat resep menjadi input pencarian `<datalist>` lengkap dengan informasi sisa stok & satuan.
   - **Pemilik:** `clinical-ui`

2. **`[IMPACT: HIGH]` [Asisten Klinik] `templates/pharmacy/index.html` — Tombol Serahkan Obat Tidak Terkunci Saat Stok Kurang & Input Obat Baru 2 Langkah**
   - **Friksi:** Di `pharmacy/index.html` (baris 254), tombol `Serahkan Obat` tetap aktif meski `sel.has_shortage == true` (tidak konsisten dengan `pharmacy/dispense.html` baris 123 yang menonaktifkannya), dan tidak ada tombol pintas `+ Isi Stok` di baris obat yang kurang. Selain itu, form `#new-medicine-panel` belum menerima input stok & batch awal sehingga Asisten harus kerja dua kali.
   - **Solusi:** Kunci (`disabled`) tombol `Serahkan Obat` saat `sel.has_shortage` aktif, pasang tombol pintas `+ Isi Stok` (`data-quick-stock`) tepat di baris obat yang kurang, serta tambahkan bagian opsional *Stok & Batch Awal* di form `Tambah Master Obat Baru`.
   - **Pemilik:** `clinical-ui`, `rust-backend`

3. **`[IMPACT: HIGH]` [Resepsionis / Kasir] `templates/partials/queue_table.html` & `templates/billing/pay.html` — Tidak Ada Jalur Kasir Cepat & Jalan Buntu Tagihan Kosong**
   - **Friksi:** Pasien layanan cepat (mis. cek tensi atau tindakan singkat tanpa resep) tidak punya tombol pintas `Kasir` di tabel antrean sebelum status `DISPENSED`. Sebaliknya, jika halaman `/billing/{visit_id}` dibuka saat `items.is_empty()`, tidak ada tombol untuk menambah biaya layanan sementara tombol `Proses Pembayaran` Rp 0 tetap aktif.
   - **Solusi:** Tambahkan aksi pintas `Kasir` di baris antrean untuk kunjungan layanan cepat, nonaktifkan tombol `Proses Pembayaran` saat daftar item kosong, dan sediakan form ringkas `+ Tambah Biaya Layanan` langsung di kartu rincian tagihan.
   - **Pemilik:** `clinical-ui`, `rust-backend`

4. **`[IMPACT: HIGH]` [Admin / Resepsionis] `src/modules/reports_backup/reports.rs`, `export.rs`, `templates/reports/index.html` — Tidak Ada ID Unik Kunjungan di Laporan & Tidak Sinkron dengan Laporan Pendapatan**
   - **Friksi:** Kueri `load_visits_report` (baris 252–258) hanya mengambil `visit_date`, `queue_number`, `rm_number`, `patient_name`, dan `status`. Karena `No. RM` melekat pada pasien (bukan kunjungan), kunjungan berulang dari pasien yang sama tidak punya satu kolom kode unik transaksi/kunjungan di tabel maupun ekspor CSV/XLSX. Sebaliknya, `load_revenue_report` (baris 311–324) hanya menampilkan `invoice_number` tanpa `ID Kunjungan`, `No. RM`, atau `Nama Pasien` sehingga sulit direkonsiliasi 1-ke-1 di Excel.
   - **Solusi:** Tarik `v.id` (diformat mis. `VIS-000123`), jam daftar (`substr(v.created_at, 12, 5)`), dan `invoices.invoice_number` (via `LEFT JOIN invoices`) ke Laporan Kunjungan (HTML + CSV + XLSX). Tambahkan pula `ID Kunjungan`, `No. RM`, dan `Nama Pasien` di Laporan Pendapatan Kasir (HTML + CSV + XLSX).
   - **Pemilik:** `rust-backend`, `clinical-ui`

5. **`[IMPACT: MEDIUM]` [Asisten Klinik] `templates/vitals/form.html` — Urutan Field Inti/Opsional Tercampur & Duplikasi Kotak Catatan**
   - **Friksi:** Field yang sering diisi (seperti Berat Badan) berada di bawah 3 field opsional dalam grid yang sama. Selain itu, terdapat dua textarea yang maknanya tumpang tindih (`Keluhan Singkat & Catatan Awal` dan `Catatan Tambahan Asisten`).
   - **Solusi:** Kelompokkan field inti di bagian atas (**Tekanan Darah**, **Berat Badan**, **Keluhan Singkat**), pisahkan 5 parameter opsional ke blok terpisah yang ringkas/dapat dilipat, dan satukan dua kotak catatan menjadi satu bidang yang tegas.
   - **Pemilik:** `clinical-ui`

6. **`[IMPACT: MEDIUM]` [Admin / Pengguna Awam] `templates/auth/login.html` & `templates/layouts/base.html` — Pilihan Peran Login Kosmetik & Panduan Multi-PC LAN Kurang Jelas**
   - **Friksi:** Dua kartu peran (`Admin / Dokter` dan `Asisten / Resepsionis`) di `login.html` tidak dikirim ke backend (hanya mengubah placeholder & label tombol), sehingga membingungkan pengguna awam dan menambah 1 klik mubazir. Sementara alamat LAN di footer sidebar (`base.html` baris 112–113) belum bisa disalin sekali klik dan belum menjelaskan agar PC kedua cukup membuka browser (bukan menjalankan `.exe` terpisah).
   - **Solusi:** Hapus kartu peran kosmetik di `login.html` agar fokus langsung ke *Nama Pengguna* + *Kata Sandi*. Jadikan badge `LAN Aktif` / blok alamat LAN di sidebar bisa diklik untuk menampilkan tombol `Salin Alamat` + panduan singkat 1 baris koneksi perangkat kedua.
   - **Pemilik:** `clinical-ui`

7. **`[IMPACT: MEDIUM]` [Resepsionis] `templates/patients/index.html` vs `templates/patients/new.html` — Form Pasien Baru Ganda & Field Tidak Sinkron**
   - **Friksi:** Panel inline di `patients/index.html` memiliki `Keluhan Awal` tanpa `Golongan Darah`, sedangkan halaman `patients/new.html` memiliki `Golongan Darah` tanpa `Keluhan Awal`.
   - **Solusi:** Samakan skema field standar di kedua form (atau arahkan seluruh pendaftaran baru ke satu panel inline yang lengkap dengan `Golongan Darah` sebagai field opsional ringkas).
   - **Pemilik:** `clinical-ui`

---

## 3. Rencana Eksekusi Bertahap (Slice Plan)

Eksekusi mengikuti **Strict Hub-and-Spoke Specialist Pipeline** (`medic-orchestrator.md`):

### Fase 1 — Quick Wins (Dampak Instan, Risiko Rendah)
- [ ] **1.1 Pengaman Stok Kurang Farmasi** (`clinical-ui`)
  - File: `templates/pharmacy/index.html`
  - Tambahkan kondisi `disabled` pada tombol `Serahkan Obat` saat `sel.has_shortage` aktif, dan pasang tombol pintas `+ Isi Stok` (`data-quick-stock="{{ item.medicine_id }}"`) di baris obat yang kurang.
- [ ] **1.2 Dirty-Form Guard di Ruang Dokter** (`clinical-ui`)
  - File: `templates/emr/detail.html`, `static/js/htmx.min.js`
  - Tandai form EMR sebagai kotor saat ada input di SOAP/resep/tindakan, lalu munculkan konfirmasi jika Dokter mengklik tautan `Buat Surat` sebelum menyimpan.
- [ ] **1.3 Tombol Salin Alamat LAN & Panduan Multi-PC** (`clinical-ui`)
  - File: `templates/layouts/base.html`, `static/js/htmx.min.js`
  - Tambahkan tombol `Salin` di samping `shell.lan_address` beserta keterangan ringkas: *"Buka alamat ini di browser PC/HP lain pada WiFi yang sama (jangan jalankan .exe di 2 PC)"*.

### Fase 2 — Integritas & Rekonsiliasi Laporan (ID Unik Kunjungan & Struk)
- [ ] **2.1 Backend Kueri Laporan Kunjungan & Pendapatan** (`rust-backend`, review oleh `database-reviewer`)
  - File: `src/modules/reports_backup/reports.rs`
  - `load_visits_report`: tambahkan `v.id` (format tampilan `VIS-{:06}`), `substr(v.created_at, 12, 5)` sebagai jam daftar, dan `LEFT JOIN invoices i ON i.visit_id = v.id AND i.status = 'PAID'` untuk mengambil `i.invoice_number` (fallback `"-"`).
  - `load_revenue_report`: `INNER JOIN visits v ON v.id = i.visit_id INNER JOIN patients p ON p.id = v.patient_id` untuk menyertakan `visit_id` (`VIS-{:06}`), `p.rm_number`, dan `p.full_name`.
- [ ] **2.2 Template HTML & Ekspor CSV/Excel** (`clinical-ui`, `rust-backend`)
  - File: `templates/reports/index.html`, `src/modules/reports_backup/export.rs`
  - Tampilkan kolom `ID Kunjungan`, `Jam`, dan `No. Struk` di tabel Laporan Kunjungan; tampilkan `ID Kunjungan`, `No. RM`, dan `Nama Pasien` di tabel Laporan Pendapatan Kasir.
  - Pastikan ekspor `.csv` (tetap lewat `csv_safe_cell`) dan `.xlsx` memuat kolom baru yang identik agar siap di-`VLOOKUP` / rekonsiliasi.
- [ ] **2.3 Pengujian Regresi Laporan** (`e2e-runner`)
  - File: `tests/reports.rs`
  - Tambah uji kasus 1 pasien dengan 2 kunjungan berbeda (termasuk 2 kunjungan di hari yang sama) untuk memastikan setiap baris memiliki `ID Kunjungan` unik dan sinkron dengan `No. Struk` di Laporan Pendapatan serta file ekspor CSV/XLSX.

### Fase 3 — Perbaikan Friksi Alur Klinis Utama (`IMPACT: HIGH`)
- [ ] **3.1 Pemilih Obat Resep Berbasis Pencarian** (`clinical-ui`, `rust-backend`)
  - File: `templates/emr/detail.html`, `templates/emr/partials/rx_row.html` (atau partial baris resep terkait), `static/js/htmx.min.js`
  - Ganti `<select>` panjang dengan input pencarian `<datalist>` obat aktif + petunjuk sisa stok & satuan, tetap mengirimkan `medicine_id` valid ke backend.
- [ ] **3.2 Input Stok & Batch Awal Saat Tambah Master Obat Baru** (`rust-backend`, `clinical-ui`)
  - File: `templates/pharmacy/index.html`, modul `src/modules/pharmacy/`
  - Tambah field opsional (*No. Batch Awal*, *Qty Awal*, *Tanggal Kedaluwarsa*) di `#new-medicine-panel`; jika diisi, simpan master obat + batch pertama dalam satu transaksi SQLite atomik.
- [ ] **3.3 Alur Kasir Cepat & Tambah Biaya Layanan di Kasir** (`rust-backend`, `clinical-ui`)
  - File: `templates/partials/queue_table.html`, `templates/billing/pay.html`, modul `src/modules/billing/`
  - Tambah pintasan sekunder `Kasir` untuk kunjungan layanan cepat; kunci tombol `Proses Pembayaran` jika `items.is_empty()`; sediakan form ringkas `+ Tambah Biaya Layanan` di `/billing/{visit_id}` (dengan validasi RBAC & Rupiah `INTEGER`).

### Fase 4 — Penyederhanaan Form & Pengalaman Staf (`IMPACT: MEDIUM`)
- [ ] **4.1 Pengelompokan Form Tanda Vital** (`clinical-ui`)
  - File: `templates/vitals/form.html`
  - Naikkan field inti (*Tekanan Darah*, *Berat Badan*, *Keluhan*) ke blok utama, pindahkan 5 parameter opsional ke blok terpisah, dan gabungkan 2 textarea catatan menjadi satu.
- [ ] **4.2 Penyederhanaan Halaman Login** (`clinical-ui`)
  - File: `templates/auth/login.html`, `static/js/htmx.min.js`
  - Hapus kartu pemilih peran kosmetik (`data-login-role`) beserta kode JS-nya (sekaligus menghemat budget ukuran JS).
- [ ] **4.3 Sinkronisasi Form Pasien Baru** (`clinical-ui`)
  - File: `templates/patients/index.html`, `templates/patients/new.html`
  - Samakan field antara panel inline dan halaman terpisah (`Golongan Darah` opsional + `Keluhan Awal`).

---

## 4. Gate Verifikasi & Kriteria Selesai (`CONSTRAINTS.md`)

Sebelum dinyatakan selesai (`qa-auditor`):
- [ ] `cargo test` hijau seluruhnya (termasuk tes baru di `tests/reports.rs` untuk pasien dengan kunjungan berulang).
- [ ] `cargo clippy --all-targets -- -D warnings` bersih tanpa warning.
- [ ] Budget aset terjaga: `static/css/app.css` <= 25 KB, `static/js/htmx.min.js` <= 20 KB, dan 100% offline (zero URL eksternal/CDN).
- [ ] Invarian klinis tetap utuh: `medical_records` append-only, banner alergi non-dismissable, RBAC `403` terjaga, nominal Rupiah `INTEGER`, dan sanitasi CSV injection (`csv_safe_cell`) aktif untuk seluruh kolom baru.
- [ ] Audit aksesibilitas (`a11y-architect`) & pengecekan visual viewport `1366x768` dan `768x1024` via `chrome-devtools` MCP di Antigravity CLI.
