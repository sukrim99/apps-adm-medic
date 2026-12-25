---
name: verify
description: "Jalankan verifikasi penuh (quality gate, RBAC, FEFO, offline-CDN, dan release check) sebelum mengklaim selesai."
disable-model-invocation: true
---

# Workflow: `/verify`

## Prinsip: Bukti Sebelum Klaim
Dilarang menyatakan tugas/fase selesai sebelum menjalankan perintah verifikasi aktual dan membaca outputnya. Rujuk `m10-performance` dan `m07-concurrency` saat mengaudit performa/konkurensi.

## Langkah Eksekusi

1. Jalankan gate lengkap:
   ```powershell
   .\scripts\check.ps1 -Mode full
   ```
2. Periksa invarian kritis proyek:
   - **RBAC:** Setiap route baru memiliki pemeriksaan role server-side (bukan hanya sembunyi di HTML).
   - **Data Medis:** Tidak ada query `DELETE` pada `medical_records`.
   - **Transaksi Atomik:** Pemotongan stok FEFO dan pembayaran kasir berjalan di dalam transaksi SQLite `BEGIN IMMEDIATE`.
   - **Offline-First & Budget:** Nol URL eksternal/CDN; CSS ≤ 25 KB; JS ≤ 20 KB.
3. Laporkan output aktual (pass/fail per tahap + jumlah test lulus). Jika ada 1 saja yang gagal, status akhir wajib **BELUM SELESAI**.
