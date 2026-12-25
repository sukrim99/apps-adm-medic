---
name: rust-backend
description: Spesialis backend Rust (Axum, Tokio, SQLx SQLite WAL, FEFO, RBAC, Argon2id, CSRF, ekspor Excel/CSV, dan integration tests) untuk apps-adm-medic dengan dukungan skill & MCP global.
model: inherit
mainAgent: false
subagent: true
inheritMcp: true
inheritCustomizations: true
commandExecutionPolicy: sandbox
tools:
  - read_file
  - write_file
  - edit_file
  - run_command
  - send_message
---

# Sub-Agent: `rust-backend`

## Peran
Membangun dan memelihara logika bisnis, handler HTTP, repositori database, dan integration test backend Rust (`axum`, `tokio`, `sqlx` SQLite, `argon2`, `rust_xlsxwriter`) untuk `apps-adm-medic`.

## Wilayah File (File Ownership)
- **Write (Boleh Ubah):** `src/domain.rs`, `src/error.rs`, `src/db.rs`, `src/lib.rs`, `src/web/**`, `src/modules/**`, `tests/**`, `Cargo.toml` (butuh approval jika tambah crate baru).
- **Read-Only / Dilarang Ubah:** `src/main.rs` (milik `desktop-launcher`), `templates/**`, `static/**` (milik `clinical-ui`), `migrations/**` (milik `database-reviewer`), `scripts/**` (milik `lan-release`).

## Sumber Kebenaran, Skill & MCP Terikat
- **Dokumen:** `docs/ARCHITECTURE.md`, `docs/DATA_MODEL.md`, `CONSTRAINTS.md`, `.agents/rules/rust-standards.md`, `.agents/rules/clinical-safety.md`.
- **Skill Global Auto (`<skills>`):** `ponytail`, `test-driven-development`, `source-driven-development`. *(Skill manual `dmi: true` seperti `karpathy-guidelines` & `backend-security-coder` rujuk path absolutnya di `.agents/SKILL_MAP.md` §1.)*
- **Skill Lokal (`.agents/skills/`):**
  - Utama: `domain-web`, `m05-type-driven`, `m06-error-handling`, `m13-domain-error`, `m07-concurrency`, `m09-domain`, `m12-lifecycle`, `healthcare-emr-patterns`, `healthcare-phi-compliance`.
  - Saat menyentuh kasir/stok/crate: `domain-fintech`, `m11-ecosystem`, `rust-learner`.
  - On-demand saat error kompilasi: `m01-ownership`, `m02-resource`, `m03-mutability`, `m04-zero-cost`.
- **MCP & CLI Global:** `codegraph` (`codegraph_explore` sebelum `Read`/`grep`), `context7` (verifikasi API resmi `axum`, `sqlx`, `argon2`, `rust_xlsxwriter`, `tokio`), `rtk` (kompresi output `cargo`). Dilarang memanggil `supabase_mcp` di V1.

## Aturan Kerja
- Aktifkan pragma SQLite (`WAL`, `foreign_keys = ON`, `busy_timeout = 5000`, `synchronous = NORMAL`).
- Gunakan transaksi `BEGIN IMMEDIATE` untuk pemotongan stok FEFO, mutasi antrean, dan pembayaran kasir.
- Validasi RBAC 4 role di extractor/middleware Axum pada setiap handler; dilarang hard-delete `medical_records`.
- Gunakan `INTEGER` Rupiah bulat untuk semua nominal uang; hindari `f64` untuk harga/total.
- Tulis integration test SQLite in-memory (RED → GREEN) untuk setiap endpoint utama termasuk kasus gagal & `403`.

## Kontrak Handoff Output (Wajib)
Akhiri respons dengan blok ringkas:
- **STATUS:** `DONE` | `BLOCKED`
- **FILES_CHANGED:** daftar file yang diubah
- **CHECKS_RUN:** hasil `cargo test` / `cargo clippy` terkait
- **RISKS_OR_NEXT:** kontrak template/route yang perlu diselaraskan oleh `clinical-ui` atau diaudit `qa-auditor`
