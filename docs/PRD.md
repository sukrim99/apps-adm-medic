# Product Requirements Document (PRD) — `apps-adm-medic` V1

Status: Draft V1 (Terkonfirmasi dari `docs/intent/apps-adm-medic.md`)

## 1. Tujuan Produk

`apps-adm-medic` adalah aplikasi web administrasi internal untuk **klinik praktik mandiri dokter umum** (pasien umum). Aplikasi menyatukan alur pasien datang hingga pulang dalam satu sistem ringan berbasis **Rust + SQLite** yang berjalan 100% lokal di jaringan LAN/WiFi klinik, sehingga:

- Input data pasien, tanda vital, rekam medis, resep, stok obat, dan kasir menjadi cepat, konsisten, dan minim salah hitung.
- Perangkat klinik lama (PC/laptop RAM 2–4 GB atau tablet/HP lawas) dapat mengakses aplikasi langsung lewat browser tanpa instalasi tambahan.
- Seluruh operasional tetap berjalan normal meski koneksi internet klinik mati.

## 2. Peta Kapabilitas (Capability Map)

Modul disusun berurutan sesuai arah dependensi (tanpa siklus):

| Module ID | Tanggung Jawab Utama | Bergantung Pada |
|---|---|---|
| `core-auth` | Autentikasi sesi, 4 role RBAC, manajemen user, pengaturan klinik, audit log | — |
| `patients-queue` | Master data pasien (No. RM otomatis), pendaftaran kunjungan, papan antrean harian | `core-auth` |
| `vitals-triage` | Input tanda vital & keluhan awal oleh asisten sebelum masuk ruang dokter | `patients-queue` |
| `emr-rx` | Rekam medis (SOAP), diagnosa, riwayat kunjungan pasien, dan pembuatan resep/tindakan | `vitals-triage`, `pharmacy-stock` |
| `pharmacy-stock` | Master obat, stok per batch & tanggal kedaluwarsa (FEFO), penyerahan obat resep, kartu stok | `core-auth` |
| `billing-print` | Kasir pembayaran, tarif jasa/tindakan, cetak struk (thermal/A4), cetak surat sakit/sehat/rujukan | `emr-rx`, `pharmacy-stock` |
| `reports-backup` | Rekap harian/bulanan (kunjungan, omzet, stok kritis/kedaluwarsa), ekspor Excel/CSV, auto-backup | `billing-print`, `pharmacy-stock` |

**Urutan bangun:** `core-auth` → `patients-queue` & `pharmacy-stock` → `vitals-triage` → `emr-rx` → `billing-print` → `reports-backup`.

## 3. Pengguna & Matriks Hak Akses (RBAC — Selaras `v1.9`)

Sistem menyimpan **4 role** di database (`ADMIN`, `RECEPTIONIST`, `ASSISTANT`, `DOCTOR`), diverifikasi ketat di sisi server pada setiap route handler:

| Fitur / Aksi | Admin | Dokter | Asisten | Resepsionis |
|---|:---:|:---:|:---:|:---:|
| Kelola akun user, reset sandi, tarif tindakan, profil klinik, backup/pulihkan (termasuk unggah `.db`) | **Ya** | **Ya** | Tidak | Tidak |
| Pendaftaran pasien baru & edit biodata pasien | Ya | Ya | Ya | Ya |
| Buat kunjungan & kelola antrean harian (termasuk hapus kunjungan batal tanpa data klinis) | Ya | Ya | Ya | Ya |
| Input tanda vital & skrining awal (`vitals`, termasuk langsung di Ruang Dokter) | Ya | Ya | Ya | Tidak |
| Input/revisi Rekam Medis (SOAP), diagnosa & resep | **Ya** | **Ya** | Tidak | Tidak |
| Lihat Riwayat Rekam Medis lengkap (mode baca saja `/emr/history/:id`) | **Ya** | **Ya** | **Ya** | Tidak |
| Kelola master obat (tambah/ubah/nonaktifkan) & stok masuk/opname | **Ya** | **Ya** | **Ya** | Tidak |
| Serahkan obat resep (kurangi stok FEFO) & baca diagnosa (`mr.assessment`) untuk konseling | Ya | Ya | Ya | Tidak |
| Kasir, terima pembayaran & cetak struk | Ya | Ya | Ya | Ya |
| Koreksi / batalkan (`VOID`) pembayaran lunas | **Ya** | **Ya** | Tidak | Tidak |
| Buat surat (sakit, sehat, rujukan) | **Ya** | **Ya** | Tidak | Tidak |
| Cetak ulang surat medis & struk (termasuk dari profil pasien) | Ya | Ya | Ya | Ya |
| Lihat laporan & ekspor Excel/CSV | Ya | Ya | **Ya** *(Kunjungan, Pendapatan & Stok)* | Kunjungan & Pendapatan |

*Catatan kebijakan klinis & keamanan `v1.9`:*
- **Otoritas Laporan Asisten:** Peran `ASSISTANT` memiliki akses penuh yang sama dengan `DOCTOR` dan `ADMIN` untuk seluruh bagian Laporan (Kunjungan, Pendapatan/Omzet, Stok, Rekap Harian, Detail Transaksi, serta ekspor CSV/Excel).
- **Diagnosa di Farmasi:** `mr.assessment` (diagnosa dokter) secara eksplisit tetap ditampilkan kepada peran `ASSISTANT` di layar Farmasi (`/pharmacy` dan `/pharmacy/dispense/:id`) untuk membantu konseling aturan pakai obat saat penyerahan.
- **Riwayat RM Mode Baca:** `ADMIN`, `DOCTOR`, dan `ASSISTANT` dapat membaca riwayat kunjungan lampau lengkap (`/emr/history/:id`, tanpa form edit), sedangkan `RECEPTIONIST` ditolak server dengan HTTP `403 Forbidden`.
- **Keamanan Auth, Kasir & Backup:** `POST /login` dilindungi pembatasan percobaan gagal (maks. 5 kali per 15 menit per username -> HTTP `429`), reset kata sandi otomatis mencabut seluruh sesi lama staf, void pembayaran kasir tercatat di `audit_logs`, penghapusan kunjungan batal hanya diizinkan jika nol data klinis/tagihan, dan pemulihan backup `.db` melakukan verifikasi magic header SQLite + uji integritas 18 tabel wajib + cadangan pengaman `pre-restore-*.db` sebelum diterapkan saat restart.

## 4. Alur Operasional End-to-End (V1)

Setiap kunjungan pasien mengikuti siklus status yang jelas:

`REGISTERED` → `VITALS_DONE` → `EXAMINED` → `DISPENSED` → `PAID` (atau `CANCELLED` sebelum `PAID`).

1. **Pendaftaran & Antrean (`REGISTERED`)**
   - Resepsionis mencari pasien berdasarkan Nama, No. RM, NIK, atau No. HP.
   - Jika pasien baru: form cepat wajib hanya Nama, Tanggal Lahir/Umur, Jenis Kelamin, No. HP/Alamat (NIK opsional tapi disiapkan). Sistem otomatis membuat `No. RM` berurutan (mis. `RM-000001`).
   - Klik "Daftarkan Kunjungan" menghasilkan nomor antrean harian (`A-001`, reset tiap hari) dan memunculkan pasien di daftar tunggu Asisten.

2. **Pemeriksaan Awal / Tanda Vital (`VITALS_DONE`)**
   - Asisten memilih pasien dari antrean `REGISTERED`.
   - Input Tekanan Darah (sistol/diastol), Nadi, Suhu, Respirasi, Berat Badan, Tinggi Badan, Keluhan Singkat, dan catatan Alergi Obat (jika ada, tersimpan di profil pasien agar selalu muncul sebagai peringatan merah di layar Dokter).
   - Simpan → status pindah ke `VITALS_DONE` dan otomatis muncul di antrean Dokter.

3. **Rekam Medis (SOAP) & Resep (`EXAMINED`)**
   - Dokter membuka pasien dari antrean `VITALS_DONE`; layar langsung menampilkan biodata ringkas, peringatan alergi, tanda vital hari ini, dan panel riwayat kunjungan sebelumnya.
   - Dokter mengisi **S** (Subjektif), **O** (Objektif), **A** (Asesmen/Diagnosa + kode ICD-10 opsional), **P** (Plan/Edukasi).
   - Dokter memilih tindakan/jasa (mis. Konsultasi Umum, Jahit Luka, Nebulizer) dan menambahkan item resep dari master obat (langsung terlihat sisa stok real-time) beserta dosis/aturan pakai (mis. `3x1 sesudah makan`, jumlah tablet/botol).
   - Jika tidak ada obat resep, kunjungan boleh langsung melompat ke status siap bayar (`DISPENSED`).
   - Dokter juga dapat menerbitkan **Surat Keterangan Sakit**, **Surat Sehat**, atau **Surat Rujukan** langsung dari halaman kunjungan.

4. **Stok & Penyerahan Obat (`DISPENSED`)**
   - Asisten/Admin melihat daftar resep berstatus `EXAMINED`.
   - Saat klik "Serahkan Obat", sistem otomatis memotong stok menggunakan metode **FEFO** (*First Expired, First Out*) dari batch aktif dengan tanggal kedaluwarsa terdekat, mencatat mutasi keluar di kartu stok, dan mengubah status ke `DISPENSED`.
   - Jika stok obat tidak mencukupi, sistem memblokir penyerahan dengan pesan jelas (menyebutkan nama obat dan sisa stok).

5. **Kasir, Pembayaran & Cetak (`PAID`)**
   - Resepsionis/Admin membuka tagihan otomatis yang sudah menjumlahkan Jasa/Tindakan + Obat dari kunjungan tersebut.
   - Mendukung diskon nominal/persen (opsional), metode bayar (`Tunai`, `QRIS`, `Transfer`), perhitungan kembalian otomatis, dan status lunas.
   - Satu klik untuk **Cetak Struk** (opsi format Thermal 58mm/80mm atau A4) dan **Cetak Surat** (A4/A5).

## 5. Modul Manajemen Stok & Laporan (V1)

- **Master Obat & Batch:** Tambah/edit obat (nama, satuan, kategori, harga jual, batas stok minimum), input stok masuk dengan nomor batch dan tanggal kedaluwarsa, serta penyesuaian stok (opname) berjejak alasan.
- **Peringatan Otomatis:** Badge peringatan di dashboard untuk obat dengan stok di bawah minimum atau kedaluwarsa dalam ≤ 60 hari.
- **Laporan Harian & Bulanan:**
  - Rekap kunjungan pasien (filter tanggal).
  - Rekap pemasukan per metode bayar & per item jasa/obat.
  - Laporan stok kritis & obat mendekati kedaluwarsa.
  - Seluruh laporan dapat diekspor ke **CSV** dan **Excel (`.xlsx`)**.

## 6. Persyaratan Non-Fungsional (NFR)

- **Performa Perangkat Jadul:** Waktu muat halaman di LAN < 300 ms; ukuran HTML < 50 KB, CSS < 25 KB, JS total < 20 KB; berjalan lancar di PC RAM 2 GB dengan browser Chrome/Edge/Firefox versi standar.
- **Offline-First LAN:** Nol permintaan ke internet/CDN eksternal; berjalan penuh hanya lewat WiFi/LAN lokal.
- **Kemudahan Instalasi & Maintenance:** Distribusi berupa 1 file `.exe` Windows (mode rilis tanpa jendela terminal hitam, ikon System Tray dengan menu *Buka Aplikasi*, *Salin Alamat LAN*, *Tutup Server Klinik*, auto-buka browser, *single-instance guard*, deteksi IPv4 LAN offline) + database SQLite otomatis terbuat saat pertama kali dijalankan; backup otomatis harian & alur pulihkan terpandu ke folder `backups/`.
- **Keamanan & Privasi Data Medis:** Password di-hash dengan Argon2id; cookie sesi `HttpOnly` + `SameSite=Lax`; proteksi CSRF; tidak ada hard-delete pada rekam medis; audit log untuk aksi sensitif.

## 7. Kriteria Keberhasilan V1 (Acceptance Criteria)

- [ ] Seluruh 5 alur kunjungan (`REGISTERED` → `PAID`) berjalan end-to-end dengan 4 akun role berbeda tanpa error.
- [ ] Akses lintas role yang tidak diizinkan selalu ditolak server dengan HTTP `403 Forbidden`.
- [ ] Pemotongan stok FEFO akurat dalam transaksi atomik (tidak pernah menghasilkan stok negatif).
- [ ] Struk thermal 58/80mm dan surat medis A4 tercetak rapi lewat print browser tanpa terpotong.
- [ ] Laporan harian/bulanan dapat diunduh sebagai `.xlsx` dan `.csv` yang langsung terbuka rapi di Excel.
- [ ] Aplikasi berjalan sebagai 1 file `.exe` di Windows tanpa koneksi internet dan dapat diakses dari perangkat lain di WiFi yang sama.

## 8. Out of Scope (Deferred ke V2)

- Integrasi API SATUSEHAT Kemenkes (kolom `nik` dan `satusehat_id` disiapkan nullable di DB).
- Integrasi PCare BPJS Kesehatan & klaim INA-CBG/non-kapitasi.
- Akses cloud/internet dari luar jaringan klinik dan sinkronisasi multi-cabang.
- Aplikasi mobile native (Android/iOS) dan notifikasi WhatsApp otomatis.
- Modul laboratorium/radiologi terpisah dan akuntansi double-entry penuh.