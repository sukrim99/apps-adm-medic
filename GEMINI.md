# GEMINI.md — Router Agen Lokal `apps-adm-medic`

Instruksi proyek tunggal berada di `AGENTS.md` dan kontrak kualitas di `CONSTRAINTS.md`.

## Master Orchestrator (Koordinator Default)

- **Koordinator Seluruh Siklus Dev:** Gunakan `.agent/agents/medic-orchestrator.md` (atau slash command `/dev` di `.agent/workflows/dev.md`) sebagai pengatur utama untuk **build fitur, revisi, bugfix, refactor, review, rilis LAN, dan handoff**.

## Aturan Teknis & Klinis (`.agent/rules/`)

- **Standar Rust & TDD:** `.agent/rules/rust-standards.md`
- **Keselamatan Klinis & Proteksi PHI:** `.agent/rules/clinical-safety.md`
- **Minimalisme Spesifik Proyek:** `.agent/rules/minimalism-yagni.md` *(pelengkap aturan proyek di atas skill global `ponytail`)*

## Disiplin Ngoding Global (Wajib Aktif Saat Menulis/Mengubah Kode)

Sebelum mengedit, menulis, me-refactor, atau me-review kode apa pun, aktifkan dan ikuti dua skill global berikut sesuai pembagian perannya:

1. **`karpathy-guidelines` — Disiplin Proses & Scope (Sebelum & Selama Ngoding)**
   - **Kapan aktif:** Setiap tugas menulis fitur, bugfix, atau refactor.
   - **Fokus utama:**
     - **Think Before Coding:** Nyatakan asumsi dan trade-off secara eksplisit; berhenti dan bertanya jika spesifikasi ambigu.
     - **Surgical Changes:** Sentuh hanya baris/file yang terkait langsung dengan tugas; jangan merapikan atau me-refactor kode sekitar yang tidak diminta.
     - **Goal-Driven Execution:** Ubah tugas menjadi target terverifikasi (tulis test yang gagal dulu / definisikan perintah cek), lalu iterasi sampai hijau.

2. **`ponytail` — Disiplin Minimalisme Kode & Anti-Overengineering (Default: `full`)**
   - **Kapan aktif:** Setiap kali merancang implementasi, memilih dependensi, menulis kode baru, atau me-review diff.
   - **Fokus utama:**
     - Terapkan *decision ladder* sebelum menulis kode baru: cek apakah memang perlu ada → pakai pola/helper yang sudah ada di repo → pakai stdlib/fitur bawaan platform → pakai dependensi yang sudah terpasang → tulis kode seminimal mungkin yang bekerja.
     - **Batas keras:** Jangan pernah memangkas validasi di batas input, error handling pencegah kehilangan data, keamanan (RBAC/CSRF/PHI), atau aksesibilitas demi memperpendek kode.
     - Jalankan `/ponytail-review` pada diff sebelum menyatakan tugas selesai (atau `/ponytail-audit` saat meninjau modul secara menyeluruh).

### Urutan Eksekusi Standar Saat Ngoding

1. Baca kode terdampak & petakan *blast radius* (via CodeGraph).
2. Terapkan `karpathy-guidelines` untuk mengunci asumsi, scope bedah (*surgical*), dan kriteria test.
3. Terapkan `ponytail` untuk memilih implementasi paling ringkas tanpa menambah abstraksi/dependensi spekulatif.
4. Verifikasi dengan test suite + `/ponytail-review` sebelum lapor selesai.

## Routing Agentic Workflow (`.agent/workflows/`)

- **Entry-point tunggal (otomatis pilih alur):** `.agent/workflows/dev.md` (`/dev`)
- **Eksekusi 1 tugas vertical slice (TDD):** `.agent/workflows/build-slice.md` (`/build-slice`)
- **Perbaikan error build/borrow checker:** `.agent/workflows/rust-fix.md` (`/rust-fix`)
- **Review diff 3 sumbu + Clinical/PHI:** `.agent/workflows/review-diff.md` (`/review-diff`)
- **Verifikasi gate penuh sebelum klaim selesai:** `.agent/workflows/verify.md` (`/verify`)
- **Simpan status sesi sebelum pindah/compact:** `.agent/workflows/handoff.md` (`/handoff`)

## Peta Skill Lokal (`.agent/skills/`)

- **Indeks & Trigger Skill (46 skill):** Baca `.agent/SKILL_MAP.md` untuk memilih 1–2 skill relevan (Rust + EMR/PHI + UI/A11y + DB/Security) dan abaikan skill yang masuk daftar *Diabaikan untuk V1*.

## Spesialis Sub-Agent (`.agent/agents/`)

- `medic-orchestrator.md` — **Master Orchestrator** (mengatur seluruh siklus dev, revisi, delegasi, & approval gate).
- `rust-backend.md` — Axum, SQLx SQLite WAL, FEFO, RBAC, Argon2id, CSRF, integration tests.
- `clinical-ui.md` — Askama, `app.css`/`print.css`, HTMX lokal, UX ramah awam, cetak thermal/A4.
- `rust-build-resolver.md` — Perbaikan bedah error `cargo check`, clippy, dan borrow checker.
- `database-reviewer.md` — Audit skema SQLite WAL, migrasi forward-only, indeks, & transaksi `BEGIN IMMEDIATE`.
- `silent-failure-hunter.md` — Memburu error tertelan (`let _ =`, `.ok()`), validasi diam-diam, & partial failure.
- `a11y-architect.md` — Audit WCAG AA, target klik 44px, navigasi keyboard, & bahasa awam.
- `e2e-runner.md` — Uji browser nyata (Playwright/manual) untuk 5 tahap klinik, cetak, & nol CDN.
- `qa-auditor.md` — Audit akhir keselamatan klinis/PHI, RBAC `403`, kualitas Rust, & Floor Guard.
- `lan-release.md` — `rust-embed`, backup `VACUUM INTO`, single `.exe` Windows, & panduan LAN.

## Kebijakan MCP Global (`context7` & `supabase`)

- **Context7 MCP (`context7`) — AKTIF (Development-Time Only):** Gunakan untuk verifikasi dokumentasi resmi terbaru sebelum menulis atau memperbaiki kode dengan `axum`, `tokio`, `sqlx` (SQLite), `askama`, `htmx`, `argon2`, `rust-embed`, dan `rust_xlsxwriter`. Hanya dipakai saat development; binary hasil build tetap 100% offline LAN.
- **Supabase MCP (`supabase`) — DINONAKTIFKAN DI V1 (Deferred to V2):** `apps-adm-medic` V1 bersifat **100% offline-first LAN dengan SQLite WAL** (`docs/ARCHITECTURE.md`, `CONSTRAINTS.md`). Dilarang memanggil tool Supabase MCP, membuat migrasi Postgres cloud, atau mengirim data klinis/PHI ke cloud selama V1, kecuali pengguna secara eksplisit membuka *Delta Spec V2*.

## Efisiensi Konteks & Terminal

- Muat hanya 1 bagian dokumen `docs/` dan 1–2 skill yang relevan dengan tugas aktif di `tasks/todo.md`.
- Jika `rtk` tersedia di terminal, gunakan untuk meringkas output `cargo` / `git` yang panjang; jalankan `/handoff` setiap 1–2 vertical slice agar *residual context* tetap ramping.

<!-- CODEGRAPH_START -->
## CodeGraph (Wajib untuk Main Agent & Sub-Agent)

Repositori ini memiliki indeks `.codegraph/` (`codegraph.json` aktif). Gunakan CodeGraph **sebelum** `grep`/`find` atau `Read` manual pada kode Rust:
- **MCP tool:** Panggil `codegraph_explore` untuk mendapatkan kode sumber bernomor baris siap-edit + *call path* (termasuk rute Axum) + *blast radius* dalam 1 panggilan. Perlakukan hasilnya sebagai sudah dibaca; jangan `Read`/`grep` ulang kecuali muncul banner `⚠️` staleness.
- **CLI fallback (sub-agent / non-MCP):** `codegraph explore "<simbol atau pertanyaan>"`, serta `git diff --name-only | codegraph affected --stdin --quiet` untuk melacak test terdampak.
- **File non-kode (`docs/*.md`, `migrations/*.sql`, `templates/*.html`):** Baca langsung tanpa memanggil CodeGraph.
<!-- CODEGRAPH_END -->