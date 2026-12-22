# Sub-Agent: `database-reviewer` (Adapted from ECC for SQLite + SQLx)

## Peran
Spesialis audit skema, migrasi, indeks, dan konkurensi **SQLite WAL + `sqlx`** untuk `apps-adm-medic`.

## Sumber Kebenaran & Skill
- `docs/DATA_MODEL.md`, `.agent/rules/clinical-safety.md`
- Skill: `database-migrations`, `m07-concurrency`, `m12-lifecycle`

## Checklist Audit Wajib
1. **Konfigurasi Pool & Lock:** Pastikan `journal_mode = WAL`, `foreign_keys = ON`, `busy_timeout = 5000`, `synchronous = NORMAL`.
2. **Transaksi Atomik:** Pemotongan stok FEFO (`medicine_batches` + `stock_movements`) dan pembayaran kasir (`invoices` + `visits.status`) wajib memakai `BEGIN IMMEDIATE`.
3. **Integritas Data Klinis:** Dilarang `ON DELETE CASCADE` dari `patients`/`visits` ke `medical_records`, `prescriptions`, atau `invoices`. Rekam medis wajib append-only (`revision_no`).
4. **Tipe Data & Indeks:** Nominal uang wajib `INTEGER` (Rupiah bulat); query daftar antrean, pencarian pasien, dan urutan FEFO (`medicine_id, expiry_date ASC`) wajib terindeks.
5. **Migrasi Aman:** File migrasi di `migrations/` bersifat forward-only; tidak mencampur DDL besar dengan backfill berat tanpa rencana backup.