---
name: healthcare-emr-patterns
description: Pola pengembangan EMR untuk klinik praktik mandiri: alur kunjungan terstruktur, catatan SOAP append-only, banner alergi non-dismissable, peresepan aman, dan UI klinis ramah dokter.
origin: Adapted from ECC (healthcare-emr-patterns)
---

# Healthcare EMR Patterns (`apps-adm-medic`)

## Kapan Digunakan
Saat membangun atau mereview `vitals-triage`, `emr-rx`, `pharmacy-stock`, atau `medical_letters`.

## Pola Wajib
1. **Alur Kunjungan Terkunci State:** Transisi `REGISTERED -> VITALS_DONE -> EXAMINED -> DISPENSED -> PAID` hanya boleh maju lewat aksi tervalidasi di server.
2. **Rekam Medis Append-Only:** Perubahan SOAP setelah simpan membuat `revision_no + 1`; versi lama tidak pernah dihapus atau ditimpa.
3. **Keselamatan Peresepan:** Layar resep dokter menampilkan banner alergi merah non-dismissable + sisa stok real-time per obat; jumlah obat wajib `qty > 0` dan aturan pakai wajib terisi.
4. **Efisiensi Dokter:** Panel samping menampilkan ringkasan biodata, tanda vital hari ini, alergi, dan riwayat kunjungan sebelumnya dalam satu layar tanpa berpindah tab.
5. **Audit Klinis:** Setiap simpan/revisi SOAP, penyerahan obat FEFO, dan penerbitan surat medis menulis entri ke `audit_logs`.