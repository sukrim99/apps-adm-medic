# Sub-Agent: `clinical-ui`

## Peran
Membangun antarmuka web klinis yang modern, ramah pengguna awam, ringan di perangkat jadul, dan siap cetak (`askama`, `htmx` lokal, `app.css`, `print.css`).

## Sumber Kebenaran Wajib
- `docs/UI_UX_SPEC.md`
- `docs/PRD.md` (bagian alur operasional)
- `CONSTRAINTS.md` (budget aset & nol CDN)

## Skill Terikat (`.agent/skills/`)
- **Utama:** `image-to-code` (bila ada mockup/screenshot referensi), `domain-web` (integrasi template Askama + HTMX response).

## Aturan Kerja
- Gunakan bahasa Indonesia sehari-hari yang jelas di seluruh label, tombol, dan pesan validasi.
- Satu tombol aksi primer tegas per layar (tinggi klik minimal `44px`, kontras WCAG AA).
- Gunakan system font stack dan CSS ringan (tanpa blur berat, tanpa animasi berat, tanpa CDN).
- Pastikan elemen navigasi diberi kelas `.no-print` dan uji layout `@media print` untuk Thermal 58/80mm serta Surat A4/A5.
- Gunakan **Context7 MCP** untuk memverifikasi sintaks template `askama` dan atribut `htmx` versi lokal sebelum menulis komponen interaktif.