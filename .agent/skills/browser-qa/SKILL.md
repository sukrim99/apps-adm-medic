---
name: browser-qa
description: Verifikasi UI end-to-end di browser nyata (Playwright MCP / uji manual): cek console error, alur form & auth 4 role, print preview thermal/A4, dan nol request CDN eksternal.
origin: Adapted from ECC (browser-qa)
---

# Browser QA (`apps-adm-medic`)

## Kapan Digunakan
Saat mencapai Checkpoint fase atau sebelum rilis `.exe` untuk memastikan UI benar-benar bekerja di browser nyata.

## Langkah Verifikasi
1. **Smoke & Offline Check:** Buka aplikasi di server lokal LAN, pastikan nol console error, nol uncaught exception, dan **0 request ke domain eksternal/CDN**.
2. **Auth & Alur Kritis:** Uji login 4 role, form pendaftaran pasien, input vital + alergi, layar SOAP + resep dokter, serah obat FEFO, dan pembayaran kasir.
3. **Viewport & Print:** Verifikasi tampilan rapi di layar desktop lama (`1366x768`) dan tablet (`768x1024`), serta cek `@media print` untuk Struk Thermal 58/80mm dan Surat A4 (elemen `.no-print` hilang).
4. **Verdict:** Keluarkan status tegas **`SHIP`** atau **`DO-NOT-SHIP`** beserta daftar temuan.