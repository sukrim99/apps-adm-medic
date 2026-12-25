# Audit Mendalam Efektivitas Workflow Workspace `apps-adm-medic`

- **Target Workspace:** `D:\CODE-REPO\apps-adm-medic` (branch `v1.6`)
- **Tanggal Audit:** 25 Desember 2026
- **Metode Verifikasi:** Uji live `validate_agy.py --type workspace --json`, inspeksi runtime `<user_rules>` / `<skills>` / `<mcp_servers>`, verifikasi spesifikasi resmi Antigravity (`docs-cache/`), eksekusi `.\scripts\check.ps1 -Mode fast`, serta audit kuantitatif berkas `.agent/`, `docs/`, `tasks/`, `src/`, dan riwayat Git.

---

## 1. Ringkasan Eksekutif & Skor Efektivitas

Secara **desain konseptual & disiplin hasil kode**, workflow `apps-adm-medic` sudah terbukti mampu mengantar proyek sampai `v1.6` dengan kualitas Rust yang sangat bersih (`0` `#[allow]`, `0` `unwrap()`/`expect()`/`panic!()`/`unsafe` di jalur produksi `src/`, dan `check.ps1 -Mode fast` lulus).

Namun secara **efektivitas eksekusi runtime Antigravity & efisiensi token/orkestrasi**, terdapat **kesenjangan struktural besar antara "desain di atas kertas" vs "perilaku aktual runtime"**. Banyak aturan keselamatan kritis, skill wajib, dan batasan read-only sebenarnya **tidak bekerja secara mekanis**, sementara overhead konteks membengkak melebihi ukuran kode sumber aplikasinya sendiri.

| Dimensi Audit | Skor | Status | Ringkasan Bukti Utama |
| :--- | :---: | :---: | :--- |
| **1. Kualitas Kode & Gate Mekanis** | **8,5 / 10** | Kuat (ada celah) | `src/` (`14.891` LOC) nol `unwrap`/`unsafe`/`#[allow]`; `check.ps1 -Mode fast` `PASS`, tapi makan `36 dtk` (klaim `< 5 dtk`) dan belum mencegat `#[allow]`/`panic!`/hard-delete EMR. |
| **2. Aktivasi Runtime Antigravity** | **3,0 / 10** | **Kritis** | `validate_agy.py` gagal (`56 ERROR`, `15 WARNING`, `1 NOTE`). **3/3 file `.agent/rules/*.md` dibuang diam-diam** karena tanpa YAML frontmatter; `.agent/workflows/` sudah *deprecated*. |
| **3. Guardrail Agen & Keamanan MCP** | **3,5 / 10** | **Kritis** | **12/12 subagent** tanpa `tools:` (*unrestricted write/exec*, termasuk 5 auditor *"Read-Only"* & orchestrator *"Zero-Coding"*). `supabase_mcp` (terlarang di V1) justru aktif; 6 MCP wajib tidak terhubung. |
| **4. Efisiensi Konteks & Token** | **4,0 / 10** | Lemah | `.agent/` (`544 KB`) **1,16× lebih besar dari `src/` (`468 KB`)**. 9 skill lokal berstatus *"Diabaikan V1"* tetap terinjeksi di setiap turn (`~688` token terbuang/turn) + 32 skill berkunci CJK. |
| **5. Ergonomi Orkestrasi & Routing** | **5,0 / 10** | Friksi Tinggi | Tabrakan 3 router (`leader-router` vs `superpowers` vs `medic-orchestrator`). Aturan *"bahkan edit 1 baris wajib delegasi"* memicu *orchestration tax* tinggi tanpa *fast-path*. |
| **6. Sinkronisasi State, Plan & Indeks** | **4,5 / 10** | Drift Tinggi | **21 skill global `dmi: true`** diwajibkan tapi tak terlihat di `<skills>`. `.codegraph/` basi `~45,5 jam`; `graphify-out/` belum ada; duplikasi `PLAN_UX_AUDIT_V1_7.md`; 57 perubahan belum di-commit. |
| **Skor Efektivitas Keseluruhan** | **4,8 / 10** | **Perlu Perampingan & Hardening** | **Produk matang, tetapi mesin workflow-nya over-engineered di kertas & bocor di runtime.** |

---

## 2. Kekuatan Nyata yang Harus Dipertahankan

Sebelum memangkas atau merombak, elemen berikut terbukti memberikan dampak positif langsung dan **wajib dipertahankan**:

1. **Pemisahan `AGENTS.md` + `CONSTRAINTS.md` yang Jelas:**
   - [AGENTS.md](file:///d:/CODE-REPO/apps-adm-medic/AGENTS.md) (`4.848 B` / `~1.212` token) berfungsi efektif sebagai *index pointer* ke `docs/` agar agen tidak memuat semua spesifikasi sekaligus.
   - [CONSTRAINTS.md](file:///d:/CODE-REPO/apps-adm-medic/CONSTRAINTS.md) (`2.526 B`) menetapkan kontrak terukur (*floor guard*, nol CDN, budget CSS ≤ 25 KB & JS ≤ 20 KB) yang berhasil menjaga disiplin implementasi lintas versi.
2. **Standar Kebersihan Kode Produksi Rust:**
   - Pemindaian terhadap seluruh `41` file produksi `src/**/*.rs` (`14.891` LOC) di luar `#[cfg(test)]` membuktikan:
     - `#[allow(...)]`: **0** · `panic!(`: **0** · `.unwrap()`: **0** · `.expect(`: **0** · `unsafe {`: **0** · `DELETE FROM medical_records`: **0**.
   - Diperkuat oleh `13` file integration test (`5.962` LOC) dan `.gitignore` yang mencegah kebocoran `*.db`, `/data/`, `/backups/`, `.env`, dan `.codegraph/`.
3. **Pembagian Domain Spesialis & Kontrak Handoff Terstruktur:**
   - Matriks *File Ownership* pada [medic-orchestrator.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/medic-orchestrator.md#L35-L49) meminimalkan bentrok edit paralel antara DB, Rust backend, template Askama/CSS, launcher Windows, dan rilis LAN, dengan format handoff konsisten (`STATUS`, `FILES_CHANGED`, `CHECKS_RUN`, `RISKS_OR_NEXT`).

---

## 3. Diagnosis Mendalam: 6 Akar Masalah Efektivitas

### Masalah 1 — Kegagalan Aktivasi Runtime Antigravity *(CRITICAL)*

> [!CAUTION]
> Aturan keselamatan klinis paling kritis di proyek ini (**proteksi PHI, banner alergi non-dismissable, FEFO atomik, append-only EMR**) saat ini **tidak pernah dimuat otomatis oleh Antigravity**.

1. **Seluruh file di `.agent/rules/` dibuang diam-diam (`3 WARNING: RULE_NO_FRONTMATTER`):**
   - [clinical-safety.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/rules/clinical-safety.md), [rust-standards.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/rules/rust-standards.md), dan [minimalism-yagni.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/rules/minimalism-yagni.md) dimulai langsung dengan `# Heading` tanpa YAML frontmatter (`trigger: always_on | model_decision | glob`).
   - Sesuai dokumentasi resmi Antigravity (`rules.md`: *"Every `.md` file inside `rules/` must start with YAML frontmatter declaring a valid `trigger`"*), dan **terkonfirmasi langsung di `<user_rules>` sesi aktif ini**: hanya `AGENTS.md` dan `GEMINI.md` yang dimuat; ketiga file `.agent/rules/*.md` hilang total dari konteks aktif maupun conditional rules.
2. **6 file `.agent/workflows/*.md` memakai mekanisme *Deprecated*:**
   - [dev.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/workflows/dev.md), [build-slice.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/workflows/build-slice.md), [review-diff.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/workflows/review-diff.md), [verify.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/workflows/verify.md), [rust-fix.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/workflows/rust-fix.md), dan [handoff.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/workflows/handoff.md) masih memakai format legacy `.agent/workflows/`.
   - Berdasarkan `migration/workflows-to-skills.md`, Antigravity telah mendeprekasi `workflows/` dan mengarahkannya ke `.agents/skills/<name>/SKILL.md` (dengan `disable-model-invocation: true` agar nol overhead saat tidak dipanggil).
3. **56 Error Validasi Frontmatter `SKILL.md` (`validate_agy.py` -> exit code `1`):**
   - Mayoritas skill lokal berasal dari paket eksternal berformat Claude Code/Cursor/Codex yang menggunakan key tidak dikenal oleh validator Antigravity (`user-invocable`, `globs`, `argument-hint`, `context`, `agent`, `source`, `origin`), plus komentar YAML cacat di [image-to-code/SKILL.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/skills/image-to-code/SKILL.md).
   - Folder proyek juga masih memakai alias legacy `.agent/` bukannya `.agents/` (`NOTE: WORKSPACE_LEGACY_DIR`).

---

### Masalah 2 — *Paper Guardrails*: Pembatasan Agen & MCP Tidak Ditegakkan di Runtime *(CRITICAL)*

1. **12/12 Custom Agent memiliki akses *Full Write + Exec* (`AGENT_TOOLS_UNRESTRICTED`):**
   - Seluruh berkas di `.agent/agents/*.md` menghilangkan field `tools:` di YAML frontmatter. Menurut `subagents.md`, mengosongkan atau menghilangkan `tools:` memberi **seluruh tool default** termasuk `write_file`, `edit_file`, dan `run_command`.
   - Akibatnya, klaim **Read-Only** pada [qa-auditor.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/qa-auditor.md), [silent-failure-hunter.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/silent-failure-hunter.md), [a11y-architect.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/a11y-architect.md), [e2e-runner.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/e2e-runner.md), [ux-clinic-analyst.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/ux-clinic-analyst.md), serta larangan coding pada [medic-orchestrator.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/medic-orchestrator.md) **hanya bergantung pada instruksi prosa** tanpa pembatasan tool nyata.
2. **Kebijakan MCP V1 Bertolak Belakang dengan Runtime Aktual:**
   - [GEMINI.md](file:///d:/CODE-REPO/apps-adm-medic/GEMINI.md#L73-L81) melarang `supabase_mcp` di V1 dan mewajibkan 6 MCP (`codegraph`, `graphify`, `chrome-devtools`, `gridcraft`, `pdfcraft`, `ai-memory`).
   - Fakta runtime sesi ini (`<mcp_servers>`):
     - **Yang terhubung:** `context7_context7`, `stitch_StitchMCP`, dan **`supabase_mcp` (36 tool aktif!)** — karena tidak ada `.agents/mcp_config.json` yang menonaktifkan `supabase_mcp` dan seluruh 12 agent memasang `inheritMcp: true`.
     - **Yang tidak terhubung:** `codegraph`, `graphify`, `chrome-devtools`, `gridcraft`, `pdfcraft`, dan `ai-memory` (selaras dengan temuan `1 ERROR` pada `~/.gemini/config/mcp_config.json` yang tercatat di [global_inventory_docs.md](file:///d:/CODE-REPO/apps-adm-medic/docs/global_inventory_docs.md#L296)).
3. **Celah Penegakan [scripts/check.ps1](file:///d:/CODE-REPO/apps-adm-medic/scripts/check.ps1) vs [CONSTRAINTS.md](file:///d:/CODE-REPO/apps-adm-medic/CONSTRAINTS.md):**
   - `CONSTRAINTS.md` §1 melarang `#[allow(...)]`, `panic!()`, `DELETE FROM medical_records`, dan secret di kode; namun `check.ps1` hanya memindai `todo!(`, `unimplemented!(`, `#[ignore]`, dan `std::thread::sleep`.
   - `CONSTRAINTS.md` §4 menyatakan `-Mode fast` berjalan **`< 5 detik`**, tetapi eksekusi aktual memakan **`36 detik`** (`cargo clippy --all-targets` saja `15,59 detik`). Ketidaksesuaian ini membuat `-Mode fast` terlalu berat sebagai *edit-loop gate* cepat (padahal `cargo check` + floor guard jauh lebih cepat untuk mode fast, sementara `clippy` bisa ditaruh di `-Mode task`).

---

### Masalah 3 — Bloat Konteks & Infrastruktur Agen Lebih Besar dari Aplikasi *(HIGH)*

| Komponen | Jumlah File | Ukuran Disk | Est. Token | Dampak ke Konteks |
| :--- | :---: | :---: | :---: | :--- |
| Kode produksi `src/` | 41 `.rs` | `467,7 KB` | — | Aset utama proyek |
| Seluruh `.agent/` | **146 file** | **`544,0 KB`** | — | **1,16× lebih besar dari `src/`** |
| Workspace `always_on` (`AGENTS.md` + `GEMINI.md`) | 2 file | `13,4 KB` | `~3.360` tok/turn | Ditumpuk di atas 7 rule global `always_on` |
| `.agent/skills/` total di disk | 46 dir / 124 file | `487,2 KB` | — | `unsafe-checker` sendiri `57` file (`189,4 KB`) walau `unsafe = 0` |
| Metadata `<skills>` workspace per turn | 41 skill aktif | `12,7 KB` | **`~3.172` tok/turn** | Memakan **~16%** dari batas agregat `20.000` token kustomisasi |
| └ Dari skill berstatus *"Diabaikan V1"* | **9 skill aktif** | `2,8 KB` | **`~688` tok/turn** | **100% limbah token & risiko false-trigger** |

- **Bukti konkret pemborosan:** Meski [SKILL_MAP.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/SKILL_MAP.md#L54-L56) melarang pemuatan 13 skill lokal non-V1, **9 skill di antaranya tetap masuk ke `<skills>` di setiap turn** (`domain-cli`, `domain-cloud-native`, `domain-embedded`, `domain-iot`, `domain-ml`, `m14-mental-model`, `meta-cognition-parallel`, `rust-daily`, `rust-skill-creator`) karena tidak diberi `disable-model-invocation: true`, tidak dihapus, dan tidak difilter lewat `.agents/skills.json` (`exclude`).
- **Polusi trigger multibahasa:** **32 dari 46 skill lokal** menyertakan kata kunci Mandarin/CJK panjang di `description` (contoh: `rust-router` mencapai `882` karakter). Sesuai `skills.md`, deskripsi panjang memboroskan *20,000-token customization budget* dan membuat skill menjadi kandidat eviksi pertama.
- **Redundansi `always_on`:** [GEMINI.md](file:///d:/CODE-REPO/apps-adm-medic/GEMINI.md) (`8.593 B`) mengulang daftar 12 agent, 6 workflow, dan aturan MCP yang sudah tertulis di `medic-orchestrator.md` dan `SKILL_MAP.md`.

---

### Masalah 4 — Tabrakan Multi-Router & *Orchestration Tax* Berlebihan *(HIGH)*

```mermaid
flowchart TD
    U["Permintaan User (mis. fix 1 baris CSS/label)"] --> G1["Global leader-router (always_on): <=2 file -> langsung ponytail"]
    U --> G2["Global superpowers (always_on): using-superpowers + brainstorming"]
    U --> L1["Lokal GEMINI.md + medic-orchestrator: 1 baris pun WAJIB delegasi"]
    L1 --> B["Spawn Builder (model: pro/flash) + ulang rules & skills"]
    B --> H["Self-Heal: rust-build-resolver"]
    H --> A1["Spawn qa-auditor (model: pro)"]
    H --> A2["Spawn silent-failure-hunter (model: pro)"]
    H --> A3["Spawn a11y-architect (model: flash)"]
    A1 & A2 & A3 --> G["check.ps1 -Mode task/full"]
```

1. **Kontradiksi aturan routing:** Aturan global `leader-router` menerapkan *tiering* sehat (`trivial/small <= 2 file` -> eksekusi langsung via `ponytail`), sedangkan [medic-orchestrator.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/agents/medic-orchestrator.md#L19) memaksakan *"Zero-Coding bahkan untuk 1 baris"* tanpa *fast-path*.
2. **Biaya orkestrasi tidak proporsional:** Untuk bugfix kecil 1–2 file, memaksa 4–6 pemanggilan `invoke_subagent` (masing-masing mengulang konteks rules/skills dan memakai hardcoded `model: pro` pada 6 dari 12 agent) memperbesar biaya token & latensi 3–5× tanpa tambahan jaminan mutu dibanding 1 eksekutor + `check.ps1` + 1 review singkat.
3. **Hardcoded `model: pro` / `flash`:** Semua 12 file di `.agent/agents/` mengunci model (`pro`/`flash`) alih-alih `model: inherit`, mengurangi fleksibilitas pengaturan biaya dari sesi utama.
4. **Inkonsistensi internal dokumen:** `GEMINI.md` (2×), `medic-orchestrator.md` (3×), dan `dev.md` (2×) menyebut **"10 spesialis"**, padahal jumlah file spesialis aktual di `.agent/agents/` sudah **11 spesialis** (+ `medic-orchestrator` = 12 file).

---

### Masalah 5 — 21 Skill Global *"Tak Terlihat"* (`dmi: true`) & Indeks Basi *(HIGH)*

1. **Cargo-cult references pada 21 skill global `disable-model-invocation: true`:**
   - [GEMINI.md](file:///d:/CODE-REPO/apps-adm-medic/GEMINI.md#L16-L36), [SKILL_MAP.md](file:///d:/CODE-REPO/apps-adm-medic/.agent/SKILL_MAP.md), dan 11 file agent mewajibkan **21 skill global** yang seluruhnya diset **`Manual (dmi: true)`** — paling mencolok **`karpathy-guidelines`** (diwajibkan di **11 file**!), plus `rust-async-patterns`, `memory-safety-patterns`, `error-handling-patterns`, `auth-implementation-patterns`, `backend-security-coder`, `frontend-security-coder`, `web-design-guidelines`, `database-migration`, `sql-optimization-patterns`, `devapps-contract-validator`, `devapps-release-gate`, `ai-debt-detector`, `e2e-testing-patterns`, `multi-reviewer-patterns`, `task-coordination-strategies`, `parallel-feature-development`, `ponytail-audit`, `dependency-upgrade`.
   - Karena `disable-model-invocation: true`, Antigravity **tidak mencantumkannya di `<skills>`**, sementara file agent tidak memberikan path absolutnya (`C:\Users\darma\.gemini\config\skills\...` / `C:\Users\darma\.agents\skills\...`). Subagent tidak tahu file tersebut ada di mana, sehingga instruksi *"wajib aktifkan"* menjadi perintah kosong.
2. **CodeGraph basi `~45,5 jam`:** `.codegraph/codegraph.db` terakhir diperbarui `2026-12-22 23:29:28`, sementara file Rust terbaru ([billing_print/repo.rs](file:///d:/CODE-REPO/apps-adm-medic/src/modules/billing_print/repo.rs)) diubah `2026-12-24 21:02:43` (`delta = 163.996 dtk`). Padahal `GEMINI.md` mewajibkan `codegraph_explore` sebelum `Read`/`grep`.
3. **Graphify repo belum pernah dibangun:** `GEMINI.md`, `medic-orchestrator.md`, dan `qa-auditor.md` menginstruksikan pemakaian `graphify` lintas modul, tetapi direktori `./graphify-out/` tidak ada (`exists=False`).

---

### Masalah 6 — Entropi Workspace, Plan Sprawl & Risiko Aset *(MEDIUM-HIGH)*

1. **Fragmentasi & Duplikasi Rencana Kerja (*Plan Sprawl*):**
   - Terdapat **6 berkas rencana/todo simultan**: [tasks/plan.md](file:///d:/CODE-REPO/apps-adm-medic/tasks/plan.md), [tasks/todo.md](file:///d:/CODE-REPO/apps-adm-medic/tasks/todo.md), [tasks/todo_ux_v1_7.md](file:///d:/CODE-REPO/apps-adm-medic/tasks/todo_ux_v1_7.md), [docs/PLAN_UX_AUDIT_V1_7.md](file:///d:/CODE-REPO/apps-adm-medic/docs/PLAN_UX_AUDIT_V1_7.md), [tasks/PLAN_UX_AUDIT_V1_7.md](file:///d:/CODE-REPO/apps-adm-medic/tasks/PLAN_UX_AUDIT_V1_7.md) (**duplikat identik 100%, `11.615 B`!**), dan [tasks/PLAN_UX_AUDIT_V1_8.md](file:///d:/CODE-REPO/apps-adm-medic/tasks/PLAN_UX_AUDIT_V1_8.md) (yang kembali mengulang temuan v1.7 seperti penghapusan kartu peran `/login` & salin alamat LAN).
   - [tasks/handoff.md](file:///d:/CODE-REPO/apps-adm-medic/tasks/handoff.md) **tidak pernah dibuat** padahal dirujuk sebagai langkah wajib Boot Sequence `medic-orchestrator.md` dan `/handoff`. Sementara handoff lintas-sesi di `ai-memory` (23 Des) masih menunjuk worktree `refactor_stitch_ui_screens` yang sudah tidak terdaftar di `git worktree list`.
2. **Kebersihan Git & File Pribadi di Repo Proyek:**
   - Branch `v1.6` menumpuk **48 file modified + 9 item untracked** yang mencampur kode fitur v1.6, pembaruan launcher, refactor `.agent/`, dan dokumen rencana v1.7/v1.8 tanpa commit atomik per fase.
   - **3 git worktree lama** masih tertinggal (`analisis_peningkatan_sistem`, `stich_screens_adm_medic`, `sync_stitch_screens_adm`).
   - [docs/global_inventory_docs.md](file:///d:/CODE-REPO/apps-adm-medic/docs/global_inventory_docs.md) (`46,0 KB`, untracked) berisi profil lingkungan lokal workstation (`C:\Users\darma\...`) dan seharusnya **tidak ditaruh di repo kode aplikasi klinik**.
3. **Risiko Teknis Terkait Workflow UI:**
   - **Headroom CSS sangat tipis:** `static/css/` saat ini **`23,45 KB / 25 KB` (`93,8%`)** — sisa hanya **`1,55 KB`** untuk seluruh rencana `v1.7` + `v1.8`.
   - **Anomali `static/js/htmx.min.js`:** File bernama `htmx.min.js` (`14,43 KB`) sebenarnya berisi *mini-runtime JS kustom* yang terus diedit langsung untuk logika aplikasi (filter antrean, login role, rencana alert alergi & dirty-form guard), sehingga membingungkan agen baru yang mengira file itu pustaka vendor HTMX standar.

---

## 4. Peta Jalan Perbaikan Terprioritas

Urutan di bawah disusun berdasarkan **rasio dampak tertinggi dengan perubahan paling bedah (*high leverage, low churn*)**:

### Prioritas 0 — Perbaiki yang Diam-Diam Mati & Bocor *(Dampak Langsung Terbesar)*
1. **Aktifkan 3 file rule modular** dengan menambahkan YAML frontmatter valid (dan migrasi folder `.agent/` → `.agents/` secara terencana):
   - `clinical-safety.md` → `trigger: always_on` (karena `1,86 KB` sangat ringan dan berstatus *CRITICAL — BLOCK*).
   - `rust-standards.md` → `trigger: glob` dengan `globs: "*.rs, Cargo.toml"`.
   - `minimalism-yagni.md` → `trigger: model_decision` (dengan `description` ringkas) atau gabungkan intinya ke `AGENTS.md` agar tidak dobel dengan plugin global `ponytail`.
2. **Kunci `tools:` secara eksplisit pada 5 auditor Read-Only & Orchestrator:**
   - Untuk `qa-auditor`, `silent-failure-hunter`, `a11y-architect`, `e2e-runner`, `ux-clinic-analyst`: tetapkan whitelist read-only (mis. `read_file` + `run_command` hanya bila butuh jalankan test/browser di `e2e-runner`, **tanpa** `write_file`/`edit_file`).
   - Untuk `medic-orchestrator`: putuskan secara sadar apakah tetap zero-coding ketat atau mengizinkan fast-path; jika zero-coding, dokumentasikan batasnya dengan jelas.
3. **Tegakkan blokir `supabase_mcp` di level workspace & perbaiki koneksi MCP global:**
   - Buat `.agents/mcp_config.json` (atau nonaktifkan di ruang lingkup proyek) agar `supabase_mcp` berstatus `"disabled": true` secara mekanis di V1.
   - Audit `~/.gemini/config/mcp_config.json` lewat `/ag-mcp-check` (`validate_agy.py --type mcp --json`) untuk memperbaiki `1 ERROR` yang membuat `codegraph`, `graphify`, `chrome-devtools`, `gridcraft`, `pdfcraft`, dan `ai-memory` tidak terhubung.

### Prioritas 1 — Pangkas Bloat Konteks & Hapus *Orchestration Tax*
4. **Bersihkan `.agent/skills/` dari 13 skill non-V1 + rapikan frontmatter:**
   - Hapus (atau pindahkan/exclude via `.agents/skills.json`) **13 skill non-V1** (`domain-embedded`, `domain-iot`, `domain-ml`, `domain-cloud-native`, `domain-cli`, `core-*`, `rust-skill-creator`, `rust-daily`, `m14-mental-model`, `meta-cognition-parallel`) serta `unsafe-checker` (`189 KB` FFI rules untuk proyek `0` unsafe) — menghemat **>260 KB di repo** dan **~688+ token/turn** di prompt.
   - Hapus key frontmatter non-Antigravity (`user-invocable`, `globs`, `argument-hint`, `context`, `agent`, `origin`, `source`) dan pangkas keyword CJK pada skill yang dipertahankan sampai `validate_agy.py --type workspace` keluar dengan **exit code `0` (`0 ERROR`)**.
5. **Tambahkan *Size-Tier Fast Path* pada `medic-orchestrator` & selaraskan dengan `leader-router`:**
   - **`Small` (`<= 2` file, tanpa ubah skema/RBAC/PHI):** Kerjakan langsung atau cukup 1 builder + `check.ps1 -Mode task` (hindari spawn 5 subagent).
   - **`Standard` (`3–5` file / 1 domain):** 1–2 spesialis + 1 auditor relevan (`qa-auditor` atau `a11y-architect`).
   - **`Large` / Menyentuh PHI, RBAC, FEFO, Migrasi, atau Rilis:** Jalankan penuh pipeline estafet + audit paralel.
   - Ubah `model: pro`/`flash` pada agent menjadi `model: inherit` (kecuali subagent ringan tertentu yang memang sengaja `flash`), dan koreksi teks *"10 spesialis"* menjadi jumlah aktual (atau konsolidasikan dari 11 menjadi 7–8 peran inti agar lebih lincah).
6. **Berikan *Explicit Path* atau Ganti 21 Referensi Skill `dmi: true`:**
   - Untuk skill global yang benar-benar penting (`karpathy-guidelines` atau ringkas 3 prinsip intinya langsung di `AGENTS.md`), cantumkan path eksplisitnya atau hilangkan daftar 10+ nama skill `dmi: true` per agent yang tidak pernah dibaca agar instruksi agent kembali tajam & kredibel.
7. **Migrasi 6 file `.agent/workflows/*.md` ke `.agents/skills/<name>/SKILL.md`:**
   - Beri `disable-model-invocation: true` pada skill slash command (`/dev`, `/build-slice`, `/review-diff`, `/verify`, `/rust-fix`, `/handoff`) sehingga siap dipakai on-demand dengan `0` token overhead dan sesuai standar Antigravity terkini.

### Prioritas 2 — Perkuat Gate Mekanis & Rapikan State Proyek
8. **Tutup celah `scripts/check.ps1` & perbaiki kecepatan `-Mode fast`:**
   - Tambah cek Floor Guard di `check.ps1` untuk `#[allow(`, `panic!(`, dan `DELETE\s+FROM\s+medical_records` di `src/` non-test.
   - Pertimbangkan memisahkan `-Mode fast` (`Floor Guard` + `cargo fmt --check` + `cargo check`, target nyata `< 5–8 dtk`) dari `-Mode task` (`+ clippy -D warnings + offline/budget + cargo test`).
9. **Rapikan `GEMINI.md`, Git, Worktree, & Plan Tunggal:**
   - Pangkas `GEMINI.md` dari `8,6 KB` menjadi router tipis (`<= 2,5 KB`) tanpa mengulang isi `AGENTS.md` / `medic-orchestrator.md`.
   - Hapus duplikat `docs/PLAN_UX_AUDIT_V1_7.md`, konsolidasikan `PLAN_UX_AUDIT_V1_7.md` + `PLAN_UX_AUDIT_V1_8.md` menjadi **1 backlog aktif tunggal**, keluarkan `docs/global_inventory_docs.md` dari repo proyek, buat commit bersih untuk perubahan `v1.6`, pangkas 3 worktree lama, dan refresh `.codegraph/`.
   - Pertimbangkan merename `static/js/htmx.min.js` → `static/js/clinic.js` (atau pisahkan bila memang bukan vendor HTMX) agar tidak menyesatkan agen UI berikutnya.
