# SKILL_MAP.md — Pemetaan Skill Lokal & Global untuk `apps-adm-medic`

Menggabungkan **52 skill lokal** (`.agents/skills/`: `46` skill domain/Rust + `6` slash-workflow hasil migrasi dari `workflows/`) dengan **skill & MCP global terpilih**. Muat **hanya 1–3 skill** yang relevan dengan tugas aktif agar jendela konteks tetap ramping.

## 1. Skill & MCP Global Terintegrasi

> **Catatan Aktivasi:** Skill berlabel **Auto** muncul otomatis di `<skills>`. Skill berlabel **Manual (`dmi: true`)** tidak muncul di `<skills>`—baca langsung file `SKILL.md`-nya lewat path absolut yang dicantumkan di bawah.

| Domain | Skill Global Auto (`<skills>`) | Skill Global Manual (`dmi: true` — baca via path) | MCP / CLI Global | Pemilik Utama |
|---|---|---|---|---|
| **Disiplin Ngoding** | `ponytail`, `ponytail-review` | `C:\Users\darma\.gemini\config\skills\karpathy-guidelines\SKILL.md`, `ponytail-audit` (plugin `ponytail`) | — | Semua spesialis & auditor |
| **Orkestrasi & Plan** | `superpowers` (`brainstorming`, `writing-plans`, `subagent-driven-development`, `dispatching-parallel-agents`, `verification-before-completion`), `constraint-driven-development`, `session-guard`, `ai-memory` | `C:\Users\darma\.agents\skills\task-coordination-strategies\SKILL.md`, `C:\Users\darma\.agents\skills\parallel-feature-development\SKILL.md` | `codegraph`, `graphify_graphify`, `ai-memory`, `rtk` | `medic-orchestrator` |
| **Backend Rust & Auth** | `test-driven-development`, `source-driven-development` | `C:\Users\darma\.agents\skills\rust-async-patterns\SKILL.md`, `C:\Users\darma\.agents\skills\memory-safety-patterns\SKILL.md`, `C:\Users\darma\.agents\skills\error-handling-patterns\SKILL.md`, `C:\Users\darma\.agents\skills\auth-implementation-patterns\SKILL.md`, `C:\Users\darma\.gemini\config\skills\backend-security-coder\SKILL.md`, `C:\Users\darma\.agents\skills\devapps-contract-validator\SKILL.md` | `codegraph`, `context7`, `rtk` | `rust-backend` |
| **UI, Stitch, UX & A11y** | `stitch-plugin`, `design-md`, `design-to-code`, `design-critique`, `edit-design`, `impeccable`, `ui-ux-pro-max`, `modern-web-guidance`, `a11y-debugging` | `C:\Users\darma\.gemini\config\skills\frontend-security-coder\SKILL.md`, `C:\Users\darma\.agents\skills\web-design-guidelines\SKILL.md` | `stitch_StitchMCP`, `chrome-devtools`, `context7` | `clinical-ui`, `a11y-architect`, `ux-clinic-analyst` |
| **Desktop & Rilis Windows** | `windows-device-diagnostics`, `systematic-debugging`, `verification-before-completion` | `C:\Users\darma\.agents\skills\devapps-release-gate\SKILL.md`, `C:\Users\darma\.agents\skills\dependency-upgrade\SKILL.md` | `codegraph`, `context7`, `rtk` | `desktop-launcher`, `lan-release` |
| **Database SQLite** | `deprecation-and-migration` | `C:\Users\darma\.agents\skills\database-migration\SKILL.md`, `C:\Users\darma\.agents\skills\sql-optimization-patterns\SKILL.md` | `codegraph`, `context7` | `database-reviewer` |
| **E2E, Ekspor & Audit** | `chrome-devtools`, `cookie-debugging`, `debug-optimize-lcp`, `playwright-cli`, `security-auditor`, `parallel-debugging`, `requesting-code-review` | `C:\Users\darma\.agents\skills\e2e-testing-patterns\SKILL.md`, `C:\Users\darma\.agents\skills\ai-debt-detector\SKILL.md`, `C:\Users\darma\.agents\skills\multi-reviewer-patterns\SKILL.md` | `chrome-devtools`, `gridcraft`, `pdfcraft`, `graphify_graphify` | `e2e-runner`, `qa-auditor`, `silent-failure-hunter`, `test-auditor` |

## 2. Slash Workflow Skills Lokal (`.agents/skills/`, `disable-model-invocation: true`)

Nol overhead konteks per turn; panggil langsung via slash command:
- `/dev` (`.agents/skills/dev/SKILL.md`) — Entry-point `medic-orchestrator` (*Small*/*Standard*/*Large*).
- `/build-slice` (`.agents/skills/build-slice/SKILL.md`) — Eksekusi 1 vertical slice TDD dari `tasks/todo.md`.
- `/rust-fix` (`.agents/skills/rust-fix/SKILL.md`) — Perbaikan bedah error Rust/clippy/borrow checker.
- `/review-diff` (`.agents/skills/review-diff/SKILL.md`) — Audit diff 4 sumbu (Spec, Rust Quality, Clinical Safety/PHI, Minimalism/YAGNI).
- `/verify` (`.agents/skills/verify/SKILL.md`) — Verifikasi gate penuh (`.\scripts\check.ps1 -Mode full`).
- `/handoff` (`.agents/skills/handoff/SKILL.md`) — Simpan batas sesi ke `tasks/handoff.md`.

## 3. Skill Lokal Inti — Domain Klinik, UI/UX, DB & Security (`.agents/skills/`)

| Skill (`.agents/skills/<nama>/SKILL.md`) | Kapan Dipicu | Pemilik Utama |
|---|---|---|
| `healthcare-emr-patterns` | Membangun alur kunjungan, SOAP append-only, resep, dan banner alergi non-dismissable | `rust-backend`, `clinical-ui` |
| `healthcare-phi-compliance` | Audit & implementasi proteksi data pasien (PHI), logging aman, dan RBAC minimum privilege | `rust-backend`, `qa-auditor` |
| `frontend-a11y` | Membangun/mereview form Askama, label, kontras WCAG AA, target klik 44px, dan keyboard nav | `clinical-ui`, `a11y-architect` |
| `make-interfaces-feel-better` | Memoles spasi, radius konsentris, hierarki visual, hover/loading/empty state di `app.css` | `clinical-ui`, `a11y-architect` |
| `browser-qa` | Uji E2E browser nyata: 4 role, print thermal/A4, nol CDN, nol console error | `e2e-runner`, `qa-auditor` |
| `database-migrations` | Menulis atau mengubah migrasi SQLite (`migrations/`) secara forward-only & aman | `database-reviewer`, `rust-backend` |
| `security-review` | Audit auth Argon2id, session cookie, CSRF, RBAC, XSS Askama, dan SQL parameterization | `qa-auditor`, `rust-backend` |

## 4. Skill Lokal Inti — Rust Engineering (`.agents/skills/`)

| Skill (`.agents/skills/<nama>/SKILL.md`) | Kapan Dipicu | Pemilik Utama |
|---|---|---|
| `rust-router` | Entry-point saat menemui keputusan teknis/arsitektur Rust lintas topik | Semua agen Rust |
| `domain-web` | Membuat router `axum`, handler, extractor RBAC, session cookie, CSRF, middleware | `rust-backend` |
| `domain-fintech` | Menulis kalkulasi Rupiah bulat (`INTEGER`), diskon/kembalian kasir, ledger `stock_movements` | `rust-backend` |
| `m05-type-driven` | Mendesain state machine `visits.status` & newtype agar state ilegal mustahil dikompilasi | `rust-backend` |
| `m06-error-handling` | Mendesain `Result`/`Option` dan `thiserror` tanpa `unwrap()` di jalur HTTP | `rust-backend`, `silent-failure-hunter` |
| `m13-domain-error` | Memisahkan error internal server vs pesan error bahasa Indonesia yang ramah awam | `rust-backend`, `silent-failure-hunter` |
| `m07-concurrency` | Menulis async `tokio`, pool SQLite WAL, dan background backup/tray task bebas deadlock | `rust-backend`, `desktop-launcher`, `lan-release` |
| `m12-lifecycle` | Mengelola siklus hidup koneksi DB, transaksi `BEGIN IMMEDIATE`, dan graceful shutdown | `rust-backend`, `desktop-launcher`, `lan-release` |
| `m09-domain` | Memodelkan entitas klinik, invariant rekam medis append-only, dan aturan FEFO | `rust-backend` |
| `m11-ecosystem` & `rust-learner` | Memverifikasi crate, versi, dan feature flag di `Cargo.toml` sebelum menambah dependency | `rust-backend`, `desktop-launcher`, `lan-release` |
| `image-to-code` *(manual `dmi: true`)* | Mengubah screenshot/mockup referensi UI menjadi token `app.css` & template Askama (`/image-to-code`) | `clinical-ui` |
| `coding-guidelines` | Memeriksa gaya kode Rust, penamaan, clippy, dan `rustfmt` saat review | `qa-auditor` |
| `m15-anti-pattern` | Mendeteksi anti-pattern (`clone` berlebihan, `unwrap()` di produksi, error ditelan) | `qa-auditor`, `silent-failure-hunter` |
| `unsafe-checker` | Memastikan nol blok `unsafe` tak beralasan (dan audit soundness jika terpaksa ada) | `qa-auditor` |
| `m10-performance` | Memastikan konsumsi RAM server <= 35 MB & respons LAN < 300 ms di PC jadul | `qa-auditor`, `lan-release` |

## 5. Skill On-Demand (Hanya Saat Error Kompilasi atau Refactor)

- **Error Borrow Checker / Trait:** `m01-ownership` (E0382/E0597), `m02-resource` (`Arc`/`Box`), `m03-mutability` (E0499/E0502), `m04-zero-cost` (E0277/trait bound).
- **Navigasi & Refactor LSP:** `rust-code-navigator`, `rust-call-graph`, `rust-symbol-analyzer`, `rust-trait-explorer`, `rust-refactor-helper`, `rust-deps-visualizer`.

## 6. Skill Lokal Non-V1 (Disimpan di Disk, `disable-model-invocation: true`)

Tetap tersedia secara manual via `/<nama>` tanpa membebani konteks `<skills>` per turn (`0` token overhead):
- **Lokal non-V1 (`13` skill):** `domain-embedded`, `domain-iot`, `domain-ml`, `domain-cloud-native`, `domain-cli`, `core-actionbook`, `core-agent-browser`, `core-dynamic-skills`, `core-fix-skill-docs`, `rust-skill-creator`, `rust-daily`, `m14-mental-model`, `meta-cognition-parallel`.
- **Global non-V1 / beda stack:** `supabase` / `supabase-postgres-best-practices` / `supabase_mcp` (diblokir di workspace lewat `.agents/plugins.json`), `postgresql-table-design`, `fastapi-*`, `python-*`, `nextjs-*`, `react-*`, `typescript-*`, `nodejs-*`, `go-*`, `dotnet-*`, `gdrive`, `gsheets`, `anggi-writing-solving-style`, `agent-learning`.
