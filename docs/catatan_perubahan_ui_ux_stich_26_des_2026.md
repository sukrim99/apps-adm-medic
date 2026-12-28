# Catatan Pekerjaan, Penambahan & Perubahan `adm-medic`

**Tanggal:** 26 Desember 2026  
**Proyek:** `apps-adm-medic` — Sistem Informasi & Operasional Klinik  
**Cakupan:** Design System, Component Kit, 9 Layar Desktop (`1280px`), 9 Layar Tablet Portrait (`768×1024`), serta Dokumentasi

---

## A. Fondasi Desain & Sistem Komponen (Baru Dibuat)

1. **Design System (`DESIGN.md` & `tailwind.config.js`):**
   - Menerapkan konsep **Modern Clinical Minimalism** (Light Mode default, border `1px` tegas, tanpa bayangan berat/blur, target sentuh minimal `44px` di desktop dan `48px` di tablet).
   - Menetapkan token warna semantik (`light-primary` `#0F766E`, `light-background` `#F6F8FA`, `light-surface` `#FFFFFF`, serta pasangan status `info`, `warning`, `success`, dan `danger`).
   - Menetapkan skala tipografi (`Wix Madefor Display` untuk judul, `Radio Canada Big` untuk isi/label, `Spline Sans Mono` untuk angka tabular/kode RM/invoice, serta ikon `Material Symbols Outlined`).
2. **Component Kit (`components/`):**
   - Membangun 5 komponen standar yang digunakan ulang di seluruh layar: `badge.html`, `button.html`, `card.html`, `table.html`, dan `typography.html`.

---

## B. Pembuatan 18 Layar Aplikasi (9 Desktop + 9 Tablet Portrait)

Seluruh layar dibangun dengan navigasi terhubung antarmodul (sidebar tetap di Desktop, drawer geser `#app-sidebar` di Tablet Portrait):

1. **Login Klinik** (`Login` & `Login (Tablet Portrait)`)
2. **Beranda & Papan Antrean** (`Beranda & Papan Antrean` & versi Tablet Portrait)
3. **Pasien & Pendaftaran** (`Pasien & Pendaftaran` & versi Tablet Portrait)
4. **Pemeriksaan Awal (Asisten)** (`Pemeriksaan Awal` & versi Tablet Portrait)
5. **Ruang Dokter (EMR & Resep)** (`Ruang Dokter` & versi Tablet Portrait)
6. **Farmasi & Stok Obat (FEFO)** (`Farmasi & Stok Obat` & versi Tablet Portrait)
7. **Kasir & Pembayaran** (`Kasir & Pembayaran` & versi Tablet Portrait)
8. **Laporan Klinik** (`Laporan Klinik` & versi Tablet Portrait)
9. **Pengaturan & Backup** (`Pengaturan & Backup` & versi Tablet Portrait)

---

## C. Penambahan Fitur, Perubahan Alur & Perbaikan Per Modul

### 1. Identitas & Navigasi Global (Seluruh 18 Layar)
- **Penggunaan Logo Resmi:** Mengganti ikon placeholder pada header/sidebar seluruh 18 layar dengan aset logo yang diunggah (`logo-icon-only-c853f3.png`).
- **Sinkronisasi Peran & Pengguna:** Menambahkan pembacaan sesi pengguna dari `localStorage` (`admMedicUser` dan `admMedicRole`) pada header serta penyesuaian akses menu.

### 2. Login Klinik (Desktop & Tablet Portrait)
- **Penghapusan Pemilih Peran Manual:** Menghapus tab **Pilih Peran Login** dari form login sehingga peran pengguna dideteksi otomatis dari ID pengguna yang dimasukkan.

### 3. Ruang Dokter — EMR & Resep (Desktop & Tablet Portrait)
- **Penambahan Tindakan & Jasa Medis oleh Dokter:**
  - Dokter dapat menentukan tindakan/jasa medis dan tarifnya secara langsung (input teks bebas + preset opsional, tarif `Rp` editable, tombol **Tambah Jasa**, perhitungan **Subtotal Tindakan & Jasa Medis** otomatis, serta sinkronisasi ke Kasir via `localStorage.admMedicServices`).
- **Penataan Ulang Riwayat Kunjungan (Tablet Portrait):**
  - Memindahkan bagian **Riwayat Kunjungan Sebelumnya** ke bagian atas (di bawah ringkasan pasien, sebelum form SOAP) agar dokter tidak perlu menggulir jauh.
  - Menambahkan tombol pintas **Riwayat (2)** di header untuk melompat cepat ke riwayat kunjungan.
- **Penambahan Peringatan Alergi Obat:**
  - Menambahkan badge **Alergi: Amoxicillin** pada ringkasan pasien.
  - Menambahkan pengecekan langsung (`#rx-allergy-warning`) saat dokter memilih obat di resep yang memicu alergi pasien.

### 4. Farmasi & Stok Obat (Desktop & Tablet Portrait)
- **Penambahan Antrean Resep Masuk Interaktif:**
  - Menambahkan daftar **Antrean Resep (2)** untuk pasien `A-002` (Budi Santoso) dan `A-001` (Siti Aminah) beserta detail item obat dan batch FEFO yang akan terpotong.
  - Menambahkan interaksi klik pada daftar antrean untuk berpindah antar detail resep.
  - Menambahkan aksi tombol **Serahkan Obat** yang menandai resep sebagai `Sudah Diserahkan`, memperbarui jumlah antrean tersisa, menampilkan notifikasi pemotongan stok FEFO, dan otomatis berpindah ke resep berikutnya yang belum diserahkan.

### 5. Kasir & Pembayaran (Desktop & Tablet Portrait)
- **Penambahan Antrean Menunggu Bayar (2):**
  - Menambahkan baris chip pemilih antrean (`#pending-queue-list`) untuk berpindah antar tagihan pasien yang sudah selesai diperiksa dan menunggu pembayaran.
  - Setelah klik **Bayar & Selesai**, antrean otomatis berpindah ke pasien berikutnya yang masih menunggu bayar.
- **Penataan Ulang Riwayat Transaksi (Tablet Portrait):**
  - Memindahkan kartu/tabel **Riwayat Transaksi Selesai** dari tampilan utama tablet ke tombol **Riwayat (2)** di header yang membuka modal `#tx-history-modal`, agar area tagihan utama tetap ringkas dan nyaman disentuh.
  - Penamaan **Riwayat Transaksi Selesai** dan **Riwayat (2)** tetap dipertahankan sesuai keputusan pengguna.
- **Penambahan Validasi Pembayaran Tunai:**
  - Menambahkan validasi pada metode pembayaran tunai (`CASH`): jika nominal uang tunai kurang dari total tagihan, sistem menampilkan pesan error (`#cash-error-msg`) dan mencegah transaksi diselesaikan.

### 6. Laporan Klinik (Desktop & Tablet Portrait)
- **Penambahan Bagian Detail Transaksi:**
  - Menambahkan bagian **Detail Transaksi** (bukan *Riwayat Transaksi*) lengkap dengan kolom pencarian invoice/pasien (`#tx-search`).
  - Menambahkan modal rincian item transaksi (`#tx-detail-modal`) untuk melihat detail tindakan, obat, metode bayar, dan total per invoice.
- **Penambahan Ekspor Excel:**
  - Menambahkan tombol **Ekspor Excel** (`#export-tx-excel-btn`) pada bagian Detail Transaksi di versi Desktop maupun Tablet Portrait.

---

## D. Verifikasi & Dokumentasi
- **Pemeriksaan Tampilan & Kode (`design-checker`):** Memastikan tidak ada overflow, tumpang tindih, kontras rendah, atau pelanggaran token desain pada layar Desktop dan Tablet Portrait yang diperbarui.
- **Dokumentasi Catatan Proyek:** Membuat dokumen ini (`Catatan Pekerjaan & Perubahan (26 Des 2026)`) di canvas agar seluruh penambahan, perubahan, dan keputusan desain terdokumentasi rapi.
