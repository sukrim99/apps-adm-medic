use chrono::{Datelike, NaiveDate};
use sqlx::{Executor, FromRow, Sqlite, SqliteConnection, SqlitePool};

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
    pub visit_date: String,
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
    pub has_clinical_or_invoice_data: i64,
}

#[derive(Debug, Clone)]
pub struct DuplicateCandidateRow {
    pub patient_id: i64,
    pub rm_number: String,
    pub full_name: String,
    pub birth_date: String,
    pub phone: String,
    pub match_reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergePatientResult {
    pub target_patient_id: i64,
    pub visits_moved: u64,
}

#[derive(Debug, FromRow)]
struct DuplicateLookupRow {
    id: i64,
    rm_number: String,
    full_name: String,
    birth_date: String,
    phone: String,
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

pub fn parse_age_years_to_birth_date(raw: &str, today: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Umur pasien (tahun) wajib diisi (0 sampai 150).".to_string(),
        ));
    }
    let age = trimmed.parse::<i64>().map_err(|_| {
        AppError::Validation("Umur pasien harus berupa angka bulat (0 sampai 150).".to_string())
    })?;
    if !(0..=150).contains(&age) {
        return Err(AppError::Validation(
            "Umur pasien harus di antara 0 sampai 150 tahun.".to_string(),
        ));
    }
    let today_date = NaiveDate::parse_from_str(today.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::Internal("Format tanggal server tidak valid.".to_string()))?;
    let birth_year = today_date.year() - age as i32;
    Ok(format!("{birth_year:04}-01-01"))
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

pub fn normalize_phone_digits(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_digit).collect()
}

pub fn merge_allergies(target_allergies: &str, source_allergies: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut merged = Vec::new();
    for raw in [target_allergies, source_allergies] {
        for part in raw.split([',', ';']) {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = trimmed.to_lowercase();
            if seen.insert(key) {
                merged.push(trimmed.to_string());
            }
        }
    }
    merged.join(", ")
}

pub async fn find_possible_duplicate_patients(
    pool: &SqlitePool,
    full_name: &str,
    birth_date: &str,
    phone: &str,
) -> Result<Vec<DuplicateCandidateRow>, AppError> {
    let norm_name = full_name.trim().to_lowercase();
    let birth_year = birth_date
        .trim()
        .get(..4)
        .filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or("");
    let phone_digits = normalize_phone_digits(phone);
    let check_phone = phone_digits.len() >= 6;
    let check_name_age = !norm_name.is_empty() && !birth_year.is_empty();

    if !check_phone && !check_name_age {
        return Ok(Vec::new());
    }

    let rows = sqlx::query_as::<_, DuplicateLookupRow>(
        "SELECT id, rm_number, full_name, birth_date, phone
         FROM patients
         WHERE (?1 != '' AND substr(birth_date, 1, 4) = ?1)
            OR (?2 = 1
                AND phone != ''
                AND REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(phone, '-', ''), ' ', ''), '+', ''), '.', ''), '(', ''), ')', '') = ?3)
         ORDER BY id DESC;",
    )
    .bind(if check_name_age { birth_year } else { "" })
    .bind(i64::from(check_phone))
    .bind(&phone_digits)
    .fetch_all(pool)
    .await?;

    let input_name_len = norm_name.chars().count();
    let mut scored: Vec<(u8, DuplicateCandidateRow)> = Vec::new();

    for row in rows {
        let phone_match = check_phone && normalize_phone_digits(&row.phone) == phone_digits;
        let row_name = row.full_name.trim().to_lowercase();
        let row_name_len = row_name.chars().count();
        let same_year = check_name_age && row.birth_date.trim().get(..4) == Some(birth_year);
        let name_match = same_year
            && !row_name.is_empty()
            && (row_name == norm_name
                || (input_name_len >= 3
                    && row_name_len >= 3
                    && (row_name.contains(&norm_name) || norm_name.contains(&row_name))));

        let (priority, reason) = match (name_match, phone_match) {
            (true, true) => (0u8, "Nama, umur, & No. HP sama"),
            (true, false) => (1u8, "Nama & umur sama"),
            (false, true) => (1u8, "No. HP sama"),
            (false, false) => continue,
        };

        scored.push((
            priority,
            DuplicateCandidateRow {
                patient_id: row.id,
                rm_number: row.rm_number,
                full_name: row.full_name,
                birth_date: row.birth_date,
                phone: row.phone,
                match_reason: reason.to_string(),
            },
        ));
    }

    scored.sort_by_key(|(priority, _)| *priority);
    scored.truncate(5);
    Ok(scored.into_iter().map(|(_, row)| row).collect())
}

pub async fn merge_patients_atomic(
    pool: &SqlitePool,
    source_id: PatientId,
    target_rm_number: &str,
    actor_id: UserId,
) -> Result<MergePatientResult, AppError> {
    let target_rm_clean = target_rm_number.trim().to_ascii_uppercase();
    if target_rm_clean.is_empty() {
        return Err(AppError::Validation(
            "Nomor RM tujuan wajib diisi.".to_string(),
        ));
    }

    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let source = sqlx::query_as::<_, PatientRow>(
        "SELECT id, rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at
         FROM patients WHERE id = ?1;",
    )
    .bind(source_id.0)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Data pasien tidak ditemukan.".to_string()))?;

    let target = sqlx::query_as::<_, PatientRow>(
        "SELECT id, rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at
         FROM patients WHERE UPPER(TRIM(rm_number)) = ?1;",
    )
    .bind(&target_rm_clean)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        AppError::NotFound(
            "Nomor RM tujuan tidak ditemukan. Periksa kembali Nomor RM yang dimasukkan."
                .to_string(),
        )
    })?;

    if source.id == target.id {
        return Err(AppError::Validation(
            "Nomor RM tujuan tidak boleh sama dengan pasien ini.".to_string(),
        ));
    }

    let merged_allergies = merge_allergies(&target.allergies, &source.allergies);
    let merged_phone = if target.phone.trim().is_empty() {
        source.phone.trim().to_string()
    } else {
        target.phone.clone()
    };
    let merged_address = if target.address.trim().is_empty() {
        source.address.trim().to_string()
    } else {
        target.address.clone()
    };
    let merged_blood_type = if target.blood_type.trim().is_empty() {
        source.blood_type.trim().to_string()
    } else {
        target.blood_type.clone()
    };
    let merged_nik = match target
        .nik
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(existing) => Some(existing.to_string()),
        None => source
            .nik
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    };

    let moved = sqlx::query("UPDATE visits SET patient_id = ?1 WHERE patient_id = ?2;")
        .bind(target.id)
        .bind(source.id)
        .execute(&mut *tx)
        .await?;
    let visits_moved = moved.rows_affected();

    // Delete source BEFORE updating target so UNIQUE(nik) on source is released first.
    sqlx::query("DELETE FROM patients WHERE id = ?1;")
        .bind(source.id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "UPDATE patients
         SET allergies = ?1, phone = ?2, address = ?3, blood_type = ?4, nik = ?5, updated_at = ?6
         WHERE id = ?7;",
    )
    .bind(&merged_allergies)
    .bind(&merged_phone)
    .bind(&merged_address)
    .bind(&merged_blood_type)
    .bind(&merged_nik)
    .bind(&now)
    .bind(target.id)
    .execute(&mut *tx)
    .await?;

    let summary = format!(
        "Penggabungan RM pasien source_id={} ke target_id={} (visits_moved={})",
        source.id, target.id, visits_moved
    );
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'PATIENT_MERGE', 'patient', ?2, ?3, ?4);",
    )
    .bind(actor_id.0)
    .bind(target.id)
    .bind(&summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(MergePatientResult {
        target_patient_id: target.id,
        visits_moved,
    })
}

pub fn build_fts5_prefix_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .take(8)
        .map(|tok| format!("\"{tok}\"*"))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

pub async fn search_patients(
    pool: &SqlitePool,
    query: &str,
    limit: i64,
) -> Result<Vec<PatientRow>, AppError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let rows = sqlx::query_as::<_, PatientRow>(
            "SELECT id, rm_number, nik, full_name, birth_date, gender, phone, address, allergies, blood_type, created_at, updated_at
             FROM patients ORDER BY id DESC LIMIT ?1;",
        )
        .bind(limit)
        .fetch_all(pool)
        .await?;
        return Ok(rows);
    }

    if let Some(fts_q) = build_fts5_prefix_query(trimmed) {
        let fts_rows = sqlx::query_as::<_, PatientRow>(
            "SELECT p.id, p.rm_number, p.nik, p.full_name, p.birth_date, p.gender,
                    p.phone, p.address, p.allergies, p.blood_type, p.created_at, p.updated_at
             FROM patients_fts
             INNER JOIN patients p ON p.id = patients_fts.rowid
             WHERE patients_fts MATCH ?1
             ORDER BY p.id DESC
             LIMIT ?2;",
        )
        .bind(fts_q)
        .bind(limit)
        .fetch_all(pool)
        .await?;
        if !fts_rows.is_empty() {
            return Ok(fts_rows);
        }
    }

    let pattern = format!("%{trimmed}%");
    let rows = sqlx::query_as::<_, PatientRow>(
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
    .await?;
    Ok(rows)
}

async fn next_rm_number<'e, E>(executor: E) -> Result<String, AppError>
where
    E: Executor<'e, Database = Sqlite>,
{
    let next_seq: i64 = sqlx::query_scalar(
        "SELECT MAX(
            COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'patients'), 0),
            COALESCE((SELECT MAX(id) FROM patients), 0)
         ) + 1;",
    )
    .fetch_one(executor)
    .await?;
    Ok(format_rm_number(next_seq))
}

fn parse_deleted_queue_seq(summary: &str, marker: &str) -> Option<i64> {
    let (_, tail) = summary.split_once(marker)?;
    let digit_len = tail.bytes().take_while(u8::is_ascii_digit).count();
    if digit_len == 0 {
        return None;
    }
    tail[..digit_len].parse::<i64>().ok()
}

async fn next_queue_number_in_tx(
    tx: &mut SqliteConnection,
    visit_date: &str,
) -> Result<String, AppError> {
    let existing: Vec<String> =
        sqlx::query_scalar("SELECT queue_number FROM visits WHERE visit_date = ?1;")
            .bind(visit_date)
            .fetch_all(&mut *tx)
            .await?;
    let visits_max = existing
        .iter()
        .filter_map(|q| q.strip_prefix("A-"))
        .filter_map(|s| s.parse::<i64>().ok())
        .max()
        .unwrap_or(0);

    let deleted_marker = format!("visit_date={visit_date}, queue=A-");
    let deleted_like = format!("%{deleted_marker}%");
    let deleted_summaries: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'VISIT_DELETE' AND summary LIKE ?1;",
    )
    .bind(&deleted_like)
    .fetch_all(&mut *tx)
    .await?;
    let deleted_max = deleted_summaries
        .iter()
        .filter_map(|s| parse_deleted_queue_seq(s, &deleted_marker))
        .max()
        .unwrap_or(0);

    let next_seq = visits_max.max(deleted_max) + 1;
    Ok(format_queue_number(next_seq))
}

pub async fn get_next_rm_preview(pool: &SqlitePool) -> Result<String, AppError> {
    next_rm_number(pool).await
}

pub async fn search_patients_with_visit_meta(
    pool: &SqlitePool,
    query: &str,
    today: &str,
    limit: i64,
) -> Result<Vec<PatientListRow>, AppError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let rows = sqlx::query_as::<_, PatientListRow>(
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
        .await?;
        return Ok(rows);
    }

    if let Some(fts_q) = build_fts5_prefix_query(trimmed) {
        let fts_rows = sqlx::query_as::<_, PatientListRow>(
            "SELECT p.id, p.rm_number, p.nik, p.full_name, p.birth_date, p.gender,
                    p.phone, p.address, p.allergies,
                    (SELECT MAX(v.visit_date) FROM visits v WHERE v.patient_id = p.id AND v.status != 'CANCELLED') AS last_visit_date,
                    (SELECT v.queue_number FROM visits v WHERE v.patient_id = p.id AND v.visit_date = ?1 AND v.status NOT IN ('CANCELLED', 'PAID') ORDER BY v.id DESC LIMIT 1) AS today_queue_number
             FROM patients_fts
             INNER JOIN patients p ON p.id = patients_fts.rowid
             WHERE patients_fts MATCH ?2
             ORDER BY p.id DESC
             LIMIT ?3;",
        )
        .bind(today)
        .bind(fts_q)
        .bind(limit)
        .fetch_all(pool)
        .await?;
        if !fts_rows.is_empty() {
            return Ok(fts_rows);
        }
    }

    let pattern = format!("%{trimmed}%");
    let rows = sqlx::query_as::<_, PatientListRow>(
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
    .await?;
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

    let rm_number = next_rm_number(&mut *tx).await?;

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

    let rm_number = next_rm_number(&mut *tx).await?;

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

    let queue_number = next_queue_number_in_tx(&mut tx, visit_date).await?;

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

    let queue_number = next_queue_number_in_tx(&mut tx, visit_date).await?;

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

pub async fn delete_cancelled_visit(
    pool: &SqlitePool,
    visit_id: VisitId,
    actor_id: UserId,
) -> Result<(), AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let visit_row: Option<(String, String, String)> =
        sqlx::query_as("SELECT status, visit_date, queue_number FROM visits WHERE id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((raw_status, visit_date, queue_number)) = visit_row else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };
    let current = VisitStatus::parse(&raw_status)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;

    match current {
        VisitStatus::Cancelled | VisitStatus::Registered => {}
        VisitStatus::VitalsDone
        | VisitStatus::Examined
        | VisitStatus::Dispensed
        | VisitStatus::Paid => {
            return Err(AppError::Conflict(
                "Hanya kunjungan berstatus Dibatalkan atau Baru Daftar yang dapat dihapus dari antrean."
                    .to_string(),
            ));
        }
    }

    let linked_count: i64 = sqlx::query_scalar(
        "SELECT
            (SELECT COUNT(*) FROM vitals WHERE visit_id = ?1)
          + (SELECT COUNT(*) FROM medical_records WHERE visit_id = ?1)
          + (SELECT COUNT(*) FROM prescriptions WHERE visit_id = ?1)
          + (SELECT COUNT(*) FROM invoices WHERE visit_id = ?1)
          + (SELECT COUNT(*) FROM medical_letters WHERE visit_id = ?1);",
    )
    .bind(visit_id.0)
    .fetch_one(&mut *tx)
    .await?;

    if linked_count > 0 {
        return Err(AppError::Conflict(
            "Kunjungan yang sudah memiliki data pemeriksaan, resep, atau tagihan tidak dapat dihapus."
                .to_string(),
        ));
    }

    let del = sqlx::query("DELETE FROM visits WHERE id = ?1;")
        .bind(visit_id.0)
        .execute(&mut *tx)
        .await?;
    if del.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Data kunjungan berubah saat dihapus. Silakan muat ulang halaman.".to_string(),
        ));
    }

    let audit_summary = format!(
        "Kunjungan batal tanpa data klinis dihapus dari antrean (visit_date={visit_date}, queue={queue_number})"
    );
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'VISIT_DELETE', 'visit', ?2, ?3, ?4);",
    )
    .bind(actor_id.0)
    .bind(visit_id.0)
    .bind(&audit_summary)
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
        "SELECT v.id AS visit_id, v.visit_date, v.queue_number, v.patient_id, p.rm_number,
                p.full_name AS patient_name, p.birth_date, p.gender, p.allergies,
                v.status, v.chief_complaint, v.created_at,
                vt.systolic_mmhg, vt.diastolic_mmhg, vt.temperature_c,
                COALESCE((SELECT COUNT(*) FROM prescription_items pi WHERE pi.prescription_id = pr.id), 0) AS rx_item_count,
                inv.total_amount AS invoice_total, inv.payment_method,
                CASE
                    WHEN EXISTS (SELECT 1 FROM vitals vt2 WHERE vt2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM medical_records mr2 WHERE mr2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM prescriptions pr2 WHERE pr2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM invoices inv2 WHERE inv2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM medical_letters ml2 WHERE ml2.visit_id = v.id)
                    THEN 1
                    ELSE 0
                END AS has_clinical_or_invoice_data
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

pub async fn list_prior_unfinished_queue(
    pool: &SqlitePool,
    today_iso: &str,
) -> Result<Vec<QueueItemRow>, AppError> {
    let rows = sqlx::query_as::<_, QueueItemRow>(
        "SELECT v.id AS visit_id, v.visit_date, v.queue_number, v.patient_id, p.rm_number,
                p.full_name AS patient_name, p.birth_date, p.gender, p.allergies,
                v.status, v.chief_complaint, v.created_at,
                vt.systolic_mmhg, vt.diastolic_mmhg, vt.temperature_c,
                COALESCE((SELECT COUNT(*) FROM prescription_items pi WHERE pi.prescription_id = pr.id), 0) AS rx_item_count,
                inv.total_amount AS invoice_total, inv.payment_method,
                CASE
                    WHEN EXISTS (SELECT 1 FROM vitals vt2 WHERE vt2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM medical_records mr2 WHERE mr2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM prescriptions pr2 WHERE pr2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM invoices inv2 WHERE inv2.visit_id = v.id)
                      OR EXISTS (SELECT 1 FROM medical_letters ml2 WHERE ml2.visit_id = v.id)
                    THEN 1
                    ELSE 0
                END AS has_clinical_or_invoice_data
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         LEFT JOIN vitals vt ON vt.visit_id = v.id
         LEFT JOIN prescriptions pr ON pr.visit_id = v.id AND pr.status != 'CANCELLED'
         LEFT JOIN invoices inv ON inv.visit_id = v.id AND inv.status != 'VOID'
         WHERE v.visit_date < ?1
           AND v.status NOT IN ('PAID', 'CANCELLED')
         ORDER BY v.visit_date DESC, v.id DESC
         LIMIT 100;",
    )
    .bind(today_iso)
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

    #[test]
    fn parses_age_years_to_birth_date_strictly() {
        assert_eq!(
            parse_age_years_to_birth_date("0", "2026-12-27").unwrap(),
            "2026-01-01"
        );
        assert_eq!(
            parse_age_years_to_birth_date("35", "2026-12-27").unwrap(),
            "1991-01-01"
        );
        assert_eq!(
            parse_age_years_to_birth_date("150", "2026-12-27").unwrap(),
            "1876-01-01"
        );
        assert!(parse_age_years_to_birth_date("-1", "2026-12-27").is_err());
        assert!(parse_age_years_to_birth_date("151", "2026-12-27").is_err());
        assert!(parse_age_years_to_birth_date("abc", "2026-12-27").is_err());
        assert!(parse_age_years_to_birth_date("", "2026-12-27").is_err());
    }

    #[test]
    fn normalizes_phone_digits_and_merges_allergies_without_loss() {
        assert_eq!(normalize_phone_digits("+62 812-3456-7890"), "6281234567890");
        assert_eq!(normalize_phone_digits("0812 0000 1111"), "081200001111");
        assert_eq!(normalize_phone_digits("  "), "");

        assert_eq!(
            merge_allergies("Amoxicillin, Sulfa", "amoxicillin; Ibuprofen, sulfa"),
            "Amoxicillin, Sulfa, Ibuprofen"
        );
        assert_eq!(merge_allergies("", "Penisilin"), "Penisilin");
        assert_eq!(merge_allergies("Penisilin", ""), "Penisilin");
        assert_eq!(merge_allergies("  ", " ; , "), "");
    }

    #[test]
    fn builds_safe_fts5_prefix_queries() {
        assert_eq!(
            build_fts5_prefix_query("RM-000001").as_deref(),
            Some("\"RM\"* \"000001\"*")
        );
        assert_eq!(
            build_fts5_prefix_query("Budi Santoso").as_deref(),
            Some("\"Budi\"* \"Santoso\"*")
        );
        assert_eq!(build_fts5_prefix_query("---"), None);
        assert_eq!(build_fts5_prefix_query("   "), None);
        assert_eq!(
            build_fts5_prefix_query("NOT \"OR\" * (test) - ^ :").as_deref(),
            Some("\"NOT\"* \"OR\"* \"test\"*")
        );
        assert_eq!(
            build_fts5_prefix_query("t1 t2 t3 t4 t5 t6 t7 t8 t9 t10").as_deref(),
            Some("\"t1\"* \"t2\"* \"t3\"* \"t4\"* \"t5\"* \"t6\"* \"t7\"* \"t8\"*")
        );
    }

    #[test]
    fn parses_deleted_queue_sequence_from_audit_summary() {
        let marker = "visit_date=2026-12-28, queue=A-";
        assert_eq!(
            parse_deleted_queue_seq(
                "Kunjungan batal tanpa data klinis dihapus dari antrean (visit_date=2026-12-28, queue=A-002)",
                marker
            ),
            Some(2)
        );
        assert_eq!(
            parse_deleted_queue_seq("visit_date=2026-12-28, queue=A-1005", marker),
            Some(1005)
        );
        assert_eq!(
            parse_deleted_queue_seq(
                "Kunjungan batal (visit_date=2026-12-27, queue=A-099)",
                marker
            ),
            None
        );
        assert_eq!(
            parse_deleted_queue_seq(
                "Kunjungan batal tanpa data klinis dihapus dari antrean",
                marker
            ),
            None
        );
        assert_eq!(
            parse_deleted_queue_seq("visit_date=2026-12-28, queue=A-abc)", marker),
            None
        );
    }
}
