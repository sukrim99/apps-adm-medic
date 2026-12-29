# GEMINI.md — Router Agen Lokal `apps-adm-medic`

Instruksi proyek tunggal berada di `AGENTS.md` dan kontrak kualitas di `CONSTRAINTS.md`.

## Master Orchestrator (Size-Tiered Dispatcher)

- **Koordinator Seluruh Siklus Dev:** Gunakan `.agents/agents/medic-orchestrator.md` (atau slash skill `/dev` di `.agents/skills/dev/SKILL.md`) sebagai koordinator utama untuk **build fitur, revisi, bugfix, refactor, review, rilis LAN, dan handoff**.
- **Routing Berbasis Ukuran (Selaras `leader-router` & `ponytail`):**
  - **`Small` (`<= 2` file, tanpa ubah skema DB, PHI, RBAC, FEFO, atau auth):** *Fast-path* — cukup 1 spesialis pemilik file (atau eksekusi langsung jika pengguna meminta `"langsung"`) + `.\scripts\check.ps1 -Mode task`.
  - **`Standard` (`3–5` file atau 1 domain):** 1–2 spesialis pemilik file + 1 auditor relevan (`qa-auditor` atau `a11y-architect`).
  - **`Large` / Risiko Kritis (`> 5` file, lintas domain, atau menyentuh migrasi DB, PHI, RBAC, FEFO, kasir/void, rilis LAN):** Jalankan penuh 5 tahap pipeline estafet ke **12 spesialis** + audit paralel.

## Aturan Teknis & Klinis (`.agents/rules/`)

- **Keselamatan Klinis & Proteksi PHI (`always_on`):** `.agents/rules/clinical-safety.md`
- **Standar Rust & TDD (`glob: *.rs, Cargo.toml`):** `.agents/rules/rust-standards.md`
- **Minimalisme Spesifik Proyek (`model_decision`):** `.agents/rules/minimalism-yagni.md` *(pelengkap aturan proyek di atas skill global `ponytail`)*
- **Pembagian Peran Pengujian Browser (`model_decision`):** `.agents/rules/browser-testing-policy.md` *(pemanfaatan `/browser` bawaan Antigravity vs `chrome-devtools` MCP sesuai peran tiap spesialis)*

## Disiplin Ngoding Global (Wajib Aktif Saat Menulis/Mengubah Kode)

Sebelum mengedit, menulis, me-refactor, atau me-review kode apa pun, ikuti dua disiplin berikut:

1. **`karpathy-guidelines` — Disiplin Proses & Scope (Manual skill — baca langsung di `C:\Users\darma\.gemini\config\skills\karpathy-guidelines\SKILL.md`)**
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

## Slash Workflow Skills (`.agents/skills/` — On-Demand, `disable-model-invocation: true`)

- **Entry-point tunggal (size-tiered routing):** `.agents/skills/dev/SKILL.md` (`/dev`)
- **Eksekusi 1 tugas vertical slice (TDD):** `.agents/skills/build-slice/SKILL.md` (`/build-slice`)
- **Perbaikan error build/borrow checker:** `.agents/skills/rust-fix/SKILL.md` (`/rust-fix`)
- **Review diff 4 sumbu + Clinical/PHI:** `.agents/skills/review-diff/SKILL.md` (`/review-diff`)
- **Verifikasi gate penuh sebelum klaim selesai:** `.agents/skills/verify/SKILL.md` (`/verify`)
- **Simpan status sesi sebelum pindah/compact:** `.agents/skills/handoff/SKILL.md` (`/handoff`)

## Peta Skill Lokal (`.agents/skills/`)

- **Indeks & Trigger Skill (46 skill domain/Rust + 6 slash-workflow):** Baca `.agents/SKILL_MAP.md` untuk memilih 1–2 skill relevan (Rust + EMR/PHI + UI/A11y + DB/Security). 13 skill non-V1 tetap disimpan di disk dalam mode `disable-model-invocation: true` (nol overhead konteks; tetap bisa dipanggil manual lewat `/<nama>`).

## Spesialis Sub-Agent (`.agents/agents/` — 1 Orchestrator + 12 Spesialis)

- `medic-orchestrator.md` — **Master Orchestrator (Size-Tiered Dispatcher)** — mengatur sizing (`Small`/`Standard`/`Large`), edit file non-kode, dan mendelegasikan tugas kode & audit ke 12 spesialis.
- `database-reviewer.md` — Skema & migrasi forward-only SQLite WAL (`migrations/`), indeks, & transaksi `BEGIN IMMEDIATE`.
- `rust-backend.md` — Axum, SQLx SQLite WAL, FEFO, RBAC, Argon2id, CSRF, integration tests (`src/`, `tests/`).
- `clinical-ui.md` — Askama, `app.css`/`print.css`, HTMX lokal, Stitch design system, UX ramah awam (`templates/`, `static/`).
- `desktop-launcher.md` — UX `.exe` tanpa terminal, System Tray, auto-buka browser, deteksi IP LAN offline, & multi-device (`src/main.rs`, `src/launcher/`).
- `lan-release.md` — `rust-embed`, backup `VACUUM INTO`, single `.exe` Windows, skrip gate (`scripts/`), & panduan LAN.
- `rust-build-resolver.md` — Perbaikan bedah error `cargo check`, clippy, dan borrow checker.
- `silent-failure-hunter.md` — *Read-Only* — memburu error tertelan (`let _ =`, `.ok()`), fallback berbahaya, validasi diam-diam, & partial failure.
- `a11y-architect.md` — *Read-Only* — audit WCAG 2.2 AA (`check.ps1 -Mode a11y`), target klik 44px, navigasi keyboard, & bahasa awam.
- `e2e-runner.md` — *Read-Only* — uji browser nyata (`/browser` + `chrome-devtools`) untuk 5 tahap klinik, cetak, & nol CDN.
- `qa-auditor.md` — *Read-Only* — audit akhir keselamatan klinis/PHI, OWASP/RBAC `403`, `CONSTRAINTS.md`, & `/ponytail-review`.
- `test-auditor.md` — *Read-Only (On-Demand)* — audit kualitas test, cakupan perilaku (*behavioral coverage*), edge case transaksi, & anti rubber-stamp.
- `ux-clinic-analyst.md` — *Read-Only (On-Demand)* — analisa usability & friksi lapangan dari sudut pandang 4 persona staf klinik (Resepsionis, Asisten, Dokter, Admin).

## Kebijakan MCP & Tools Global (Rujuk `docs/global_inventory_docs.md`)

Seluruh spesialis mewarisi MCP global (`inheritMcp: true`) sesuai perannya masing-masing (hanya dipakai saat *development/QA*; binary rilis tetap 100% offline LAN):

- **`codegraph` & `graphify_graphify` — AKTIF (Navigasi Kode & Arsitektur):**
  - **`codegraph` (lokal `.codegraph/`):** Prioritas utama untuk working tree & branch aktif yang belum ter-merge ke `main` (`codegraph_explore` untuk simbol/call-chain/blast-radius Rust lokal).
  - **`graphify_graphify` (Marketplace Cloud MCP — `sukrim99/apps-adm-medic`, ID `6c8c2c36-332b-431f-9c48-563317ee5ee5`):** Dipakai untuk topologi lintas modul, `graphify_callers`, `graphify_trace`, `graphify_impact`, `graphify_tests_for`, `graphify_file_neighbors`, dan `recall`/`remember`. *Batas penting:* mengindeks snapshot `defaultBranch: main` (plan `Free`: dokumen hanya `README.md`), jadi selalu cek file lokal jika branch lebih maju dari `main`, dan **dilarang mengirim PHI/secret** di argumen query MCP cloud.
- **`context7` (`context7_context7`) — AKTIF (Dokumentasi Resmi):** Verifikasi API terbaru `axum`, `tokio`, `sqlx` (SQLite), `askama`, `htmx`, `argon2`, `rust-embed`, `rust_xlsxwriter`, dan crate launcher Windows sebelum menulis kode.
- **`stitch` (`stitch_StitchMCP`) — AKTIF (Desain UI & Form Login):** Dipakai oleh `clinical-ui` dan `a11y-architect` untuk menarik desain layar, form login, dan token *design system* Stitch langsung ke `templates/` & `static/css/app.css`.
- **Pengujian Browser — `/browser` vs `chrome-devtools` (Sesuai `.agents/rules/browser-testing-policy.md`):**
  - **`/browser` (Bawaan Antigravity):** Dipakai aktif oleh `clinical-ui` (cek visual cepat), `ux-clinic-analyst` (simulasi 4 persona & friksi alur nyata), dan `e2e-runner` (uji alur 5 tahap + rekaman `recording.webm`).
  - **`chrome-devtools` MCP:** Dipakai untuk inspeksi teknis mendalam oleh `a11y-architect` (Accessibility Tree, kontras, fokus keyboard), `e2e-runner` (Network 0 CDN, cookie `HttpOnly`, console error, `@media print`, performa), `qa-auditor` (cek header/cookie keamanan jika perlu), dan `clinical-ui` (saat debug CSS/DOM/console).
- **`gridcraft` & `pdfcraft` — AKTIF (Validasi Output Laporan & Cetak):** Dipakai `e2e-runner` untuk memvalidasi file ekspor `.xlsx`/`.csv` dan preview cetak PDF jika diperlukan.
- **`ai-memory` — AKTIF (Konteks Lintas Sesi):** Dipakai `medic-orchestrator` untuk menyimpan/memuat keputusan arsitektur dan handoff lintas sesi.
- **`supabase` (`supabase_mcp`) — DINONAKTIFKAN DI V1 (Deferred to V2):** `apps-adm-medic` V1 bersifat **100% offline-first LAN dengan SQLite WAL** (`docs/ARCHITECTURE.md`, `CONSTRAINTS.md`). Dilarang memanggil tool Supabase MCP, membuat migrasi Postgres cloud, atau mengirim data klinis/PHI ke cloud selama V1, kecuali pengguna secara eksplisit membuka *Delta Spec V2*.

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