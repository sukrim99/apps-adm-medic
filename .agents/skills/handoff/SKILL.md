---
name: handoff
description: "Simpan batas sesi yang bisa dilanjutkan ulang (restartable session boundary) ke tasks/handoff.md sebelum pindah sesi atau compact."
disable-model-invocation: true
---

# Workflow: `/handoff`

## Langkah Eksekusi

1. Kumpulkan status aktual dari `git status`, `tasks/todo.md`, dan hasil verifikasi terakhir.
2. Tulis atau perbarui `tasks/handoff.md` berisi tepat 5 bagian ringkas:
   - **Tugas Selesai & Keputusan Aktif:** Ringkasan 2–4 baris.
   - **Tugas Berikutnya:** Nomor & judul task berikutnya di `tasks/todo.md`.
   - **Status Working Tree:** File berubah (committed / uncommitted).
   - **Baseline Verifikasi Terakhir:** Perintah `check.ps1` yang terakhir dijalankan dan hasilnya.
   - **Blocker / Pertanyaan Terbuka:** Daftar item yang menunggu keputusan pengguna (atau "Tidak ada").
3. Pastikan tidak ada informasi rahasia di `tasks/handoff.md`.
