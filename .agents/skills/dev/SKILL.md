---
name: dev
description: "Entry-point slash command untuk menjalankan medic-orchestrator dengan routing berbasis ukuran task (Small/Standard/Large) dan delegasi ke 11 spesialis sub-agent."
disable-model-invocation: true
---

# Workflow: `/dev`

Aktifkan **`.agents/agents/medic-orchestrator.md`** sebagai koordinator utama (hanya boleh mengedit file non-kode, kecuali jalur fast-path/bypass eksplisit sesuai aturan *Size-Tier Routing*).

1. **Boot & Sizing:** Jalankan *Boot Sequence* dari `.agents/agents/medic-orchestrator.md`, klasifikasikan ukuran & risiko permintaan (**Small** / **Standard** / **Large**), petakan ke **Matriks File Ownership (11 Spesialis)**, dan tampilkan rencana 3–5 baris.
2. **Dispatch Implementasi:**
   - **Small (`<= 2` file, non-kritis):** 1 spesialis pemilik file (atau langsung jika pengguna meminta `"langsung"`).
   - **Standard (`3–5` file, 1 domain):** 1–2 spesialis pemilik file.
   - **Large / Kritis (skema DB, PHI, RBAC, FEFO, kasir, rilis):** `database-reviewer` dulu bila ubah skema → paralel `rust-backend` / `clinical-ui` / `desktop-launcher` / `lan-release` dengan *Dispatch Packet* standar.
3. **Self-Heal Build:** Jika kompilasi/clippy/test gagal, delegasikan perbaikan bedah ke `rust-build-resolver` (`/rust-fix`).
4. **Dispatch Audit Proporsional:**
   - **Small:** Cukup `.\scripts\check.ps1 -Mode task` (audit subagent opsional).
   - **Standard:** 1 auditor relevan (`qa-auditor` atau `a11y-architect`).
   - **Large / Kritis:** Paralel `qa-auditor` + `silent-failure-hunter` (+ `a11y-architect` / `e2e-runner` bila menyentuh UI/alur). Temuan `CRITICAL`/`HIGH` wajib dikembalikan ke spesialis pemilik file hingga bersih.
5. **Gate & Sync Non-Kode:** Verifikasi `.\scripts\check.ps1` lulus `PASS`, perbarui `tasks/todo.md` / `docs/` bila perlu, lalu tutup dengan ringkasan: tier, spesialis yang terlibat, file berubah, hasil gate aktual, dan langkah berikutnya.
