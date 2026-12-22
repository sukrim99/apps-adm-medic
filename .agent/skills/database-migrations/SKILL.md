---
name: database-migrations
description: Pola migrasi SQLite aman dengan sqlx::migrate!(): forward-only, backup pra-migrasi, pemisahan DDL & backfill, dan pengujian pada database terisi data.
origin: Adapted from ECC (database-migrations)
---

# Database Migration Patterns (SQLite + `sqlx`)

## Kapan Digunakan
Setiap kali membuat atau mengubah file di `migrations/` (`0001_init.sql`, `0002_*.sql`, dst.).

## Prinsip Wajib
1. **Forward-Only:** Jangan mengedit file migrasi yang sudah dijalankan di klinik; selalu buat file migrasi baru berurutan.
2. **Backup Sebelum Migrasi:** Sebelum rilis versi baru ke PC klinik, pastikan backup `VACUUM INTO` tersedia.
3. **Batasan SQLite `ALTER TABLE`:** Perubahan kolom/constraint kompleks di SQLite gunakan pola buat tabel baru -> salin data -> swap nama dalam transaksi dengan `PRAGMA foreign_keys = OFF` sementara lalu verifikasi `PRAGMA foreign_key_check`.
4. **Test Migrasi Wajib:** Setiap migrasi baru diuji di `cargo test` mulai dari database kosong (`sqlite::memory:`) hingga skema terbaru.