# AGENTS.md — `apps-adm-medic`

Panduan utama untuk AI coding agent yang bekerja pada repositori **`apps-adm-medic`** (Aplikasi Web Administrasi Klinik Praktik Mandiri Dokter Umum berbasis Rust + SQLite, berjalan 100% lokal di LAN sebagai single `.exe`).

## Context Pointers (Baca Sesuai Tugas)

Jangan memuat semua dokumen sekaligus. Baca dokumen spesifik berikut saat menyentuh area terkait:

- **Intent & Batasan Utama:** `docs/intent/apps-adm-medic.md` — baca saat memulai sesi baru atau mengecek apakah fitur masuk V1 atau di luar ruang lingkup.
- **Kebutuhan Produk, Role & Alur Klinik:** `docs/PRD.md` — baca saat membangun fitur, cek hak akses RBAC (4 role), atau memverifikasi acceptance criteria.
- **Arsitektur Teknis, Stack & Keamanan:** `docs/ARCHITECTURE.md` — baca saat membuat modul Rust, routing Axum, auth, cetak, ekspor, atau build single `.exe`.
- **Skema Database & State Machine:** `docs/DATA_MODEL.md` — baca sebelum menulis migrasi SQL, query `sqlx`, atau mengubah status kunjungan/stok obat.
- **Desain UI/UX, Layout & Cetak:** `docs/UI_UX_SPEC.md` — baca sebelum membuat template Askama, CSS, interaksi HTMX, atau layout cetak struk/surat.
- **Rencana & Daftar Tugas Aktif:** `tasks/plan.md` dan `tasks/todo.md` — baca untuk memilih tugas berikutnya sesuai urutan dependensi dan memperbarui status checklist.

## Ringkasan Arsitektur & Stack

- **Bahasa & Runtime:** Rust (Edition 2021+, stable toolchain).
- **Web Framework:** `axum` + `tokio`.
- **Template & Frontend:** `askama` (server-side HTML) + `htmx` (lokal, tanpa CDN) + CSS ringan buatan sendiri (tanpa bundler Node/npm wajib).
- **Database:** SQLite (`sqlx` dengan WAL mode, foreign keys aktif, migrasi tertanam).
- **Packaging:** `rust-embed` untuk aset statis sehingga distribusi ke PC klinik cukup **1 file `.exe`** + 1 folder data lokal.
- **Target Perangkat:** Browser standar pada PC/laptop/tablet lama (RAM kecil) di jaringan WiFi/LAN lokal (offline-first).

## Perintah Utama (Windows PowerShell)

```powershell
# Jalankan mode development
cargo run

# Cek kompilasi & lint ketat
cargo check
cargo clippy --all-targets -- -D warnings
cargo fmt --check

# Jalankan seluruh pengujian (unit & integrasi)
cargo test

# Build rilis single binary (.exe)
cargo build --release
```

## Batasan Agen (Boundaries)

### Always Do
- Verifikasi hak akses role (RBAC) di sisi server pada setiap route handler, bukan hanya menyembunyikan tombol di UI.
- Gunakan parameterisasi query `sqlx` untuk mencegah SQL injection dan jalankan transaksi SQLite untuk operasi stok obat dan pembayaran kasir.
- Pastikan seluruh aset frontend (CSS, HTMX, ikon SVG) dimuat secara lokal via `rust-embed` tanpa ketergantungan internet/CDN.
- Jalankan `cargo test` dan `cargo clippy` sebelum menandai tugas selesai di `tasks/todo.md`.
- Catat setiap perubahan penting pada data medis, stok obat, atau transaksi kasir ke tabel `audit_logs`.

### Ask First
- Menambah dependency crate baru di `Cargo.toml` yang belum tercantum di `docs/ARCHITECTURE.md`.
- Mengubah skema tabel atau enum status kunjungan yang sudah berjalan di migrasi sebelumnya.
- Menambahkan fitur di luar ruang lingkup V1 (mis. integrasi SATUSEHAT, BPJS PCare, cloud sync, multi-cabang).

### Never Do
- Jangan menggunakan framework SPA berat (React/Angular/Vue penuh) atau library CSS/JS yang memuat skrip dari CDN eksternal.
- Jangan menghapus atau menimpa permanen data rekam medis pasien (`medical_records` bersifat append/revisi berjejak, bukan hard-delete).
- Jangan menyimpan password dalam bentuk plaintext atau hardcode kredensial/secret di kode sumber.
- Jangan melewatkan atau menghapus test yang gagal demi membuat build hijau.

## Konvensi Kode & Bahasa

- **Kode & Identifier:** Bahasa Inggris (`snake_case` untuk fungsi/modul/kolom DB, `PascalCase` untuk struct/enum).
- **UI, Pesan Error Pengguna & Cetakan:** Bahasa Indonesia sehari-hari yang jelas, ramah pengguna awam, tanpa istilah teknis/developer.
- **Error Handling:** Gunakan `AppError` terpusat yang memetakan error internal menjadi halaman/fragment HTML ramah pengguna (untuk browser/HTMX) dan mencatat detail teknis di log server.
- **Prinsip Pengujian:** Setiap vertical slice minimal memiliki test integrasi database/handler untuk alur sukses dan penolakan RBAC.

## Kontrak Kualitas & Workflow Agentic

- **Master Orchestrator:** Gunakan `.agents/agents/medic-orchestrator.md` (slash skill `/dev`) untuk mengatur seluruh siklus build, revisi, bugfix, audit, rilis LAN, dan handoff dengan routing berbasis ukuran task (*Small* / *Standard* / *Large*).

- **Quality Bar & Floor Guard:** Baca `CONSTRAINTS.md` sebelum menulis kode. Jalankan `powershell -ExecutionPolicy Bypass -File scripts/check.ps1 -Mode task` sebelum menandai tugas selesai.
- **Slash Workflow & Sub-Agent:** Ikuti slash skill di `.agents/skills/` (`/dev`, `/build-slice`, `/verify`, `/review-diff`, `/rust-fix`, `/handoff`) dan pembagian peran di `.agents/agents/`.
