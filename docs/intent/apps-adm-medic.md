# Statement of Intent — `apps-adm-medic`

Tanggal konfirmasi: 2026-12-22
Status: Terkonfirmasi

- **Outcome:** Aplikasi web administrasi klinik praktik mandiri dokter umum berbasis **Rust + SQLite** (1 file `.exe` lokal LAN), diawali dengan paket dokumentasi lengkap dan terstruktur agar AI coding agent memahami arsitektur, alur, dan batasannya dengan presisi.
- **User:** 4 role operasional harian klinik — **Admin**, **Resepsionis**, **Asisten**, dan **Dokter**.
- **Ruang Lingkup V1:**
  1. Pendaftaran pasien & antrean harian.
  2. Pemeriksaan awal / tanda vital oleh asisten.
  3. Rekam medis (SOAP) & peresepan oleh dokter.
  4. Manajemen stok obat & penyerahan obat.
  5. Kasir/pembayaran, cetak struk (thermal 58/80mm atau A4), cetak surat medis (surat sakit, surat sehat, rujukan), serta laporan harian/bulanan dengan ekspor Excel/CSV.
- **Success Criteria:**
  - Staf klinik non-teknis dapat mengoperasikan seluruh alur pasien datang hingga pulang dengan nyaman melalui browser pada perangkat lama (RAM kecil) dengan tampilan modern dan ramah pengguna awam.
  - Repositori `D:\CODE-REPO\apps-adm-medic` memiliki spesifikasi lengkap dan konsisten sehingga AI coding agent dapat mengeksekusi pembangunan secara bertahap tanpa salah asumsi.
- **Constraints:**
  - 100% lokal di jaringan LAN/WiFi klinik (tetap berjalan penuh saat internet mati).
  - Instalasi dan maintenance minimal (1 file `.exe` + database SQLite lokal + backup otomatis).
  - Ringan di perangkat jadul (server-rendered HTML, tanpa animasi berat, tanpa CDN eksternal), namun tetap tampil modern dan rapi.
- **Out of Scope (V1 — Deferred ke V2):**
  - Integrasi API SATUSEHAT Kemenkes dan PCare BPJS (skema data tetap disiapkan agar mudah disambungkan nanti).
  - Akses online/cloud dari luar jaringan klinik.
  - Multi-cabang klinik.
  - Aplikasi mobile native (Android/iOS).