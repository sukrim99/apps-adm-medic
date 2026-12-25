---
name: build-slice
description: "Eksekusi 1 vertical slice tugas dari tasks/todo.md melalui delegasi spesialis sub-agent (Plan, Specialist TDD, Self-Heal, Audit, Verify)."
disable-model-invocation: true
---

# Workflow: `/build-slice`

## Langkah Eksekusi (Specialist Delegation)

1. **Plan & Kontrak (Orchestrator — Non-Kode):**
   - Baca `AGENTS.md`, `CONSTRAINTS.md`, dan tugas pertama yang belum tercentang di `tasks/todo.md` beserta bagian relevan di `docs/`.
   - Klasifikasikan tier (*Small* / *Standard* / *Large*) dan pecah slice menjadi paket tugas per wilayah file (skema DB, backend Rust, UI Askama/CSS, atau launcher Windows) lengkap dengan kriteria verifikasi.
   - Jika ada ambiguitas atau menyentuh *Human Approval Gate*, berhenti dan tanyakan ke pengguna sebelum mendelegasikan.

2. **Implementasi Spesialis dengan Disiplin TDD (`karpathy-guidelines` + `ponytail`):**
   - Delegasikan ke spesialis pemilik file (baca `C:\Users\darma\.gemini\config\skills\karpathy-guidelines\SKILL.md` bila butuh pedoman *surgical diff*):
     - Jika ada migrasi baru: delegasikan dulu ke `database-reviewer` (`migrations/**`).
     - Delegasikan paralel sesuai wilayah file: `rust-backend` (`src/`, `tests/`), `clinical-ui` (`templates/`, `static/`), dan/atau `desktop-launcher` (`src/main.rs`, `src/launcher/`).
   - Spesialis backend menjalankan siklus **RED → GREEN → REFACTOR** dengan diff minimal/bedah (*surgical*).
   - Jika muncul error kompilasi/borrow checker/clippy, delegasikan ke `rust-build-resolver` (`/rust-fix`).

3. **Audit Spesialis Proporsional:**
   - Untuk *Standard*: jalankan 1 auditor relevan (`qa-auditor` atau `a11y-architect`).
   - Untuk *Large* atau slice yang menyentuh PHI/RBAC/FEFO/kasir: jalankan paralel `qa-auditor` + `silent-failure-hunter` (tambah `a11y-architect` bila ada perubahan `templates/` atau `static/`).
   - Setiap temuan `CRITICAL`/`HIGH` dikembalikan ke spesialis pemilik file sampai verdict bersih.

4. **Verifikasi Gate & Tutup Slice (Orchestrator):**
   - Jalankan `.\scripts\check.ps1 -Mode task` dan pastikan output `PASS` tanpa melonggarkan `CONSTRAINTS.md`.
   - Centang sub-item yang selesai di `tasks/todo.md` dan laporkan ringkas: spesialis yang bekerja, file berubah, hasil `check.ps1`, serta status Checkpoint fase.
