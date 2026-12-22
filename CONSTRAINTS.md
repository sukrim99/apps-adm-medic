# CONSTRAINTS.md — Kontrak Kualitas `apps-adm-medic`

Terakhir ditinjau: 2026-12-22
Dokumen ini adalah kontrak kualitas mekanis proyek. **Jangan melonggarkan ambang batas di sini demi membuat perubahan lulus cek.**

## 1. Floor (Selalu Ditegakkan Tanpa Pengecualian)

- **Tanpa suppression baru:** Dilarang menambah `#[allow(clippy::...)]`, `#[allow(dead_code)]`, atau `#[allow(unused)]` pada kode produksi tanpa baris pengecualian tertulis di bagian Exceptions.
- **Tanpa stub belum selesai:** Dilarang meninggalkan `todo!()`, `unimplemented!()`, atau `panic!()` di jalur request HTTP.
- **Tanpa test yang dilewati/dihapus:** Dilarang menambah `#[ignore]` atau menghapus assertion test yang gagal.
- **Tanpa secret di kode sumber:** Dilarang menyimpan password, session secret, atau file `.db` produksi di repositori.
- **Tanpa hard-delete rekam medis:** Data `medical_records` wajib append-only per `revision_no`.

## 2. Ambang Batas Terukur (Enforced)

| Dimensi | Aturan | Dicek Oleh | Jalan Saat |
|---|---|---|---|
| Format Rust | 100% sesuai `rustfmt` | `cargo fmt --check` | fast, task, full |
| Lint & Safety | Nol warning Clippy | `cargo clippy --all-targets -- -D warnings` | fast, task, full |
| Test Suite | 100% unit & integration test lulus | `cargo test` | task, full |
| Floor Guard | Nol `todo!()`, `unimplemented!()`, `#[ignore]` | `.\scripts\check.ps1 -Mode fast` | fast, task, full |
| Offline-First | Nol URL eksternal/CDN di `templates/` & `static/` | `.\scripts\check.ps1 -Mode task` | task, full |
| Budget CSS | Total `static/css/*.css` <= 25 KB | `.\scripts\check.ps1 -Mode task` | task, full |
| Budget JS | Total `static/js/*.js` <= 20 KB | `.\scripts\check.ps1 -Mode task` | task, full |
| Release Binary | Build rilis single `.exe` bersih | `cargo build --release` | full / release |

## 3. Metrik Pantauan (Measured, Must Not Regress)

| Metrik | Target V1 | Arah |
|---|---|---|
| Ukuran HTML per halaman | <= 50 KB | tidak boleh naik |
| Konsumsi RAM server saat idle | <= 35 MB | tidak boleh naik |
| Waktu respons LAN lokal | < 300 ms | tidak boleh melambat |

## 4. Perintah Gate Tunggal

```powershell
# Cepat setelah edit (< 5 detik)
.\scripts\check.ps1 -Mode fast

# Sebelum menandai 1 task selesai di tasks/todo.md (< 90 detik)
.\scripts\check.ps1 -Mode task

# Sebelum checkpoint fase / rilis single .exe
.\scripts\check.ps1 -Mode full
```

## 5. Exceptions

| ID | Aturan | Path | Alasan | Owner | Kadaluarsa |
|---|---|---|---|---|---|
| *(kosong)* | — | — | — | — | — |