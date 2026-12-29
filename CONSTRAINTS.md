# CONSTRAINTS.md — Kontrak Kualitas `apps-adm-medic`

Terakhir ditinjau: 2026-12-28
Dokumen ini adalah kontrak kualitas mekanis proyek (sumber kebenaran tunggal). **Jangan melonggarkan ambang batas atau menghapus cek di sini demi membuat perubahan lulus gate.**

---

## 1. Floor (Selalu Ditegakkan Tanpa Pengecualian — Blocking)

- **Tanpa suppression baru:** Dilarang menambah `#[allow(...)]` (termasuk `clippy::*`, `dead_code`, `unused`) pada kode produksi (`src/`) tanpa baris pengecualian tertulis berbatas waktu di Bagian 5.
- **Tanpa stub atau panic produksi:** Dilarang meninggalkan `todo!()`, `unimplemented!()`, atau `panic!()` di `src/`.
- **Tanpa blocking sleep di async:** Dilarang menggunakan `std::thread::sleep` di `src/`; gunakan `tokio::time::sleep`.
- **Tanpa test yang dilewati/dihapus:** Dilarang menambah `#[ignore]`, menghapus test, atau memangkas assertion agar build hijau.
- **Tanpa secret atau data produksi di repo:** Dilarang menyimpan password, session secret, atau file `.db` produksi di repositori.
- **Keselamatan klinis & PHI:** Data `medical_records` wajib *append-only* per `revision_no` (tanpa hard-delete), dan `audit_logs` / log aplikasi dilarang memuat PHI (nama pasien, NIK, diagnosis, keluhan).
- **Integritas kontrak:** Perubahan yang melonggarkan `CONSTRAINTS.md` atau `scripts/check.ps1` dalam commit fitur yang sama dianggap pelanggaran gate.

---

## 2. Ambang Batas Terukur (Enforced — Blocking)

Setiap baris menunjuk langsung ke perintah mekanis yang menegakkannya.

| Dimensi | Aturan & Alasan | Dicek Oleh | Jalan Saat |
|---|---|---|---|
| **Floor Guard** | Nol `todo!()`, `unimplemented!()`, `#[ignore]` (`src/`, `tests/`); nol `std::thread::sleep`, `#[allow(...)]`, `panic!()` (`src/`). Mencegah kode setengah jadi & suppression diam-diam. | `.\scripts\check.ps1 -Mode fast` | fast, task, full |
| **Format Rust** | 100% sesuai `rustfmt` agar diff bersih dan deterministik. | `cargo fmt --check` | fast, task, full |
| **Lint & Safety** | Nol warning Clippy pada semua target (`lib`, `bin`, `tests`). | `cargo clippy --all-targets -- -D warnings` | fast, task, full |
| **Offline-First** | Nol URL eksternal/CDN di `templates/` & `static/` (kecuali namespace SVG standar). Klinik wajib berjalan 100% LAN tanpa internet. | `.\scripts\check.ps1 -Mode task` | task, full |
| **Budget CSS** | Total `static/css/*.css` <= 25 KB (`25.600 B`) demi perangkat klinik lama. | `.\scripts\check.ps1 -Mode task` | task, full |
| **Budget JS** | Total `static/js/*.js` <= 20 KB (`20.480 B`) demi perangkat klinik lama. | `.\scripts\check.ps1 -Mode task` | task, full |
| **Test Suite & Ratchet** | 100% lulus, total test **>= 155** (tidak boleh turun), waktu eksekusi test **<= 90 dtk** (dijaga dengan `argon2`/`blake2` `opt-level = 2` di `Cargo.toml`). | `.\scripts\check.ps1 -Mode task` | task, full |
| **Security: Dependencies** | Nol kerentanan dependency baru di luar Exceptions Bagian 5 (cek eksternal terhadap RustSec Advisory DB). | `.\scripts\check.ps1 -Mode full` (`cargo audit`) | full / release |
| **Accessibility (WCAG 2.2 AA)** | Nol pelanggaran `critical` atau `serious` pada halaman aktif (cek eksternal via `axe-core` + `scripts/quality-gate.mjs`). | `.\scripts\check.ps1 -Mode a11y -A11yUrl <URL_SERVER_LOKAL>` | runtime QA / fase close |
| **Release Binary** | Build rilis single `.exe` bersih tanpa error. | `.\scripts\check.ps1 -Mode full` (`cargo build --release`) | full / release |

---

## 3. Metrik Pantauan (Measured, Must Not Regress)

| Metrik | Baseline (2026-12-28) | Target / Batas | Arah |
|---|---|---|---|
| Total unit & integration test | 155 passed (0 failed) | >= 155 | tidak boleh turun |
| Waktu eksekusi `cargo test` | ~7,5 dtk | <= 90 dtk | tidak boleh melambat |
| Durasi warm `check.ps1 -Mode task` | ~23,1 dtk | <= 90 dtk | tidak boleh melambat |
| Total ukuran CSS (`static/css/`) | 22,05 KB | <= 25 KB | tidak boleh naik |
| Total ukuran JS (`static/js/`) | 19,43 KB | <= 20 KB | tidak boleh naik |
| Ukuran HTML per halaman | *(ukur saat Fase 5.2)* | <= 50 KB | tidak boleh naik |
| Konsumsi RAM server saat idle | *(ukur saat Fase 5.2)* | <= 35 MB | tidak boleh naik |
| Waktu respons LAN lokal | *(ukur saat Fase 5.2)* | < 300 ms | tidak boleh melambat |

---

## 4. Perintah Gate Tunggal

```powershell
# Cepat setelah edit (Floor Guard + fmt + clippy)
.\scripts\check.ps1 -Mode fast

# Sebelum menandai 1 task selesai (fast + offline + budget aset + 155+ test & ratchet)
.\scripts\check.ps1 -Mode task

# Audit aksesibilitas WCAG 2.2 AA terhadap server lokal yang sedang berjalan
.\scripts\check.ps1 -Mode a11y -A11yUrl "<URL_SERVER_LOKAL>"

# Sebelum checkpoint fase / rilis single .exe (task + cargo audit + cargo build --release; opsional + -A11yUrl)
.\scripts\check.ps1 -Mode full
```

---

## 5. Exceptions (Berbatas Waktu — Maksimal 90 Hari)

| ID | Aturan | Path / Crate | Alasan | Owner | Kadaluarsa |
|---|---|---|---|---|---|
| **E1** | `cargo-audit` (`RUSTSEC-2026-0367`, `0368`, `0369`, `0429`, `0545`, `0548`) | `zip 2.6.1` (transitif via `rust_xlsxwriter 0.84.2`) | Hanya dipakai *write-only* untuk ekspor `.xlsx`; aplikasi tidak pernah mengekstrak arsip ZIP tidak tepercaya. Tunggu rilis `rust_xlsxwriter` yang mendukung `zip >= 9`. | @owner | 2027-03-28 |
| **E2** | `cargo-audit` (`RUSTSEC-2026-0459`, medium 6.8) | `libsqlite3-sys 0.30.1` (transitif via `sqlx 0.8.6`) | Database SQLite berjalan lokal di LAN klinik tepercaya; patch memerlukan upgrade mayor `sqlx` (`libsqlite3-sys >= 0.39`). | @owner | 2027-03-28 |
| **E3** | `cargo-audit` (`RUSTSEC-2023-0071`, medium 5.9) | `rsa 0.9.10` (transitif tidak aktif di `Cargo.lock`) | Tidak terkompilasi pada target SQLite aktif (`cargo tree -i rsa` kosong); aplikasi memakai `argon2id` & `sha2`. | @owner | 2027-03-28 |
