-- Forward-only migration: SQLite FTS5 external-content search index for patients.
-- Never modify after production deployment.

CREATE VIRTUAL TABLE IF NOT EXISTS patients_fts USING fts5(
    rm_number,
    full_name,
    phone,
    nik,
    content='patients',
    content_rowid='id',
    tokenize='unicode61'
);

CREATE TRIGGER IF NOT EXISTS patients_fts_ai
AFTER INSERT ON patients
BEGIN
    INSERT INTO patients_fts(rowid, rm_number, full_name, phone, nik)
    VALUES (new.id, new.rm_number, new.full_name, new.phone, COALESCE(new.nik, ''));
END;

CREATE TRIGGER IF NOT EXISTS patients_fts_ad
AFTER DELETE ON patients
BEGIN
    INSERT INTO patients_fts(patients_fts, rowid, rm_number, full_name, phone, nik)
    VALUES ('delete', old.id, old.rm_number, old.full_name, old.phone, COALESCE(old.nik, ''));
END;

CREATE TRIGGER IF NOT EXISTS patients_fts_au
AFTER UPDATE ON patients
BEGIN
    INSERT INTO patients_fts(patients_fts, rowid, rm_number, full_name, phone, nik)
    VALUES ('delete', old.id, old.rm_number, old.full_name, old.phone, COALESCE(old.nik, ''));
    INSERT INTO patients_fts(rowid, rm_number, full_name, phone, nik)
    VALUES (new.id, new.rm_number, new.full_name, new.phone, COALESCE(new.nik, ''));
END;

-- Backfill existing patient rows (for upgrades from v1.7 databases already containing data).
INSERT INTO patients_fts(patients_fts) VALUES ('rebuild');
