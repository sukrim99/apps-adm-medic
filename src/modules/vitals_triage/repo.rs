use sqlx::{FromRow, SqlitePool};

use crate::domain::{now_wib, UserId, VisitId, VisitStatus};
use crate::error::AppError;

#[derive(Debug, Clone, FromRow)]
pub struct VitalsQueueRow {
    pub visit_id: i64,
    pub queue_number: String,
    pub rm_number: String,
    pub patient_name: String,
    pub allergies: String,
    pub chief_complaint: String,
    pub status: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct VisitVitalsDetailRow {
    pub visit_id: i64,
    pub queue_number: String,
    pub visit_date: String,
    pub status: String,
    pub chief_complaint: String,
    pub patient_id: i64,
    pub rm_number: String,
    pub patient_name: String,
    pub birth_date: String,
    pub gender: String,
    pub phone: String,
    pub allergies: String,
    pub last_visit_date: Option<String>,
    pub latest_clinical_visit_id: Option<i64>,
    pub systolic_mmhg: Option<i64>,
    pub diastolic_mmhg: Option<i64>,
    pub heart_rate_bpm: Option<i64>,
    pub temperature_c: Option<f64>,
    pub respiratory_rate: Option<i64>,
    pub weight_kg: Option<f64>,
    pub height_cm: Option<f64>,
    pub spo2_pct: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct VitalsInput {
    pub systolic_mmhg: Option<i64>,
    pub diastolic_mmhg: Option<i64>,
    pub heart_rate_bpm: Option<i64>,
    pub temperature_c: Option<f64>,
    pub respiratory_rate: Option<i64>,
    pub weight_kg: Option<f64>,
    pub height_cm: Option<f64>,
    pub spo2_pct: Option<i64>,
    pub notes: String,
    pub chief_complaint: String,
    pub allergies: String,
}

pub fn parse_opt_i64(
    raw: &str,
    field_label: &str,
    min: i64,
    max: i64,
) -> Result<Option<i64>, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let val = trimmed
        .parse::<i64>()
        .map_err(|_| AppError::Validation(format!("{field_label} harus berupa angka bulat.")))?;
    if val < min || val > max {
        return Err(AppError::Validation(format!(
            "{field_label} harus di antara {min} sampai {max}."
        )));
    }
    Ok(Some(val))
}

pub fn parse_opt_f64(
    raw: &str,
    field_label: &str,
    min: f64,
    max: f64,
) -> Result<Option<f64>, AppError> {
    let trimmed = raw.trim().replace(',', ".");
    if trimmed.is_empty() {
        return Ok(None);
    }
    let val = trimmed.parse::<f64>().map_err(|_| {
        AppError::Validation(format!("{field_label} harus berupa angka yang valid."))
    })?;
    if !val.is_finite() || val < min || val > max {
        return Err(AppError::Validation(format!(
            "{field_label} harus di antara {min} sampai {max}."
        )));
    }
    Ok(Some(val))
}

pub fn validate_vitals_input(input: &VitalsInput) -> Result<(), AppError> {
    if let (Some(sys), Some(dia)) = (input.systolic_mmhg, input.diastolic_mmhg) {
        if sys <= dia {
            return Err(AppError::Validation(
                "Tekanan darah sistolik harus lebih tinggi dari diastolik.".to_string(),
            ));
        }
    }
    let has_any_metric = input.systolic_mmhg.is_some()
        || input.diastolic_mmhg.is_some()
        || input.heart_rate_bpm.is_some()
        || input.temperature_c.is_some()
        || input.respiratory_rate.is_some()
        || input.weight_kg.is_some()
        || input.height_cm.is_some()
        || input.spo2_pct.is_some()
        || !input.chief_complaint.trim().is_empty()
        || !input.notes.trim().is_empty();
    if !has_any_metric {
        return Err(AppError::Validation(
            "Isi minimal satu pengukuran tanda vital, keluhan awal, atau catatan pemeriksaan."
                .to_string(),
        ));
    }
    Ok(())
}

pub async fn list_vitals_queue(
    pool: &SqlitePool,
    visit_date: &str,
) -> Result<Vec<VitalsQueueRow>, AppError> {
    let rows = sqlx::query_as::<_, VitalsQueueRow>(
        "SELECT v.id AS visit_id, v.queue_number, p.rm_number,
                p.full_name AS patient_name, p.allergies, v.chief_complaint, v.status
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         WHERE v.visit_date = ?1 AND v.status IN ('REGISTERED', 'VITALS_DONE')
         ORDER BY
            CASE v.status WHEN 'REGISTERED' THEN 1 ELSE 2 END,
            v.id ASC;",
    )
    .bind(visit_date)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_visit_vitals_detail(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Option<VisitVitalsDetailRow>, AppError> {
    let row = sqlx::query_as::<_, VisitVitalsDetailRow>(
        "SELECT v.id AS visit_id, v.queue_number, v.visit_date, v.status, v.chief_complaint,
                p.id AS patient_id, p.rm_number, p.full_name AS patient_name,
                p.birth_date, p.gender, p.phone, p.allergies,
                (SELECT MAX(v2.visit_date) FROM visits v2 WHERE v2.patient_id = p.id AND v2.id != v.id AND v2.status != 'CANCELLED') AS last_visit_date,
                (SELECT v2.id FROM visits v2
                 WHERE v2.patient_id = p.id
                   AND v2.id != v.id
                   AND v2.status != 'CANCELLED'
                   AND (EXISTS (SELECT 1 FROM vitals vt2 WHERE vt2.visit_id = v2.id)
                        OR EXISTS (SELECT 1 FROM medical_records mr2 WHERE mr2.visit_id = v2.id))
                 ORDER BY v2.visit_date DESC, v2.id DESC LIMIT 1) AS latest_clinical_visit_id,
                vt.systolic_mmhg, vt.diastolic_mmhg, vt.heart_rate_bpm, vt.temperature_c,
                vt.respiratory_rate, vt.weight_kg, vt.height_cm, vt.spo2_pct, vt.notes
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         LEFT JOIN vitals vt ON vt.visit_id = v.id
         WHERE v.id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn save_vitals_and_advance(
    pool: &SqlitePool,
    visit_id: VisitId,
    input: &VitalsInput,
    actor_id: UserId,
) -> Result<(), AppError> {
    validate_vitals_input(input)?;
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let visit_row: Option<(i64, String)> =
        sqlx::query_as("SELECT patient_id, status FROM visits WHERE id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;

    let Some((patient_id, status_raw)) = visit_row else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };

    let current = VisitStatus::parse(&status_raw)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
    if !matches!(current, VisitStatus::Registered | VisitStatus::VitalsDone) {
        return Err(AppError::Conflict(
            "Tanda vital hanya dapat diubah saat status kunjungan Baru Daftar atau Siap Periksa Dokter."
                .to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO vitals (
            visit_id, systolic_mmhg, diastolic_mmhg, heart_rate_bpm, temperature_c,
            respiratory_rate, weight_kg, height_cm, spo2_pct, notes, recorded_by, recorded_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(visit_id) DO UPDATE SET
            systolic_mmhg = excluded.systolic_mmhg,
            diastolic_mmhg = excluded.diastolic_mmhg,
            heart_rate_bpm = excluded.heart_rate_bpm,
            temperature_c = excluded.temperature_c,
            respiratory_rate = excluded.respiratory_rate,
            weight_kg = excluded.weight_kg,
            height_cm = excluded.height_cm,
            spo2_pct = excluded.spo2_pct,
            notes = excluded.notes,
            recorded_by = excluded.recorded_by,
            recorded_at = excluded.recorded_at;",
    )
    .bind(visit_id.0)
    .bind(input.systolic_mmhg)
    .bind(input.diastolic_mmhg)
    .bind(input.heart_rate_bpm)
    .bind(input.temperature_c)
    .bind(input.respiratory_rate)
    .bind(input.weight_kg)
    .bind(input.height_cm)
    .bind(input.spo2_pct)
    .bind(input.notes.trim())
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let prev_allergies: String =
        sqlx::query_scalar("SELECT allergies FROM patients WHERE id = ?1;")
            .bind(patient_id)
            .fetch_one(&mut *tx)
            .await?;

    sqlx::query("UPDATE patients SET allergies = ?1, updated_at = ?2 WHERE id = ?3;")
        .bind(input.allergies.trim())
        .bind(&now)
        .bind(patient_id)
        .execute(&mut *tx)
        .await?;

    if prev_allergies.trim() != input.allergies.trim() {
        sqlx::query(
            "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
             VALUES (?1, 'PATIENT_ALLERGY_UPDATE', 'patient', ?2, 'Catatan alergi pasien diperbarui', ?3);",
        )
        .bind(actor_id.0)
        .bind(patient_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    if current == VisitStatus::Registered && current.can_transition_to(VisitStatus::VitalsDone) {
        sqlx::query(
            "UPDATE visits SET status = 'VITALS_DONE', chief_complaint = ?1, updated_at = ?2 WHERE id = ?3;",
        )
        .bind(input.chief_complaint.trim())
        .bind(&now)
        .bind(visit_id.0)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query("UPDATE visits SET chief_complaint = ?1, updated_at = ?2 WHERE id = ?3;")
            .bind(input.chief_complaint.trim())
            .bind(&now)
            .bind(visit_id.0)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'VITALS_RECORD', 'visit', ?2, 'Pemeriksaan tanda vital disimpan', ?3);",
    )
    .bind(actor_id.0)
    .bind(visit_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_numeric_vitals_strictly() {
        assert_eq!(parse_opt_i64("", "Sistolik", 40, 300).unwrap(), None);
        assert_eq!(
            parse_opt_i64("120", "Sistolik", 40, 300).unwrap(),
            Some(120)
        );
        assert!(parse_opt_i64("abc", "Sistolik", 40, 300).is_err());
        assert!(parse_opt_i64("150", "SpO2", 50, 100).is_err());
        assert!(parse_opt_f64("-1", "Suhu", 30.0, 45.0).is_err());
        assert_eq!(
            parse_opt_f64("36,8", "Suhu", 30.0, 45.0).unwrap(),
            Some(36.8)
        );

        let bad_bp = VitalsInput {
            systolic_mmhg: Some(80),
            diastolic_mmhg: Some(90),
            ..VitalsInput::default()
        };
        assert!(validate_vitals_input(&bad_bp).is_err());

        let partial_vitals = VitalsInput {
            systolic_mmhg: Some(120),
            weight_kg: Some(60.5),
            ..VitalsInput::default()
        };
        assert!(validate_vitals_input(&partial_vitals).is_ok());

        let complaint_only = VitalsInput {
            chief_complaint: "Demam ringan sejak kemarin".to_string(),
            ..VitalsInput::default()
        };
        assert!(validate_vitals_input(&complaint_only).is_ok());

        let empty_all = VitalsInput {
            chief_complaint: "   ".to_string(),
            notes: "   ".to_string(),
            ..VitalsInput::default()
        };
        assert!(validate_vitals_input(&empty_all).is_err());
        assert!(validate_vitals_input(&VitalsInput::default()).is_err());
    }
}
