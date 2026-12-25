use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{
    format_date_short_id, format_gender_age, today_wib, PatientId, Role, VisitId, VisitStatus,
};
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
    chief_complaint: Option<String>,
    register_visit: Option<String>,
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
    nik: String,
    full_name: String,
    gender_age: String,
    phone: String,
    address: String,
    allergies: String,
    has_allergies: bool,
    last_visit_display: String,
    today_queue: String,
}

struct VisitHistoryView {
    visit_id: i64,
    visit_date: String,
    queue_number: String,
    status_label: &'static str,
    badge_class: &'static str,
    chief_complaint: String,
    is_paid: bool,
    latest_letter_id: Option<i64>,
    has_clinical_data: bool,
}

#[derive(Template)]
#[template(path = "patients/index.html")]
struct PatientsIndexTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    query: String,
    next_rm_preview: String,
    csrf_token: String,
    patients: Vec<PatientListItem>,
    can_register: bool,
}

#[derive(Template)]
#[template(path = "patients/_rows.html")]
struct PatientsRowsTemplate {
    csrf_token: String,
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
    birth_date_display: String,
    gender: String,
    gender_label: &'static str,
    phone: String,
    address: String,
    nik: String,
    blood_type: String,
    allergies: String,
    has_allergies: bool,
    can_edit: bool,
    can_view_emr_history: bool,
    is_newly_created: bool,
    visits: Vec<VisitHistoryView>,
}

fn to_patient_items(rows: Vec<repo::PatientListRow>, today: &str) -> Vec<PatientListItem> {
    rows.into_iter()
        .map(|r| {
            let gender_age = format_gender_age(&r.gender, &r.birth_date, today);
            let allergies = r.allergies.trim().to_string();
            let has_allergies = !allergies.is_empty();
            let last_visit_display = match (
                r.last_visit_date.as_deref(),
                r.today_queue_number.as_deref(),
            ) {
                (Some(d), Some(q)) => format!("{} ({q})", format_date_short_id(d)),
                (Some(d), None) => format_date_short_id(d),
                (None, Some(q)) => format!("Hari ini ({q})"),
                (None, None) => "Belum pernah".to_string(),
            };
            PatientListItem {
                id: r.id,
                rm_number: r.rm_number,
                nik: r.nik.unwrap_or_default(),
                full_name: r.full_name,
                gender_age,
                phone: r.phone,
                address: r.address,
                allergies,
                has_allergies,
                last_visit_display,
                today_queue: r.today_queue_number.unwrap_or_default(),
            }
        })
        .collect()
}

pub async fn patients_index(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SearchQuery>,
) -> Result<Response, AppError> {
    let clinic_name = load_clinic_name(&state.pool).await?;
    let today = today_wib();
    let q = query.q.unwrap_or_default();
    let rows = repo::search_patients_with_visit_meta(&state.pool, &q, &today, 50).await?;
    let next_rm_preview = repo::get_next_rm_preview(&state.pool).await?;
    Ok(HtmlTemplate(PatientsIndexTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "patients"),
        flash_message: None,
        query: q,
        next_rm_preview,
        csrf_token: user.csrf_token.clone(),
        patients: to_patient_items(rows, &today),
        can_register: user.role.can_register_patient(),
    })
    .into_response())
}

pub async fn patients_search(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SearchQuery>,
) -> Result<Response, AppError> {
    let today = today_wib();
    let q = query.q.unwrap_or_default();
    let rows = repo::search_patients_with_visit_meta(&state.pool, &q, &today, 50).await?;
    Ok(HtmlTemplate(PatientsRowsTemplate {
        csrf_token: user.csrf_token.clone(),
        patients: to_patient_items(rows, &today),
        can_register: user.role.can_register_patient(),
    })
    .into_response())
}

pub async fn patient_new_page(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Doctor,
            Role::Assistant,
            Role::Receptionist,
        ],
    )?;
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
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Doctor,
            Role::Assistant,
            Role::Receptionist,
        ],
    )?;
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
    let should_register_visit = form.register_visit.as_deref() == Some("1");
    let chief_complaint = form.chief_complaint.unwrap_or_default().trim().to_string();
    let patient_input = repo::PatientInput {
        nik: nik_opt,
        full_name: &full_name,
        birth_date: &birth_date,
        gender,
        phone: &phone,
        address: &address,
        allergies: &allergies,
        blood_type: &blood_type,
    };

    if should_register_visit {
        match repo::create_patient_and_visit(
            &state.pool,
            patient_input,
            &today_wib(),
            &chief_complaint,
            user.user_id,
        )
        .await
        {
            Ok(_) => return Ok(Redirect::to("/?msg=registered").into_response()),
            Err(AppError::Conflict(msg)) => {
                let clinic_name = load_clinic_name(&state.pool).await?;
                return Ok((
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
                    .into_response());
            }
            Err(err) => return Err(err),
        }
    }

    let created = repo::create_patient(&state.pool, patient_input, user.user_id).await;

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
    let mut visits = Vec::with_capacity(visit_rows.len());
    for v in visit_rows {
        let st = VisitStatus::parse(&v.status)
            .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
        visits.push(VisitHistoryView {
            visit_id: v.visit_id,
            visit_date: format_date_short_id(&v.visit_date),
            queue_number: v.queue_number,
            status_label: st.display_id(),
            badge_class: st.badge_class(),
            chief_complaint: v.chief_complaint,
            is_paid: st == VisitStatus::Paid,
            latest_letter_id: v.latest_letter_id,
            has_clinical_data: v.has_clinical_data > 0,
        });
    }

    let has_allergies = !patient.allergies.trim().is_empty();
    let birth_date_display = format_date_short_id(&patient.birth_date);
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
            birth_date_display,
            gender: patient.gender,
            gender_label,
            phone: patient.phone,
            address: patient.address,
            nik: patient.nik.unwrap_or_default(),
            blood_type: patient.blood_type,
            allergies: patient.allergies,
            has_allergies,
            can_edit: user.role.can_register_patient(),
            can_view_emr_history: user.role.can_view_emr_history(),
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
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Doctor,
            Role::Assistant,
            Role::Receptionist,
        ],
    )?;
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
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Doctor,
            Role::Assistant,
            Role::Receptionist,
        ],
    )?;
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
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Doctor,
            Role::Assistant,
            Role::Receptionist,
        ],
    )?;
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
