---
trigger: always_on
description: "Aturan CRITICAL keselamatan klinis & proteksi PHI apps-adm-medic: nol PHI di log/error/URL/storage, banner alergi non-dismissable, stok FEFO atomik, rekam medis append-only, dan audit trail WIB."
---

# Clinical Safety & PHI Protection Rules (Adapted from ECC)

Data pasien adalah data medis sensitif. Pelanggaran aturan di bawah ini berstatus **CRITICAL — BLOCK**.

## 1. Proteksi PHI / Data Pasien
- **Nol PHI di log & error:** Dilarang menulis nama pasien, NIK, tanggal lahir, diagnosa, keluhan, atau obat pasien ke `tracing::info!`, `eprintln!`, atau pesan error mentah. Di log server cukup catat ID numerik (`visit_id`, `patient_id`, `user_id`).
- **Nol PHI di URL query string:** Hindari mengirim NIK/diagnosa di query URL GET (pencarian pasien gunakan parameter ringan tanpa menyimpan data medis di history URL sensitif).
- **Nol PHI di `localStorage`/`sessionStorage`:** Seluruh state klinis dirender dari server; browser klien tidak boleh menyimpan data pasien secara permanen.

## 2. Keselamatan Klinis (Patient Safety)
- **Banner Alergi Non-Dismissable:** Peringatan alergi obat di layar Dokter dan Farmasi wajib tampil permanen (merah tegas, tidak boleh berupa toast yang hilang otomatis).
- **Validasi Input Ketat:** Input tanda vital, jumlah obat (`qty > 0`), atau nominal negatif wajib ditolak secara eksplisit — tidak boleh diam-diam diabaikan atau dibulatkan ke nol.
- **Stok FEFO Atomik:** Batch kedaluwarsa (`expiry_date < hari_ini`) wajib otomatis dilewati; kekurangan stok wajib membatalkan seluruh transaksi penyerahan obat.

## 3. Integritas Data Medis
- **Nol `ON DELETE CASCADE` ke data klinis:** Penghapusan tidak boleh merembet ke `medical_records`, `prescriptions`, atau `invoices`.
- **Append-Only Rekam Medis:** Perubahan SOAP setelah tersimpan dicatat sebagai revisi baru (`revision_no + 1`), bukan menimpa atau menghapus catatan lama.
- **Audit Trail & Timezone:** Setiap aksi buat/revisi EMR, serah/penyesuaian stok, batal kunjungan, dan pembayaran wajib tercatat di `audit_logs` dengan timezone konsisten WIB (`+07:00`).