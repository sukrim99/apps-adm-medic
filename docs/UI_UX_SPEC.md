# Spesifikasi UI/UX — `apps-adm-medic` V1

## 1. Prinsip Desain: Modern, Ramah Awam & Super Ringan

Pengguna utama adalah staf klinik non-teknis (Admin, Resepsionis, Asisten, Dokter) yang bekerja cepat di depan pasien menggunakan PC/laptop lama atau tablet.

- **Modern tapi Ringan:** Tampilan bersih bergaya klinis modern (ruang putih lega, kartu lembut bertepi tipis `1px`, sudut membulat `8px`, hierarki tipografi tegas) tanpa blur/backdrop-filter, tanpa animasi berat, tanpa framework CSS/JS raksasa.
- **Bahasa Sehari-hari:** Gunakan label Indonesia yang akrab di klinik ("Daftar Pasien", "Cek Tensi & Vital", "Periksa Dokter", "Serahkan Obat", "Bayar & Cetak Struk") — hindari istilah teknis seperti *triage*, *dispense*, atau *commit*.
- **Satu Aksi Utama per Layar:** Setiap tahap memiliki 1 tombol aksi primer berwarna tegas (mis. **Simpan & Kirim ke Dokter**) dengan ukuran klik minimal `44px` tinggi agar mudah diklik mouse maupun layar sentuh.
- **Toleran Kesalahan (Anti Salah Klik):** Aksi destruktif/batal selalu meminta konfirmasi singkat berbahasa jelas; pesan validasi muncul tepat di samping kolom input yang bermasalah.
- **Ramah Keyboard:** Navigasi form menggunakan `Tab` yang logis dan pencarian pasien mendukung fokus cepat (`/`).

## 2. Design Tokens (`static/css/app.css`)

```css
:root {
  /* Warna Klinis Modern & Kontras Tinggi (WCAG AA) */
  --bg-page: #F6F8FA;
  --bg-surface: #FFFFFF;
  --bg-subtle: #EEF2F6;
  --text-primary: #0F172A;
  --text-secondary: #475569;
  --border-color: #CBD5E1;

  --brand-primary: #0F766E;      /* Clinical Teal */
  --brand-primary-hover: #115E59;
  --brand-soft: #CCFBF1;

  --status-info: #1D4ED8;        /* Menunggu / Baru Daftar */
  --status-warning: #B45309;     /* Stok Menipis / Periksa Awal */
  --status-success: #15803D;     /* Selesai / Lunas */
  --status-danger: #B91C1C;      /* Alergi Obat / Stok Habis / Batal */

  /* Tipografi: System Font Stack (0 KB download) */
  --font-sans: system-ui, -apple-system, "Segoe UI", Roboto, Arial, sans-serif;
  --font-mono: ui-monospace, Consolas, "Courier New", monospace;

  /* Skala Ukuran Nyaman Dibaca */
  --text-sm: 0.875rem;   /* 14px */
  --text-base: 1rem;     /* 16px - baseline teks utama */
  --text-lg: 1.125rem;   /* 18px */
  --text-xl: 1.375rem;   /* 22px */

  /* Spasi & Radius */
  --radius-sm: 6px;
  --radius-md: 8px;
  --radius-lg: 12px;
}
```

## 3. Tata Letak Utama (Shell)

- **Sidebar Kiri (220px, dapat dilipat pada layar < 960px):** Menampilkan menu sesuai role yang login agar layar tidak ramai oleh menu yang tidak dipakai role tersebut.
  - Beranda / Antrean Hari Ini
  - Pasien & Pendaftaran
  - Pemeriksaan Awal (Asisten)
  - Ruang Dokter (EMR & Resep)
  - Farmasi & Stok Obat
  - Kasir & Pembayaran
  - Laporan
  - Pengaturan & Backup (khusus Admin)
- **Top Bar Ringkas (56px):** Nama klinik, tanggal hari ini, indikator status koneksi lokal, nama pengguna + badge role, dan tombol **Keluar**.
- **Banner Peringatan Global (Kondisional):** Muncul rapi di Beranda jika ada obat stok kritis atau mendekati kedaluwarsa (≤ 60 hari).

## 4. Spesifikasi Layar Kunci

### A. Beranda & Papan Antrean (`/`)
- 4 kartu ringkas di atas: **Total Pasien Hari Ini**, **Menunggu Asisten**, **Menunggu Dokter**, **Menunggu Obat/Kasir**.
- Tabel antrean hari ini dengan badge status berwarna jelas (`Baru Daftar`, `Siap Periksa Dokter`, `Ambil Obat`, `Siap Bayar`, `Selesai`) dan 1 tombol aksi langsung sesuai role pengguna.
- Auto-refresh halus via HTMX setiap 15 detik (`hx-get="/queue/partial" hx-trigger="every 15s"`) hanya pada isi tabel antrean — tidak me-reload seluruh halaman.

### B. Pendaftaran Pasien (`/patients`, `/visits/new`)
- Kotak pencarian besar di paling atas: ketik Nama / No. RM / No. HP → hasil muncul instan via HTMX (`hx-trigger="keyup changed delay:250ms"`).
- Tombol besar **"+ Pasien Baru"** jika nama belum ditemukan; setelah simpan pasien baru langsung menawarkan 1 klik **"Langsung Daftarkan Antrean Hari Ini"**.

### C. Pemeriksaan Awal Asisten (`/vitals/{visit_id}`)
- Grid input 2 kolom yang besar dan jelas dengan satuan di sebelah kanan kolom (`mmHg`, `x/menit`, `°C`, `kg`, `cm`, `%`).
- Kolom khusus **Alergi Obat** berbingkai merah lembut — jika diisi, langsung memperbarui data alergi pasien.
- Tombol primer: **Simpan & Kirim ke Antrean Dokter**.

### D. Ruang Dokter: Rekam Medis & Resep (`/emr/{visit_id}`)
- Layout 2 kolom (70% form pemeriksaan saat ini, 30% panel samping **Ringkasan Pasien + Banner Alergi Merah + Riwayat Kunjungan Sebelumnya** agar dokter tidak perlu pindah tab).
- Form **SOAP** terpisah rapi (Subjektif, Objektif, Asesmen/Diagnosa, Plan).
- Bagian **Tindakan & Resep Obat**: tambah/hapus baris obat secara dinamis via HTMX; setiap pilihan obat langsung menampilkan sisa stok saat ini (mis. `Paracetamol 500mg — Sisa: 120 tab`).
- Tombol cepat **"Buat Surat (Sakit / Sehat / Rujukan)"** tanpa kehilangan isian SOAP.

### E. Farmasi & Kasir (`/pharmacy`, `/billing`)
- **Farmasi:** Daftar resep menunggu penyerahan → klik buka detail → terlihat obat, aturan pakai, dan batch FEFO yang akan terpotong → 1 klik **"Serahkan Obat"**.
- **Kasir:** Rincian otomatis Jasa + Obat, input diskon, pilih metode bayar (`Tunai`, `QRIS`, `Transfer`), input uang diterima dengan **hitung kembalian otomatis** → 1 klik **"Bayar & Selesai"**, langsung memunculkan tombol **"Cetak Struk"** dan **"Cetak Surat"**.

## 5. Spesifikasi Cetak (`static/css/print.css`)

- Seluruh elemen navigasi (sidebar, topbar, tombol aksi) diberi kelas `.no-print { display: none !important; }`.
- **Struk Thermal (58mm / 80mm):** Font monospace jelas, header nama & alamat klinik, tanggal, No. Struk, daftar item + subtotal, diskon, total, bayar/kembalian, footer klinik.
- **Surat Medis (A4 / A5):** Kop surat klinik rapi (nama klinik, alamat, telepon), judul surat + nomor surat otomatis, isi biodata pasien & keterangan medis, tanggal cetak, dan blok tanda tangan + nama + SIP dokter.

## 6. Anggaran Performa Perangkat Jadul

| Metrik | Target Maksimum |
|---|---|
| Ukuran HTML per halaman | ≤ 50 KB |
| Ukuran total CSS (`app.css` + `print.css`) | ≤ 25 KB |
| Ukuran total JS (`htmx.min.js` + helper < 2 KB) | ≤ 20 KB |
| Permintaan ke internet / CDN eksternal | **0 (wajib nol)** |
| Waktu render di browser PC RAM 2 GB (LAN) | < 300 ms |


## 9. Identitas Visual Terpasang (`v1.6`)

Detail lengkap ada di [docs/brand/](brand/README.md); ringkasan implementasi:

- **Font lokal variable `.woff2`** di `static/fonts/` (0 CDN, ~73 KB): `Wix Madefor Display` (judul, KPI, nama brand — `--fd`), `Radio Canada Big` (teks tubuh — `--ff`), `Spline Sans Mono` + `tabular-nums` (No. RM, antrean, vital, Rupiah, struk — `--fm`). Fallback `system-ui` / `ui-monospace`.
- **Logo ikon saja (tanpa teks)** di `static/img/`, bersumber dari `docs/brand/assets/logo-icon-only.png`: `logo-adm-medic.png` (sidebar, topbar auth, setup; `32x32`), `favicon.png` (`64x64`, semua halaman termasuk error), `logo-paper-cop.png` (kop surat A4/A5 dan struk A4; `52x52`). Struk thermal 58/80mm tetap teks tanpa gambar.
- **Cache-buster** CSS `?v=6` dan HTMX `?v=5` seragam di semua layout/halaman cetak; `Cache-Control: no-cache` untuk semua aset statis.
- **Guard:** `tests/static_assets.rs` memverifikasi 9 aset embed (MIME + magic bytes `wOF2` / PNG). Budget CSS total <= 25 KB ditegakkan `scripts/check.ps1`.
