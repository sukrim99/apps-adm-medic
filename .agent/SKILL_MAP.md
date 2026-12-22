# SKILL_MAP.md — Pemetaan Skill Lokal `.agent/skills/` untuk `apps-adm-medic`

Total **46 skill lokal** (39 skill Rust + 7 skill pilihan hasil adaptasi ECC). Muat **hanya** 1–2 skill yang relevan dengan tugas aktif agar jendela konteks tetap ramping.

## 1. Skill Aktif Inti — Domain Klinik, UI/UX, DB & Security (Adaptasi ECC)

| Skill (`.agent/skills/<nama>/SKILL.md`) | Kapan Dipicu | Pemilik Utama |
|---|---|---|
| `healthcare-emr-patterns` | Membangun alur kunjungan, SOAP append-only, resep, dan banner alergi non-dismissable | `rust-backend`, `clinical-ui` |
| `healthcare-phi-compliance` | Audit & implementasi proteksi data pasien (PHI), logging aman, dan RBAC minimum privilege | `rust-backend`, `qa-auditor` |
| `frontend-a11y` | Membangun/mereview form Askama, label, kontras WCAG AA, target klik 44px, dan keyboard nav | `clinical-ui`, `a11y-architect` |
| `make-interfaces-feel-better` | Memoles spasi, radius konsentris, hierarki visual, hover/loading/empty state di `app.css` | `clinical-ui`, `a11y-architect` |
| `browser-qa` | Uji E2E browser nyata (Playwright/manual): 4 role, print thermal/A4, nol CDN, nol console error | `e2e-runner`, `qa-auditor` |
| `database-migrations` | Menulis atau mengubah migrasi SQLite (`migrations/`) secara forward-only & aman | `rust-backend`, `database-reviewer` |
| `security-review` | Audit auth Argon2id, session cookie, CSRF, RBAC, XSS Askama, dan SQL parameterization | `qa-auditor`, `rust-backend` |

## 2. Skill Aktif Inti — Rust Engineering (Lokal)

| Skill (`.agent/skills/<nama>/SKILL.md`) | Kapan Dipicu | Pemilik Utama |
|---|---|---|
| `rust-router` | Entry-point saat menemui keputusan teknis/arsitektur Rust yang lintas topik | Semua agen |
| `domain-web` | Membuat router `axum`, handler, extractor RBAC, session cookie, CSRF, middleware | `rust-backend` |
| `domain-fintech` | Menulis kalkulasi Rupiah bulat (`INTEGER`), diskon/kembalian kasir, ledger `stock_movements` | `rust-backend` |
| `m05-type-driven` | Mendesain state machine `visits.status` & newtype agar state ilegal mustahil dikompilasi | `rust-backend` |
| `m06-error-handling` | Mendesain `Result`/`Option` dan `thiserror` tanpa `unwrap()` di jalur HTTP | `rust-backend` |
| `m13-domain-error` | Memisahkan error internal server vs pesan error bahasa Indonesia yang ramah awam | `rust-backend` |
| `m07-concurrency` | Menulis async `tokio`, pool SQLite WAL, dan background backup task bebas deadlock | `rust-backend`, `lan-release` |
| `m12-lifecycle` | Mengelola siklus hidup koneksi DB, transaksi `BEGIN IMMEDIATE`, dan graceful shutdown | `rust-backend`, `lan-release` |
| `m09-domain` | Memodelkan entitas klinik, invariant rekam medis append-only, dan aturan FEFO | `rust-backend` |
| `m11-ecosystem` & `rust-learner` | Memverifikasi crate, versi, dan feature flag di `Cargo.toml` sebelum menambah dependency | `rust-backend`, `lan-release` |
| `image-to-code` | Mengubah screenshot/mockup referensi UI menjadi token `app.css` & template Askama | `clinical-ui` |
| `coding-guidelines` | Memeriksa gaya kode Rust, penamaan, clippy, dan `rustfmt` saat review | `qa-auditor` |
| `m15-anti-pattern` | Mendeteksi anti-pattern (`clone` berlebihan, `unwrap()` di produksi, error ditelan) | `qa-auditor`, `silent-failure-hunter` |
| `unsafe-checker` | Memastikan nol blok `unsafe` tak beralasan (dan audit soundness jika terpaksa ada) | `qa-auditor` |
| `m10-performance` | Memastikan konsumsi RAM server <= 35 MB & respons LAN < 300 ms di PC jadul | `qa-auditor`, `lan-release` |

## 3. Skill On-Demand (Hanya Saat Error Kompilasi atau Refactor)

- **Error Borrow Checker / Trait:** `m01-ownership` (E0382/E0597), `m02-resource` (`Arc`/`Box`), `m03-mutability` (E0499/E0502), `m04-zero-cost` (E0277/trait bound).
- **Navigasi & Refactor LSP:** `rust-code-navigator`, `rust-call-graph`, `rust-symbol-analyzer`, `rust-trait-explorer`, `rust-refactor-helper`, `rust-deps-visualizer`.

## 4. Skill Diabaikan untuk V1 (Jangan Dimuat)

- **Domain di luar ruang lingkup:** `domain-embedded`, `domain-iot`, `domain-ml`, `domain-cloud-native`, `domain-cli`.
- **Internal / Maintenance / Eksperimental:** `core-actionbook`, `core-agent-browser`, `core-dynamic-skills`, `core-fix-skill-docs`, `rust-skill-creator`, `rust-daily`, `m14-mental-model`, `meta-cognition-parallel`.