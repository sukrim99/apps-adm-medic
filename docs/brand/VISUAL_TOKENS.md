# Referensi Token Visual — `apps-adm-medic`

Spesifikasi token warna (Light & Dark), tipografi, spasi, bentuk, elevasi, dan gerak dari *Clinical Operations Design System* beserta pemetaannya ke CSS (`static/css/app.css` dan `static/css/print.css`).

## 1. Token Warna (Light, Dark & Semantik)

### Warna Semantik (Berlaku di Light & Dark)

| Token Design System | Token CSS | HEX | Penggunaan |
|---|---|---|---|
| `info` / `on-info` | `--in` / `#FFFFFF` | `#1D4ED8` / `#FFFFFF` | Status menunggu / baru daftar |
| `info-soft` / `on-info-soft` | `--ins` / `--int` | `#DBEAFE` / `#1E3A8A` | Latar & teks badge/alert info |
| `warning` / `on-warning` | `--wn` / `#FFFFFF` | `#B45309` / `#FFFFFF` | Stok menipis / periksa awal |
| `warning-soft` / `on-warning-soft` | `--wns` / `--wnt` | `#FEF3C7` / `#78350F` | Latar & teks badge/alert peringatan |
| `success` / `on-success` | `--ok` / `#FFFFFF` | `#15803D` / `#FFFFFF` | Selesai / lunas / LAN aktif |
| `success-soft` / `on-success-soft` | `--oks` / `--okt` | `#DCFCE7` / `#14532D` | Latar & teks badge/alert sukses |
| `danger` / `on-danger` | `--dg` / `#FFFFFF` | `#B91C1C` / `#FFFFFF` | Alergi obat / stok habis / batal |
| `danger-soft` / `on-danger-soft` | `--dgs` / `--dgt` | `#FEE2E2` / `#7F1D1D` | Latar & teks banner alergi/error |

### Warna Tema (Light Mode vs Dark Mode)

| Token Design System | Token CSS | Light Mode | Dark Mode | Fungsi |
|---|---|---|---|---|
| `primary` | `--pr` | `#0F766E` | `#80D5CB` | Aksi utama, fokus, tab aktif |
| `on-primary` | `--on-pr` | `#FFFFFF` | `#003733` | Teks/ikon di atas `primary` |
| `primary-hover` | `--ph` | `#115E59` | `#64BAB0` | Status *hover* tombol primer |
| `primary-container` | `--ps` | `#CCFBF1` | `#0F766E` | Menu aktif, baris terpilih, total tagihan |
| `on-primary-container` | `--pt` | `#003733` | `#CCFBF1` | Teks di atas `primary-container` |
| `secondary` | `--sc` | `#466460` | `#ACCDC8` | Aksi/elemen sekunder terstruktur |
| `on-secondary` | `--on-sc` | `#FFFFFF` | `#173532` | Teks di atas `secondary` |
| `secondary-container` | `--scs` | `#C5E6E1` | `#304E4B` | Wadah aksen sekunder lembut |
| `on-secondary-container` | `--sct` | `#173532` | `#C5E6E1` | Teks di atas `secondary-container` |
| `background` | `--bg` | `#F6F8FA` | `#0B1420` | Latar utama halaman |
| `on-background` | `--tx` | `#0F172A` | `#F1F5F9` | Teks utama di atas kanvas |
| `surface` | `--sf` | `#FFFFFF` | `#111C2D` | Kartu, form, modal, tabel |
| `on-surface` | `--tx` | `#0F172A` | `#F1F5F9` | Teks utama di atas permukaan |
| `surface-subtle` | `--sb` | `#EEF2F6` | `#1A273B` | Header tabel, input *disabled* |
| `on-surface-subtle` | `--ts` | `#475569` | `#94A3B8` | Teks sekunder, hint, timestamp |
| `surface-variant` | `--sv` | `#E2E8F0` | `#24344D` | *Hover* tab/baris netral |
| `on-surface-variant` | `--tv` | `#334155` | `#CBD5E1` | Teks di atas `surface-variant` |
| `outline` | `--bc` | `#64748B` | `#64748B` | Batas kolom input & tombol sekunder |
| `outline-variant` | `--bd` | `#CBD5E1` | `#334155` | Garis tepi kartu & pemisah tabel `1px` |

## 2. Skala Tipografi

| Token | Font Family | Size | Weight | Line Height | Letter Spacing | Penggunaan |
|---|---|---|---|---|---|---|
| `display-lg` | Wix Madefor Display | `36px` | `700` | `44px` | `-0.5px` | Angka KPI utama desktop |
| `display-lg-mobile` | Wix Madefor Display | `28px` | `700` | `36px` | `-0.25px` | Angka KPI pada tablet/layar sempit |
| `headline-lg` | Wix Madefor Display | `24px` | `700` | `32px` | `-0.25px` | Judul halaman utama |
| `headline-md` | Wix Madefor Display | `20px` | `600` | `28px` | `-0.15px` | Judul bagian / modal |
| `title-md` | Wix Madefor Display | `16px` | `600` | `24px` | `0px` | Judul kartu / panel |
| `body-lg` | Radio Canada Big | `16px` | `400` | `24px` | `0px` | Teks utama, catatan SOAP, nama pasien |
| `body-md` | Radio Canada Big | `14px` | `400` | `20px` | `0px` | Isi sel tabel, deskripsi sekunder |
| `label-lg` | Radio Canada Big | `14px` | `600` | `20px` | `0.1px` | Label input, tombol, navigasi |
| `label-sm` | Radio Canada Big | `12px` | `600` | `16px` | `0.2px` | Badge status, header kolom tabel |
| `mono-md` | Spline Sans Mono | `14px` | `500` | `20px` | `0px` | No. RM (`RM-000001`), kode antrean (`A-001`), Rupiah |
| `mono-sm` | Spline Sans Mono | `12px` | `500` | `16px` | `0px` | Batch obat, satuan, metadata teknis cetak |

> **Aturan Bundling Offline:** Semua file `.woff2` untuk *Wix Madefor Display*, *Radio Canada Big*, dan *Spline Sans Mono* harus disimpan lokal (0 request internet/CDN) dengan fallback stack sistem (`system-ui, -apple-system, "Segoe UI", sans-serif` dan `ui-monospace, Consolas, monospace`). Aktifkan `font-variant-numeric: tabular-nums` pada seluruh kelas monospace dan angka.

## 3. Spasi, Bentuk, Elevasi & Gerak

- **Skala Spasi (`4px`/`8px` grid):** `gutter-xs: 4px`, `gutter-sm: 8px`, `gutter-md: 16px`, `gutter-lg: 24px`, `gutter-xl: 32px`, `section: 32px`, `page-margin: 24px`.
- **Radius Sudut (`rounded`):** `sm: 6px` (badge/kontrol tabel), `DEFAULT/md: 8px` (kartu, input, tombol utama), `lg: 12px` (kartu login/modal), `full: 9999px` (pill status & indikator peran).
- **Elevasi:** Mengandalkan kontras tonal (`surface` di atas `background`) dan garis tepi `1px solid var(--bd)` tanpa *backdrop-blur* atau bayangan tebal agar render tetap instan di PC RAM 2 GB.
- **Gerak (`motion`):**
  - `state-change`: `100ms ease-out` (khusus warna/opasitas pada *hover* dan fokus tombol/tautan/baris tabel).
  - `surface-enter`: `180ms cubic-bezier(0.2, 0, 0, 1)` (kemunculan panel/modal tanpa *layout shift*).
  - Wajib mendukung `@media (prefers-reduced-motion: reduce)`.
- **Cetak (`static/css/print.css`):** Elemen navigasi disembunyikan dengan `.no-print`; struk thermal (58mm/80mm) memakai `Spline Sans Mono` hitam-putih, dan surat medis (A4/A5) menampilkan kop `[ISI_NAMA_INSTANSI]` tanpa latar warna.
