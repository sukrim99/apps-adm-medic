use askama::Template;
use axum::extract::{Path, RawForm, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};

use crate::domain::{format_rupiah, today_wib, PatientId, Role, VisitId, VisitStatus};
use crate::error::AppError;
use crate::modules::emr_rx::repo::{
    self, parse_rx_rows, parse_tariff_ids, EmrSaveInput, EmrVisitDetailRow,
};
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, parse_form_pairs, AppState, FlashMessage, ShellContext};

struct EmrQueueItem {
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
#[template(path = "emr/index.html")]
struct EmrIndexTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    items: Vec<EmrQueueItem>,
}

struct VitalsSnapshotView {
    bp: String,
    heart_rate: String,
    temperature: String,
    resp_rate: String,
    spo2: String,
    weight_height: String,
    notes: String,
}

struct TariffOptionView {
    id: i64,
    name: String,
    price_label: String,
    selected: bool,
}

struct MedicineOptionView {
    id: i64,
    name: String,
    unit: String,
    active_stock: i64,
    price_label: String,
}

struct ExistingRxItemView {
    medicine_id: i64,
    qty: i64,
    dosage_instruction: String,
}

struct PriorVisitView {
    visit_date: String,
    assessment: String,
    plan: String,
    revision_no: i64,
}

#[derive(Template)]
#[template(path = "emr/detail.html")]
struct EmrDetailTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    visit_id: i64,
    queue_number: String,
    visit_date: String,
    rm_number: String,
    patient_name: String,
    birth_date: String,
    gender_label: &'static str,
    has_allergies: bool,
    allergies: String,
    chief_complaint: String,
    vitals_summary: Option<VitalsSnapshotView>,
    revision_count: i64,
    subjective: String,
    objective: String,
    assessment: String,
    icd10_code: String,
    plan: String,
    tariffs: Vec<TariffOptionView>,
    medicines: Vec<MedicineOptionView>,
    rx_items: Vec<ExistingRxItemView>,
    history: Vec<PriorVisitView>,
}

#[derive(Template)]
#[template(path = "partials/rx_row.html")]
struct RxRowTemplate {
    medicines: Vec<MedicineOptionView>,
}

struct DraftFormValues {
    subjective: String,
    objective: String,
    assessment: String,
    icd10_code: String,
    plan: String,
    selected_tariffs: Vec<i64>,
    rx_items: Vec<ExistingRxItemView>,
}

fn first_value(pairs: &[(String, String)], key: &str) -> String {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

fn first_opt_value<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn all_values(pairs: &[(String, String)], key: &str) -> Vec<String> {
    pairs
        .iter()
        .filter(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .collect()
}

fn build_vitals_snapshot(detail: &EmrVisitDetailRow) -> Option<VitalsSnapshotView> {
    if detail.has_vitals == 0 {
        return None;
    }
    let bp = match (detail.systolic_mmhg, detail.diastolic_mmhg) {
        (Some(sys), Some(dia)) => format!("{sys}/{dia} mmHg"),
        (Some(sys), None) => format!("{sys} mmHg"),
        (None, Some(dia)) => format!("{dia} mmHg"),
        (None, None) => "-".to_string(),
    };
    let heart_rate = detail
        .heart_rate_bpm
        .map(|v| format!("{v} x/menit"))
        .unwrap_or_else(|| "-".to_string());
    let temperature = detail
        .temperature_c
        .map(|v| format!("{v:.1} °C"))
        .unwrap_or_else(|| "-".to_string());
    let resp_rate = detail
        .respiratory_rate
        .map(|v| format!("{v} x/menit"))
        .unwrap_or_else(|| "-".to_string());
    let spo2 = detail
        .spo2_pct
        .map(|v| format!("{v}%"))
        .unwrap_or_else(|| "-".to_string());
    let weight_height = match (detail.weight_kg, detail.height_cm) {
        (Some(w), Some(h)) => format!("{w:.1} kg / {h:.1} cm"),
        (Some(w), None) => format!("{w:.1} kg"),
        (None, Some(h)) => format!("{h:.1} cm"),
        (None, None) => "-".to_string(),
    };
    Some(VitalsSnapshotView {
        bp,
        heart_rate,
        temperature,
        resp_rate,
        spo2,
        weight_height,
        notes: detail.vitals_notes.clone().unwrap_or_default(),
    })
}

async fn load_medicine_views(state: &AppState) -> Result<Vec<MedicineOptionView>, AppError> {
    let rows = repo::list_medicine_options(&state.pool, &today_wib()).await?;
    Ok(rows
        .into_iter()
        .map(|m| MedicineOptionView {
            id: m.id,
            name: m.name,
            unit: m.unit,
            active_stock: m.active_stock,
            price_label: format_rupiah(m.sell_price),
        })
        .collect())
}

fn action_label_for_status(status: VisitStatus) -> &'static str {
    match status {
        VisitStatus::Registered | VisitStatus::VitalsDone => "Periksa",
        VisitStatus::Examined => "Ubah SOAP / Resep",
        VisitStatus::Dispensed | VisitStatus::Paid | VisitStatus::Cancelled => "Lihat",
    }
}

fn build_draft_rx_preview(
    med_ids: &[String],
    qtys: &[String],
    dosages: &[String],
) -> Vec<ExistingRxItemView> {
    let row_count = med_ids.len().max(qtys.len()).max(dosages.len());
    let mut items = Vec::new();
    for idx in 0..row_count {
        let med_raw = med_ids.get(idx).map(String::as_str).unwrap_or("").trim();
        let qty_raw = qtys.get(idx).map(String::as_str).unwrap_or("").trim();
        let dosage_raw = dosages.get(idx).map(String::as_str).unwrap_or("").trim();
        if med_raw.is_empty() && qty_raw.is_empty() && dosage_raw.is_empty() {
            continue;
        }
        items.push(ExistingRxItemView {
            medicine_id: med_raw.parse::<i64>().unwrap_or(0),
            qty: qty_raw.parse::<i64>().unwrap_or(0),
            dosage_instruction: dosage_raw.to_string(),
        });
    }
    items
}

async fn render_detail_response(
    state: &AppState,
    user: &AuthUser,
    visit_id: VisitId,
    draft: Option<DraftFormValues>,
    form_error: Option<String>,
    status_code: StatusCode,
) -> Result<Response, AppError> {
    let detail = repo::get_emr_visit_detail(&state.pool, visit_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    let revision_count = repo::count_soap_revisions(&state.pool, visit_id).await?;
    let tariff_rows = repo::list_active_tariffs(&state.pool).await?;
    let medicines = load_medicine_views(state).await?;
    let history_rows =
        repo::list_prior_visits(&state.pool, PatientId(detail.patient_id), visit_id).await?;

    let (subjective, objective, assessment, icd10_code, plan, selected_tariffs, rx_items) =
        match draft {
            Some(d) => (
                d.subjective,
                d.objective,
                d.assessment,
                d.icd10_code,
                d.plan,
                d.selected_tariffs,
                d.rx_items,
            ),
            None => {
                let latest = repo::get_latest_soap(&state.pool, visit_id).await?;
                let selected = repo::list_selected_tariff_ids(&state.pool, visit_id).await?;
                let rx_rows = repo::list_existing_rx_items(&state.pool, visit_id).await?;
                let rx = rx_rows
                    .into_iter()
                    .map(|r| ExistingRxItemView {
                        medicine_id: r.medicine_id,
                        qty: r.qty,
                        dosage_instruction: r.dosage_instruction,
                    })
                    .collect();
                match latest {
                    Some(soap) => (
                        soap.subjective,
                        soap.objective,
                        soap.assessment,
                        soap.icd10_code,
                        soap.plan,
                        selected,
                        rx,
                    ),
                    None => (
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        selected,
                        rx,
                    ),
                }
            }
        };

    let tariffs = tariff_rows
        .into_iter()
        .map(|t| TariffOptionView {
            id: t.id,
            name: t.name,
            price_label: format_rupiah(t.price),
            selected: selected_tariffs.contains(&t.id),
        })
        .collect();

    let history = history_rows
        .into_iter()
        .map(|h| PriorVisitView {
            visit_date: h.visit_date,
            assessment: h.assessment,
            plan: h.plan,
            revision_no: h.revision_no,
        })
        .collect();

    let gender_label = if detail.gender == "P" {
        "Perempuan"
    } else {
        "Laki-laki"
    };
    let has_allergies = !detail.allergies.trim().is_empty();
    let vitals_summary = build_vitals_snapshot(&detail);

    Ok((
        status_code,
        HtmlTemplate(EmrDetailTemplate {
            shell: ShellContext::from_user(clinic_name, user, "emr"),
            flash_message: None,
            form_error,
            visit_id: detail.visit_id,
            queue_number: detail.queue_number,
            visit_date: detail.visit_date,
            rm_number: detail.rm_number,
            patient_name: detail.patient_name,
            birth_date: detail.birth_date,
            gender_label,
            has_allergies,
            allergies: detail.allergies,
            chief_complaint: detail.chief_complaint,
            vitals_summary,
            revision_count,
            subjective,
            objective,
            assessment,
            icd10_code,
            plan,
            tariffs,
            medicines,
            rx_items,
            history,
        }),
    )
        .into_response())
}

pub async fn emr_index(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Doctor])?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    let rows = repo::list_emr_queue(&state.pool, &today_wib()).await?;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let status = VisitStatus::parse(&r.status)
            .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
        items.push(EmrQueueItem {
            visit_id: r.visit_id,
            queue_number: r.queue_number,
            rm_number: r.rm_number,
            patient_name: r.patient_name,
            has_allergies: !r.allergies.trim().is_empty(),
            chief_complaint: r.chief_complaint,
            status_label: status.display_id(),
            badge_class: status.badge_class(),
            action_label: action_label_for_status(status),
        });
    }

    Ok(HtmlTemplate(EmrIndexTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "emr"),
        flash_message: None,
        items,
    })
    .into_response())
}

pub async fn emr_rx_row(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Doctor])?;
    let medicines = load_medicine_views(&state).await?;
    Ok(HtmlTemplate(RxRowTemplate { medicines }).into_response())
}

pub async fn emr_detail_page(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Doctor])?;
    render_detail_response(&state, &user, VisitId(visit_id), None, None, StatusCode::OK).await
}

pub async fn emr_submit(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    raw_form: RawForm,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Doctor])?;
    let pairs = parse_form_pairs(&raw_form.0);
    verify_csrf(&user, &headers, first_opt_value(&pairs, "_csrf"))?;

    let subjective = first_value(&pairs, "subjective");
    let objective = first_value(&pairs, "objective");
    let assessment = first_value(&pairs, "assessment");
    let icd10_code = first_value(&pairs, "icd10_code");
    let plan = first_value(&pairs, "plan");
    let raw_tariffs = all_values(&pairs, "service_tariff_id");
    let raw_med_ids = all_values(&pairs, "medicine_id");
    let raw_qtys = all_values(&pairs, "rx_qty");
    let raw_dosages = all_values(&pairs, "rx_dosage");

    let draft_for_error = |selected_tariffs: Vec<i64>| DraftFormValues {
        subjective: subjective.clone(),
        objective: objective.clone(),
        assessment: assessment.clone(),
        icd10_code: icd10_code.clone(),
        plan: plan.clone(),
        selected_tariffs,
        rx_items: build_draft_rx_preview(&raw_med_ids, &raw_qtys, &raw_dosages),
    };

    let service_tariff_ids = match parse_tariff_ids(&raw_tariffs) {
        Ok(ids) => ids,
        Err(AppError::Validation(msg)) => {
            return render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                Some(draft_for_error(Vec::new())),
                Some(msg),
                StatusCode::BAD_REQUEST,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    let rx_items = match parse_rx_rows(&raw_med_ids, &raw_qtys, &raw_dosages) {
        Ok(items) => items,
        Err(AppError::Validation(msg)) => {
            return render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                Some(draft_for_error(service_tariff_ids)),
                Some(msg),
                StatusCode::BAD_REQUEST,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    let input = EmrSaveInput {
        subjective: subjective.clone(),
        objective: objective.clone(),
        assessment: assessment.clone(),
        icd10_code: icd10_code.clone(),
        plan: plan.clone(),
        service_tariff_ids: service_tariff_ids.clone(),
        rx_items,
    };

    match repo::save_emr_and_rx(&state.pool, VisitId(visit_id), &input, user.user_id).await {
        Ok(_) => Ok(Redirect::to("/?msg=emr_saved").into_response()),
        Err(AppError::Validation(msg)) => {
            render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                Some(draft_for_error(service_tariff_ids)),
                Some(msg),
                StatusCode::BAD_REQUEST,
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                Some(draft_for_error(service_tariff_ids)),
                Some(msg),
                StatusCode::CONFLICT,
            )
            .await
        }
        Err(err) => Err(err),
    }
}
