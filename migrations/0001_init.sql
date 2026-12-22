-- Initial SQLite schema for apps-adm-medic V1
-- Forward-only migration: never modify after production deployment.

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
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id INTEGER,
    summary TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE patients (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    rm_number TEXT NOT NULL UNIQUE,
    nik TEXT UNIQUE,
    satusehat_id TEXT,
    full_name TEXT NOT NULL,
    birth_date TEXT NOT NULL,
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
    visit_date TEXT NOT NULL,
    queue_number TEXT NOT NULL,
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
    revision_no INTEGER NOT NULL DEFAULT 1,
    subjective TEXT NOT NULL DEFAULT '',
    objective TEXT NOT NULL DEFAULT '',
    assessment TEXT NOT NULL DEFAULT '',
    icd10_code TEXT NOT NULL DEFAULT '',
    plan TEXT NOT NULL DEFAULT '',
    doctor_id INTEGER NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    UNIQUE (visit_id, revision_no)
);

CREATE TABLE medicines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    unit TEXT NOT NULL,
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
    expiry_date TEXT NOT NULL,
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
    dosage_instruction TEXT NOT NULL,
    unit_price_snapshot INTEGER NOT NULL CHECK (unit_price_snapshot >= 0)
);

CREATE TABLE stock_movements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    medicine_id INTEGER NOT NULL REFERENCES medicines(id),
    batch_id INTEGER REFERENCES medicine_batches(id),
    movement_type TEXT NOT NULL CHECK (movement_type IN (
        'STOCK_IN', 'DISPENSE_OUT', 'ADJUSTMENT_IN', 'ADJUSTMENT_OUT', 'EXPIRED_OUT'
    )),
    qty_delta INTEGER NOT NULL,
    reference_type TEXT NOT NULL,
    reference_id INTEGER,
    reason TEXT NOT NULL DEFAULT '',
    created_by INTEGER NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL
);

CREATE TABLE service_tariffs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    price INTEGER NOT NULL CHECK (price >= 0),
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE invoices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_number TEXT NOT NULL UNIQUE,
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
    item_ref_id INTEGER NOT NULL,
    item_name TEXT NOT NULL,
    qty INTEGER NOT NULL CHECK (qty > 0),
    unit_price INTEGER NOT NULL CHECK (unit_price >= 0),
    line_total INTEGER NOT NULL CHECK (line_total >= 0)
);

CREATE TABLE medical_letters (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    letter_number TEXT NOT NULL UNIQUE,
    visit_id INTEGER NOT NULL REFERENCES visits(id),
    letter_type TEXT NOT NULL CHECK (letter_type IN ('SICK_LEAVE', 'HEALTH_CERT', 'REFERRAL')),
    sick_days INTEGER,
    start_date TEXT,
    end_date TEXT,
    purpose TEXT,
    referral_target TEXT,
    referral_reason TEXT,
    notes TEXT NOT NULL DEFAULT '',
    issued_by INTEGER NOT NULL REFERENCES users(id),
    issued_at TEXT NOT NULL
);

CREATE INDEX idx_patients_name ON patients(full_name);
CREATE INDEX idx_patients_phone ON patients(phone);
CREATE INDEX idx_visits_date_status ON visits(visit_date, status);
CREATE INDEX idx_visits_patient ON visits(patient_id, visit_date DESC);
CREATE INDEX idx_batches_fefo ON medicine_batches(medicine_id, expiry_date ASC) WHERE qty_remaining > 0;
CREATE INDEX idx_invoices_paid_at ON invoices(paid_at);
CREATE INDEX idx_audit_created_at ON audit_logs(created_at DESC);
