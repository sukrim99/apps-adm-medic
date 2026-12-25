# Panduan Nada Suara & Microcopy UI — `apps-adm-medic`

Acuan penulisan teks antarmuka yang tenang, langsung, dan konsisten dengan strategi konten *Clinical Operations Design System*.

## 1. Aturan Kapitalisasi & Format Lokal

- **Title Case:** Wajib untuk item navigasi sidebar, judul halaman, judul kartu, dan tombol aksi primer (contoh: `Daftar Pasien`, `Cek Tensi & Vital`, `Bayar & Cetak Struk`).
- **Sentence case:** Wajib untuk teks bantuan (*helper text*), notifikasi/alert, pesan validasi, dan *empty state* tabel.
- **Format Angka, Kode & Tanggal (Lokal Indonesia):**
  - Mata uang: `Rp 45.000` (titik sebagai pemisah ribuan, tanpa `,00` bila bulat, pakai `tabular-nums`).
  - Tanggal & waktu: `22 Des 2026`, `08:45 WIB`.
  - Nomor identitas: Nomor RM (`RM-000142`) dan kode antrean (`A-001`) memakai `Spline Sans Mono` + `tabular-nums`.

## 2. Kamus Istilah Operasional

| Gunakan (Bahasa Kerja Staf) | Hindari (Jargon Teknis / Asing) |
|---|---|
| Daftar Pasien | Patient Registration |
| Cek Tensi & Vital | Triage / Initial Screening |
| Periksa Dokter | Clinical Consultation / EMR Entry |
| Serahkan Obat | Dispense Medication |
| Bayar & Cetak Struk | Checkout / Invoice Settlement |
| Simpan Data | Commit / Submit Payload |

## 3. Pola & Contoh Microcopy per Skenario

| Skenario | Tepat | Kurang Tepat |
|---|---|---|
| **Empty State Antrean** | `Belum ada pasien dalam antrean hari ini. Daftarkan kunjungan baru untuk memulai.` | `Tidak ada data ditemukan (0 rows).` |
| **Validasi Input** | `Nomor HP pasien wajib diisi (minimal 10 digit) sebelum mendaftar antrean.` | `Field phone_number invalid.` |
| **Peringatan Alergi** | `Pasien memiliki riwayat alergi: Amoxicillin. Periksa ulang pilihan obat sebelum menyimpan resep.` | `Warning! Alergi terdeteksi, hati-hati ya dok.` |
| **Stok Tidak Cukup** | `Stok Paracetamol 500mg tersisa 5 tablet. Kurangi jumlah resep atau perbarui stok di menu Farmasi.` | `Error 409: Inventory constraint violation.` |
| **Konfirmasi Batal** | `Batalkan kunjungan ini? Data antrean akan dihapus dari daftar aktif hari ini.` | `Yakin mau hapus? Aksi tidak bisa dibatalkan!` |
| **Gangguan Koneksi LAN** | `Koneksi ke server lokal terputus. Periksa kabel jaringan atau coba muat ulang halaman.` | `Request timeout / Network failure.` |
