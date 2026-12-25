---
name: review-diff
description: "Review perubahan kode pada 4 sumbu (Spec, Rust Quality/Floor Guard, Clinical Safety/PHI, dan Minimalism/YAGNI) dengan severity tiers ECC."
disable-model-invocation: true
---

# Workflow: `/review-diff`

Adopsi persona `.agents/agents/qa-auditor.md` dan muat `.agents/rules/rust-standards.md`, `.agents/rules/clinical-safety.md`, `.agents/rules/minimalism-yagni.md`, serta skill `coding-guidelines`, `m15-anti-pattern`, `unsafe-checker`.

## Langkah Eksekusi

1. Ambil perubahan aktual via `git status` dan `git diff`.
2. **Sumbu 1 — Spec & Domain Compliance:** Cocokkan dengan acceptance criteria `tasks/todo.md`, state machine `docs/DATA_MODEL.md`, dan pastikan nol scope creep V2.
3. **Sumbu 2 — Rust Quality & Floor Guard (`CONSTRAINTS.md`):** Cek nol pelonggaran `CONSTRAINTS.md`/`check.ps1`, nol `unwrap()` di jalur HTTP, nol blocking di async, nol wildcard `_ =>` pada enum klinis, nol `#[allow(...)]` baru.
4. **Sumbu 3 — Clinical Safety & PHI Protection:** Cek nol PHI di log/error/URL/localStorage, banner alergi non-dismissable, nol hard-delete/cascade-delete pada data medis, transaksi FEFO & kasir atomik, dan entri `audit_logs`.
5. **Sumbu 4 — Minimalism, YAGNI & `shortcut:` Ledger:** Cek apakah diff bisa lebih ringkas tanpa memangkas keselamatan/test, pastikan nol dependency crate baru tanpa persetujuan, nol abstraksi sekali pakai, dan daftarkan setiap komentar `shortcut:` baru yang muncul di diff.
6. Keluarkan laporan berjenjang (`CRITICAL` / `HIGH` / `MEDIUM`) diakhiri verdict: **`SAFE TO DEPLOY`**, **`NEEDS FIXES`**, atau **`BLOCK — PATIENT SAFETY / SECURITY RISK`**.
