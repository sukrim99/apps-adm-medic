# Dokumentasi Brand & Design System — `apps-adm-medic`

Direktori ini menjadi acuan tunggal (*single source of truth*) identitas merek, token visual, komponen UI, dan gaya bahasa antarmuka untuk `apps-adm-medic` (*Clinical Operations Design System*) pada `[ISI_NAMA_INSTANSI]`.

## Daftar Dokumen

| Dokumen | Cakupan | Kapan Dibaca |
|---|---|---|
| [BRAND_GUIDELINES.md](./BRAND_GUIDELINES.md) | 5 bagian inti pedoman merek: aksioma, identitas visual (Light & Dark), nada suara, Do/Don't, dan checklist verifikasi. | Sebelum merancang fitur baru, materi visual, atau memberi instruksi ke AI agent. |
| [VISUAL_TOKENS.md](./VISUAL_TOKENS.md) | Token lengkap warna Light/Dark/Semantik, skala tipografi (`Wix Madefor Display`, `Radio Canada Big`, `Spline Sans Mono`), spasi, bentuk, dan motion. | Saat mengedit CSS (`static/css/app.css`, `print.css`) atau membangun tema gelap. |
| [VOICE_AND_MICROCOPY.md](./VOICE_AND_MICROCOPY.md) | Aturan Title Case vs Sentence case, format lokal Indonesia (`Rp`, `WIB`, `RM-000142`), kamus istilah, dan contoh pesan UI. | Saat menulis label, tombol, validasi form, alert, atau *empty state*. |
| [COMPONENT_GUIDE.md](./COMPONENT_GUIDE.md) | Struktur shell (`220px` sidebar, `56px` topbar) dan aturan pakai 5 keluarga komponen kanonis (`Badge`, `Button`, `Card`, `Table`, `Typography`). | Saat merakit atau mengaudit halaman HTML/Askama. |

## Catatan Data Belum Tersedia

Nama resmi fasilitas kesehatan, alamat, nomor kontak, dan logo instansi belum ditetapkan secara statis di repositori ini. Gunakan penanda `[ISI_NAMA_INSTANSI]` pada seluruh dokumen dan template hingga diisi melalui pengaturan aplikasi.
