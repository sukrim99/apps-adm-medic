---
name: frontend-a11y
description: Pola aksesibilitas HTML semantik, form, navigasi keyboard, fokus, dan kontras warna WCAG AA untuk Askama + HTMX di perangkat jadul.
origin: Adapted from ECC (frontend-a11y)
---

# Frontend Accessibility Patterns (Askama + HTMX)

## Kapan Digunakan
Saat membangun atau mereview template HTML Askama, form pendaftaran/vital/SOAP/kasir, tabel antrean, modal konfirmasi, atau CSS.

## Pola Wajib
1. **HTML Semantik:** Gunakan `<button>`, `<a href>`, `<nav>`, `<main>`, `<table>` dengan `<thead>`/`<th scope="col">` — dilarang memakai `<div onclick>` untuk tombol.
2. **Form Ramah Awam:** Setiap input wajib punya `<label for="id_input">` yang jelas, pesan error terhubung via `aria-describedby`, dan `aria-invalid="true"` saat validasi gagal.
3. **Target Klik & Kontras:** Tinggi tombol & input minimal `44px`; kontras teks >= 4.5:1; badge status selalu menyertakan teks (bukan warna saja).
4. **Fokus & HTMX:** Gunakan `aria-live="polite"` untuk pembaruan fragmen HTMX (notifikasi simpan/error) dan pastikan `:focus-visible` selalu terlihat jelas saat navigasi `Tab`.