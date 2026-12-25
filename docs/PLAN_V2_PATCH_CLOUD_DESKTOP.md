# Rencana Kerja V2: Perbaikan Klinis, Farmasi, Tampilan Login Stitch, Aplikasi Desktop, & Sinkronisasi Online

- **Proyek:** `apps-adm-medic` (Aplikasi Administrasi Klinik Praktik Mandiri Dokter Umum)
- **Tanggal:** 23 Desember 2026
- **Status:** Siap Disetujui untuk Eksekusi (belum ada kode atau database yang diubah)
- **Sumber:** `02_PROBLEM_PATCH.md`, hasil diskusi `/grill-me`, dan Stitch Project ID `3288076523331388581` (*App Adm Medic*)

Dokumen ini merangkum 5 masalah yang perlu diselesaikan beserta keputusan desain yang sudah disepakati, urutan pengerjaan yang aman, serta cara memastikan setiap bagian benar-benar beres sebelum dipakai di klinik.

---

## 1. Ringkasan Tujuan & 5 Masalah yang Diselesaikan

| No | Masalah di Catatan Awal | Solusi Final yang Disepakati |
| --- | --- | --- |
| 1 | Beberapa kolom pemeriksaan awal terasa memaksa diisi semua | **5 kolom dijadikan opsional** dengan tanda `(Opsional)` yang jelas. Simpan data tetap boleh selama minimal 1 informasi pemeriksaan terisi. |
| 2 | Asisten/Admin belum leluasa mengelola stok dan data obat | **Kendali penuh Farmasi & Stok** untuk **Admin, Dokter, dan Asisten**, termasuk ubah data obat, nonaktifkan obat, dan tambah stok cepat langsung dari daftar obat. |
| 3 | Halaman login & pengaturan belum selaras dengan desain Stitch terbaru, serta pembagian akses belum sesuai kebutuhan praktik | Terapkan desain **Login** & **Pengaturan/Backup** dari Stitch, dan perbarui **aturan hak akses 4 peran** agar Admin dan Dokter punya akses penuh. |
| 4 | Membuka file `.exe` masih memunculkan layar hitam terminal | Kemas aplikasi sebagai **jendela desktop Windows mandiri**: klik dua kali `.exe` langsung tampil antarmuka aplikasi, tutup jendela langsung keluar bersih. |
| 5 | Jika dibuka di dua laptop berbeda, data berisiko terpisah dan tidak saling terhubung | Hubungkan semua perangkat ke **1 database pusat online (Supabase)** secara real-time, dengan **Mode Lokal (SQLite)** sebagai cadangan darurat jika internet padam. |

---

## 2. Keputusan Desain Final (Hasil Diskusi)

### Poin 1 — Pemeriksaan Awal (Tanda Vital) Fleksibel

- Lima parameter berikut **tidak wajib diisi** dan diberi penanda visual `(Opsional)` yang mudah terlihat pada formulir:
  1. **Denyut Nadi**
  2. **Suhu Tubuh**
  3. **Laju Pernapasan**
  4. **Tinggi Badan**
  5. **Saturasi Oksigen (SpO2)**
- **Aturan simpan baru:** Seluruh kolom angka tanda vital boleh dikosongkan selama **minimal 1 informasi pemeriksaan terisi**, yaitu:
  - salah satu angka tanda vital, **atau**
  - keluhan utama (`chief_complaint`), **atau**
  - catatan pemeriksaan (`notes`).
- Bila semuanya kosong, aplikasi tetap menolak simpan dengan pesan bahasa Indonesia yang ramah agar tidak ada catatan pemeriksaan kosong yang tersimpan tanpa sengaja.

### Poin 2 — Kendali Penuh Farmasi & Stok Obat

- Hak kelola penuh diberikan kepada **Admin, Dokter, dan Asisten** (tidak lagi dibatasi ke Admin saja).
- Fitur yang tersedia langsung di halaman **Farmasi & Stok** (`/pharmacy`):
  - Tambah master obat baru *(sudah ada)*.
  - **Ubah/edit master obat** *(baru)*: nama obat, satuan, kategori, harga jual, dan batas stok minimum.
  - **Nonaktifkan/arsip obat** *(baru)*: obat tidak dihapus permanen (`is_active = 0`), sehingga riwayat resep dan transaksi lama tetap utuh dan aman.
  - **Tombol/modal cepat "Tambah Stok Masuk"** *(baru)* langsung dari daftar obat, tanpa harus membuka halaman detail obat satu per satu.
  - Opname / penyesuaian stok rusak atau kedaluwarsa *(sudah ada)*.
  - Penyerahan obat berurutan sesuai tanggal kedaluwarsa terdekat / FEFO *(sudah ada)*.

### Poin 3 — Desain Login & Pengaturan dari Stitch + Hak Akses 4 Peran Baru

#### A. Halaman Masuk (`screens/login/Login.html` dari Stitch)
- **Bar atas:** logo `adm-medic`, nama klinik, indikator status koneksi, dan informasi alamat server.
- **Kartu login terpusat** berjudul `"Masuk ke Sistem Klinik"`:
  - **2 kartu pilihan kelompok peran:** **Admin / Dokter** dan **Asisten / Resepsionis**.
  - Kolom nama pengguna dengan ikon.
  - Kolom kata sandi dengan ikon, **tombol lihat/sembunyikan sandi**, dan keterangan durasi shift.
  - Pilihan centang: `"Tetap masuk di perangkat ini selama shift hari ini"`.
  - Tombol utama yang menyesuaikan pilihan peran: `"Masuk sebagai ..."`.
- **Bagian bawah (footer):** `"Lupa kata sandi? Hubungi Admin Klinik."` beserta versi aplikasi.

#### B. Halaman Pengaturan & Backup (`screens/pengaturan-backup/PengaturanBackup.html` dari Stitch)
- Selaraskan tampilan **Pengaturan Klinik**, **Kelola Staf**, dan **Backup Data** agar seragam dengan desain Stitch.
- Tambahkan bagian pengaturan **Mode Koneksi** (Online Supabase / Cadangan Lokal SQLite) beserta indikator status koneksi saat ini.

#### C. Matriks Hak Akses 4 Peran Baru
Sistem tetap menyimpan **4 peran berbeda di database** (`ADMIN`, `DOCTOR`, `ASSISTANT`, `RECEPTIONIST`), lalu dikelompokkan menjadi 2 kartu pada layar login. Seluruh aturan **tetap dicek ketat di server**, bukan sekadar menyembunyikan tombol:

| Modul / Fitur | Admin | Dokter | Asisten | Resepsionis |
| --- | :---: | :---: | :---: | :---: |
| Beranda & Papan Antrean | Ya | Ya | Ya | Ya |
| Pasien & Pendaftaran | Ya | Ya | Ya | Ya |
| Pemeriksaan Awal (Tanda Vital) | Ya | Ya | Ya | Tidak (`403`) |
| Ruang Dokter (EMR & Surat Medis) | **Ya** | **Ya** | Tidak (`403`) | Tidak (`403`) |
| Farmasi & Stok (Kendali Penuh) | **Ya** | **Ya** | **Ya** | Tidak (`403`) |
| Kasir & Pembayaran | Ya | Ya | Ya | Ya |
| Laporan Lengkap | Ya | Ya | Terbatas (stok) | Terbatas (kunjungan & pendapatan) |
| Kelola Staf | **Ya** | **Ya** | Tidak (`403`) | Tidak (`403`) |
| Pengaturan Klinik | **Ya** | **Ya** | Tidak (`403`) | Tidak (`403`) |
| Backup Data | **Ya** | **Ya** | Tidak (`403`) | Tidak (`403`) |

> Catatan: Beberapa aturan peran V1 sebelumnya (misalnya Admin dilarang masuk Ruang Dokter, atau Dokter dilarang mengelola Staf/Pengaturan/Backup) sengaja diubah sesuai kebutuhan praktik klinik di atas.

### Poin 4 — Peluncuran Langsung File `.exe` (Tanpa Layar Hitam Terminal)

- Ketika staf mengklik dua kali file `.exe`, **langsung terbuka jendela aplikasi desktop Windows mandiri** — tidak ada lagi jendela hitam CMD/PowerShell yang membingungkan.
- Secara teknis, aplikasi menjalankan server lokal kecil di dalam komputer sendiri (`127.0.0.1`) lalu menampilkannya di jendela ringan bawaan Windows (**WebView2** melalui `tao` + `wry`), sehingga penggunaan memori tetap hemat di PC/laptop lama.
- Saat tombol tutup (**X**) pada jendela aplikasi diklik, **seluruh proses berhenti secara bersih** tanpa meninggalkan aplikasi berjalan diam-diam di latar belakang.

### Poin 5 — Konektivitas Multi-Device Real-Time (Supabase + Mode Cadangan Lokal)

- **Cara kerja utama (Online):** Setiap laptop di klinik menjalankan `.exe` masing-masing, tetapi semuanya membaca dan menulis ke **1 database pusat online di Supabase (PostgreSQL)**. Hasilnya, perubahan antrean, pemeriksaan, resep, stok obat, dan kasir langsung terlihat di perangkat lain — bahkan bila memakai WiFi berbeda atau dibuka dari luar klinik.
- **Kesiapan proyek Supabase:** Memanfaatkan akun Supabase yang sudah terhubung di lingkungan kerja ini (cek proyek yang sudah ada atau buat proyek khusus `apps-adm-medic` setelah persetujuan sebelum Tahap 3 dimulai).
- **Mode Cadangan Lokal (SQLite):** Jika internet klinik sedang bermasalah, Admin/Dokter tetap bisa beralih ke **Mode Lokal (SQLite)** melalui halaman Pengaturan sebagai langkah darurat.
- **Pengalaman saat offline / gangguan jaringan:**
  - Bar atas menampilkan status yang jelas: **`Online · Terhubung`** atau **`Mode Lokal`**.
  - Jika koneksi terputus saat pengguna menyimpan/memuat data, muncul pesan ramah: `"Koneksi internet terputus, periksa WiFi lalu coba lagi"`.
  - Daftar antrean dan status kunjungan diperbarui otomatis secara berkala / real-time antar perangkat tanpa harus terus menekan tombol muat ulang manual.

---

## 3. Peta Tahapan Eksekusi (4 Tahap Berurutan)

Pengerjaan dibagi menjadi 4 tahap berurutan agar setiap tahap bisa diuji dan dipastikan stabil sebelum lanjut ke tahap berikutnya.

### Tahap 1 — Perbaikan Cepat Klinis & Farmasi
**Tujuan:** Menyelesaikan masalah harian paling mendesak di ruang periksa dan farmasi tanpa mengubah struktur besar.

- **Perubahan utama:**
  - Perbarui validasi tanda vital agar 5 kolom opsional boleh dikosongkan selama salah satu tanda vital, keluhan utama (`chief_complaint`), atau catatan (`notes`) terisi.
  - Tambahkan penanda `(Opsional)` yang jelas pada 5 kolom di formulir pemeriksaan awal.
  - Tambahkan fitur **edit master obat**, **nonaktifkan/arsip obat (`is_active = 0`)**, dan **modal/panel cepat "Tambah Stok Masuk"** di halaman Farmasi.
  - Buka akses kendali penuh Farmasi & Stok untuk **Admin, Dokter, dan Asisten**.
- **File terdampak:**
  - `src/modules/vitals_triage/repo.rs` (`validate_vitals_input` ikut menghitung `chief_complaint`)
  - `src/modules/vitals_triage/handlers.rs`
  - `templates/vitals/form.html`
  - `src/modules/pharmacy_stock/repo.rs`
  - `src/modules/pharmacy_stock/handlers.rs`
  - `templates/pharmacy/index.html` dan `templates/pharmacy/detail.html`
  - `tests/vitals_triage.rs` dan `tests/pharmacy_stock.rs`

### Tahap 2 — Desain Login & Pengaturan Stitch + Hak Akses 4 Peran Baru
**Tujuan:** Memperbarui wajah aplikasi pada halaman masuk/pengaturan dan menyelaraskan aturan hak akses server sesuai matriks baru.

- **Perubahan utama:**
  - Terapkan desain `screens/login/Login.html` dan `screens/pengaturan-backup/PengaturanBackup.html` ke template Askama dan CSS lokal (tetap tanpa CDN eksternal dan menjaga anggaran CSS <= 25 KB serta JS <= 20 KB).
  - Implementasi 2 kartu kelompok peran, toggle intip kata sandi, opsi ingat sesi selama shift hari ini, dan indikator status koneksi di bar atas.
  - Perbarui pengecekan hak akses di sisi server pada seluruh rute modul sesuai tabel matriks V2.
  - Perbarui pengujian otomatis hak akses lama yang masih memakai aturan V1.
- **File terdampak:**
  - `templates/auth/login.html`, `templates/auth/settings.html`, `templates/auth/users.html`
  - `templates/reports/backup.html`
  - `templates/layouts/` (bar atas, navigasi, dan indikator koneksi)
  - `static/css/app.css` (dan `static/js/` jika ada helper ringan untuk kartu peran / toggle sandi)
  - `src/web/auth.rs`, `src/web/dashboard.rs`, `src/web/mod.rs`, serta handler RBAC pada modul terkait
  - `tests/auth_rbac.rs`, `tests/emr_rx.rs`, `tests/letters.rs`, `tests/billing.rs`, `tests/backup.rs`

### Tahap 3 — Konektivitas Multi-Device Real-Time (Supabase + Mode Cadangan Lokal)
**Tujuan:** Memastikan seluruh laptop klinik berbagi satu sumber data online secara real-time, dengan cadangan lokal bila internet mati.

- **Perubahan utama:**
  - Konfirmasi proyek Supabase (cek proyek eksisting atau buat proyek khusus `apps-adm-medic`) dan siapkan migrasi skema PostgreSQL yang setara dengan tabel SQLite saat ini.
  - Tambahkan dukungan PostgreSQL (`sqlx` Postgres feature) di `Cargo.toml` setelah disetujui.
  - Rapikan lapisan penyimpanan agar mendukung dua mode: **Online (Supabase)** sebagai mode utama multi-perangkat dan **Mode Lokal (SQLite)** sebagai cadangan darurat dari halaman Pengaturan.
  - Simpan konfigurasi koneksi di file lokal perangkat (tidak pernah ditanam di kode sumber/binary `.exe` atau di-commit ke Git).
  - Tambahkan indikator status koneksi di bar atas, pesan ramah saat internet terputus, dan pembaruan otomatis real-time pada papan antrean serta modul terkait.
- **Catatan kontrak V1 ke V2:**
  - Tahap ini merupakan perubahan lingkup (*Delta Spec V2*), karena V1 sebelumnya bersifat offline-only SQLite LAN. Dokumen `docs/PRD.md`, `docs/ARCHITECTURE.md`, dan `docs/DATA_MODEL.md` perlu diperbarui selaras saat tahap ini dijalankan.

### Tahap 4 — Kemasan Aplikasi Desktop Windows Mandiri (`.exe` Tanpa Terminal)
**Tujuan:** Mengubah pengalaman membuka aplikasi menjadi seperti program Windows biasa tanpa jendela hitam CMD/PowerShell.

- **Perubahan utama:**
  - Tambahkan crate pembungkus jendela desktop ringan Windows (WebView2 / `tao` + `wry`) di `Cargo.toml` setelah disetujui.
  - Aktifkan mode aplikasi tanpa konsol (`#![windows_subsystem = "windows"]`) untuk build rilis Windows.
  - Jalankan server internal pada alamat lokal `127.0.0.1` dengan port otomatis/terkonfigurasi, buka jendela utama ke alamat tersebut, dan hentikan server secara bersih ketika jendela ditutup.
  - Pastikan proses cetak struk thermal dan surat medis A4 berjalan mulus dari dalam jendela aplikasi desktop.
- **File terdampak:**
  - `Cargo.toml`
  - `src/main.rs` (dan modul kecil khusus peluncur jendela desktop jika diperlukan)
  - `scripts/check.ps1` atau panduan instalasi/penggunaan untuk staf klinik

---

## 4. Daftar Persetujuan Sebelum Eksekusi (Gerbang Aman)

Sebelum perubahan besar dieksekusi, hal-hal berikut perlu disetujui secara eksplisit:

1. **Penambahan paket/crate baru di `Cargo.toml`:**
   - Dukungan database PostgreSQL (`sqlx` Postgres / TLS) untuk koneksi ke Supabase.
   - Pembungkus jendela desktop Windows ringan (`tao` + `wry` / WebView2 atau alternatif setara).
2. **Aktivasi Supabase & pembuatan/migrasi proyek V2:**
   - Izin membuka pembatasan V1 untuk menggunakan Supabase MCP, memeriksa proyek eksisting atau membuat proyek khusus `apps-adm-medic`, serta menjalankan migrasi skema tabel.
3. **Perubahan aturan hak akses (RBAC) & dokumen kontrak:**
   - Persetujuan final atas perubahan akses **Admin & Dokter = akses penuh**, termasuk memperbarui pengujian lama dan dokumen kontrak (`docs/PRD.md`, `docs/ARCHITECTURE.md`, `docs/DATA_MODEL.md`, dan `CONSTRAINTS.md` bila batas ukuran aset/aturan V2 perlu disesuaikan).

---

## 5. Keamanan Data Pasien (PHI) & Standar Kualitas

- **Koneksi aman:** Komunikasi antara `.exe` di laptop klinik dan Supabase wajib terenkripsi (TLS/HTTPS).
- **Kerahasiaan kredensial:** Kunci/alamat koneksi Supabase disimpan di file konfigurasi perangkat masing-masing (tidak di-hardcode di kode sumber, tidak ditanam di file `.exe`, dan tidak di-commit ke Git).
- **Perlindungan rekam medis:**
  - Rekam medis tetap bersifat tambah/revisi berjejak (*append-only*) — tidak ada penghapusan permanen data medis.
  - Obat lama tidak dihapus permanen — cukup dinonaktifkan agar resep lama tetap sah dibaca.
  - Banner alergi pasien tetap tampil permanen dan tidak bisa ditutup paksa.
  - Log audit (`audit_logs`) hanya mencatat aktivitas tanpa membocorkan isi medis sensitif pasien.
- **Kontrol kualitas kode:**
  - Tetap mematuhi `CONSTRAINTS.md` (nol request CDN eksternal, CSS <= 25 KB, JS <= 20 KB — jika tampilan Login/Pengaturan melebihi batas, dirapikan dulu sebelum meminta perubahan batas).
  - Tidak ada warning `cargo clippy --all-targets -- -D warnings`, tidak ada test yang dilewati/diabaikan, dan lulus `scripts/check.ps1 -Mode full` pada setiap tonggak tahap.

---

## 6. Kriteria Selesai & Cara Pengujian per Tahap

### Tahap 1 — Klinis & Farmasi
- [x] Kelima parameter opsional tampil jelas dengan label `(Opsional)` di formulir Pemeriksaan Awal.
- [x] Simpan Pemeriksaan Awal berhasil walau 5 parameter tersebut kosong (misal hanya keluhan utama, tekanan darah, atau catatan yang diisi).
- [x] Simpan ditolak dengan pesan ramah jika **seluruh** kolom pemeriksaan kosong.
- [x] Admin, Dokter, dan Asisten berhasil menambah obat, mengubah data obat, menonaktifkan obat (tanpa merusak riwayat resep lama), dan menambah stok masuk cepat langsung dari `/pharmacy`.
- [x] `cargo test` untuk modul vital & farmasi lulus.

### Tahap 2 — Login Stitch, Pengaturan, & RBAC
- [x] Tampilan Login cocok dengan `screens/login/Login.html`: 2 kartu peran, intip sandi, opsi ingat shift, tombol dinamis, status koneksi, dan footer.
- [x] Tampilan Pengaturan, Kelola Staf, & Backup selaras dengan `screens/pengaturan-backup/PengaturanBackup.html`.
- [x] **Admin & Dokter** bisa membuka seluruh modul termasuk Ruang Dokter, Kelola Staf, Pengaturan, dan Backup.
- [x] **Asisten** bisa mengakses Farmasi penuh, Pemeriksaan Awal, Kasir, dan Laporan stok, namun **ditolak (`403`)** saat mengakses Ruang Dokter, Kelola Staf, Pengaturan, atau Backup.
- [x] **Resepsionis** bisa mengakses Beranda, Pendaftaran, Kasir, dan Laporan kunjungan/pendapatan, namun **ditolak (`403`)** saat mengakses Pemeriksaan Awal, Ruang Dokter, Farmasi, Kelola Staf, Pengaturan, atau Backup.
- [x] Seluruh pengujian RBAC yang sudah diperbarui lulus, tanpa error konsol dan nol request CDN eksternal.

### Tahap 3 — Multi-Device Real-Time (Supabase + Cadangan Lokal)
- [ ] Dua laptop berbeda yang menjalankan `.exe` terhubung ke 1 proyek Supabase yang sama.
- [ ] Pasien yang didaftarkan di Laptop A langsung muncul di antrean Laptop B; catatan vital/resep/status pembayaran ikut tersinkronisasi tanpa bentrok.
- [ ] Indikator atas menampilkan **`Online · Terhubung`** saat normal dan **`Mode Lokal`** saat beralih ke cadangan SQLite.
- [ ] Saat koneksi internet diputus, aplikasi menampilkan pesan ramah `"Koneksi internet terputus, periksa WiFi lalu coba lagi"` (bukan error teknis mentah).
- [ ] Mode Lokal (SQLite) dapat diaktifkan dari halaman Pengaturan sebagai cadangan darurat.

### Tahap 4 — Aplikasi Desktop Windows (`.exe` — System Tray + Auto-Buka Browser)
- [x] Mode rilis `.exe` memakai `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` (tanpa layar hitam terminal) dan mencatat log diagnostik ke `logs/apps-adm-medic.log`.
- [x] Ikon System Tray Windows (`tray-icon` + `tao`) dengan menu *Buka Aplikasi*, *Salin Alamat LAN*, dan *Tutup Server Klinik* (non-blocking via `EventLoopProxy`).
- [x] Auto-buka browser lokal, *single-instance guard* (klik `.exe` dua kali membuka tab browser tanpa bentrok port), dan deteksi IPv4 LAN offline (`local-ip-address`).
- [x] Shutdown bersih menunggu thread server & menutup pool SQLite WAL sebelum keluar.
- [ ] Uji manual interaktif klik dua kali `.exe` rilis di desktop Windows & cetak struk thermal / surat A4 *(direkomendasikan setelah rilis)*.
- [x] Peningkatan `v1.6` tambahan (di luar Tahap 3 Supabase): Rate Limit Login (`429`), Reset Kata Sandi Staf + cabut sesi, Void/Koreksi Pembayaran Kasir, Safe Backup Restore + snapshot pengaman, Pencarian Cepat Master Obat, Cetak Ulang Struk/Surat di Profil Pasien, serta pemadatan CSS (`23.09 KB`) & JS (`14.3 KB`).
- [x] `powershell -ExecutionPolicy Bypass -File scripts/check.ps1 -Mode full` lulus tanpa error *(diverifikasi pada gate akhir)*.
