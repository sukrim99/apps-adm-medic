# Brand Guidelines — `apps-adm-medic`

Pedoman merek operasional untuk `apps-adm-medic`, aplikasi administrasi medis berbasis **Modern Clinical Minimalism** bagi staf administrasi, resepsionis, asisten, dan dokter pada `[ISI_NAMA_INSTANSI]` melalui jaringan lokal (LAN).

> **Catatan Grounding:** Nama instansi, alamat, nomor kontak, dan logo resmi fasilitas kesehatan belum ditetapkan di dokumen ini; gunakan penanda `[ISI_NAMA_INSTANSI]` hingga diisi melalui pengaturan aplikasi.

---

## 1. Fondasi & Aksioma Merek `apps-adm-medic`

1. **Kejelasan Informasi Tanpa Ambiguitas**
   Staf klinik memproses data pasien, antrean, dan transaksi secara cepat di depan pasien di bawah pencahayaan ruang praktik yang terang. Hierarki tonal, kontras WCAG AA, dan istilah klinis sehari-hari memastikan identitas serta status pasien terbaca akurat dalam sekali lirik.
2. **Kecepatan Operasional Satu Jalur**
   Setiap elemen dekoratif, animasi lambat, atau tombol ambigu memperlambat loket pendaftaran pada PC lama maupun tablet. Setiap layar menonjolkan satu aksi primer yang tegas dengan target klik minimal `44px` dan transisi maksimal `100ms`.
3. **Keandalan & Presisi Data**
   Kesalahan input data medis, alergi obat, atau nominal tagihan berdampak langsung pada keselamatan pasien dan akurasi kas. Warna semantik ketat, angka sejajar (`tabular-nums`), dan umpan balik validasi spesifik mencegah salah klik maupun salah baca.

---

## 2. Identitas Visual

### Arahan Logo
- **Bentuk Dasar:** Ikon geometris palang medis sederhana yang menyatu dengan kartu rekam medis di dalam wadah bersudut `8px` (`rounded.md`), memakai batas tegas `1px` tanpa gradasi atau bayangan (*drop shadow*).
- **Konfigurasi:** Ikon `32×32px` berlatar `#0F766E` (mode gelap `#80D5CB` dengan ikon `#003733`) dipadukan dengan wordmark **`apps-adm-medic`** (`Wix Madefor Display`, `700`) dan subjudul opsional `[ISI_NAMA_INSTANSI]`.
- **Skala & Ruang Kosong:** Ukuran minimum ikon `24×24px` dengan ruang kosong minimal `8px` di sekelilingnya agar tetap tajam pada layar resolusi standar maupun cetakan hitam-putih.

### Palet Warna UI (Light & Dark Mode)

| Nama | HEX (Light) | HEX (Dark) | Fungsi di UI |
|---|---|---|---|
| Clinical Teal (Primary) | `#0F766E` | `#80D5CB` | Tombol aksi utama, ikon merek, fokus keyboard, dan tab aktif (`on-primary`: `#FFFFFF` / `#003733`). |
| Primary Hover | `#115E59` | `#64BAB0` | Status *hover* pada tombol primer untuk umpan balik klik instan. |
| Primary Container | `#CCFBF1` | `#0F766E` | Latar menu navigasi aktif, item terpilih, dan ringkasan tagihan (`on-container`: `#003733` / `#CCFBF1`). |
| Clinical Sage (Secondary) | `#466460` | `#ACCDC8` | Aksi sekunder terstruktur dan elemen pendukung non-utama (`container`: `#C5E6E1` / `#304E4B`). |
| Canvas Background | `#F6F8FA` | `#0B1420` | Latar halaman utama untuk mengurangi silau mata selama shift kerja panjang. |
| Card Surface | `#FFFFFF` | `#111C2D` | Permukaan kartu, formulir, dan tabel data (`on-surface`: `#0F172A` / `#F1F5F9`). |
| Surface Subtle | `#EEF2F6` | `#1A273B` | Header tabel, panel bertingkat, dan input *disabled* (`on-subtle`: `#475569` / `#94A3B8`). |
| Surface Variant | `#E2E8F0` | `#24344D` | Status *hover* baris/tab netral dan pemisah area (`on-variant`: `#334155` / `#CBD5E1`). |
| Outline / Variant | `#64748B` / `#CBD5E1` | `#64748B` / `#334155` | Batas kolom input aktif (`outline`) dan garis tepi kartu/tabel `1px` (`outline-variant`). |
| Status Info | `#1D4ED8` | `#1D4ED8` | Antrean baru atau informasi netral (`soft`: `#DBEAFE`, teks `#1E3A8A`). |
| Status Sukses | `#15803D` | `#15803D` | Data tersimpan, transaksi lunas, dan status LAN aktif (`soft`: `#DCFCE7`, teks `#14532D`). |
| Status Peringatan | `#B45309` | `#B45309` | Stok menipis, kedaluwarsa dekat, atau tahap perlu verifikasi (`soft`: `#FEF3C7`, teks `#78350F`). |
| Status Kritis / Danger | `#B91C1C` | `#B91C1C` | Alergi obat, validasi gagal, stok habis, dan aksi batal/hapus (`soft`: `#FEE2E2`, teks `#7F1D1D`). |

### Rekomendasi Tipografi
- **Display & Judul (`Wix Madefor Display`):** Dipakai untuk judul halaman (`24px`/`700`), angka KPI (`36px`/`700`), dan subjudul kartu (`16px`–`20px`/`600`) agar pemindaian layar berlangsung cepat.
- **Teks Tubuh & Label (`Radio Canada Big`):** Baseline `16px` (`line-height: 24px`) untuk nama pasien, catatan SOAP, dan baris tabel; `14px`/`600` untuk label formulir; `12px`/`600` untuk badge status.
- **Data Numerik & Kode (`Spline Sans Mono`):** Ukuran `14px`/`500` dan `12px`/`500` dengan `tabular-nums` wajib untuk Nomor RM (`RM-000001`), kode antrean (`A-001`), tanda vital, dan nominal Rupiah (`Rp 45.000`).
- **Catatan Offline LAN:** Ketiga font wajib di-*bundle* lokal (self-hosted, 0 permintaan CDN eksternal) dengan fallback `system-ui, sans-serif` dan `ui-monospace, Consolas, monospace`.

---

## 3. Nada Suara & Microcopy UI

### Karakter Suara
- **Tenang, Langsung & Sehari-hari:** Gunakan istilah klinis Indonesia yang akrab bagi staf (*Daftar Pasien*, *Cek Tensi & Vital*, *Periksa Dokter*, *Serahkan Obat*, *Bayar & Cetak Struk*) tanpa jargon teknis IT atau bahasa Inggris medis yang tidak perlu.
- **Kapitalisasi & Format Lokal Konsisten:** Gunakan **Title Case** untuk menu navigasi, judul halaman, dan tombol primer; **Sentence case** untuk teks bantuan, peringatan, dan *empty state*; serta format lokal Indonesia (`Rp 45.000`, `22 Des 2026`, `08:45 WIB`).
- **Berorientasi Tindakan Tunggal:** Setiap pesan error atau status kosong wajib menjelaskan apa yang kurang sekaligus satu langkah perbaikan berikutnya.

### Perbandingan Kalimat UI (Tepat vs Kurang Tepat)

| Konteks | Tepat | Kurang Tepat |
|---|---|---|
| **Empty State Antrean** | `Belum ada pasien dalam antrean hari ini. Daftarkan kunjungan baru untuk memulai.` | `Data antrean kosong (0 rows returned).` |
| **Peringatan Kritis / Stok** | `Stok Paracetamol 500mg tersisa 5 tablet. Kurangi jumlah resep atau perbarui stok di menu Farmasi.` | `Error 409: Inventory constraint violation pada item obat terkait.` |

---

## 4. Aturan Pakai (Do & Don't)

### Do (Lakukan)
- Gunakan kontras permukaan tonal (`#FFFFFF` di atas `#F6F8FA`) dan batas tipis `1px` (`outline-variant`) untuk membentuk hierarki kartu dan panel.
- Jaga satu tombol primer (`#0F766E`, tinggi minimal `44px`, sudut `8px`) per tahap alur kerja dengan label aksi spesifik.
- Terapkan `Spline Sans Mono` + `tabular-nums` pada seluruh Nomor RM, nomor antrean, tanda vital, dan kolom mata uang Rupiah.
- Batasi transisi hanya pada perubahan warna/opasitas (`100ms ease-out`) serta hormati preferensi `prefers-reduced-motion`.

### Don't (Hindari)
- Jangan memakai efek `backdrop-filter`/blur, bayangan berat (*drop shadow*), atau animasi berulang yang memberatkan perangkat RAM 2 GB.
- Jangan memakai warna merah kritis (`#B91C1C`) untuk dekorasi atau tombol rutin selain peringatan alergi obat, error, atau aksi pembatalan.
- Jangan mencampur jargon teknis/asing (*triage*, *dispense*, *commit*, kode error mentah) ke dalam label tombol maupun notifikasi staf.
- Jangan memuat font atau aset visual dari CDN eksternal yang melanggar arsitektur 100% lokal LAN.

---

## 5. Checklist Verifikasi

- [ ] **Verifikasi Kontras & Tipografi:** Rasio kontras memenuhi WCAG AA di Light maupun Dark Mode, target klik minimal `44px`, serta pasangan font (`Wix Madefor Display`, `Radio Canada Big`, `Spline Sans Mono`) terpasang lokal dengan `tabular-nums` aktif pada angka.
- [ ] **Verifikasi Kejelasan Bahasa:** Navigasi/judul/tombol primer memakai Title Case, teks bantuan/alert memakai Sentence case, istilah bebas jargon asing, dan format angka/tanggal sesuai lokal Indonesia (`Rp`, `WIB`).
- [ ] **Verifikasi Keselarasan Merek & Performa:** Hierarki memakai batas `1px` tanpa blur/shadow berat, transisi ≤ `100ms` (`180ms` untuk kemunculan permukaan), warna status hanya untuk kondisi semantik, dan identitas fasilitas memakai `[ISI_NAMA_INSTANSI]` bila data resmi belum diisi.
