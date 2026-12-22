---
description: Entry-point tunggal untuk menjalankan medic-orchestrator pada semua jenis pekerjaan development (build, revisi, bugfix, review, rilis, handoff).
---

# Workflow: `/dev`

Aktifkan **`.agent/agents/medic-orchestrator.md`** sebagai koordinator utama.

1. Jalankan **Boot Sequence** dari `medic-orchestrator.md`.
2. Petakan permintaan pengguna ke baris yang sesuai pada **Tabel Routing Mode Kerja & Sub-Agent**.
3. Orkestrasikan workflow & sub-agent terkait secara berurutan hingga gate verifikasi (`.\scripts\check.ps1`) lulus `PASS`.
4. Tutup dengan ringkasan singkat: mode yang dijalankan, file berubah, hasil gate aktual, dan langkah berikutnya di `tasks/todo.md`.