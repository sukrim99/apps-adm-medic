# apps-adm-medic

Aplikasi web administrasi klinik praktik mandiri dokter umum yang berjalan **100% lokal di jaringan WiFi/LAN** (*offline-first*). Seluruh tampilan, aset statis, dan database SQLite tertanam dalam satu program Windows (`.exe`) tanpa ketergantungan internet maupun CDN eksternal.

## Ringkasan Fitur & Peran (4 Role)

- **Teknologi:** Rust (`axum` + `tokio` + `askama` + `htmx` lokal) dan SQLite (mode WAL, migrasi otomatis).
- **Alur Klinik Terpadu:** Pendaftaran & antrean pasien, pemeriksaan awal (tanda vital), rekam medis SOAP & resep dokter (riwayat revisi terjaga), farmasi & pengurangan stok FEFO, kasir & cetak struk thermal/A4, surat medis (sakit/sehat/rujukan), laporan Excel/CSV, serta cadangan data (backup) otomatis harian.
- **4 Peran Pengguna:**
  1. **Admin:** Kelola akun staf, profil klinik, cadangan/unduh backup, serta pemantauan penuh administrasi (tidak mengubah catatan medis dokter).
  2. **Resepsionis:** Pendaftaran pasien, antrean, pembayaran kasir, cetak struk, serta laporan kunjungan & pendapatan.
  3. **Asisten:** Pemeriksaan awal (tanda vital), kelola stok & penyerahan obat (FEFO), serta laporan stok obat.
  4. **Dokter:** Pemeriksaan pasien (SOAP), resep obat, penerbitan surat medis, serta melihat profil klinik dan laporan.

## Instalasi Cepat di PC Klinik Windows (3 Langkah)

1. **Salin file aplikasi:** Buat folder khusus, misalnya `C:\KlinikApp\`, lalu salin file `apps-adm-medic.exe` ke dalam folder tersebut.
2. **Jalankan server:** Klik dua kali `apps-adm-medic.exe` (jendela konsol hitam akan muncul menampilkan alamat lokal & IP LAN komputer, serta lokasi folder `data/` dan `backups/`). Biarkan jendela tetap terbuka selama klinik beroperasi.
3. **Buka browser & isi Setup Awal:** Buka browser (Chrome/Edge/Firefox) di `http://127.0.0.1:8080`, lalu lengkapi formulir **Setup Awal** (nama klinik, nama dokter, nomor SIP, alamat, lebar kertas thermal 58/80 mm, serta akun Admin pertama).

> Untuk mematikan server dengan aman di akhir jam praktik, klik jendela konsol lalu tekan `Ctrl+C`.

## Pengaturan Windows Firewall (Jaringan Private LAN)

Agar komputer, laptop, atau tablet lain di WiFi/LAN klinik yang sama bisa mengakses aplikasi melalui `http://<IP-KOMPUTER-SERVER>:8080`, buka **Windows PowerShell (Run as Administrator)** di PC server dan jalankan perintah berikut:

```powershell
New-NetFirewallRule `
  -DisplayName "apps-adm-medic LAN (TCP 8080)" `
  -Direction Inbound `
  -Protocol TCP `
  -LocalPort 8080 `
  -Profile Private `
  -Action Allow
```

Catatan keamanan:
- Gunakan profil **`Private`** (bukan `Public`) agar hanya perangkat dalam jaringan lokal klinik yang bisa terhubung.
- Pastikan jaringan WiFi klinik memakai kata sandi yang aman (WPA2/WPA3).
- Jika ingin mengubah port atau lokasi database, buat file `config.toml` di samping `apps-adm-medic.exe` (opsi: `host`, `port`, `database_path`, `backup_dir`, `session_ttl_hours`) atau atur variabel lingkungan `APP_HOST`, `APP_PORT`, `APP_DB_PATH`, `APP_BACKUP_DIR`, dan `APP_SESSION_TTL_HOURS`.

## Backup Otomatis Harian & Cara Restore Manual

- **Lokasi & Jadwal:** Server otomatis memeriksa dan membuat cadangan database sekali setiap hari ke folder **`backups/clinic-YYYYMMDD.db`** menggunakan metode aman SQLite (`VACUUM INTO`).
- **Retensi 30 Hari:** Sistem menyimpan **30 file backup terbaru**. File backup harian yang lebih lama akan dibersihkan otomatis agar ruang penyimpanan tetap lega.
- **Backup Manual & Unduh:** Admin dapat membuka menu **Cadangan Data (Backup)** di `/admin/backup`, klik **Backup Sekarang**, lalu mengunduh file `.db` terbaru ke flashdisk atau media simpan terpisah setiap minggu.

### Cara Restore Manual

1. **Matikan server** `apps-adm-medic.exe` terlebih dahulu (`Ctrl+C` di jendela konsol).
2. **Amankan database lama:** Ganti nama file `data\clinic.db` menjadi misalnya `data\clinic.db.lama` (jika ada file pendamping `clinic.db-wal` dan `clinic.db-shm`, pindahkan juga agar tidak bentrok dengan database hasil restore).
3. **Salin file backup:** Salin file `backups\clinic-YYYYMMDD.db` yang ingin dipulihkan ke folder `data\`, lalu ubah namanya menjadi **`clinic.db`**.
4. **Jalankan kembali** `apps-adm-medic.exe`, buka browser, lalu pastikan data klinik, pasien, dan transaksi terakhir sudah tampil dengan benar.

## Panduan Build & Pengujian Developer

Pastikan toolchain Rust (`cargo`) dan Visual Studio 18 C++ Build Tools sudah terpasang.

### 1. Aktifkan Lingkungan Build MSVC (Windows)

Jika `link.exe` belum aktif di terminal PowerShell/CMD Anda, jalankan dulu `vcvars64.bat` dari Visual Studio 18:

```cmd
call "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat"
```

(Sesuaikan edisi `Community`/`Professional`/`Enterprise`/`BuildTools` bila lokasi instalasi berbeda.)

### 2. Jalankan Pemeriksaan & Pengujian

```powershell
# Pemeriksaan tugas harian (floor guard, fmt, clippy, offline-first, budget aset, cargo test)
powershell -ExecutionPolicy Bypass -File scripts/check.ps1 -Mode task

# Pemeriksaan penuh + build rilis single .exe (target\release\apps-adm-medic.exe)
powershell -ExecutionPolicy Bypass -File scripts/check.ps1 -Mode full
```

### 3. Build Rilis Manual

```powershell
cargo build --release
```

File distribusi utama tersedia di `target\release\apps-adm-medic.exe`.
