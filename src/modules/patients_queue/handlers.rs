use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{
    calculate_age_years, format_date_short_id, format_gender_age, today_wib, PatientId, Role,
    VisitId, VisitStatus,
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
    msg: Option<String>,
}

#[derive(Deserialize)]
pub struct PatientForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    full_name: String,
    birth_date: Option<String>,
    age_years: Option<String>,
    gender: String,
    phone: Option<String>,
    address: Option<String>,
    nik: Option<String>,
    blood_type: Option<String>,
    allergies: Option<String>,
    chief_complaint: Option<String>,
    register_visit: Option<String>,
    confirm_duplicate: Option<String>,
}

#[derive(Deserialize)]
pub struct MergePatientForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    target_rm_number: String,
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

#[derive(Deserialize)]
pub struct DeleteVisitForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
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

struct DuplicateCandidateView {
    patient_id: i64,
    rm_number: String,
    full_name: String,
    age_display: String,
    phone: String,
    match_reason: String,
}

#[derive(Template)]
#[template(path = "patients/new.html")]
struct PatientNewTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    full_name: String,
    age_years: String,
    gender: String,
    phone: String,
    address: String,
    nik: String,
    blood_type: String,
    allergies: String,
    chief_complaint: String,
    duplicate_candidates: Vec<DuplicateCandidateView>,
    confirm_duplicate: bool,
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
    age_years: String,
    age_display: String,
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
    can_merge: bool,
    merge_error: Option<String>,
    is_newly_created: bool,
    visits: Vec<VisitHistoryView>,
}

struct DetailRenderOptions {
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    merge_error: Option<String>,
    is_newly_created: bool,
}

fn resolve_birth_date_from_form(
    age_years: Option<&str>,
    birth_date: Option<&str>,
    today: &str,
) -> Result<String, AppError> {
    let age_raw = age_years.map(str::trim).unwrap_or("");
    if !age_raw.is_empty() {
        return repo::parse_age_years_to_birth_date(age_raw, today);
    }
    let bd_raw = birth_date.map(str::trim).unwrap_or("");
    if !bd_raw.is_empty() {
        repo::validate_birth_date(bd_raw, today)?;
        return Ok(bd_raw.to_string());
    }
    Err(AppError::Validation(
        "Umur pasien (tahun) wajib diisi (0 sampai 150).".to_string(),
    ))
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
        age_years: String::new(),
        gender: "L".to_string(),
        phone: String::new(),
        address: String::new(),
        nik: String::new(),
        blood_type: String::new(),
        allergies: String::new(),
        chief_complaint: String::new(),
        duplicate_candidates: Vec::new(),
        confirm_duplicate: false,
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

    let today = today_wib();
    let full_name = form.full_name.trim().to_string();
    let age_years_raw = form.age_years.as_deref().unwrap_or("").trim().to_string();
    let gender_raw = form.gender.trim().to_string();
    let phone = form.phone.unwrap_or_default().trim().to_string();
    let address = form.address.unwrap_or_default().trim().to_string();
    let nik_clean = form.nik.unwrap_or_default().trim().to_string();
    let blood_type = form.blood_type.unwrap_or_default().trim().to_string();
    let allergies = form.allergies.unwrap_or_default().trim().to_string();
    let chief_complaint = form.chief_complaint.unwrap_or_default().trim().to_string();

    if full_name.is_empty() {
        let clinic_name = load_clinic_name(&state.pool).await?;
        return Ok((
            StatusCode::BAD_REQUEST,
            HtmlTemplate(PatientNewTemplate {
                shell: ShellContext::from_user(clinic_name, &user, "patients"),
                flash_message: None,
                form_error: Some("Nama lengkap pasien wajib diisi.".to_string()),
                full_name,
                age_years: age_years_raw,
                gender: gender_raw,
                phone,
                address,
                nik: nik_clean,
                blood_type,
                allergies,
                chief_complaint,
                duplicate_candidates: Vec::new(),
                confirm_duplicate: false,
            }),
        )
            .into_response());
    }

    let birth_date = match resolve_birth_date_from_form(
        form.age_years.as_deref(),
        form.birth_date.as_deref(),
        &today,
    ) {
        Ok(bd) => bd,
        Err(AppError::Validation(msg)) => {
            let clinic_name = load_clinic_name(&state.pool).await?;
            return Ok((
                StatusCode::BAD_REQUEST,
                HtmlTemplate(PatientNewTemplate {
                    shell: ShellContext::from_user(clinic_name, &user, "patients"),
                    flash_message: None,
                    form_error: Some(msg),
                    full_name,
                    age_years: age_years_raw,
                    gender: gender_raw,
                    phone,
                    address,
                    nik: nik_clean,
                    blood_type,
                    allergies,
                    chief_complaint,
                    duplicate_candidates: Vec::new(),
                    confirm_duplicate: false,
                }),
            )
                .into_response());
        }
        Err(err) => return Err(err),
    };

    let gender = match repo::validate_gender(&gender_raw) {
        Ok(g) => g,
        Err(AppError::Validation(msg)) => {
            let clinic_name = load_clinic_name(&state.pool).await?;
            return Ok((
                StatusCode::BAD_REQUEST,
                HtmlTemplate(PatientNewTemplate {
                    shell: ShellContext::from_user(clinic_name, &user, "patients"),
                    flash_message: None,
                    form_error: Some(msg),
                    full_name,
                    age_years: age_years_raw,
                    gender: gender_raw,
                    phone,
                    address,
                    nik: nik_clean,
                    blood_type,
                    allergies,
                    chief_complaint,
                    duplicate_candidates: Vec::new(),
                    confirm_duplicate: false,
                }),
            )
                .into_response());
        }
        Err(err) => return Err(err),
    };

    let age_years_display = if !age_years_raw.is_empty() {
        age_years_raw
    } else {
        calculate_age_years(&birth_date, &today)
            .map(|a| a.to_string())
            .unwrap_or_default()
    };

    if form.confirm_duplicate.as_deref() != Some("1") {
        let candidates =
            repo::find_possible_duplicate_patients(&state.pool, &full_name, &birth_date, &phone)
                .await?;
        if !candidates.is_empty() {
            let clinic_name = load_clinic_name(&state.pool).await?;
            let duplicate_candidates = candidates
                .into_iter()
                .map(|c| {
                    let age_display = calculate_age_years(&c.birth_date, &today)
                        .map(|a| format!("{a} thn"))
                        .unwrap_or_else(|| "-".to_string());
                    DuplicateCandidateView {
                        patient_id: c.patient_id,
                        rm_number: c.rm_number,
                        full_name: c.full_name,
                        age_display,
                        phone: c.phone,
                        match_reason: c.match_reason,
                    }
                })
                .collect();
            return Ok((
                StatusCode::OK,
                HtmlTemplate(PatientNewTemplate {
                    shell: ShellContext::from_user(clinic_name, &user, "patients"),
                    flash_message: None,
                    form_error: None,
                    full_name,
                    age_years: age_years_display,
                    gender: gender.to_string(),
                    phone,
                    address,
                    nik: nik_clean,
                    blood_type,
                    allergies,
                    chief_complaint,
                    duplicate_candidates,
                    confirm_duplicate: true,
                }),
            )
                .into_response());
        }
    }

    let nik_opt = if nik_clean.is_empty() {
        None
    } else {
        Some(nik_clean.as_str())
    };
    let should_register_visit = form.register_visit.as_deref() == Some("1");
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
            &today,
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
                        age_years: age_years_display,
                        gender: gender.to_string(),
                        phone,
                        address,
                        nik: nik_clean,
                        blood_type,
                        allergies,
                        chief_complaint,
                        duplicate_candidates: Vec::new(),
                        confirm_duplicate: false,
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
                    age_years: age_years_display,
                    gender: gender.to_string(),
                    phone,
                    address,
                    nik: nik_clean,
                    blood_type,
                    allergies,
                    chief_complaint,
                    duplicate_candidates: Vec::new(),
                    confirm_duplicate: false,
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
    opts: DetailRenderOptions,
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
    let today = today_wib();
    let computed_age = calculate_age_years(&patient.birth_date, &today);
    let age_years = computed_age.map(|a| a.to_string()).unwrap_or_default();
    let age_display = computed_age
        .map(|a| format!("{a} thn"))
        .unwrap_or_else(|| "-".to_string());
    let gender_label = if patient.gender == "P" {
        "Perempuan"
    } else {
        "Laki-laki"
    };
    let can_merge = match user.role {
        Role::Admin => true,
        Role::Receptionist | Role::Assistant | Role::Doctor => false,
    };

    Ok((
        opts.status,
        HtmlTemplate(PatientDetailTemplate {
            shell: ShellContext::from_user(clinic_name, user, "patients"),
            flash_message: opts.flash_message,
            form_error: opts.form_error,
            patient_id: patient.id,
            rm_number: patient.rm_number,
            full_name: patient.full_name,
            age_years,
            age_display,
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
            can_merge,
            merge_error: opts.merge_error,
            is_newly_created: opts.is_newly_created,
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
    } else if query.msg.as_deref() == Some("merged") {
        Some(FlashMessage {
            kind: "success",
            text: "Data pasien duplikat berhasil digabungkan secara utuh ke Nomor RM ini."
                .to_string(),
        })
    } else {
        None
    };
    render_detail(
        &state,
        &user,
        PatientId(id),
        DetailRenderOptions {
            status: StatusCode::OK,
            flash_message: flash,
            form_error: None,
            merge_error: None,
            is_newly_created: is_new,
        },
    )
    .await
}

pub async fn patient_merge(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<MergePatientForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    match repo::merge_patients_atomic(
        &state.pool,
        PatientId(id),
        &form.target_rm_number,
        user.user_id,
    )
    .await
    {
        Ok(res) => Ok(
            Redirect::to(&format!("/patients/{}?msg=merged", res.target_patient_id))
                .into_response(),
        ),
        Err(AppError::Validation(msg)) => {
            render_detail(
                &state,
                &user,
                PatientId(id),
                DetailRenderOptions {
                    status: StatusCode::BAD_REQUEST,
                    flash_message: None,
                    form_error: None,
                    merge_error: Some(msg),
                    is_newly_created: false,
                },
            )
            .await
        }
        Err(AppError::NotFound(msg)) => {
            render_detail(
                &state,
                &user,
                PatientId(id),
                DetailRenderOptions {
                    status: StatusCode::NOT_FOUND,
                    flash_message: None,
                    form_error: None,
                    merge_error: Some(msg),
                    is_newly_created: false,
                },
            )
            .await
        }
        Err(err) => Err(err),
    }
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

    let existing = repo::get_patient(&state.pool, PatientId(id))
        .await?
        .ok_or_else(|| AppError::NotFound("Data pasien tidak ditemukan.".to_string()))?;

    let today = today_wib();
    let full_name = form.full_name.trim().to_string();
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
            DetailRenderOptions {
                status: StatusCode::BAD_REQUEST,
                flash_message: None,
                form_error: Some("Nama lengkap pasien wajib diisi.".to_string()),
                merge_error: None,
                is_newly_created: false,
            },
        )
        .await;
    }
    let computed_birth_date = match resolve_birth_date_from_form(
        form.age_years.as_deref(),
        form.birth_date.as_deref(),
        &today,
    ) {
        Ok(bd) => bd,
        Err(AppError::Validation(msg)) => {
            return render_detail(
                &state,
                &user,
                PatientId(id),
                DetailRenderOptions {
                    status: StatusCode::BAD_REQUEST,
                    flash_message: None,
                    form_error: Some(msg),
                    merge_error: None,
                    is_newly_created: false,
                },
            )
            .await;
        }
        Err(err) => return Err(err),
    };
    let age_raw = form.age_years.as_deref().map(str::trim).unwrap_or("");
    let birth_date = if !age_raw.is_empty()
        && age_raw.parse::<i64>().ok().is_some_and(|submitted| {
            calculate_age_years(&existing.birth_date, &today) == Some(submitted)
        }) {
        existing.birth_date
    } else {
        computed_birth_date
    };
    let gender = match repo::validate_gender(&gender_raw) {
        Ok(g) => g,
        Err(AppError::Validation(msg)) => {
            return render_detail(
                &state,
                &user,
                PatientId(id),
                DetailRenderOptions {
                    status: StatusCode::BAD_REQUEST,
                    flash_message: None,
                    form_error: Some(msg),
                    merge_error: None,
                    is_newly_created: false,
                },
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
                DetailRenderOptions {
                    status: StatusCode::CONFLICT,
                    flash_message: None,
                    form_error: Some(msg),
                    merge_error: None,
                    is_newly_created: false,
                },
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

pub async fn visit_delete(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<DeleteVisitForm>,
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

    repo::delete_cancelled_visit(&state.pool, VisitId(id), user.user_id).await?;
    Ok(Redirect::to("/?msg=deleted").into_response())
}
