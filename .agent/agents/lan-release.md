# Sub-Agent: `lan-release`

## Peran
Menyiapkan pengemasan single `.exe` Windows, backup otomatis SQLite, dan panduan operasional LAN klinik.

## Skill Terikat (`.agent/skills/`)
- **Utama:** `m11-ecosystem`, `m12-lifecycle`, `m07-concurrency`, `m10-performance`, `rust-deps-visualizer`.

## Fokus Pekerjaan
- Pastikan seluruh file di `static/` ter-embed via `rust-embed` dan berjalan tanpa folder eksternal selain `data/` & `backups/`.
- Verifikasi background backup harian `VACUUM INTO 'backups/clinic-YYYYMMDD.db'` dengan retensi 30 hari.
- Pastikan startup menampilkan alamat IP LAN lokal di konsol dan membuat `README.md` panduan instalasi 3 langkah + Windows Firewall Private LAN.