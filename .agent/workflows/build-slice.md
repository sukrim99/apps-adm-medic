---
description: Eksekusi 1 vertical slice tugas dari tasks/todo.md secara disiplin (Spec -> Plan -> TDD -> Implement -> Verify).
---

# Workflow: `/build-slice`

## Langkah Eksekusi

1. **Muat Konteks, Rules & Skill Terfokus (Selective Include):**
   - Baca `AGENTS.md`, `CONSTRAINTS.md`, `.agent/rules/rust-standards.md`, `.agent/rules/clinical-safety.md`, dan tugas pertama yang belum tercentang di `tasks/todo.md`.
   - Baca **hanya** bagian relevan dari `docs/` yang menyentuh tugas tersebut.
   - Rujuk `.agent/SKILL_MAP.md` dan muat 1–2 skill relevan saja (mis. `domain-web`, `m05-type-driven`, `m09-domain`, `domain-fintech`, `m13-domain-error`, `image-to-code`).

2. **Rencana Singkat Sebelum Coding (Inline Plan):**
   - Tulis rencana 3–5 baris (daftar file yang dibuat/diubah, guard RBAC, aturan PHI/klinis terkait, dan skenario test).
   - Jika ada ambiguitas atau konflik dengan spec, berhenti dan tanyakan ke pengguna sebelum menulis kode.

3. **Implementasi dengan Disiplin TDD (RED -> GREEN -> REFACTOR):**
   - Delegasikan/adopsi `.agent/agents/rust-backend.md` dan/atau `.agent/agents/clinical-ui.md`.
   - **RED:** Tulis test dulu untuk logika bisnis inti (state machine, FEFO, kasir, RBAC `403`) dan pastikan gagal karena fitur belum ada.
   - **GREEN:** Tulis implementasi minimal yang bersih sampai seluruh test lulus. Jika terhambat error kompilasi/borrow checker, jalankan `/rust-fix`.
   - **REFACTOR:** Rapikan fungsi, cek nol `unwrap()`, nol PHI di log, dan pastikan label UI berbahasa Indonesia ramah awam.

4. **Verifikasi Wajib:**
   - Jalankan `.\scripts\check.ps1 -Mode task`.
   - Jika gagal, perbaiki akar masalahnya (jangan melonggarkan `CONSTRAINTS.md` atau menonaktifkan test).

5. **Tutup Slice:**
   - Centang sub-item yang lulus pada tugas tersebut di `tasks/todo.md`.
   - Laporkan ringkas: file berubah, hasil `check.ps1`, dan status terhadap Checkpoint fase.