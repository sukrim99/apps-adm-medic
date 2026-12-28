# Rencana Kerja Patch `v1.9`: Perbaikan Lapangan (`03` & `05`), Pembaruan Desain Stitch, & Penguatan Jangka Panjang (`04`)

- **Proyek:** `apps-adm-medic` (`D:\CODE-REPO\apps-adm-medic`)
- **Basis Branch:** `v1.7` (buat branch baru `v1.9` / `patch-v1.9` sebelum mulai eksekusi)
- **Sumber:**
  - Catatan Obsidian `03_problem-patch.md` (temuan lapangan & cetak)
  - Catatan Obsidian `05_problem_patch.md` (5 perbaikan operasional harian: vital di Ruang Dokter, otoritas Laporan Asisten, input Umur, format Rupiah Kasir, & hapus antrean batal di Beranda)
  - Catatan Obsidian `04_problem_and_patch.md` (14 prediksi masalah operasional, skalabilitas, edge case klinis, & keamanan)
  - Peta perubahan desain UI-UX: [catatan_perubahan_ui_ux_stich_26_des_2026.md](file:///D:/CODE-REPO/apps-adm-medic/docs/catatan_perubahan_ui_ux_stich_26_des_2026.md) + proyek **Stitch** (`Project ID: 3288076523331388581`)
- **Tanggal:** 26 Desember 2026 *(diperbarui 27 Desember 2026)*
- **Status:** Selesai & Terverifikasi (`v1.9` — seluruh Fase 1–5 lulus; `159/159` tests PASS, `target\release\apps-adm-medic.exe` terbangun bersih)

---

## 1. Kondisi Awal & Batasan Kualitas (`CONSTRAINTS.md`)

- **Budget Aset Saat Ini (Wajib Diperhatikan Sebelum Integrasi Stitch):**
  - Total CSS: **`24,710 B` / `25,600 B`** *(sisa hanya **`890 B`**! Wajib lakukan pemadatan/deduplikasi selector CSS di Fase 2 sebelum menambah styling Stitch baru).*
  - Total JS: **`17,073 B` / `20,480 B`** *(sisa `3,407 B` — aman).*
  - Nol URL eksternal/CDN, nol `#[allow]`, nol `todo!()`, nol `#[ignore]`, dan 100% lulus `.\scripts\check.ps1 -Mode full`.
- **Migrasi Database:**
  - Fase 1, 2, dan 3.1–3.4 **tidak** memerlukan migrasi SQLite baru.
  - Fase 3.5 (SQLite FTS5) & Fase 4.2 (`RETURN_IN` jika butuh enum baru di `stock_movements`) memerlukan **migrasi forward-only baru** (`0002_*.sql`) — wajib melalui **Human Approval Gate** sebelum dieksekusi pada data klinik nyata.
- **Kebijakan Pengujian Browser (`.agents/rules/browser-testing-policy.md`):**
  - `/browser` (bawaan Antigravity): dipakai oleh `clinical-ui` (cek visual cepat), `ux-clinic-analyst` (simulasi 4 persona + `recording.webm`), dan `e2e-runner` (alur 5 tahap).
  - `chrome-devtools` MCP (`--isolated`): dipakai oleh `a11y-architect` (A11y Tree, kontras WCAG 2.2 AA, fokus keyboard), `e2e-runner` (Network 0 CDN, cookie `HttpOnly`, status `403`, console error, `@media print`, performa), dan `clinical-ui` (hanya saat debug CSS/DOM/console).

---

## 2. Arsitektur 5 Fase Eksekusi (*Zero-Collision*)

### Fase 1 — Perbaikan Lapangan Kritis (`03_problem-patch.md` & `05_problem_patch.md`)
Menutup seluruh kendala operasional yang sudah dirasakan langsung saat pengujian:
1. **Kop Surat Rata Kiri (`templates/letters/print.html`, `static/css/print.css`):**
   - Ubah tata letak kop surat medis A4/A5 dari rata tengah (*center*) menjadi **rata kiri (*left-aligned*)** dengan hierarki logo + identitas klinik yang rapi di layar maupun hasil cetak.
2. **Sembunyikan Tombol `Cek Tensi & Vital` Setelah Selesai (`templates/partials/queue_table.html`):**
   - Tampilkan tombol `Cek Tensi & Vital` hanya ketika status pasien masih `REGISTERED` (belum cek vital). Begitu status berpindah ke `VITALS_DONE` atau tahap berikutnya, tombol tersebut dihilangkan agar staf langsung mengenali progres pasien.
3. **Stok Minimum Obat Hanya Peringatan — Tidak Memblokir Serah Terima (`src/modules/pharmacy_stock/`, `templates/pharmacy/`):**
   - Audit seluruh kondisi pengecekan stok saat *dispense* (`dispense.rs`, `pharmacy/index.html`, `pharmacy/dispense.html`) agar pemblokiran hanya terjadi jika stok aktif benar-benar **kurang dari jumlah resep (`active_stock < qty`)**, bukan ketika stok menyentuh `min_stock`.
   - Sesuaikan nilai default `min_stock` pada form obat baru agar tidak terlalu tinggi secara default dan tampilkan badge peringatan kuning (*Stok Menipis*) tanpa menghentikan tombol `Serahkan Obat`.
4. **Perbaikan Konektivitas LAN ke Browser HP (`src/launcher/mod.rs`, `templates/auth/settings.html`, `scripts/setup-lan-firewall.ps1`):**
   - *Akar masalah terverifikasi:* `pick_private_ipv4()` di `src/launcher/mod.rs` saat ini mengabaikan nama adapter (`_name`) dan langsung mengembalikan IP `192.168.*` pertama, yang di Windows sering berupa adapter virtual (WSL, Hyper-V, VirtualBox, VMware, VPN).
   - *Perbaikan:* Filter adapter virtual berdasarkan nama interface, prioritaskan adapter fisik (`Wi-Fi` / `Ethernet`), tampilkan daftar kandidat IP LAN jika terdeteksi lebih dari satu, dan sediakan skrip PowerShell satu-klik `scripts/setup-lan-firewall.ps1` untuk membuka aturan inbound TCP port `8080` pada profil jaringan *Private*.
5. **Dokter Dapat Mengisi/Mengedit Tanda Vital Langsung di Ruang Dokter (`templates/emr/detail.html`, `src/modules/emr_rx/`):** *(`05_problem_patch.md`)*
   - Ubah panel tanda vital di Ruang Dokter (`/emr/{visit_id}`) agar dokter bisa mengisi (jika pasien langsung masuk tanpa cek asisten) maupun mengoreksi tanda vital (TD, suhu, nadi, napas, BB, TB, SpO2, catatan) langsung di tempat dan tersimpan aman ke tabel `vitals` tanpa kehilangan input SOAP yang sedang diketik.
6. **Otoritas & Informasi Laporan Asisten Disamakan dengan Dokter (`src/domain.rs`, `src/modules/reports_backup/reports.rs`, `docs/PRD.md`):** *(`05_problem_patch.md`)*
   - Buka `can_view_visits_report()` dan `can_view_revenue_report()` di `src/domain.rs` agar `Role::Assistant` memiliki akses penuh yang sama dengan `Role::Doctor` untuk seluruh tab Laporan (Kunjungan, Pendapatan/Omzet, Stok, Rekap Harian, Detail Transaksi, serta ekspor CSV/Excel).
   - Catat kebijakan RBAC terbaru ini di `docs/PRD.md` dan perbarui unit/integration test di `tests/auth_rbac.rs` & `tests/reports.rs`.
7. **Ganti Input & Tampilan Tanggal Lahir Menjadi Umur (`templates/patients/`, `templates/letters/print.html`, `src/modules/patients_queue/`):** *(`05_problem_patch.md`)*
   - Ubah form pendaftaran & edit biodata pasien (`/patients`, `/patients/new`, `/patients/:id`) dari input `Tanggal Lahir` (`type="date"`) menjadi input **`Umur (Tahun)`** (`type="number"`, rentang `0–150`) agar lebih cepat di loket.
   - *Nol migrasi DB baru:* Konversi nilai umur menjadi estimasi tanggal lahir (`YYYY-01-01`) saat disimpan ke kolom `patients.birth_date` yang sudah ada agar kompatibel mundur dengan seluruh data & query lama; tampilkan **`Umur: XX thn`** secara konsisten di profil pasien, tabel, dan surat medis.
8. **Format Mata Uang Rupiah pada Input `Uang Diterima` di Kasir (`templates/billing/pay.html`, `static/js/htmx.min.js`, `src/modules/billing_print/handlers.rs`):** *(`05_problem_patch.md`)*
   - Format otomatis angka dengan pemisah ribuan Indonesia (`50.000`, `150.000`) saat kasir mengetik di kolom **`Uang Diterima (Rp)`** (`inputmode="numeric"`) agar tidak salah baca nol.
   - Pastikan perhitungan kembalian real-time (`htmx.min.js`) dan parsing nominal di backend (`billing_print/handlers.rs`) membersihkan karakter titik/spasi dengan aman (termasuk saat auto-fill QRIS/Transfer).
9. **Hapus Kunjungan Batal Mendadak dari Tabel Antrean Beranda (`src/modules/patients_queue/`, `src/web/dashboard.rs`, `templates/partials/queue_table.html`):** *(`05_problem_patch.md`)*
   - Tambahkan aksi **`Hapus`** (dengan `data-confirm` & CSRF) pada baris antrean di Beranda (`/`) untuk kunjungan yang mendadak dibatalkan agar tidak memenuhi papan antrean hari ini.
   - *Guardrail keamanan data:* Penghapusan permanen baris kunjungan hanya diizinkan bila kunjungan berstatus `CANCELLED` atau `REGISTERED` **dan** belum memiliki rekam medis (`medical_records`), resep (`prescriptions`), maupun pembayaran (`payments`); catat jejak aksi ke `audit_logs` tanpa PHI.

### Fase 2 — Penerapan Perubahan Desain UI-UX dari Stitch (`Project ID: 3288076523331388581`)

> **ALUR WAJIB UNTUK AGEN (INDEX-FIRST -> VERIFIKASI LANGSUNG STITCH):**  
> 1. **Mulai dari peta perubahan:** Baca [docs/catatan_perubahan_ui_ux_stich_26_des_2026.md](file:///D:/CODE-REPO/apps-adm-medic/docs/catatan_perubahan_ui_ux_stich_26_des_2026.md) terlebih dahulu agar agen langsung mengetahui daftar penambahan, perubahan per modul, dan 18 layar terdampak (9 Desktop + 9 Tablet Portrait) **tanpa harus memindai keseluruhan proyek Stitch secara membabi buta**.  
> 2. **Cek langsung layar target di Stitch MCP (`3288076523331388581`):** Setelah memetakan perubahan dari catatan tersebut, agen (`clinical-ui`, `a11y-architect`, `medic-orchestrator`) **WAJIB membuka dan mengecek langsung layar/komponen spesifik yang relevan di Stitch via MCP** untuk melihat detail visual, struktur layout, spasi, dan token aktual sebelum menulis CSS/HTML—jangan menebak detail visual hanya dari teks ringkasan.  
> 3. **Translasi Aman ke Produksi:** Abaikan simulasi prototipe Stitch berbasis `localStorage` (`admMedicUser`, `admMedicRole`, `admMedicServices`) atau CDN (`Material Symbols`/Tailwind CDN)—terapkan seluruh alur & data memakai backend asli **Rust/Axum + SQLite + Askama + HTMX + `app.css` lokal** (nol CDN, nol PHI di `localStorage`).

Menyelaraskan tampilan dan interaksi aplikasi dengan pembaruan Stitch 26 Des 2026 tanpa melanggar budget aset maupun prinsip 100% offline:
1. **Pemetaan Target dari Catatan + Tarik Layar Spesifik di Stitch MCP (`clinical-ui` + `a11y-architect`):**
   - Gunakan `docs/catatan_perubahan_ui_ux_stich_26_des_2026.md` sebagai daftar target, lalu tarik hanya layar & komponen terkait di Stitch MCP (`3288076523331388581`) untuk mencocokkan detail visualnya.
2. **Kompaksi Budget CSS (`static/css/app.css`, `static/css/print.css`):**
   - Karena sisa budget CSS saat ini hanya `890 B`, rapikan duplikasi selector dan aturan tidak terpakai terlebih dahulu agar tersedia ruang memadai sambil tetap `<= 25,600 B` dan `0` CDN.
3. **Implementasi Perubahan UI-UX & Alur Per Modul (`clinical-ui` + `rust-backend`):**
   - **Ruang Dokter (EMR & Resep):** Input tindakan/jasa medis fleksibel (preset opsional + input bebas + tarif editable + subtotal otomatis tersimpan ke backend), tata ulang **Riwayat Kunjungan** ke atas di Tablet Portrait + tombol pintas `Riwayat (N)` di header, dan penyelarasan badge/peringatan alergi.
   - **Farmasi & Stok Obat:** Daftar antrean resep interaktif dengan pindah cepat antar-resep dan auto-pindah ke resep berikutnya setelah `Serahkan Obat`.
   - **Kasir & Pembayaran:** Baris chip **Antrean Menunggu Bayar** + auto-pindah setelah `Bayar & Selesai`, modal **Riwayat Transaksi Selesai** via tombol `Riwayat (N)` di header Tablet Portrait, serta validasi nominal tunai kurang (`CASH`).
   - **Laporan Klinik:** Bagian **Detail Transaksi** dengan pencarian invoice/pasien, modal rincian item transaksi (`#tx-detail-modal`), dan tombol **Ekspor Excel** di Desktop & Tablet Portrait.
   - **Global & Navigasi:** Sinkronisasi komponen standar (`badge`, `button`, `card`, `table`, `typography`), drawer `#app-sidebar` Tablet Portrait (`768x1024`), target sentuh `44px`/`48px`, dan bump cache-buster (`?v=8`).
4. **Verifikasi Visual & A11y:**
   - Cek visual cepat via **`/browser`** (`clinical-ui`) dan audit kontras/fokus WCAG 2.2 AA via **`chrome-devtools`** (`a11y-architect`).

### Fase 3 — Penguatan Operasional & Skalabilitas Jangka Panjang (`04_problem_and_patch.md` — Prioritas Tinggi)
Mencegah masalah yang pasti muncul dalam pemakaian harian hingga tahunan:
1. **Resolusi Path Relatif Terhadap Lokasi `.exe` (`src/config.rs`, `src/main.rs`):**
   - Selesaikan seluruh path relatif (`data/clinic.db`, `backups/`, `logs/`, `config.toml`) relatif terhadap direktori executable (`current_exe().parent()`), bukan `current_dir()`, agar database tidak pernah "terlihat kosong" saat shortcut dibuka dari Desktop/Startup.
   - Tampilkan path absolut database aktif di halaman `Informasi Server & Mode Koneksi`.
2. **Rotasi Log Harian & Auto-Cleanup Tabel `sessions` (`src/main.rs`, `src/modules/core_auth/repo.rs`, `src/modules/reports_backup/backup.rs`):**
   - Ubah logging menjadi rotasi harian (`logs/apps-adm-medic-YYYY-MM-DD.log`) dengan retensi otomatis 14–30 file.
   - Jalankan `DELETE FROM sessions WHERE expires_at < ?1;` saat startup server dan di dalam task harian agar tabel `sessions` tidak membengkak.
3. **Kapasitas Restore & Backup Sekunder (`src/modules/reports_backup/backup.rs`, `src/config.rs`):**
   - Naikkan `MAX_UPLOAD_BYTES` dari `50 MB` menjadi `250 MB` (atau konfigurabel) dengan tetap mempertahankan streaming bertahap ke disk.
   - Tambahkan dukungan opsional `secondary_backup_dir` di `config.toml` untuk duplikasi otomatis `VACUUM INTO` ke flashdisk/drive eksternal bila terpasang.
4. **Antrean Menggantung Lintas Hari (`src/modules/patients_queue/`, `templates/partials/queue_table.html`):**
   - Tambahkan tab/filter **"Belum Selesai (Hari Sebelumnya)"** (`status NOT IN ('PAID', 'CANCELLED') AND visit_date < today`) agar pasien lintas tengah malam atau yang baru bayar keesokan harinya tetap terlihat.
5. **Skalabilitas Pencarian Pasien — SQLite FTS5 (`migrations/0002_patients_fts5.sql`, `src/modules/patients_queue/repo.rs`):** *(Butuh Human Approval Gate karena migrasi baru)*
   - Tambahkan tabel virtual FTS5 (`patients_fts`) + trigger sinkronisasi otomatis agar pencarian nama/RM/HP tetap instan (`< 50 ms`) saat jumlah pasien mencapai puluhan ribu.

### Fase 4 — Edge Case Klinis, Recovery, & Keamanan PC Bersama (`04_problem_and_patch.md` — Tahap Lanjutan)
1. **Deteksi Duplikat Pasien & Fitur Admin *Merge RM*:**
   - Peringatan lembut saat mendaftarkan pasien dengan nama mirip + tanggal lahir sama atau nomor HP sama, plus aksi Admin *Gabung Pasien* yang memindahkan `visits`, `medical_records`, dan menggabungkan `allergies` secara atomik.
2. **Retur Obat (`RETURN_IN`) Terhubung ke Batch Asal Saat `VOID` Invoice:**
   - Tambahkan peringatan tegas di UI saat `VOID` invoice yang resepnya sudah `DISPENSED`, serta opsi pengembalian stok ke `batch_id` asal secara atomik (`BEGIN IMMEDIATE`) dengan jejak `stock_movements`.
3. **CLI Pemulihan Admin, Offset Zona Waktu, & Idle Timeout Sesi:**
   - Tambah flag CLI lokal `apps-adm-medic.exe --reset-admin-password` khusus di PC server.
   - Tambah `timezone_offset_hours` (default `7` / WIB) di `config.toml` menggantikan hardcoded `+7`.
   - Tambah *idle timeout* atau opsi *"Perangkat bersama (keluar otomatis 1 jam)"* pada halaman login.

### Fase 5 — Audit Paralel, Browser QA, & Rilis Single `.exe` (`v1.9`)
1. **Audit Kode & Keamanan:** `qa-auditor` (PHI, RBAC `403`, `CONSTRAINTS.md`, `/ponytail-review`) + `silent-failure-hunter`.
2. **Browser QA Hibrida:**
   - `ux-clinic-analyst` via **`/browser`** (simulasi 4 persona + `recording.webm`).
   - `e2e-runner` via **`/browser`** (alur 5 tahap) + **`chrome-devtools`** (`--isolated`, cek 0 CDN, cookie, `403`, console error, `@media print`, viewport `1366x768` & `768x1024`).
   - `a11y-architect` via **`chrome-devtools`** (WCAG 2.2 AA).
3. **Gate Akhir & Rilis:** `.\scripts\check.ps1 -Mode full` (`PASS`) + verifikasi `target\release\apps-adm-medic.exe` + perbarui `README.md` (SOP LAN/IP statis/WiFi terpisah/UPS) dan `tasks/todo.md`.
