# Model Data & Skema SQLite — `apps-adm-medic` V1

Seluruh timestamp disimpan dalam format ISO-8601 teks (`YYYY-MM-DDTHH:MM:SS+07:00` atau UTC konsisten) dan seluruh nominal uang disimpan sebagai `INTEGER` (Rupiah bulat, tanpa desimal floating-point) untuk mencegah galat pembulatan.

## 1. State Machine Kunjungan (`visits.status`)

```text
REGISTERED ──▶ VITALS_DONE ──▶ EXAMINED ──▶ DISPENSED ──▶ PAID
    │               │              │             │
    └───────────────┴──────────────┴─────────────┴──▶ CANCELLED
```

Aturan transisi wajib divalidasi di domain layer Rust:
- `REGISTERED` → `VITALS_DONE` (Asisten/Dokter/Admin selesai input tanda vital) atau `EXAMINED` (jika dokter langsung periksa tanpa asisten).
- `VITALS_DONE` → `EXAMINED` (Dokter simpan SOAP + resep).
- `EXAMINED` → `DISPENSED` (Asisten/Dokter/Admin serahkan obat FEFO; otomatis melompat ke `DISPENSED` saat dokter simpan jika kunjungan tidak memiliki resep obat).
- `DISPENSED` → `PAID` (Resepsionis/Admin selesaikan pembayaran kasir).
- `CANCELLED` hanya diperbolehkan sebelum status `PAID`. Jika sudah `DISPENSED`, pembatalan wajib mengembalikan stok obat via mutasi `ADJUSTMENT_IN` dalam satu transaksi.

## 2. Skema Tabel Utama (SQLite DDL)

### A. Autentikasi, Pengaturan & Audit (`core-auth`)

```sql
CREATE TABLE clinic_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    clinic_name TEXT NOT NULL,
    doctor_name TEXT NOT NULL,
    doctor_sip TEXT NOT NULL DEFAULT '',
    address TEXT NOT NULL DEFAULT '',
    phone TEXT NOT NULL DEFAULT '',
    receipt_footer TEXT NOT NULL DEFAULT 'Semoga lekas sembuh',
    thermal_width_mm INTEGER NOT NULL DEFAULT 80 CHECK (thermal_width_mm IN (58, 80)),
    updated_at TEXT NOT NULL
);

CREATE TABLE users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    full_name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('ADMIN', 'RECEPTIONIST', 'ASSISTANT', 'DOCTOR')),
    password_hash TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    csrf_token TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE audit_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER REFERENCES users(id),
    action TEXT NOT NULL,           -- e.g. 'LOGIN_OK', 'EMR_CREATE', 'STOCK_OUT', 'INVOICE_PAY'
    entity_type TEXT NOT NULL,      -- e.g. 'patient', 'visit', 'medicine', 'invoice'
    entity_id INTEGER,
    summary TEXT NOT NULL,
    created_at TEXT NOT NULL
);
```

### B. Pasien & Antrean (`patients-queue`)

```sql
CREATE TABLE patients (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    rm_number TEXT NOT NULL UNIQUE, -- Format: RM-000001
    nik TEXT UNIQUE,                -- Opsional di V1, siap untuk SATUSEHAT V2
    satusehat_id TEXT,              -- Nullable, disiapkan untuk V2
    full_name TEXT NOT NULL,
    birth_date TEXT NOT NULL,       -- YYYY-MM-DD
    gender TEXT NOT NULL CHECK (gender IN ('L', 'P')),
    phone TEXT NOT NULL DEFAULT '',
    address TEXT NOT NULL DEFAULT '',
    allergies TEXT NOT NULL DEFAULT '',
    blood_type TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE visits (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    visit_date TEXT NOT NULL,       -- YYYY-MM-DD (untuk reset antrean harian)
    queue_number TEXT NOT NULL,     -- Format: A-001
    patient_id INTEGER NOT NULL REFERENCES patients(id),
    doctor_id INTEGER REFERENCES users(id),
    status TEXT NOT NULL CHECK (status IN (
        'REGISTERED', 'VITALS_DONE', 'EXAMINED', 'DISPENSED', 'PAID', 'CANCELLED'
    )),
    chief_complaint TEXT NOT NULL DEFAULT '',
    cancel_reason TEXT,
    created_by INTEGER NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (visit_date, queue_number)
);
```

### C. Tanda Vital & Rekam Medis (`vitals-triage`, `emr-rx`)

```sql
CREATE TABLE vitals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    visit_id INTEGER NOT NULL UNIQUE REFERENCES visits(id),
    systolic_mmhg INTEGER,
    diastolic_mmhg INTEGER,
    heart_rate_bpm INTEGER,
    temperature_c REAL,
    respiratory_rate INTEGER,
    weight_kg REAL,
    height_cm REAL,
    spo2_pct INTEGER,
    notes TEXT NOT NULL DEFAULT '',
    recorded_by INTEGER NOT NULL REFERENCES users(id),
    recorded_at TEXT NOT NULL
);

CREATE TABLE medical_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    visit_id INTEGER NOT NULL REFERENCES visits(id),
    revision_no INTEGER NOT NULL DEFAULT 1, -- Append-only revisi (tidak pernah hard-delete)
    subjective TEXT NOT NULL DEFAULT '',
    objective TEXT NOT NULL DEFAULT '',
    assessment TEXT NOT NULL DEFAULT '',
    icd10_code TEXT NOT NULL DEFAULT '',    -- Opsional di V1
    plan TEXT NOT NULL DEFAULT '',
    doctor_id INTEGER NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    UNIQUE (visit_id, revision_no)
);
```

### D. Farmasi & Stok FEFO (`pharmacy-stock`)

```sql
CREATE TABLE medicines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,      -- e.g. OB-001
    name TEXT NOT NULL,
    unit TEXT NOT NULL,             -- tablet, kapsul, botol, strip, tube
    category TEXT NOT NULL DEFAULT 'Umum',
    sell_price INTEGER NOT NULL CHECK (sell_price >= 0),
    min_stock INTEGER NOT NULL DEFAULT 10 CHECK (min_stock >= 0),
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE medicine_batches (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    medicine_id INTEGER NOT NULL REFERENCES medicines(id),
    batch_number TEXT NOT NULL,
    expiry_date TEXT NOT NULL,      -- YYYY-MM-DD (dipakai urutan FEFO)
    buy_price INTEGER NOT NULL DEFAULT 0 CHECK (buy_price >= 0),
    qty_initial INTEGER NOT NULL CHECK (qty_initial >= 0),
    qty_remaining INTEGER NOT NULL CHECK (qty_remaining >= 0),
    received_at TEXT NOT NULL,
    UNIQUE (medicine_id, batch_number)
);

CREATE TABLE prescriptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    visit_id INTEGER NOT NULL UNIQUE REFERENCES visits(id),
    status TEXT NOT NULL CHECK (status IN ('PENDING', 'DISPENSED', 'CANCELLED')),
    dispensed_by INTEGER REFERENCES users(id),
    dispensed_at TEXT,
    created_by INTEGER NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL
);

CREATE TABLE prescription_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    prescription_id INTEGER NOT NULL REFERENCES prescriptions(id) ON DELETE CASCADE,
    medicine_id INTEGER NOT NULL REFERENCES medicines(id),
    qty INTEGER NOT NULL CHECK (qty > 0),
    dosage_instruction TEXT NOT NULL, -- e.g. '3x1 sesudah makan'
    unit_price_snapshot INTEGER NOT NULL CHECK (unit_price_snapshot >= 0)
);

CREATE TABLE stock_movements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    medicine_id INTEGER NOT NULL REFERENCES medicines(id),
    batch_id INTEGER REFERENCES medicine_batches(id),
    movement_type TEXT NOT NULL CHECK (movement_type IN (
        'STOCK_IN', 'DISPENSE_OUT', 'ADJUSTMENT_IN', 'ADJUSTMENT_OUT', 'EXPIRED_OUT'
    )),
    qty_delta INTEGER NOT NULL,     -- Positif untuk masuk, negatif untuk keluar
    reference_type TEXT NOT NULL,   -- 'prescription', 'restock', 'opname'
    reference_id INTEGER,
    reason TEXT NOT NULL DEFAULT '',
    created_by INTEGER NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL
);
```

### E. Tarif, Kasir & Surat Medis (`billing-print`)

```sql
CREATE TABLE service_tariffs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,      -- e.g. JS-001
    name TEXT NOT NULL,             -- e.g. 'Konsultasi Dokter Umum'
    price INTEGER NOT NULL CHECK (price >= 0),
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE invoices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_number TEXT NOT NULL UNIQUE, -- Format: INV-YYYYMMDD-001
    visit_id INTEGER NOT NULL UNIQUE REFERENCES visits(id),
    subtotal INTEGER NOT NULL CHECK (subtotal >= 0),
    discount_amount INTEGER NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    total_amount INTEGER NOT NULL CHECK (total_amount >= 0),
    paid_amount INTEGER NOT NULL DEFAULT 0 CHECK (paid_amount >= 0),
    change_amount INTEGER NOT NULL DEFAULT 0 CHECK (change_amount >= 0),
    payment_method TEXT CHECK (payment_method IN ('CASH', 'QRIS', 'TRANSFER')),
    status TEXT NOT NULL CHECK (status IN ('UNPAID', 'PAID', 'VOID')),
    cashier_id INTEGER REFERENCES users(id),
    paid_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE invoice_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_id INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
    item_type TEXT NOT NULL CHECK (item_type IN ('SERVICE', 'MEDICINE')),
    item_ref_id INTEGER NOT NULL,   -- service_tariffs.id atau medicines.id
    item_name TEXT NOT NULL,        -- Snapshot nama saat transaksi
    qty INTEGER NOT NULL CHECK (qty > 0),
    unit_price INTEGER NOT NULL CHECK (unit_price >= 0),
    line_total INTEGER NOT NULL CHECK (line_total >= 0)
);

CREATE TABLE medical_letters (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    letter_number TEXT NOT NULL UNIQUE, -- Format: SKD/2026/12/001
    visit_id INTEGER NOT NULL REFERENCES visits(id),
    letter_type TEXT NOT NULL CHECK (letter_type IN ('SICK_LEAVE', 'HEALTH_CERT', 'REFERRAL')),
    sick_days INTEGER,              -- Khusus SICK_LEAVE
    start_date TEXT,                -- Khusus SICK_LEAVE
    end_date TEXT,                  -- Khusus SICK_LEAVE
    purpose TEXT,                   -- Khusus HEALTH_CERT (mis. melamar kerja)
    referral_target TEXT,           -- Khusus REFERRAL (RS / Dokter Spesialis tujuan)
    referral_reason TEXT,           -- Khusus REFERRAL
    notes TEXT NOT NULL DEFAULT '',
    issued_by INTEGER NOT NULL REFERENCES users(id),
    issued_at TEXT NOT NULL
);
```

## 3. Aturan Algoritma FEFO (Penyerahan Obat)

Saat `DISPENSE` dijalankan dalam satu `BEGIN IMMEDIATE` transaksi SQLite:
1. Untuk setiap `prescription_items`, ambil seluruh `medicine_batches` aktif milik `medicine_id` dengan `qty_remaining > 0` dan `expiry_date >= hari_ini`, diurutkan `ORDER BY expiry_date ASC, id ASC`.
2. Cek total `SUM(qty_remaining) >= item.qty`. Jika kurang, **rollback seluruh transaksi** dan tampilkan nama obat beserta kekurangan stoknya.
3. Kurangi `qty_remaining` secara berurutan dari batch paling cepat kedaluwarsa hingga kebutuhan `item.qty` terpenuhi, dan tulis 1 baris `stock_movements` (`DISPENSE_OUT`) untuk setiap batch yang terpotong.
4. Perbarui `prescriptions.status = 'DISPENSED'` dan `visits.status = 'DISPENSED'`.

## 4. Indeks Wajib

```sql
CREATE INDEX idx_patients_name ON patients(full_name);
CREATE INDEX idx_patients_phone ON patients(phone);
CREATE INDEX idx_visits_date_status ON visits(visit_date, status);
CREATE INDEX idx_visits_patient ON visits(patient_id, visit_date DESC);
CREATE INDEX idx_batches_fefo ON medicine_batches(medicine_id, expiry_date ASC) WHERE qty_remaining > 0;
CREATE INDEX idx_invoices_paid_at ON invoices(paid_at);
CREATE INDEX idx_audit_created_at ON audit_logs(created_at DESC);
```


## Catatan Perubahan `v1.6` (Tanpa Migrasi Skema Baru)

- Skema tetap `migrations/0001_init.sql`. Status `invoices.status = 'VOID'` kini dipakai fitur **Void Pembayaran** (Admin/Dokter, alasan wajib); kunjungan dibuka kembali dan dapat dibayar ulang.
- Aksi `audit_logs` baru: `INVOICE_VOID`, `USER_PASSWORD_RESET`, `LOGIN_RATE_LIMITED`, `DB_BACKUP`, serta aksi restore backup. Audit tidak memuat PHI.
- Pembatasan login (`LoginRateLimiter`) bersifat in-memory (tidak disimpan di database) dan ter-reset saat server dimulai ulang.
