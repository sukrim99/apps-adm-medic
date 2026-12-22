---
name: healthcare-phi-compliance
description: Pola proteksi data pasien (PHI/PII) untuk klinik: klasifikasi data sensitif, kontrol akses 4 role server-side, audit trail, dan pencegahan kebocoran di log, error, URL, dan browser storage.
origin: Adapted from ECC (healthcare-phi-compliance)
---

# Healthcare PHI/PII Compliance (`apps-adm-medic`)

## Kapan Digunakan
Setiap kali menyentuh data pasien (`patients`, `vitals`, `medical_records`, `prescriptions`, `medical_letters`), logging, error handler, atau RBAC.

## Checklist Wajib
1. **Klasifikasi PHI:** Nama lengkap, NIK, tanggal lahir, alamat, No. HP, alergi, keluhan, SOAP, diagnosa, dan resep adalah PHI.
2. **Nol PHI di Log & Error:** Di `tracing::*` dan pesan error teknis, catat hanya `patient_id`, `visit_id`, atau `user_id` — bukan nama/NIK/diagnosa pasien.
3. **Nol PHI di Browser Storage:** Jangan menyimpan data pasien di `localStorage` atau `sessionStorage`; sesi hanya memakai cookie `HttpOnly; SameSite=Lax`.
4. **RBAC Minimum Privilege:** Resepsionis tidak boleh mengakses isi SOAP dokter; Asisten melihat alergi & vital terbatas; hanya Dokter yang boleh menulis/merevisi SOAP.
5. **Integritas Relasi:** Dilarang `ON DELETE CASCADE` yang menghapus riwayat medis pasien.