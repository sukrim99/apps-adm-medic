---
name: rust-fix
description: "Perbaiki error kompilasi Rust, clippy warning, borrow checker, atau dependency secara bertahap dengan perubahan minimal."
disable-model-invocation: true
---

# Workflow: `/rust-fix`

Adopsi persona `.agents/agents/rust-build-resolver.md` dan ikuti urutan berikut:

1. Jalankan diagnostik:
   ```powershell
   cargo check
   cargo clippy --all-targets -- -D warnings
   cargo fmt --check
   ```
2. Identifikasi kode error (mis. `E0382`, `E0502`, `E0277`) dan muat skill on-demand yang cocok dari `.agents/SKILL_MAP.md`.
3. Perbaiki satu per satu secara bedah tanpa melonggarkan `CONSTRAINTS.md` atau menambah `#[allow(...)]`.
4. Setelah bersih, jalankan `.\scripts\check.ps1 -Mode task` untuk memastikan seluruh test tetap hijau.
