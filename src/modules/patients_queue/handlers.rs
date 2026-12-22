use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{today_wib, PatientId, Role, VisitId, VisitStatus};
use crate::error::AppError;
use crate::modules::patients_queue::repo;
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

#[derive(Deserialize)]
pub struct SearchQuery {
    q: Option<String>,
}

#[derive(Deserialize)]
pub struct DetailQuery {
    baru: Option<String>,
    ok: Option<String>,
}

#[derive(Deserialize)]
pub struct PatientForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    full_name: String,
    birth_date: String,
    gender: String,
    phone: Option<String>,
    address: Option<String>,
    nik: Option<String>,
    blood_type: Option<String>,
    allergies: Option<String>,
}

#[derive(Deserialize)]
pub struct RegisterVisitForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    patient_id: i64,
    chief_complaint: Option<String>,
}

#[derive(Deserialize)]
pub struct CancelVisitForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    reason: String,
}

struct PatientListItem {
    id: i64,
    rm_number: String,
    full_name: String,
    birth_date: String,
    gender_label: &'static str,
    phone: String,
    has_allergies: bool,
}

struct VisitHistoryView {
    visit_date: String,
    queue_number: String,
    status_label: &'static str,
    badge_class: &'static str,
    chief_complaint: String,
}

#[derive(Template)]
#[template(path = "patients/index.html")]
struct PatientsIndexTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    query: String,
    patients: Vec<PatientListItem>,
    can_register: bool,
}

#[derive(Template)]
#[template(path = "patients/_rows.html")]
struct PatientsRowsTemplate {
    patients: Vec<PatientListItem>,
    can_register: bool,
}

#[derive(Template)]
#[template(path = "patients/new.html")]
struct PatientNewTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    full_name: String,
    birth_date: String,
    gender: String,
    phone: String,
    address: String,
    nik: String,
    blood_type: String,
    allergies: String,
}

#[derive(Template)]
#[template(path = "patients/detail.html")]
struct PatientDetailTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    patient_id: i64,
    rm_number: String,
    full_name: String,
    birth_date: String,
    gender: String,
    gender_label: &'static str,
    phone: String,
    address: String,
    nik: String,
    blood_type: String,
    allergies: String,
    has_allergies: bool,
    can_edit: bool,
    is_newly_created: bool,
    visits: Vec<VisitHistoryView>,
}

fn to_patient_items(rows: Vec<repo::PatientRow>) -> Vec<PatientListItem> {
    rows.into_iter()
        .map(|r| PatientListItem {
            id: r.id,
            rm_number: r.rm_number,
            full_name: r.full_name,
            birth_date: r.birth_date,
            gender_label: if r.gender == "P" {
                "Perempuan"
            } else {
                "Laki-laki"
            },
            phone: r.phone,
            has_allergies: !r.allergies.trim().is_empty(),
        })
        .collect()
}

pub async fn patients_index(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SearchQuery>,
) -> Result<Response, AppError> {
    let clinic_name = load_clinic_name(&state.pool).await?;
    let q = query.q.unwrap_or_default();
    let rows = repo::search_patients(&state.pool, &q, 50).await?;
    Ok(HtmlTemplate(PatientsIndexTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "patients"),
        flash_message: None,
        query: q,
        patients: to_patient_items(rows),
        can_register: user.role.can_register_patient(),
    })
    .into_response())
}

pub async fn patients_search(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SearchQuery>,
) -> Result<Response, AppError> {
    let q = query.q.unwrap_or_default();
    let rows = repo::search_patients(&state.pool, &q, 50).await?;
    Ok(HtmlTemplate(PatientsRowsTemplate {
        patients: to_patient_items(rows),
        can_register: user.role.can_register_patient(),
    })
    .into_response())
}

pub async fn patient_new_page(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Receptionist, Role::Assistant])?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    Ok(HtmlTemplate(PatientNewTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "patients"),
        flash_message: None,
        form_error: None,
        full_name: String::new(),
        birth_date: String::new(),
        gender: "L".to_string(),
        phone: String::new(),
        address: String::new(),
        nik: String::new(),
        blood_type: String::new(),
        allergies: String::new(),
    })
    .into_response())
}

pub async fn patient_create(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<PatientForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Receptionist, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let full_name = form.full_name.trim().to_string();
    let birth_date = form.birth_date.trim().to_string();
    let gender_raw = form.gender.trim().to_string();
    let phone = form.phone.unwrap_or_default().trim().to_string();
    let address = form.address.unwrap_or_default().trim().to_string();
    let nik_clean = form.nik.unwrap_or_default().trim().to_string();
    let blood_type = form.blood_type.unwrap_or_default().trim().to_string();
    let allergies = form.allergies.unwrap_or_default().trim().to_string();

    let validation_err = if full_name.is_empty() {
        Some("Nama lengkap pasien wajib diisi.".to_string())
    } else if let Err(AppError::Validation(msg)) =
        repo::validate_birth_date(&birth_date, &today_wib())
    {
        Some(msg)
    } else if let Err(AppError::Validation(msg)) = repo::validate_gender(&gender_raw) {
        Some(msg)
    } else {
        None
    };

    if let Some(msg) = validation_err {
        let clinic_name = load_clinic_name(&state.pool).await?;
        return Ok((
            StatusCode::BAD_REQUEST,
            HtmlTemplate(PatientNewTemplate {
                shell: ShellContext::from_user(clinic_name, &user, "patients"),
                flash_message: None,
                form_error: Some(msg),
                full_name,
                birth_date,
                gender: gender_raw,
                phone,
                address,
                nik: nik_clean,
                blood_type,
                allergies,
            }),
        )
            .into_response());
    }

    let gender = repo::validate_gender(&gender_raw)?;
    let nik_opt = if nik_clean.is_empty() {
        None
    } else {
        Some(nik_clean.as_str())
    };

    let created = repo::create_patient(
        &state.pool,
        repo::PatientInput {
            nik: nik_opt,
            full_name: &full_name,
            birth_date: &birth_date,
            gender,
            phone: &phone,
            address: &address,
            allergies: &allergies,
            blood_type: &blood_type,
        },
        user.user_id,
    )
    .await;

    match created {
        Ok((patient_id, _)) => {
            Ok(Redirect::to(&format!("/patients/{}?baru=1", patient_id.0)).into_response())
        }
        Err(AppError::Conflict(msg)) => {
            let clinic_name = load_clinic_name(&state.pool).await?;
            Ok((
                StatusCode::CONFLICT,
                HtmlTemplate(PatientNewTemplate {
                    shell: ShellContext::from_user(clinic_name, &user, "patients"),
                    flash_message: None,
                    form_error: Some(msg),
                    full_name,
                    birth_date,
                    gender: gender.to_string(),
                    phone,
                    address,
                    nik: nik_clean,
                    blood_type,
                    allergies,
                }),
            )
                .into_response())
        }
        Err(err) => Err(err),
    }
}

async fn render_detail(
    state: &AppState,
    user: &AuthUser,
    patient_id: PatientId,
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    is_newly_created: bool,
) -> Result<Response, AppError> {
    let patient = repo::get_patient(&state.pool, patient_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data pasien tidak ditemukan.".to_string()))?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    let visit_rows = repo::list_patient_visits(&state.pool, patient_id).await?;
    let visits = visit_rows
        .into_iter()
        .map(|v| {
            let st = VisitStatus::parse(&v.status).unwrap_or(VisitStatus::Registered);
            VisitHistoryView {
                visit_date: v.visit_date,
                queue_number: v.queue_number,
                status_label: st.display_id(),
                badge_class: st.badge_class(),
                chief_complaint: v.chief_complaint,
            }
        })
        .collect();

    let has_allergies = !patient.allergies.trim().is_empty();
    let gender_label = if patient.gender == "P" {
        "Perempuan"
    } else {
        "Laki-laki"
    };

    Ok((
        status,
        HtmlTemplate(PatientDetailTemplate {
            shell: ShellContext::from_user(clinic_name, user, "patients"),
            flash_message,
            form_error,
            patient_id: patient.id,
            rm_number: patient.rm_number,
            full_name: patient.full_name,
            birth_date: patient.birth_date,
            gender: patient.gender,
            gender_label,
            phone: patient.phone,
            address: patient.address,
            nik: patient.nik.unwrap_or_default(),
            blood_type: patient.blood_type,
            allergies: patient.allergies,
            has_allergies,
            can_edit: user.role.can_register_patient(),
            is_newly_created,
            visits,
        }),
    )
        .into_response())
}

pub async fn patient_detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Query(query): Query<DetailQuery>,
) -> Result<Response, AppError> {
    let is_new = query.baru.as_deref() == Some("1");
    let flash = if is_new {
        Some(FlashMessage {
            kind: "success",
            text: "Pasien baru berhasil disimpan. Anda dapat langsung mendaftarkan ke antrean hari ini.".to_string(),
        })
    } else if query.ok.as_deref() == Some("1") {
        Some(FlashMessage {
            kind: "success",
            text: "Biodata pasien berhasil diperbarui.".to_string(),
        })
    } else {
        None
    };
    render_detail(
        &state,
        &user,
        PatientId(id),
        StatusCode::OK,
        flash,
        None,
        is_new,
    )
    .await
}

pub async fn patient_edit(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<PatientForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Receptionist, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let full_name = form.full_name.trim().to_string();
    let birth_date = form.birth_date.trim().to_string();
    let gender_raw = form.gender.trim().to_string();
    let phone = form.phone.unwrap_or_default().trim().to_string();
    let address = form.address.unwrap_or_default().trim().to_string();
    let nik_clean = form.nik.unwrap_or_default().trim().to_string();
    let blood_type = form.blood_type.unwrap_or_default().trim().to_string();
    let allergies = form.allergies.unwrap_or_default().trim().to_string();

    if full_name.is_empty() {
        return render_detail(
            &state,
            &user,
            PatientId(id),
            StatusCode::BAD_REQUEST,
            None,
            Some("Nama lengkap pasien wajib diisi.".to_string()),
            false,
        )
        .await;
    }
    if let Err(AppError::Validation(msg)) = repo::validate_birth_date(&birth_date, &today_wib()) {
        return render_detail(
            &state,
            &user,
            PatientId(id),
            StatusCode::BAD_REQUEST,
            None,
            Some(msg),
            false,
        )
        .await;
    }
    let gender = match repo::validate_gender(&gender_raw) {
        Ok(g) => g,
        Err(AppError::Validation(msg)) => {
            return render_detail(
                &state,
                &user,
                PatientId(id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                false,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    let nik_opt = if nik_clean.is_empty() {
        None
    } else {
        Some(nik_clean.as_str())
    };
    let updated = repo::update_patient(
        &state.pool,
        PatientId(id),
        repo::PatientInput {
            nik: nik_opt,
            full_name: &full_name,
            birth_date: &birth_date,
            gender,
            phone: &phone,
            address: &address,
            allergies: &allergies,
            blood_type: &blood_type,
        },
        user.user_id,
    )
    .await;

    match updated {
        Ok(()) => Ok(Redirect::to(&format!("/patients/{id}?ok=1")).into_response()),
        Err(AppError::Conflict(msg)) => {
            render_detail(
                &state,
                &user,
                PatientId(id),
                StatusCode::CONFLICT,
                None,
                Some(msg),
                false,
            )
            .await
        }
        Err(err) => Err(err),
    }
}

pub async fn visit_register(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<RegisterVisitForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Receptionist, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let complaint = form.chief_complaint.unwrap_or_default().trim().to_string();
    repo::create_visit(
        &state.pool,
        PatientId(form.patient_id),
        &today_wib(),
        &complaint,
        user.user_id,
    )
    .await?;

    Ok(Redirect::to("/?msg=registered").into_response())
}

pub async fn visit_cancel(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<CancelVisitForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Receptionist, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let reason = form.reason.trim();
    if reason.is_empty() {
        return Err(AppError::Validation(
            "Alasan pembatalan kunjungan wajib diisi.".to_string(),
        ));
    }

    repo::cancel_visit(&state.pool, VisitId(id), reason, user.user_id).await?;
    Ok(Redirect::to("/?msg=cancelled").into_response())
}
