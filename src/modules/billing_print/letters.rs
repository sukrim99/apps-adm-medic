use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use chrono::{Datelike, NaiveDate};
use serde::Deserialize;
use sqlx::{FromRow, SqlitePool};

use crate::domain::{
    calculate_age_years, format_date_short_id, format_time_wib, now_wib, today_wib, LetterType,
    Role, UserId, VisitId,
};
use crate::error::AppError;
use crate::modules::core_auth::repo as auth_repo;
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

const MAX_SICK_DAYS: i64 = 30;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/letters/visit/{visit_id}",
            get(letter_form).post(letter_create),
        )
        .route("/letters/{letter_id}/print", get(letter_print))
}

#[derive(Debug, Clone)]
pub struct IssuedLetterItem {
    pub id: i64,
    pub letter_number: String,
    pub type_label: &'static str,
    pub issued_at: String,
}

#[derive(Debug, Clone, FromRow)]
struct LetterSummaryRow {
    id: i64,
    letter_number: String,
    letter_type: String,
    issued_at: String,
}

#[derive(Debug, Clone, FromRow)]
struct VisitPatientHeaderRow {
    visit_id: i64,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    birth_date: String,
    gender: String,
}

#[derive(Debug, Clone, FromRow)]
struct LetterPrintRow {
    id: i64,
    letter_number: String,
    visit_id: i64,
    letter_type: String,
    sick_days: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    purpose: Option<String>,
    referral_target: Option<String>,
    referral_reason: Option<String>,
    notes: String,
    issued_at: String,
    patient_name: String,
    rm_number: String,
    birth_date: String,
    gender: String,
    patient_address: String,
}

#[derive(Deserialize)]
pub struct LetterFormInput {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    letter_type: Option<String>,
    sick_days: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    purpose: Option<String>,
    referral_target: Option<String>,
    referral_reason: Option<String>,
    notes: Option<String>,
}

#[derive(Deserialize)]
pub struct PaperQuery {
    paper: Option<String>,
}

#[derive(Template)]
#[template(path = "letters/form.html")]
struct LetterFormTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    visit_id: i64,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    patient_age_display: String,
    gender_label: &'static str,
    letter_type: String,
    sick_days: String,
    start_date: String,
    end_date: String,
    purpose: String,
    referral_target: String,
    referral_reason: String,
    notes: String,
    existing_letters: Vec<IssuedLetterItem>,
}

#[derive(Template)]
#[template(path = "letters/print.html")]
struct LetterPrintTemplate {
    clinic_name: String,
    clinic_address: String,
    clinic_phone: String,
    doctor_name: String,
    doctor_sip: String,
    visit_id: i64,
    letter_id: i64,
    letter_number: String,
    letter_type: String,
    type_title: &'static str,
    paper: String,
    paper_class: &'static str,
    patient_name: String,
    rm_number: String,
    patient_age_display: String,
    gender_label: &'static str,
    patient_address: String,
    sick_days: i64,
    start_date: String,
    end_date: String,
    purpose: String,
    referral_target: String,
    referral_reason: String,
    notes: String,
    issued_date_display: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ValidatedLetter {
    letter_type: LetterType,
    sick_days: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    purpose: Option<String>,
    referral_target: Option<String>,
    referral_reason: Option<String>,
    notes: String,
}

#[derive(Clone)]
struct FormState {
    letter_type: String,
    sick_days: String,
    start_date: String,
    end_date: String,
    purpose: String,
    referral_target: String,
    referral_reason: String,
    notes: String,
}

fn gender_label(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "L" => "Laki-laki",
        "P" => "Perempuan",
        _ => "-",
    }
}

fn letter_type_title(letter_type: LetterType) -> &'static str {
    match letter_type {
        LetterType::SickLeave => "Surat Keterangan Sakit",
        LetterType::HealthCert => "Surat Keterangan Sehat",
        LetterType::Referral => "Surat Rujukan",
    }
}

fn format_timestamp_display(raw: &str) -> String {
    let date = format_date_short_id(raw);
    let time = format_time_wib(raw);
    if time != "-" {
        format!("{date} {time}")
    } else {
        date
    }
}

fn format_date_indonesian(raw: &str) -> String {
    let Some(date_part) = raw.get(..10) else {
        return raw.to_string();
    };
    let Ok(date) = NaiveDate::parse_from_str(date_part, "%Y-%m-%d") else {
        return raw.to_string();
    };
    let month = match date.month() {
        1 => "Januari",
        2 => "Februari",
        3 => "Maret",
        4 => "April",
        5 => "Mei",
        6 => "Juni",
        7 => "Juli",
        8 => "Agustus",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        12 => "Desember",
        _ => "",
    };
    format!("{} {} {}", date.day(), month, date.year())
}

fn parse_strict_iso_date(raw: &str, label: &str) -> Result<NaiveDate, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(format!("{label} wajib diisi.")));
    }
    let bytes = trimmed.as_bytes();
    let format_ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(idx, b)| idx == 4 || idx == 7 || b.is_ascii_digit());
    if !format_ok {
        return Err(AppError::Validation(format!(
            "{label} harus memakai format tanggal YYYY-MM-DD."
        )));
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .map_err(|_| AppError::Validation(format!("{label} bukan tanggal kalender yang valid.")))
}

fn parse_paper_mode(raw: Option<&str>) -> Result<(String, &'static str), AppError> {
    let normalized = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    match normalized.as_deref().unwrap_or("a4") {
        "a4" => Ok(("a4".to_string(), "print-a4 print-letter")),
        "a5" => Ok(("a5".to_string(), "print-a5 print-letter")),
        _ => Err(AppError::Validation(
            "Ukuran kertas tidak dikenal. Pilih A4 atau A5.".to_string(),
        )),
    }
}

fn build_letter_prefix(letter_type: LetterType, today_iso: &str) -> Result<String, AppError> {
    let (Some(yyyy), Some(mm)) = (today_iso.get(0..4), today_iso.get(5..7)) else {
        return Err(AppError::Internal(
            "Format tanggal sistem tidak valid.".to_string(),
        ));
    };
    let code = match letter_type {
        LetterType::SickLeave => LetterType::SickLeave.prefix(),
        LetterType::HealthCert => LetterType::HealthCert.prefix(),
        LetterType::Referral => LetterType::Referral.prefix(),
    };
    Ok(format!("{code}/{yyyy}/{mm}/"))
}

fn next_letter_number(prefix: &str, existing_numbers: &[String]) -> Result<String, AppError> {
    let max_seq = existing_numbers
        .iter()
        .filter_map(|num| num.strip_prefix(prefix))
        .filter_map(|suffix| suffix.parse::<i64>().ok())
        .max()
        .unwrap_or(0);
    let next_seq = max_seq.checked_add(1).ok_or_else(|| {
        AppError::Internal("Nomor urut surat sudah mencapai batas sistem.".to_string())
    })?;
    Ok(format!("{prefix}{next_seq:03}"))
}

fn validate_letter_input(state: &FormState) -> Result<ValidatedLetter, AppError> {
    let Some(letter_type) = LetterType::parse(&state.letter_type) else {
        return Err(AppError::Validation(
            "Jenis surat tidak dikenal. Pilih Surat Keterangan Sakit, Surat Sehat, atau Rujukan."
                .to_string(),
        ));
    };

    let notes = state.notes.trim().to_string();

    match letter_type {
        LetterType::SickLeave => {
            let days_raw = state.sick_days.trim();
            if days_raw.is_empty() {
                return Err(AppError::Validation(
                    "Jumlah hari istirahat sakit wajib diisi.".to_string(),
                ));
            }
            let days = days_raw.parse::<i64>().map_err(|_| {
                AppError::Validation("Jumlah hari istirahat harus berupa angka bulat.".to_string())
            })?;
            if days <= 0 || days > MAX_SICK_DAYS {
                return Err(AppError::Validation(format!(
                    "Jumlah hari istirahat harus antara 1 sampai {MAX_SICK_DAYS} hari."
                )));
            }
            let start = parse_strict_iso_date(&state.start_date, "Tanggal mulai istirahat")?;
            let end = parse_strict_iso_date(&state.end_date, "Tanggal selesai istirahat")?;
            if end < start {
                return Err(AppError::Validation(
                    "Tanggal selesai istirahat tidak boleh sebelum tanggal mulai.".to_string(),
                ));
            }
            let span_days = (end - start).num_days() + 1;
            if span_days != days {
                return Err(AppError::Validation(format!(
                    "Rentang tanggal ({span_days} hari) tidak sesuai dengan jumlah hari istirahat ({days} hari)."
                )));
            }
            Ok(ValidatedLetter {
                letter_type,
                sick_days: Some(days),
                start_date: Some(start.format("%Y-%m-%d").to_string()),
                end_date: Some(end.format("%Y-%m-%d").to_string()),
                purpose: None,
                referral_target: None,
                referral_reason: None,
                notes,
            })
        }
        LetterType::HealthCert => {
            let purpose = state.purpose.trim().to_string();
            if purpose.is_empty() {
                return Err(AppError::Validation(
                    "Keperluan surat keterangan sehat wajib diisi.".to_string(),
                ));
            }
            Ok(ValidatedLetter {
                letter_type,
                sick_days: None,
                start_date: None,
                end_date: None,
                purpose: Some(purpose),
                referral_target: None,
                referral_reason: None,
                notes,
            })
        }
        LetterType::Referral => {
            let target = state.referral_target.trim().to_string();
            let reason = state.referral_reason.trim().to_string();
            if target.is_empty() {
                return Err(AppError::Validation(
                    "Tujuan fasilitas kesehatan rujukan wajib diisi.".to_string(),
                ));
            }
            if reason.is_empty() {
                return Err(AppError::Validation(
                    "Alasan rujukan wajib diisi.".to_string(),
                ));
            }
            Ok(ValidatedLetter {
                letter_type,
                sick_days: None,
                start_date: None,
                end_date: None,
                purpose: None,
                referral_target: Some(target),
                referral_reason: Some(reason),
                notes,
            })
        }
    }
}

pub async fn list_letters_for_visit(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Vec<IssuedLetterItem>, AppError> {
    let rows = sqlx::query_as::<_, LetterSummaryRow>(
        "SELECT id, letter_number, letter_type, issued_at
         FROM medical_letters
         WHERE visit_id = ?1
         ORDER BY id DESC;",
    )
    .bind(visit_id.0)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let type_label = match LetterType::parse(&row.letter_type) {
                Some(lt) => letter_type_title(lt),
                None => "Surat Medis",
            };
            IssuedLetterItem {
                id: row.id,
                letter_number: row.letter_number,
                type_label,
                issued_at: format_timestamp_display(&row.issued_at),
            }
        })
        .collect())
}

async fn get_visit_patient_header(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Option<VisitPatientHeaderRow>, AppError> {
    let row = sqlx::query_as::<_, VisitPatientHeaderRow>(
        "SELECT v.id AS visit_id,
                v.queue_number,
                p.rm_number,
                p.full_name AS patient_name,
                p.birth_date,
                p.gender
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         WHERE v.id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn get_letter_for_print(
    pool: &SqlitePool,
    letter_id: i64,
) -> Result<Option<LetterPrintRow>, AppError> {
    let row = sqlx::query_as::<_, LetterPrintRow>(
        "SELECT ml.id,
                ml.letter_number,
                ml.visit_id,
                ml.letter_type,
                ml.sick_days,
                ml.start_date,
                ml.end_date,
                ml.purpose,
                ml.referral_target,
                ml.referral_reason,
                ml.notes,
                ml.issued_at,
                p.full_name AS patient_name,
                p.rm_number,
                p.birth_date,
                p.gender,
                p.address AS patient_address
         FROM medical_letters ml
         INNER JOIN visits v ON v.id = ml.visit_id
         INNER JOIN patients p ON p.id = v.patient_id
         WHERE ml.id = ?1;",
    )
    .bind(letter_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn issue_letter(
    pool: &SqlitePool,
    visit_id: VisitId,
    data: &ValidatedLetter,
    actor_id: UserId,
) -> Result<i64, AppError> {
    let now = now_wib();
    let today = today_wib();
    let prefix = build_letter_prefix(data.letter_type, &today)?;
    let pattern = format!("{prefix}%");

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let visit_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(status_raw) = visit_status else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };
    if status_raw == "CANCELLED" {
        return Err(AppError::Conflict(
            "Surat medis tidak dapat diterbitkan untuk kunjungan yang sudah dibatalkan."
                .to_string(),
        ));
    }

    let existing_numbers: Vec<String> = sqlx::query_scalar(
        "SELECT letter_number FROM medical_letters WHERE letter_number LIKE ?1;",
    )
    .bind(&pattern)
    .fetch_all(&mut *tx)
    .await?;
    let letter_number = next_letter_number(&prefix, &existing_numbers)?;

    let res = sqlx::query(
        "INSERT INTO medical_letters (
            letter_number, visit_id, letter_type,
            sick_days, start_date, end_date,
            purpose, referral_target, referral_reason,
            notes, issued_by, issued_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12);",
    )
    .bind(&letter_number)
    .bind(visit_id.0)
    .bind(data.letter_type.as_str())
    .bind(data.sick_days)
    .bind(data.start_date.as_deref())
    .bind(data.end_date.as_deref())
    .bind(data.purpose.as_deref())
    .bind(data.referral_target.as_deref())
    .bind(data.referral_reason.as_deref())
    .bind(&data.notes)
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let letter_id = res.last_insert_rowid();
    let type_code = match data.letter_type {
        LetterType::SickLeave => LetterType::SickLeave.prefix(),
        LetterType::HealthCert => LetterType::HealthCert.prefix(),
        LetterType::Referral => LetterType::Referral.prefix(),
    };
    let summary = format!(
        "Surat medis kunjungan #{} diterbitkan ({})",
        visit_id.0, type_code
    );

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'LETTER_CREATE', 'medical_letter', ?2, ?3, ?4);",
    )
    .bind(actor_id.0)
    .bind(letter_id)
    .bind(&summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(letter_id)
}

async fn render_letter_form(
    state: &AppState,
    user: &AuthUser,
    visit_id: VisitId,
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    form_state: FormState,
) -> Result<Response, AppError> {
    let header = get_visit_patient_header(&state.pool, visit_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;

    let existing_letters = list_letters_for_visit(&state.pool, visit_id).await?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    let today = today_wib();
    let patient_age_display = calculate_age_years(&header.birth_date, &today)
        .map(|a| format!("{a} thn"))
        .unwrap_or_else(|| "-".to_string());

    Ok((
        status,
        HtmlTemplate(LetterFormTemplate {
            shell: ShellContext::from_user(clinic_name, user, "emr"),
            flash_message,
            form_error,
            visit_id: header.visit_id,
            queue_number: header.queue_number,
            rm_number: header.rm_number,
            patient_name: header.patient_name,
            patient_age_display,
            gender_label: gender_label(&header.gender),
            letter_type: form_state.letter_type,
            sick_days: form_state.sick_days,
            start_date: form_state.start_date,
            end_date: form_state.end_date,
            purpose: form_state.purpose,
            referral_target: form_state.referral_target,
            referral_reason: form_state.referral_reason,
            notes: form_state.notes,
            existing_letters,
        }),
    )
        .into_response())
}

async fn letter_form(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;

    let today = today_wib();
    let defaults = FormState {
        letter_type: LetterType::SickLeave.as_str().to_string(),
        sick_days: "1".to_string(),
        start_date: today.clone(),
        end_date: today,
        purpose: String::new(),
        referral_target: String::new(),
        referral_reason: String::new(),
        notes: String::new(),
    };

    render_letter_form(
        &state,
        &user,
        VisitId(visit_id),
        StatusCode::OK,
        None,
        None,
        defaults,
    )
    .await
}

async fn letter_create(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    Form(form): Form<LetterFormInput>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let form_state = FormState {
        letter_type: form
            .letter_type
            .unwrap_or_default()
            .trim()
            .to_ascii_uppercase(),
        sick_days: form.sick_days.unwrap_or_default().trim().to_string(),
        start_date: form.start_date.unwrap_or_default().trim().to_string(),
        end_date: form.end_date.unwrap_or_default().trim().to_string(),
        purpose: form.purpose.unwrap_or_default(),
        referral_target: form.referral_target.unwrap_or_default(),
        referral_reason: form.referral_reason.unwrap_or_default(),
        notes: form.notes.unwrap_or_default(),
    };

    let validated = match validate_letter_input(&form_state) {
        Ok(data) => data,
        Err(AppError::Validation(msg)) => {
            return render_letter_form(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                form_state,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    let letter_id = issue_letter(&state.pool, VisitId(visit_id), &validated, user.user_id).await?;
    Ok(Redirect::to(&format!("/letters/{letter_id}/print")).into_response())
}

async fn letter_print(
    State(state): State<AppState>,
    user: AuthUser,
    Path(letter_id): Path<i64>,
    Query(query): Query<PaperQuery>,
) -> Result<Response, AppError> {
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Receptionist,
            Role::Assistant,
            Role::Doctor,
        ],
    )?;

    let (paper, paper_class) = parse_paper_mode(query.paper.as_deref())?;

    let row = get_letter_for_print(&state.pool, letter_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Surat medis tidak ditemukan.".to_string()))?;

    let letter_type = LetterType::parse(&row.letter_type)
        .ok_or_else(|| AppError::Internal("Jenis surat medis tidak dikenali.".to_string()))?;
    let type_title = letter_type_title(letter_type);

    let settings = auth_repo::get_clinic_settings(&state.pool)
        .await?
        .ok_or_else(|| {
            AppError::Internal("Profil klinik belum dilengkapi untuk mencetak surat.".to_string())
        })?;
    let (clinic_name, clinic_address, clinic_phone, doctor_name, doctor_sip) = (
        settings.clinic_name,
        settings.address,
        settings.phone,
        settings.doctor_name,
        settings.doctor_sip,
    );

    let (sick_days, start_date, end_date, purpose, referral_target, referral_reason) =
        match letter_type {
            LetterType::SickLeave => {
                let d = row.sick_days.ok_or_else(|| {
                    AppError::Internal("Data jumlah hari surat sakit tidak lengkap.".to_string())
                })?;
                let s = row.start_date.ok_or_else(|| {
                    AppError::Internal("Data tanggal mulai surat sakit tidak lengkap.".to_string())
                })?;
                let e = row.end_date.ok_or_else(|| {
                    AppError::Internal(
                        "Data tanggal selesai surat sakit tidak lengkap.".to_string(),
                    )
                })?;
                (d, s, e, String::new(), String::new(), String::new())
            }
            LetterType::HealthCert => {
                let p = row.purpose.ok_or_else(|| {
                    AppError::Internal("Data keperluan surat sehat tidak lengkap.".to_string())
                })?;
                (
                    0,
                    String::new(),
                    String::new(),
                    p,
                    String::new(),
                    String::new(),
                )
            }
            LetterType::Referral => {
                let t = row.referral_target.ok_or_else(|| {
                    AppError::Internal("Data tujuan rujukan tidak lengkap.".to_string())
                })?;
                let r = row.referral_reason.ok_or_else(|| {
                    AppError::Internal("Data alasan rujukan tidak lengkap.".to_string())
                })?;
                (0, String::new(), String::new(), String::new(), t, r)
            }
        };

    let today = today_wib();
    let patient_age_display = calculate_age_years(&row.birth_date, &today)
        .map(|a| format!("{a} tahun"))
        .unwrap_or_else(|| "-".to_string());

    Ok(HtmlTemplate(LetterPrintTemplate {
        clinic_name,
        clinic_address,
        clinic_phone,
        doctor_name,
        doctor_sip,
        visit_id: row.visit_id,
        letter_id: row.id,
        letter_number: row.letter_number,
        letter_type: letter_type.as_str().to_string(),
        type_title,
        paper,
        paper_class,
        patient_name: row.patient_name,
        rm_number: row.rm_number,
        patient_age_display,
        gender_label: gender_label(&row.gender),
        patient_address: row.patient_address,
        sick_days,
        start_date: if start_date.is_empty() {
            start_date
        } else {
            format_date_short_id(&start_date)
        },
        end_date: if end_date.is_empty() {
            end_date
        } else {
            format_date_short_id(&end_date)
        },
        purpose,
        referral_target,
        referral_reason,
        notes: row.notes,
        issued_date_display: format_date_indonesian(&row.issued_at),
    })
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_state(letter_type: &str) -> FormState {
        FormState {
            letter_type: letter_type.to_string(),
            sick_days: String::new(),
            start_date: String::new(),
            end_date: String::new(),
            purpose: String::new(),
            referral_target: String::new(),
            referral_reason: String::new(),
            notes: String::new(),
        }
    }

    #[test]
    fn validates_sick_leave_rules() {
        let mut s = empty_state("SICK_LEAVE");
        s.sick_days = "3".to_string();
        s.start_date = "2026-12-22".to_string();
        s.end_date = "2026-12-24".to_string();
        s.notes = " Istirahat di rumah ".to_string();
        let valid = validate_letter_input(&s).expect("valid sick leave");
        assert_eq!(valid.letter_type, LetterType::SickLeave);
        assert_eq!(valid.sick_days, Some(3));
        assert_eq!(valid.start_date.as_deref(), Some("2026-12-22"));
        assert_eq!(valid.end_date.as_deref(), Some("2026-12-24"));
        assert_eq!(valid.notes, "Istirahat di rumah");

        for bad_days in ["", "0", "-1", "31", "dua"] {
            let mut bad = s.clone();
            bad.sick_days = bad_days.to_string();
            assert!(matches!(
                validate_letter_input(&bad),
                Err(AppError::Validation(_))
            ));
        }

        let mut reversed = s.clone();
        reversed.start_date = "2026-12-25".to_string();
        reversed.end_date = "2026-12-24".to_string();
        assert!(matches!(
            validate_letter_input(&reversed),
            Err(AppError::Validation(_))
        ));

        let mut malformed_date = s;
        malformed_date.start_date = "2026-1-5".to_string();
        assert!(matches!(
            validate_letter_input(&malformed_date),
            Err(AppError::Validation(_))
        ));
    }

    #[test]
    fn validates_health_cert_and_referral_and_unknown_type() {
        assert!(matches!(
            validate_letter_input(&empty_state("UNKNOWN")),
            Err(AppError::Validation(_))
        ));

        let mut hc = empty_state("HEALTH_CERT");
        assert!(matches!(
            validate_letter_input(&hc),
            Err(AppError::Validation(_))
        ));
        hc.purpose = "  Melamar kerja ".to_string();
        let hc_ok = validate_letter_input(&hc).expect("valid health cert");
        assert_eq!(hc_ok.purpose.as_deref(), Some("Melamar kerja"));

        let mut rf = empty_state("REFERRAL");
        rf.referral_target = "RSUD Kota".to_string();
        assert!(matches!(
            validate_letter_input(&rf),
            Err(AppError::Validation(_))
        ));
        rf.referral_reason = "Evaluasi lanjutan".to_string();
        let rf_ok = validate_letter_input(&rf).expect("valid referral");
        assert_eq!(rf_ok.referral_target.as_deref(), Some("RSUD Kota"));
        assert_eq!(rf_ok.referral_reason.as_deref(), Some("Evaluasi lanjutan"));
    }

    #[test]
    fn computes_next_letter_number_using_max_suffix() {
        let prefix = build_letter_prefix(LetterType::SickLeave, "2026-12-22").expect("prefix");
        assert_eq!(prefix, "SKD/2026/12/");

        let first = next_letter_number(&prefix, &[]).expect("first");
        assert_eq!(first, "SKD/2026/12/001");

        let existing = vec![
            "SKD/2026/12/001".to_string(),
            "SKD/2026/12/009".to_string(),
            "SKD/2026/12/003".to_string(),
            "SKD/2026/12/bad".to_string(),
        ];
        let next = next_letter_number(&prefix, &existing).expect("next");
        assert_eq!(next, "SKD/2026/12/010");
    }

    #[test]
    fn formats_indonesian_date_and_paper_modes() {
        assert_eq!(
            format_date_indonesian("2026-12-22T14:30:00+07:00"),
            "22 Desember 2026"
        );
        assert_eq!(
            format_date_indonesian("2026-01-05T08:00:00+07:00"),
            "5 Januari 2026"
        );

        let (p_default, cls_default) = parse_paper_mode(None).expect("default paper");
        assert_eq!(p_default, "a4");
        assert!(cls_default.contains("print-a4"));
        assert!(cls_default.contains("print-letter"));

        let (p_a5, cls_a5) = parse_paper_mode(Some("A5")).expect("a5 paper");
        assert_eq!(p_a5, "a5");
        assert_eq!(cls_a5, "print-a5 print-letter");

        assert!(matches!(
            parse_paper_mode(Some("thermal80")),
            Err(AppError::Validation(_))
        ));
    }
}
