---
name: make-interfaces-feel-better
description: Detail design-engineering praktis (spasi, radius konsentris, hierarki tipografi, state interaksi, empty state) agar UI klinis terasa modern dan rapi tanpa beban JS/CSS berat.
origin: Adapted from ECC (make-interfaces-feel-better)
---

# Make Interfaces Feel Better (Lightweight Clinical UI)

## Kapan Digunakan
Saat memoles `static/css/app.css`, kartu dashboard, form, tabel antrean, atau ketika tampilan terasa datar, sempit, atau membingungkan bagi pengguna awam.

## Prinsip Praktis (Zero Bloat)
1. **Concentric Radius:** Jika kartu ber-radius `12px` dengan padding `16px`, elemen di dalamnya memakai radius lebih kecil (`6px`–`8px`) agar selaras secara optis.
2. **Hierarki & Spasi Lega:** Pisahkan bagian form (Biodata, Tanda Vital, SOAP, Resep) dengan jarak konsisten dan judul bagian yang tegas; hindari dinding input rapat.
3. **State Interaksi Jelas:** Setiap tombol dan baris tabel punya state `:hover`, `:active`, `:focus-visible`, dan indikator loading HTMX (`htmx-indicator`) agar staf tahu kliknya sudah terbaca.
4. **Empty & Error State Membantu:** Jika antrean atau hasil pencarian kosong, tampilkan pesan singkat + 1 tombol aksi langsung (mis. *"+ Daftarkan Pasien Baru"*).
5. **Ringan untuk PC Jadul:** Hindari `backdrop-filter: blur()`, shadow berlapis berat, atau animasi terus-menerus; gunakan border tipis `1px` dan warna permukaan kontras lembut.