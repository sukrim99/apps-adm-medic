# Panduan Komponen & Tata Letak — `apps-adm-medic`

Standar struktur shell dan 5 keluarga komponen kanonis berdasarkan *Clinical Operations Design System* agar implementasi HTML/Askama tetap seragam dan ringan.

## 1. Struktur Shell Aplikasi

- **Sidebar Kiri (`220px`):** Tetap (*persistent*) pada desktop dan dapat dilipat pada lebar `< 960px`; hanya menampilkan menu sesuai peran login (Admin, Resepsionis, Asisten, Dokter).
- **Top Bar Ringkas (`56px`):** Menampilkan `[ISI_NAMA_INSTANSI]`, tanggal lokal (`22 Des 2026`), indikator status koneksi LAN, badge peran pengguna, dan tombol `Keluar`.
- **Area Kerja Utama:** Lebar fleksibel hingga `max-w-7xl` (`1280px`) dengan margin halaman `24px` (`page-margin`) dan jarak antar bagian `32px` (`section`).
- **Target Sentuh & Klik:** Minimal `44px` tinggi pada semua tombol, tab, tautan navigasi, dan kolom input.

## 2. Katalog Komponen Kanonis

| Keluarga Komponen | Varian Kanonis | Aturan Merek & Pakai |
|---|---|---|
| **Badge** (`@components/badge.html`) | `badge-numeric`, `badge-dot` | Bentuk pill `9999px` (`rounded.full`), font `label-sm` (`12px`/`600`), selalu gunakan warna semantik (`info`, `warning`, `success`, `danger`) disertai teks eksplisit. |
| **Button** (`@components/button.html`) | `button-primary`, `button-icon`, `button-with-icon` | Sudut `8px` (`rounded.md`), tinggi minimal `44px`, label **Title Case**, transisi `100ms ease-out`; maksimal 1 `button-primary` (`#0F766E`) per layar. |
| **Card** (`@components/card.html`) | `card-elevated`, `card-action`, `card-interactive`, `card-interactive-2` | Permukaan `#FFFFFF` (gelap `#111C2D`) dengan batas `1px` `outline-variant` dan sudut `8px`; hindari *drop shadow* berat atau blur. |
| **Table** (`@components/table.html`) | `table-standard`, `table-interactive`, `table-selectable` | Header memakai `surface-subtle` (`#EEF2F6` / `#1A273B`) dan `label-sm`; kolom No. RM, kode antrean, dan Rupiah wajib memakai `Spline Sans Mono` + `tabular-nums`. |
| **Typography** (`@components/typography.html`) | `typography-display`, `typography-body`, `typography-label` | Gunakan `Wix Madefor Display` untuk KPI/judul, `Radio Canada Big` untuk isi/label, dan `Spline Sans Mono` untuk data numerik/kode. |
