use chrono::NaiveDate;
use sqlx::{FromRow, SqlitePool};

use crate::domain::{now_wib, PatientId, UserId, VisitId, VisitStatus};
use crate::error::AppError;

#[derive(Debug, Clone, FromRow)]
pub struct PatientRow {
    pub id: i64,
    pub rm_number: String,
    pub nik: Option<String>,
    pub full_name: String,
    pub birth_date: String,
    pub gender: String,
    pub phone: String,
    pub address: String,
    pub allergies: String,
    pub blood_type: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct PatientListRow {
    pub id: i64,
    pub rm_number: String,
    pub nik: Option<String>,
    pub full_name: String,
    pub birth_date: String,
    pub gender: String,
    pub phone: String,
    pub address: String,
    pub allergies: String,
    pub last_visit_date: Option<String>,
    pub today_queue_number: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct QueueItemRow {
    pub visit_id: i64,
    pub queue_number: String,
    pub patient_id: i64,
    pub rm_number: String,
    pub patient_name: String,
    pub birth_date: String,
    pub gender: String,
    pub allergies: String,
    pub status: String,
    pub chief_complaint: String,
    pub created_at: String,
    pub systolic_mmhg: Option<i64>,
    pub diastolic_mmhg: Option<i64>,
    pub temperature_c: Option<f64>,
    pub rx_item_count: i64,
    pub invoice_total: Option<i64>,
    pub payment_method: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct PatientVisitHistoryRow {
    pub visit_id: i64,
    pub visit_date: String,
    pub queue_number: String,
    pub status: String,
    pub chief_complaint: String,
    pub latest_letter_id: Option<i64>,
    pub has_clinical_data: i64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct QueueStats {
    pub total: i64,
    pub active_count: i64,
    pub waiting_assistant: i64,
    pub waiting_doctor: i64,
    pub waiting_pharmacy: i64,
    pub waiting_cashier: i64,
    pub waiting_pharmacy_cashier: i64,
    pub paid_count: i64,
    pub cancelled_count: i64,
}

pub struct PatientInput<'a> {
    pub nik: Option<&'a str>,
    pub full_name: &'a str,
    pub birth_date: &'a str,
    pub gender: &'a str,
    pub phone: &'a str,
    pub address: &'a str,
    pub allergies: &'a str,
    pub blood_type: &'a str,
}

pub fn format_rm_number(seq: i64) -> String {
    format!("RM-{seq:06}")
}

pub fn format_queue_number(seq: i64) -> String {
    format!("A-{seq:03}")
}

pub fn validate_birth_date(raw: &str, today: &str) -> Result<(), AppError> {
    let trimmed = raw.trim();
    let parsed = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        AppError::Validation("Format tanggal lahir tidak valid. Gunakan YYYY-MM-DD.".to_string())
    })?;
    let today_date = NaiveDate::parse_from_str(today, "%Y-%m-%d")
        .map_err(|_| AppError::Internal("Format tanggal server tidak valid.".to_string()))?;
    if parsed > today_date {
        return Err(AppError::Validation(
            "Tanggal lahir tidak boleh di masa depan.".to_string(),
        ));
    }
    Ok(())
}

pub fn validate_gender(raw: &str) -> Result<&'static str, AppError> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "L" => Ok("L"),
        "P" => Ok("P"),
        _ => Err(AppError::Validation(
            "Pilih jenis kelamin Laki-laki (L) atau Perempuan (P).".to_string(),
        )),
    }
}

pub async fn search_patients(
    pool: &SqlitePool,
    query: &str,
    limit: i64,
) -> Result<Vec<PatientRow>, AppError> {
    let trimmed = query.trim();
    let rows = if trimmed.is_empty() {
        sqlx::query_as::<_, PatientRow>(
            "SELECT id, rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at
             FROM patients ORDER BY id DESC LIMIT ?1;",
        )
        .bind(limit)
        .fetch_all(pool)
        .await?
    } else {
        let pattern = format!("%{trimmed}%");
        sqlx::query_as::<_, PatientRow>(
            "SELECT id, rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at
             FROM patients
             WHERE full_name LIKE ?1
                OR rm_number LIKE ?1
                OR phone LIKE ?1
                OR COALESCE(nik, '') LIKE ?1
             ORDER BY id DESC LIMIT ?2;",
        )
        .bind(pattern)
        .bind(limit)
        .fetch_all(pool)
        .await?
    };
    Ok(rows)
}

pub async fn get_next_rm_preview(pool: &SqlitePool) -> Result<String, AppError> {
    let max_id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM patients;")
        .fetch_one(pool)
        .await?;
    Ok(format_rm_number(max_id + 1))
}

pub async fn search_patients_with_visit_meta(
    pool: &SqlitePool,
    query: &str,
    today: &str,
    limit: i64,
) -> Result<Vec<PatientListRow>, AppError> {
    let trimmed = query.trim();
    let rows = if trimmed.is_empty() {
        sqlx::query_as::<_, PatientListRow>(
            "SELECT p.id, p.rm_number, p.nik, p.full_name, p.birth_date, p.gender,
                    p.phone, p.address, p.allergies,
                    (SELECT MAX(v.visit_date) FROM visits v WHERE v.patient_id = p.id AND v.status != 'CANCELLED') AS last_visit_date,
                    (SELECT v.queue_number FROM visits v WHERE v.patient_id = p.id AND v.visit_date = ?1 AND v.status NOT IN ('CANCELLED', 'PAID') ORDER BY v.id DESC LIMIT 1) AS today_queue_number
             FROM patients p
             ORDER BY p.id DESC LIMIT ?2;",
        )
        .bind(today)
        .bind(limit)
        .fetch_all(pool)
        .await?
    } else {
        let pattern = format!("%{trimmed}%");
        sqlx::query_as::<_, PatientListRow>(
            "SELECT p.id, p.rm_number, p.nik, p.full_name, p.birth_date, p.gender,
                    p.phone, p.address, p.allergies,
                    (SELECT MAX(v.visit_date) FROM visits v WHERE v.patient_id = p.id AND v.status != 'CANCELLED') AS last_visit_date,
                    (SELECT v.queue_number FROM visits v WHERE v.patient_id = p.id AND v.visit_date = ?1 AND v.status NOT IN ('CANCELLED', 'PAID') ORDER BY v.id DESC LIMIT 1) AS today_queue_number
             FROM patients p
             WHERE p.full_name LIKE ?2
                OR p.rm_number LIKE ?2
                OR p.phone LIKE ?2
                OR COALESCE(p.nik, '') LIKE ?2
             ORDER BY p.id DESC LIMIT ?3;",
        )
        .bind(today)
        .bind(pattern)
        .bind(limit)
        .fetch_all(pool)
        .await?
    };
    Ok(rows)
}

pub async fn get_patient(
    pool: &SqlitePool,
    patient_id: PatientId,
) -> Result<Option<PatientRow>, AppError> {
    let row = sqlx::query_as::<_, PatientRow>(
        "SELECT id, rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at
         FROM patients WHERE id = ?1;",
    )
    .bind(patient_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn create_patient(
    pool: &SqlitePool,
    input: PatientInput<'_>,
    actor_id: UserId,
) -> Result<(PatientId, String), AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let max_id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM patients;")
        .fetch_one(&mut *tx)
        .await?;
    let rm_number = format_rm_number(max_id + 1);

    let res = sqlx::query(
        "INSERT INTO patients (rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10);",
    )
    .bind(&rm_number)
    .bind(input.nik)
    .bind(input.full_name)
    .bind(input.birth_date)
    .bind(input.gender)
    .bind(input.phone)
    .bind(input.address)
    .bind(input.allergies)
    .bind(input.blood_type)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("NIK tersebut sudah terdaftar pada pasien lain.".to_string())
        }
        other => AppError::Database(other),
    })?;

    let patient_id = res.last_insert_rowid();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'PATIENT_CREATE', 'patient', ?2, 'Data pasien baru ditambahkan', ?3);",
    )
    .bind(actor_id.0)
    .bind(patient_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((PatientId(patient_id), rm_number))
}

pub async fn create_patient_and_visit(
    pool: &SqlitePool,
    input: PatientInput<'_>,
    visit_date: &str,
    chief_complaint: &str,
    actor_id: UserId,
) -> Result<(PatientId, String, VisitId, String), AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let max_id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM patients;")
        .fetch_one(&mut *tx)
        .await?;
    let rm_number = format_rm_number(max_id + 1);

    let res = sqlx::query(
        "INSERT INTO patients (rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10);",
    )
    .bind(&rm_number)
    .bind(input.nik)
    .bind(input.full_name)
    .bind(input.birth_date)
    .bind(input.gender)
    .bind(input.phone)
    .bind(input.address)
    .bind(input.allergies)
    .bind(input.blood_type)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("NIK tersebut sudah terdaftar pada pasien lain.".to_string())
        }
        other => AppError::Database(other),
    })?;

    let patient_id = res.last_insert_rowid();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'PATIENT_CREATE', 'patient', ?2, 'Data pasien baru ditambahkan', ?3);",
    )
    .bind(actor_id.0)
    .bind(patient_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let today_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM visits WHERE visit_date = ?1;")
        .bind(visit_date)
        .fetch_one(&mut *tx)
        .await?;
    let queue_number = format_queue_number(today_count + 1);

    let vres = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'REGISTERED', ?4, ?5, ?6, ?6);",
    )
    .bind(visit_date)
    .bind(&queue_number)
    .bind(patient_id)
    .bind(chief_complaint)
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let visit_id = vres.last_insert_rowid();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'VISIT_REGISTER', 'visit', ?2, 'Kunjungan baru didaftarkan ke antrean harian', ?3);",
    )
    .bind(actor_id.0)
    .bind(visit_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((
        PatientId(patient_id),
        rm_number,
        VisitId(visit_id),
        queue_number,
    ))
}

pub async fn update_patient(
    pool: &SqlitePool,
    patient_id: PatientId,
    input: PatientInput<'_>,
    actor_id: UserId,
) -> Result<(), AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let res = sqlx::query(
        "UPDATE patients
         SET nik = ?1, full_name = ?2, birth_date = ?3, gender = ?4, phone = ?5,
             address = ?6, allergies = ?7, blood_type = ?8, updated_at = ?9
         WHERE id = ?10;",
    )
    .bind(input.nik)
    .bind(input.full_name)
    .bind(input.birth_date)
    .bind(input.gender)
    .bind(input.phone)
    .bind(input.address)
    .bind(input.allergies)
    .bind(input.blood_type)
    .bind(&now)
    .bind(patient_id.0)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("NIK tersebut sudah terdaftar pada pasien lain.".to_string())
        }
        other => AppError::Database(other),
    })?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "Data pasien tidak ditemukan.".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'PATIENT_UPDATE', 'patient', ?2, 'Biodata pasien diperbarui', ?3);",
    )
    .bind(actor_id.0)
    .bind(patient_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn create_visit(
    pool: &SqlitePool,
    patient_id: PatientId,
    visit_date: &str,
    chief_complaint: &str,
    actor_id: UserId,
) -> Result<(VisitId, String), AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM patients WHERE id = ?1;")
        .bind(patient_id.0)
        .fetch_optional(&mut *tx)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound(
            "Data pasien tidak ditemukan.".to_string(),
        ));
    }

    let today_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM visits WHERE visit_date = ?1;")
        .bind(visit_date)
        .fetch_one(&mut *tx)
        .await?;
    let queue_number = format_queue_number(today_count + 1);

    let res = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'REGISTERED', ?4, ?5, ?6, ?6);",
    )
    .bind(visit_date)
    .bind(&queue_number)
    .bind(patient_id.0)
    .bind(chief_complaint)
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let visit_id = res.last_insert_rowid();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'VISIT_REGISTER', 'visit', ?2, 'Kunjungan baru didaftarkan ke antrean harian', ?3);",
    )
    .bind(actor_id.0)
    .bind(visit_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((VisitId(visit_id), queue_number))
}

pub async fn cancel_visit(
    pool: &SqlitePool,
    visit_id: VisitId,
    reason: &str,
    actor_id: UserId,
) -> Result<(), AppError> {
    if reason.trim().is_empty() {
        return Err(AppError::Validation(
            "Alasan pembatalan kunjungan wajib diisi.".to_string(),
        ));
    }
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let status_raw: Option<String> = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id.0)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(raw) = status_raw else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };
    let current = VisitStatus::parse(&raw)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;

    if !current.can_transition_to(VisitStatus::Cancelled) {
        return Err(AppError::Conflict(
            "Kunjungan yang sudah lunas atau sudah dibatalkan tidak dapat dibatalkan lagi."
                .to_string(),
        ));
    }

    let has_paid_invoice: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM invoices WHERE visit_id = ?1 AND status = 'PAID';",
    )
    .bind(visit_id.0)
    .fetch_one(&mut *tx)
    .await?;
    if has_paid_invoice > 0 {
        return Err(AppError::Conflict(
            "Tagihan kunjungan sudah lunas sehingga kunjungan tidak dapat dibatalkan.".to_string(),
        ));
    }

    crate::modules::pharmacy_stock::dispense::restore_dispensed_stock_on_cancel(
        &mut tx, visit_id, reason, actor_id,
    )
    .await?;

    sqlx::query("UPDATE invoices SET status = 'VOID' WHERE visit_id = ?1 AND status = 'UNPAID';")
        .bind(visit_id.0)
        .execute(&mut *tx)
        .await?;

    let upd = sqlx::query(
        "UPDATE visits SET status = 'CANCELLED', cancel_reason = ?1, updated_at = ?2 WHERE id = ?3 AND status = ?4;",
    )
    .bind(reason.trim())
    .bind(&now)
    .bind(visit_id.0)
    .bind(current.as_str())
    .execute(&mut *tx)
    .await?;
    if upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status kunjungan berubah saat dibatalkan. Silakan muat ulang halaman.".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'VISIT_CANCEL', 'visit', ?2, 'Kunjungan dibatalkan sebelum pembayaran', ?3);",
    )
    .bind(actor_id.0)
    .bind(visit_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn get_queue_stats(pool: &SqlitePool, visit_date: &str) -> Result<QueueStats, AppError> {
    let row: (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT
            COUNT(CASE WHEN status != 'CANCELLED' THEN 1 END),
            COUNT(CASE WHEN status = 'REGISTERED' THEN 1 END),
            COUNT(CASE WHEN status = 'VITALS_DONE' THEN 1 END),
            COUNT(CASE WHEN status = 'EXAMINED' THEN 1 END),
            COUNT(CASE WHEN status = 'DISPENSED' THEN 1 END),
            COUNT(CASE WHEN status = 'PAID' THEN 1 END),
            COUNT(CASE WHEN status = 'CANCELLED' THEN 1 END)
         FROM visits
         WHERE visit_date = ?1;",
    )
    .bind(visit_date)
    .fetch_one(pool)
    .await?;

    let waiting_pharmacy_cashier = row.3 + row.4;
    Ok(QueueStats {
        total: row.0,
        active_count: row.1 + row.2 + row.3 + row.4,
        waiting_assistant: row.1,
        waiting_doctor: row.2,
        waiting_pharmacy: row.3,
        waiting_cashier: row.4,
        waiting_pharmacy_cashier,
        paid_count: row.5,
        cancelled_count: row.6,
    })
}

pub async fn list_today_queue(
    pool: &SqlitePool,
    visit_date: &str,
) -> Result<Vec<QueueItemRow>, AppError> {
    let rows = sqlx::query_as::<_, QueueItemRow>(
        "SELECT v.id AS visit_id, v.queue_number, v.patient_id, p.rm_number,
                p.full_name AS patient_name, p.birth_date, p.gender, p.allergies,
                v.status, v.chief_complaint, v.created_at,
                vt.systolic_mmhg, vt.diastolic_mmhg, vt.temperature_c,
                COALESCE((SELECT COUNT(*) FROM prescription_items pi WHERE pi.prescription_id = pr.id), 0) AS rx_item_count,
                inv.total_amount AS invoice_total, inv.payment_method
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         LEFT JOIN vitals vt ON vt.visit_id = v.id
         LEFT JOIN prescriptions pr ON pr.visit_id = v.id AND pr.status != 'CANCELLED'
         LEFT JOIN invoices inv ON inv.visit_id = v.id AND inv.status != 'VOID'
         WHERE v.visit_date = ?1
         ORDER BY
            CASE v.status
                WHEN 'VITALS_DONE' THEN 1
                WHEN 'EXAMINED' THEN 2
                WHEN 'DISPENSED' THEN 3
                WHEN 'REGISTERED' THEN 4
                WHEN 'PAID' THEN 5
                ELSE 6
            END,
            v.id ASC;",
    )
    .bind(visit_date)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_patient_visits(
    pool: &SqlitePool,
    patient_id: PatientId,
) -> Result<Vec<PatientVisitHistoryRow>, AppError> {
    let rows = sqlx::query_as::<_, PatientVisitHistoryRow>(
        "SELECT id AS visit_id,
                visit_date,
                queue_number,
                status,
                chief_complaint,
                (SELECT ml.id FROM medical_letters ml WHERE ml.visit_id = visits.id ORDER BY ml.id DESC LIMIT 1) AS latest_letter_id,
                CASE
                    WHEN EXISTS (SELECT 1 FROM vitals vt WHERE vt.visit_id = visits.id)
                      OR EXISTS (SELECT 1 FROM medical_records mr WHERE mr.visit_id = visits.id)
                    THEN 1
                    ELSE 0
                END AS has_clinical_data
         FROM visits
         WHERE patient_id = ?1
         ORDER BY visit_date DESC, id DESC
         LIMIT 20;",
    )
    .bind(patient_id.0)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rm_and_queue_numbers() {
        assert_eq!(format_rm_number(1), "RM-000001");
        assert_eq!(format_rm_number(42), "RM-000042");
        assert_eq!(format_queue_number(1), "A-001");
        assert_eq!(format_queue_number(12), "A-012");
    }

    #[test]
    fn validates_birth_date_and_gender() {
        assert!(validate_birth_date("1995-05-10", "2026-12-22").is_ok());
        assert!(validate_birth_date("2027-01-01", "2026-12-22").is_err());
        assert!(validate_birth_date("10-05-1995", "2026-12-22").is_err());
        assert_eq!(validate_gender("l").unwrap(), "L");
        assert_eq!(validate_gender("P").unwrap(), "P");
        assert!(validate_gender("X").is_err());
    }
}
