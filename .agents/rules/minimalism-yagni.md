---
trigger: model_decision
description: "Aktifkan saat merancang modul, menambah abstraksi atau crate, atau mereview diff di apps-adm-medic agar tetap minimalis, YAGNI, hemat aset (CSS <= 25 KB, JS <= 20 KB), tanpa memangkas keselamatan klinis, RBAC, atau test."
---

# Minimalisme & YAGNI (`apps-adm-medic` — Adaptasi Ponytail)

Aturan ini menjaga kode Rust, template Askama, CSS, dan HTMX tetap ramping, mudah dirawat, dan ringan untuk perangkat klinik ber-RAM rendah.

## Hierarki Prioritas

**`.agents/rules/clinical-safety.md`, `.agents/rules/rust-standards.md`, dan `CONSTRAINTS.md` selalu menang di atas aturan ini.** Minimalisme berlaku pada struktur, abstraksi, dan dependensi—bukan pada keamanan data pasien atau integritas transaksi.

## Prinsip Kerja (YAGNI & Smallest Complete Diff)

1. **Stdlib & Platform-First:** Utamakan Rust `std`, fitur bawaan `axum`, `sqlx`, `askama`, HTML semantik, dan HTMX sebelum menambah crate di `Cargo.toml` atau menulis helper custom.
2. **Smallest Complete Diff:** Batasi perubahan hanya pada file yang memang dibutuhkan vertical slice aktif di `tasks/todo.md`. Hindari refactor kosmetik atau pembersihan liar di luar scope task.
3. **Anti Over-Abstraction:** Jangan membuat trait generik, wrapper berlapis, atau utilitas untuk logika yang baru dipakai di satu tempat. Tunggu pola nyata berulang sebelum mengabstraksi, kecuali yang secara eksplisit diwajibkan `rust-standards.md` (seperti tipe domain klinis atau isolasi transaksi).
4. **Hemat Aset & Memori:** Jaga anggaran ukuran aset (`CONSTRAINTS.md`: CSS ≤ 25 KB, JS ≤ 20 KB, HTML ≤ 50 KB) dan nol permintaan CDN eksternal.

## Batas Bawah Non-Negosiasi (Dilarang Dipangkas)

Jangan pernah menyederhanakan atau menghapus hal berikut atas nama keringkasan:
- Validasi input di *trust boundary* dan otorisasi RBAC 4 role di server.
- Penanganan error pencegah kehilangan data (SQLite WAL, `BEGIN IMMEDIATE`, transaksi atomik FEFO & kasir, rekam medis *append-only*, serta `audit_logs`).
- Proteksi PHI (nol PHI di log/error/URL/localStorage) dan banner alergi *non-dismissable*.
- Standar aksesibilitas (`frontend-a11y`: kontras WCAG AA, target klik ≥ 44px, navigasi keyboard, istilah awam).
- Integration test untuk jalur berisiko (RBAC `403`, transisi 5 tahap kunjungan, stok FEFO, perhitungan kasir).

## Konvensi Utang Teknis (`shortcut:`)

Jika secara sadar memilih jalan paling sederhana untuk V1 (misalnya menyederhanakan bagian yang memang ditunda ke V2), tandai dengan komentar eksplisit agar mudah dilacak saat `/review-diff`:
- Rust: `// shortcut: <alasan singkat & batasannya>`
- Template Askama/HTML: `<!-- shortcut: <alasan singkat & batasannya> -->`
