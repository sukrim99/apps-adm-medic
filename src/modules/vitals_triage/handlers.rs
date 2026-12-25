use askama::Template;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{
    format_date_short_id, format_gender_age_long, patient_initials, today_wib, Role, VisitId,
    VisitStatus,
};
use crate::error::AppError;
use crate::modules::vitals_triage::repo::{self, parse_opt_f64, parse_opt_i64, VitalsInput};
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

#[derive(Deserialize)]
pub struct VitalsForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    systolic_mmhg: Option<String>,
    diastolic_mmhg: Option<String>,
    heart_rate_bpm: Option<String>,
    temperature_c: Option<String>,
    respiratory_rate: Option<String>,
    weight_kg: Option<String>,
    height_cm: Option<String>,
    spo2_pct: Option<String>,
    chief_complaint: Option<String>,
    allergies: Option<String>,
    notes: Option<String>,
}

struct VitalsQueueItem {
    visit_id: i64,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    has_allergies: bool,
    chief_complaint: String,
    status_label: &'static str,
    badge_class: &'static str,
    action_label: &'static str,
}

#[derive(Template)]
#[template(path = "vitals/index.html")]
struct VitalsIndexTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    items: Vec<VitalsQueueItem>,
}

#[derive(Template)]
#[template(path = "vitals/form.html")]
struct VitalsFormTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    visit_id: i64,
    patient_id: i64,
    latest_clinical_visit_id: Option<i64>,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    patient_initials: String,
    gender_age_long: String,
    phone: String,
    last_visit_display: String,
    visit_status_label: &'static str,
    has_allergies: bool,
    current_allergies: String,
    systolic_mmhg: String,
    diastolic_mmhg: String,
    heart_rate_bpm: String,
    temperature_c: String,
    respiratory_rate: String,
    weight_kg: String,
    height_cm: String,
    spo2_pct: String,
    chief_complaint: String,
    allergies: String,
    notes: String,
}

fn opt_to_string<T: ToString>(val: Option<T>) -> String {
    val.map(|v| v.to_string()).unwrap_or_default()
}

pub async fn vitals_index(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Assistant, Role::Doctor])?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    let rows = repo::list_vitals_queue(&state.pool, &today_wib()).await?;
    let items = rows
        .into_iter()
        .map(|r| {
            let status = VisitStatus::parse(&r.status).unwrap_or(VisitStatus::Registered);
            VitalsQueueItem {
                visit_id: r.visit_id,
                queue_number: r.queue_number,
                rm_number: r.rm_number,
                patient_name: r.patient_name,
                has_allergies: !r.allergies.trim().is_empty(),
                chief_complaint: r.chief_complaint,
                status_label: status.display_id(),
                badge_class: status.badge_class(),
                action_label: if status == VisitStatus::Registered {
                    "Periksa Vital"
                } else {
                    "Ubah Vital"
                },
            }
        })
        .collect();

    Ok(HtmlTemplate(VitalsIndexTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "vitals"),
        flash_message: None,
        items,
    })
    .into_response())
}

pub async fn vitals_form_page(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Assistant, Role::Doctor])?;
    let detail = repo::get_visit_vitals_detail(&state.pool, VisitId(visit_id))
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;
    let clinic_name = load_clinic_name(&state.pool).await?;

    let has_allergies = !detail.allergies.trim().is_empty();
    let visit_status_label = VisitStatus::parse(&detail.status)
        .unwrap_or(VisitStatus::Registered)
        .display_id();
    let today = today_wib();
    let last_visit_display = detail
        .last_visit_date
        .as_deref()
        .map(format_date_short_id)
        .unwrap_or_else(|| "Kunjungan pertama".to_string());

    Ok(HtmlTemplate(VitalsFormTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "vitals"),
        flash_message: None,
        form_error: None,
        visit_id: detail.visit_id,
        patient_id: detail.patient_id,
        latest_clinical_visit_id: detail.latest_clinical_visit_id,
        queue_number: detail.queue_number,
        rm_number: detail.rm_number,
        patient_initials: patient_initials(&detail.patient_name),
        gender_age_long: format_gender_age_long(&detail.gender, &detail.birth_date, &today),
        phone: detail.phone,
        last_visit_display,
        visit_status_label,
        patient_name: detail.patient_name,
        has_allergies,
        current_allergies: detail.allergies.clone(),
        systolic_mmhg: opt_to_string(detail.systolic_mmhg),
        diastolic_mmhg: opt_to_string(detail.diastolic_mmhg),
        heart_rate_bpm: opt_to_string(detail.heart_rate_bpm),
        temperature_c: opt_to_string(detail.temperature_c),
        respiratory_rate: opt_to_string(detail.respiratory_rate),
        weight_kg: opt_to_string(detail.weight_kg),
        height_cm: opt_to_string(detail.height_cm),
        spo2_pct: opt_to_string(detail.spo2_pct),
        chief_complaint: detail.chief_complaint,
        allergies: detail.allergies,
        notes: detail.notes.unwrap_or_default(),
    })
    .into_response())
}

async fn render_form_error(
    state: &AppState,
    user: &AuthUser,
    visit_id: VisitId,
    form: &VitalsForm,
    status: StatusCode,
    msg: String,
) -> Result<Response, AppError> {
    let detail = repo::get_visit_vitals_detail(&state.pool, visit_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    let allergies = form.allergies.clone().unwrap_or_default();
    let visit_status_label = VisitStatus::parse(&detail.status)
        .unwrap_or(VisitStatus::Registered)
        .display_id();
    let today = today_wib();
    let last_visit_display = detail
        .last_visit_date
        .as_deref()
        .map(format_date_short_id)
        .unwrap_or_else(|| "Kunjungan pertama".to_string());

    Ok((
        status,
        HtmlTemplate(VitalsFormTemplate {
            shell: ShellContext::from_user(clinic_name, user, "vitals"),
            flash_message: None,
            form_error: Some(msg),
            visit_id: detail.visit_id,
            patient_id: detail.patient_id,
            latest_clinical_visit_id: detail.latest_clinical_visit_id,
            queue_number: detail.queue_number,
            rm_number: detail.rm_number,
            patient_initials: patient_initials(&detail.patient_name),
            gender_age_long: format_gender_age_long(&detail.gender, &detail.birth_date, &today),
            phone: detail.phone,
            last_visit_display,
            visit_status_label,
            patient_name: detail.patient_name,
            has_allergies: !detail.allergies.trim().is_empty(),
            current_allergies: detail.allergies,
            systolic_mmhg: form.systolic_mmhg.clone().unwrap_or_default(),
            diastolic_mmhg: form.diastolic_mmhg.clone().unwrap_or_default(),
            heart_rate_bpm: form.heart_rate_bpm.clone().unwrap_or_default(),
            temperature_c: form.temperature_c.clone().unwrap_or_default(),
            respiratory_rate: form.respiratory_rate.clone().unwrap_or_default(),
            weight_kg: form.weight_kg.clone().unwrap_or_default(),
            height_cm: form.height_cm.clone().unwrap_or_default(),
            spo2_pct: form.spo2_pct.clone().unwrap_or_default(),
            chief_complaint: form.chief_complaint.clone().unwrap_or_default(),
            allergies,
            notes: form.notes.clone().unwrap_or_default(),
        }),
    )
        .into_response())
}

fn parse_vitals_form(form: &VitalsForm) -> Result<VitalsInput, AppError> {
    let systolic_mmhg = parse_opt_i64(
        form.systolic_mmhg.as_deref().unwrap_or(""),
        "Tekanan darah sistolik",
        40,
        300,
    )?;
    let diastolic_mmhg = parse_opt_i64(
        form.diastolic_mmhg.as_deref().unwrap_or(""),
        "Tekanan darah diastolik",
        20,
        200,
    )?;
    let heart_rate_bpm = parse_opt_i64(
        form.heart_rate_bpm.as_deref().unwrap_or(""),
        "Nadi",
        20,
        260,
    )?;
    let temperature_c = parse_opt_f64(
        form.temperature_c.as_deref().unwrap_or(""),
        "Suhu tubuh",
        30.0,
        45.0,
    )?;
    let respiratory_rate = parse_opt_i64(
        form.respiratory_rate.as_deref().unwrap_or(""),
        "Respirasi",
        5,
        80,
    )?;
    let weight_kg = parse_opt_f64(
        form.weight_kg.as_deref().unwrap_or(""),
        "Berat badan",
        0.5,
        350.0,
    )?;
    let height_cm = parse_opt_f64(
        form.height_cm.as_deref().unwrap_or(""),
        "Tinggi badan",
        25.0,
        260.0,
    )?;
    let spo2_pct = parse_opt_i64(
        form.spo2_pct.as_deref().unwrap_or(""),
        "Saturasi oksigen (SpO2)",
        50,
        100,
    )?;

    Ok(VitalsInput {
        systolic_mmhg,
        diastolic_mmhg,
        heart_rate_bpm,
        temperature_c,
        respiratory_rate,
        weight_kg,
        height_cm,
        spo2_pct,
        notes: form.notes.clone().unwrap_or_default(),
        chief_complaint: form.chief_complaint.clone().unwrap_or_default(),
        allergies: form.allergies.clone().unwrap_or_default(),
    })
}

pub async fn vitals_submit(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    Form(form): Form<VitalsForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Assistant, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let input = match parse_vitals_form(&form) {
        Ok(parsed) => parsed,
        Err(AppError::Validation(msg)) => {
            return render_form_error(
                &state,
                &user,
                VisitId(visit_id),
                &form,
                StatusCode::BAD_REQUEST,
                msg,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    match repo::save_vitals_and_advance(&state.pool, VisitId(visit_id), &input, user.user_id).await
    {
        Ok(()) => Ok(Redirect::to("/?msg=vitals_saved").into_response()),
        Err(AppError::Validation(msg)) => {
            render_form_error(
                &state,
                &user,
                VisitId(visit_id),
                &form,
                StatusCode::BAD_REQUEST,
                msg,
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_form_error(
                &state,
                &user,
                VisitId(visit_id),
                &form,
                StatusCode::CONFLICT,
                msg,
            )
            .await
        }
        Err(err) => Err(err),
    }
}
