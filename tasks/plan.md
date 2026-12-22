# Implementation Plan (Roadmap) — `apps-adm-medic` V1

Source spec: `docs/PRD.md`, `docs/ARCHITECTURE.md`, `docs/DATA_MODEL.md`, `docs/UI_UX_SPEC.md`

## Overview

Pembangunan `apps-adm-medic` V1 dilakukan secara **vertical slice** dalam 3 fase (12 tugas kecil-menengah), dimulai dari fondasi Rust + SQLite + Auth/RBAC + UI shell, dilanjutkan seluruh alur operasional pasien datang–pulang, dan diakhiri surat medis, laporan ekspor Excel/CSV, auto-backup, serta build single `.exe` LAN.

## Keputusan Arsitektur Kunci

- **Single Binary Rust (`axum` + `askama` + `htmx` + `rust-embed` + `sqlx` SQLite):** Nol instalasi database terpisah di PC klinik, ringan di perangkat jadul, 100% offline LAN.
- **SQLite WAL + Transaksi Atomik:** Aman diakses bersamaan oleh 4 role dan menjamin pemotongan stok FEFO tidak pernah menghasilkan stok negatif.
- **Server-Side RBAC + Audit Log:** Hak akses 4 role divalidasi di handler Axum, seluruh aksi medis/stok/kasir tercatat di `audit_logs`.
- **Print via Browser CSS (`print.css`):** Mendukung printer thermal 58/80mm dan surat A4/A5 tanpa ketergantungan driver printer di server.

## Fase & Urutan Tugas

### Fase 1: Fondasi, Autentikasi & UI Shell (`core-auth`)
- [x] Task 1: Inisialisasi proyek Cargo, konfigurasi, pool SQLite (WAL), & migrasi skema awal (`0001_init.sql`)
- [x] Task 2: Embedded static assets (`app.css`, `print.css`, `htmx.min.js`) & base layout shell Askama
- [x] Task 3: Setup Awal Klinik, Login/Logout (Argon2id + Cookie Sesi + CSRF), RBAC middleware, & Manajemen User (Admin)

**Checkpoint 1 (Fondasi):** `cargo clippy` & `cargo test` hijau; 4 role bisa login, menu tampil sesuai role, akses lintas role ditolak `403`.

### Fase 2: Alur Operasional Inti (`patients-queue` → `pharmacy-stock` → `vitals-triage` → `emr-rx` → `billing-print`)
- [x] Task 4: Master Pasien (auto No. RM + pencarian cepat HTMX) & Pendaftaran Antrean Harian (`REGISTERED`)
- [x] Task 5: Master Obat, Stok Masuk per Batch/Expired, & Peringatan Stok Kritis/Kedaluwarsa
- [x] Task 6: Pemeriksaan Awal & Tanda Vital Asisten (`REGISTERED` → `VITALS_DONE`) + Sinkron Alergi
- [x] Task 7: Ruang Dokter — Rekam Medis SOAP (append-only revisi), Riwayat Pasien, Tindakan & Resep (`VITALS_DONE` → `EXAMINED`)
- [x] Task 8: Penyerahan Obat Farmasi dengan Algoritma FEFO & Kartu Stok (`EXAMINED` → `DISPENSED`)
- [x] Task 9: Kasir Pembayaran, Tarif Jasa, Hitung Kembalian, & Cetak Struk Thermal/A4 (`DISPENSED` → `PAID`)

**Checkpoint 2 (Alur Inti End-to-End):** Satu pasien dapat melewati seluruh 5 tahap (`REGISTERED` → `PAID`) lintas 4 akun role dengan transaksi atomik dan cetak struk rapi.

### Fase 3: Surat Medis, Laporan, Backup & Rilis LAN (`billing-print`, `reports-backup`)
- [x] Task 10: Penerbitan & Cetak Surat Keterangan Sakit, Surat Sehat, dan Surat Rujukan (A4/A5)
- [x] Task 11: Laporan Harian/Bulanan (Kunjungan, Pemasukan, Stok) + Ekspor Excel (`.xlsx`) & CSV
- [x] Task 12: Backup Otomatis Harian SQLite (`VACUUM INTO`), Tombol Backup Manual, & Build Rilis Single `.exe` + Panduan LAN

**Checkpoint 3 (Siap Pakai V1):** Semua kriteria keberhasilan di `docs/PRD.md` terpenuhi, uji offline di jaringan LAN/browser perangkat lama berhasil, binary rilis `.exe` siap dijalankan.

## Risiko & Mitigasi

| Risiko | Dampak | Mitigasi |
|---|---|---|
| Bentrok tulis SQLite saat 4 staf akses bersamaan | Tinggi | Aktifkan `WAL` + `busy_timeout = 5000` + transaksi `BEGIN IMMEDIATE` untuk FEFO & kasir. |
| Browser PC jadul tidak mendukung fitur CSS/JS modern | Sedang | Pakai CSS standar (Flex/Grid dasar), system font, dan HTMX v1/v2 versi kompatibel tanpa ES module rumit. |
| Salah potong stok saat obat hampir kedaluwarsa | Tinggi | Unit test khusus FEFO (multi-batch, stok kurang, batch kedaluwarsa dilewati, rollback atomik). |
| Data klinik hilang jika PC rusak | Tinggi | Auto-backup harian `VACUUM INTO` ke folder `backups/` + tombol unduh backup manual bagi Admin. |