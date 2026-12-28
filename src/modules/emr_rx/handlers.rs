use askama::Template;
use axum::extract::{Form, Path, Query, RawForm, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{
    format_date_short_id, format_gender_age, format_rupiah, format_time_wib, today_wib, PatientId,
    PrescriptionStatus, Role, VisitId, VisitStatus,
};
use crate::error::AppError;
use crate::modules::billing_print::letters;
use crate::modules::emr_rx::repo::{
    self, parse_custom_service_rows, parse_rx_rows, parse_tariff_ids, CustomServiceInput,
    EmrSaveInput, EmrVisitDetailRow, PriorVisitRow,
};
use crate::modules::vitals_triage::repo::{parse_opt_f64, parse_opt_i64, VitalsInput};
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
    temperature: String,
    temp_is_fever: bool,
    hr_rr: String,
    spo2: String,
    weight_height: String,
    notes: String,
}

pub struct EmrVitalsFormView {
    pub systolic_mmhg: String,
    pub diastolic_mmhg: String,
    pub heart_rate_bpm: String,
    pub temperature_c: String,
    pub respiratory_rate: String,
    pub weight_kg: String,
    pub height_cm: String,
    pub spo2_pct: String,
    pub notes: String,
}

#[derive(Deserialize)]
pub struct EmrDetailQuery {
    vitals_ok: Option<String>,
}

#[derive(Deserialize)]
pub struct EmrVitalsForm {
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
    notes: Option<String>,
}

struct TariffPresetView {
    name: String,
}

struct ServiceRowView {
    name: String,
    price: i64,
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
    visit_id: i64,
    visit_date: String,
    doctor_name: String,
    assessment: String,
    icd10_code: String,
    subjective: String,
    objective: String,
    plan: String,
    vitals_line: String,
    rx_lines: Vec<String>,
}

#[derive(Deserialize)]
pub struct EmrHistoryQuery {
    from: Option<String>,
    from_visit: Option<String>,
}

struct HistoryServiceItemView {
    name: String,
    price_label: String,
}

struct HistoryRxItemView {
    medicine_name: String,
    qty_unit: String,
    dosage_instruction: String,
}

struct HistoryLetterLinkView {
    id: i64,
    letter_number: String,
    type_label: &'static str,
}

struct HistorySoapView {
    revision_no: i64,
    doctor_name: String,
    recorded_at_display: String,
    subjective: String,
    objective: String,
    assessment: String,
    icd10_code: String,
    plan: String,
}

#[derive(Template)]
#[template(path = "emr/history_detail.html")]
struct EmrHistoryDetailTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    visit_id: i64,
    patient_id: i64,
    rm_number: String,
    patient_name: String,
    gender_age: String,
    blood_type_label: String,
    has_allergies: bool,
    allergies: String,
    visit_date_display: String,
    queue_number: String,
    status_label: &'static str,
    badge_class: &'static str,
    chief_complaint: String,
    doctor_name: String,
    vitals_meta_label: String,
    vitals_summary: Option<VitalsSnapshotView>,
    soap: Option<HistorySoapView>,
    services: Vec<HistoryServiceItemView>,
    rx_status_label: Option<&'static str>,
    rx_items: Vec<HistoryRxItemView>,
    is_paid: bool,
    letters: Vec<HistoryLetterLinkView>,
    back_url: String,
    back_label: &'static str,
}

#[derive(Template)]
#[template(path = "emr/detail.html")]
struct EmrDetailTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    visit_id: i64,
    csrf_token: String,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    gender_age: String,
    blood_type_label: String,
    vitals_meta_label: String,
    has_allergies: bool,
    allergies: String,
    chief_complaint: String,
    vitals_summary: Option<VitalsSnapshotView>,
    vitals_form: EmrVitalsFormView,
    vitals_error: Option<String>,
    vitals_saved_msg: Option<String>,
    revision_count: i64,
    subjective: String,
    objective: String,
    assessment: String,
    icd10_code: String,
    plan: String,
    tariff_presets: Vec<TariffPresetView>,
    preset_prices_json: String,
    service_rows: Vec<ServiceRowView>,
    service_subtotal_label: String,
    medicines: Vec<MedicineOptionView>,
    rx_items: Vec<ExistingRxItemView>,
    history: Vec<PriorVisitView>,
}

#[derive(Template)]
#[template(path = "partials/emr_vitals_card.html")]
struct EmrVitalsCardTemplate {
    visit_id: i64,
    csrf_token: String,
    patient_name: String,
    gender_age: String,
    rm_number: String,
    blood_type_label: String,
    has_allergies: bool,
    allergies: String,
    chief_complaint: String,
    vitals_summary: Option<VitalsSnapshotView>,
    vitals_form: EmrVitalsFormView,
    vitals_error: Option<String>,
    vitals_saved_msg: Option<String>,
}

#[derive(Template)]
#[template(path = "partials/rx_row.html")]
struct RxRowTemplate {
    medicines: Vec<MedicineOptionView>,
}

#[derive(Default)]
struct DetailRenderOverrides {
    draft: Option<DraftFormValues>,
    form_error: Option<String>,
    vitals_form: Option<EmrVitalsFormView>,
    vitals_error: Option<String>,
    vitals_saved_msg: Option<String>,
}

struct DraftFormValues {
    subjective: String,
    objective: String,
    assessment: String,
    icd10_code: String,
    plan: String,
    service_rows: Vec<ServiceRowView>,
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
    let temp_is_fever = detail.temperature_c.map(|t| t >= 37.5).unwrap_or(false);
    let temperature = detail
        .temperature_c
        .map(|v| format!("{v:.1} °C"))
        .unwrap_or_else(|| "-".to_string());
    let hr_rr = match (detail.heart_rate_bpm, detail.respiratory_rate) {
        (Some(h), Some(r)) => format!("{h} / {r} x/mnt"),
        (Some(h), None) => format!("{h} / - x/mnt"),
        (None, Some(r)) => format!("- / {r} x/mnt"),
        (None, None) => "-".to_string(),
    };
    let spo2 = detail
        .spo2_pct
        .map(|v| format!("{v}%"))
        .unwrap_or_else(|| "-".to_string());
    let weight_height = match (detail.weight_kg, detail.height_cm) {
        (Some(w), Some(h)) => format!("{w:.1} kg / {h:.0} cm"),
        (Some(w), None) => format!("{w:.1} kg / - cm"),
        (None, Some(h)) => format!("- kg / {h:.0} cm"),
        (None, None) => "-".to_string(),
    };
    Some(VitalsSnapshotView {
        bp,
        temperature,
        temp_is_fever,
        hr_rr,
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

fn build_draft_service_preview(names: &[String], prices: &[String]) -> Vec<ServiceRowView> {
    let count = names.len().max(prices.len());
    let mut rows = Vec::new();
    for idx in 0..count {
        let name = names.get(idx).map(String::as_str).unwrap_or("").trim();
        let price_raw = prices.get(idx).map(String::as_str).unwrap_or("").trim();
        if name.is_empty() && price_raw.is_empty() {
            continue;
        }
        rows.push(ServiceRowView {
            name: name.to_string(),
            price: price_raw.parse::<i64>().unwrap_or(0),
        });
    }
    rows
}

fn json_escape_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn build_preset_prices_json(tariffs: &[repo::TariffRow]) -> String {
    let mut out = String::from("{");
    for (idx, t) in tariffs.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(&json_escape_str(&t.name));
        out.push_str("\":");
        out.push_str(&t.price.to_string());
    }
    out.push('}');
    out
}

fn opt_to_string<T: ToString>(val: Option<T>) -> String {
    val.map(|v| v.to_string()).unwrap_or_default()
}

fn build_vitals_form_view(detail: &EmrVisitDetailRow) -> EmrVitalsFormView {
    EmrVitalsFormView {
        systolic_mmhg: opt_to_string(detail.systolic_mmhg),
        diastolic_mmhg: opt_to_string(detail.diastolic_mmhg),
        heart_rate_bpm: opt_to_string(detail.heart_rate_bpm),
        temperature_c: opt_to_string(detail.temperature_c),
        respiratory_rate: opt_to_string(detail.respiratory_rate),
        weight_kg: opt_to_string(detail.weight_kg),
        height_cm: opt_to_string(detail.height_cm),
        spo2_pct: opt_to_string(detail.spo2_pct),
        notes: detail.vitals_notes.clone().unwrap_or_default(),
    }
}

fn form_to_vitals_view(form: &EmrVitalsForm) -> EmrVitalsFormView {
    EmrVitalsFormView {
        systolic_mmhg: form.systolic_mmhg.clone().unwrap_or_default(),
        diastolic_mmhg: form.diastolic_mmhg.clone().unwrap_or_default(),
        heart_rate_bpm: form.heart_rate_bpm.clone().unwrap_or_default(),
        temperature_c: form.temperature_c.clone().unwrap_or_default(),
        respiratory_rate: form.respiratory_rate.clone().unwrap_or_default(),
        weight_kg: form.weight_kg.clone().unwrap_or_default(),
        height_cm: form.height_cm.clone().unwrap_or_default(),
        spo2_pct: form.spo2_pct.clone().unwrap_or_default(),
        notes: form.notes.clone().unwrap_or_default(),
    }
}

fn parse_emr_vitals_form(form: &EmrVitalsForm) -> Result<VitalsInput, AppError> {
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
        chief_complaint: String::new(),
        allergies: String::new(),
    })
}

async fn render_vitals_card_response(
    state: &AppState,
    user: &AuthUser,
    visit_id: VisitId,
    vitals_form_override: Option<EmrVitalsFormView>,
    vitals_error: Option<String>,
    vitals_saved_msg: Option<String>,
) -> Result<Response, AppError> {
    let detail = repo::get_emr_visit_detail(&state.pool, visit_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;
    let today = today_wib();
    let gender_age = format_gender_age(&detail.gender, &detail.birth_date, &today);
    let blood_type_label = if detail.blood_type.trim().is_empty() {
        "-".to_string()
    } else {
        detail.blood_type.clone()
    };
    let has_allergies = !detail.allergies.trim().is_empty();
    let vitals_summary = build_vitals_snapshot(&detail);
    let vitals_form = vitals_form_override.unwrap_or_else(|| build_vitals_form_view(&detail));

    Ok(HtmlTemplate(EmrVitalsCardTemplate {
        visit_id: detail.visit_id,
        csrf_token: user.csrf_token.clone(),
        patient_name: detail.patient_name,
        gender_age,
        rm_number: detail.rm_number,
        blood_type_label,
        has_allergies,
        allergies: detail.allergies,
        chief_complaint: detail.chief_complaint,
        vitals_summary,
        vitals_form,
        vitals_error,
        vitals_saved_msg,
    })
    .into_response())
}

async fn render_detail_response(
    state: &AppState,
    user: &AuthUser,
    visit_id: VisitId,
    overrides: DetailRenderOverrides,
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

    let (subjective, objective, assessment, icd10_code, plan, service_rows, rx_items) =
        match overrides.draft {
            Some(d) => (
                d.subjective,
                d.objective,
                d.assessment,
                d.icd10_code,
                d.plan,
                d.service_rows,
                d.rx_items,
            ),
            None => {
                let latest = repo::get_latest_soap(&state.pool, visit_id).await?;
                let existing_svcs =
                    repo::list_existing_service_items(&state.pool, visit_id).await?;
                let svc_rows = if !existing_svcs.is_empty() {
                    existing_svcs
                        .into_iter()
                        .map(|s| ServiceRowView {
                            name: s.item_name,
                            price: s.unit_price,
                        })
                        .collect()
                } else if let Some(first_tariff) = tariff_rows.first() {
                    vec![ServiceRowView {
                        name: first_tariff.name.clone(),
                        price: first_tariff.price,
                    }]
                } else {
                    vec![ServiceRowView {
                        name: "Konsultasi Dokter Umum".to_string(),
                        price: 0,
                    }]
                };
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
                        svc_rows,
                        rx,
                    ),
                    None => (
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        svc_rows,
                        rx,
                    ),
                }
            }
        };

    let service_subtotal: i64 = service_rows.iter().map(|s| s.price.max(0)).sum();
    let preset_prices_json = build_preset_prices_json(&tariff_rows);
    let tariff_presets = tariff_rows
        .into_iter()
        .map(|t| TariffPresetView { name: t.name })
        .collect();

    let mut history = Vec::with_capacity(history_rows.len());
    for h in history_rows {
        let rx_rows = repo::list_rx_items_with_medicine(&state.pool, VisitId(h.visit_id)).await?;
        let rx_lines = rx_rows
            .into_iter()
            .map(|r| {
                let dosage = r.dosage_instruction.trim();
                if dosage.is_empty() {
                    format!("{} ({} {})", r.medicine_name, r.qty, r.unit)
                } else {
                    format!("{} ({} {}) — {dosage}", r.medicine_name, r.qty, r.unit)
                }
            })
            .collect();
        let vitals_line = format_vitals_inline(&h);
        let doctor_name = h
            .doctor_name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "-".to_string());
        let assessment = h
            .assessment
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| "Pemeriksaan vital (belum ada SOAP)".to_string());
        history.push(PriorVisitView {
            visit_id: h.visit_id,
            visit_date: format_date_short_id(&h.visit_date),
            doctor_name,
            assessment,
            icd10_code: h.icd10_code.unwrap_or_default(),
            subjective: h.subjective.unwrap_or_default(),
            objective: h.objective.unwrap_or_default(),
            plan: h.plan.unwrap_or_default(),
            vitals_line,
            rx_lines,
        });
    }

    let today = today_wib();
    let gender_age = format_gender_age(&detail.gender, &detail.birth_date, &today);
    let blood_type_label = if detail.blood_type.trim().is_empty() {
        "-".to_string()
    } else {
        detail.blood_type.clone()
    };
    let vitals_meta_label = match (
        detail.vitals_recorder_name.as_deref(),
        detail.vitals_recorded_at.as_deref(),
    ) {
        (Some(name), Some(ts)) => {
            format!(
                "Pemeriksaan awal dicatat oleh {name} pukul {}",
                format_time_wib(ts)
            )
        }
        _ => format!("Kunjungan {}", format_date_short_id(&detail.visit_date)),
    };
    let has_allergies = !detail.allergies.trim().is_empty();
    let vitals_summary = build_vitals_snapshot(&detail);
    let vitals_form = overrides
        .vitals_form
        .unwrap_or_else(|| build_vitals_form_view(&detail));

    Ok((
        status_code,
        HtmlTemplate(EmrDetailTemplate {
            shell: ShellContext::from_user(clinic_name, user, "emr"),
            flash_message: None,
            form_error: overrides.form_error,
            visit_id: detail.visit_id,
            csrf_token: user.csrf_token.clone(),
            queue_number: detail.queue_number,
            rm_number: detail.rm_number,
            patient_name: detail.patient_name,
            gender_age,
            blood_type_label,
            vitals_meta_label,
            has_allergies,
            allergies: detail.allergies,
            chief_complaint: detail.chief_complaint,
            vitals_summary,
            vitals_form,
            vitals_error: overrides.vitals_error,
            vitals_saved_msg: overrides.vitals_saved_msg,
            revision_count,
            subjective,
            objective,
            assessment,
            icd10_code,
            plan,
            tariff_presets,
            preset_prices_json,
            service_rows,
            service_subtotal_label: format_rupiah(service_subtotal),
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
    require_role(&user, &[Role::Admin, Role::Doctor])?;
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
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    let medicines = load_medicine_views(&state).await?;
    Ok(HtmlTemplate(RxRowTemplate { medicines }).into_response())
}

pub async fn emr_detail_page(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
    Query(query): Query<EmrDetailQuery>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    let vitals_saved_msg = if query.vitals_ok.as_deref() == Some("1") {
        Some("Tanda vital berhasil disimpan.".to_string())
    } else {
        None
    };
    render_detail_response(
        &state,
        &user,
        VisitId(visit_id),
        DetailRenderOverrides {
            vitals_saved_msg,
            ..DetailRenderOverrides::default()
        },
        StatusCode::OK,
    )
    .await
}

pub async fn emr_vitals_submit(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    Form(form): Form<EmrVitalsForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let is_htmx = headers
        .get("hx-request")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let submitted_view = form_to_vitals_view(&form);

    let input = match parse_emr_vitals_form(&form) {
        Ok(parsed) => parsed,
        Err(AppError::Validation(msg)) => {
            if is_htmx {
                return render_vitals_card_response(
                    &state,
                    &user,
                    VisitId(visit_id),
                    Some(submitted_view),
                    Some(msg),
                    None,
                )
                .await;
            }
            return render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                DetailRenderOverrides {
                    vitals_form: Some(submitted_view),
                    vitals_error: Some(msg),
                    ..DetailRenderOverrides::default()
                },
                StatusCode::BAD_REQUEST,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    match repo::upsert_vitals_from_emr(&state.pool, VisitId(visit_id), &input, user.user_id).await {
        Ok(()) => {
            if is_htmx {
                render_vitals_card_response(
                    &state,
                    &user,
                    VisitId(visit_id),
                    None,
                    None,
                    Some("Tanda vital berhasil disimpan.".to_string()),
                )
                .await
            } else {
                Ok(Redirect::to(&format!("/emr/{visit_id}?vitals_ok=1")).into_response())
            }
        }
        Err(AppError::Validation(msg)) => {
            if is_htmx {
                render_vitals_card_response(
                    &state,
                    &user,
                    VisitId(visit_id),
                    Some(submitted_view),
                    Some(msg),
                    None,
                )
                .await
            } else {
                render_detail_response(
                    &state,
                    &user,
                    VisitId(visit_id),
                    DetailRenderOverrides {
                        vitals_form: Some(submitted_view),
                        vitals_error: Some(msg),
                        ..DetailRenderOverrides::default()
                    },
                    StatusCode::BAD_REQUEST,
                )
                .await
            }
        }
        Err(AppError::Conflict(msg)) => {
            if is_htmx {
                render_vitals_card_response(
                    &state,
                    &user,
                    VisitId(visit_id),
                    Some(submitted_view),
                    Some(msg),
                    None,
                )
                .await
            } else {
                render_detail_response(
                    &state,
                    &user,
                    VisitId(visit_id),
                    DetailRenderOverrides {
                        vitals_form: Some(submitted_view),
                        vitals_error: Some(msg),
                        ..DetailRenderOverrides::default()
                    },
                    StatusCode::CONFLICT,
                )
                .await
            }
        }
        Err(err) => Err(err),
    }
}

fn format_vitals_inline(row: &PriorVisitRow) -> String {
    let mut parts = Vec::new();
    match (row.systolic_mmhg, row.diastolic_mmhg) {
        (Some(sys), Some(dia)) => parts.push(format!("TD {sys}/{dia} mmHg")),
        (Some(sys), None) => parts.push(format!("TD {sys} mmHg")),
        (None, Some(dia)) => parts.push(format!("TD {dia} mmHg")),
        (None, None) => {}
    }
    if let Some(temp) = row.temperature_c {
        parts.push(format!("Suhu {temp:.1} °C"));
    }
    if let Some(hr) = row.heart_rate_bpm {
        parts.push(format!("Nadi {hr} x/mnt"));
    }
    if let Some(rr) = row.respiratory_rate {
        parts.push(format!("RR {rr} x/mnt"));
    }
    if let Some(spo2) = row.spo2_pct {
        parts.push(format!("SpO2 {spo2}%"));
    }
    if let Some(w) = row.weight_kg {
        parts.push(format!("BB {w:.1} kg"));
    }
    if let Some(h) = row.height_cm {
        parts.push(format!("TB {h:.0} cm"));
    }
    parts.join(" · ")
}

fn resolve_history_navigation(
    from: Option<&str>,
    from_visit_raw: Option<&str>,
    patient_id: i64,
    role: Role,
) -> (String, &'static str, &'static str) {
    let from_norm = from.map(str::trim).unwrap_or("");
    let effective_from = if from_norm == "emr" && !role.can_write_emr() {
        ""
    } else {
        from_norm
    };
    let from_visit = from_visit_raw
        .and_then(|s| s.trim().parse::<i64>().ok())
        .filter(|&id| id > 0);
    let active_nav = match effective_from {
        "vitals" => "vitals",
        "emr" => "emr",
        _ => "patients",
    };
    let (back_url, back_label) = match (effective_from, from_visit) {
        ("vitals", Some(vid)) => (format!("/vitals/{vid}"), "Kembali ke Pemeriksaan Awal"),
        ("emr", Some(vid)) => (format!("/emr/{vid}"), "Kembali ke Ruang Dokter"),
        _ => (
            format!("/patients/{patient_id}"),
            "Kembali ke Profil Pasien",
        ),
    };
    (back_url, back_label, active_nav)
}

pub async fn emr_history_detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
    Query(query): Query<EmrHistoryQuery>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;

    let visit_id = VisitId(visit_id);
    let detail = repo::get_emr_visit_detail(&state.pool, visit_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;
    let status = VisitStatus::parse(&detail.status)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;

    let clinic_name = load_clinic_name(&state.pool).await?;
    let latest_soap = repo::get_latest_soap(&state.pool, visit_id).await?;
    let service_rows = repo::list_existing_service_items(&state.pool, visit_id).await?;
    let rx_status_raw = repo::get_prescription_status(&state.pool, visit_id).await?;
    let rx_rows = repo::list_rx_items_with_medicine(&state.pool, visit_id).await?;
    let letter_rows = letters::list_letters_for_visit(&state.pool, visit_id).await?;

    let soap = latest_soap.map(|s| {
        let doc = s
            .doctor_name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "-".to_string());
        let recorded_at_display = format!(
            "{} · {}",
            format_date_short_id(&s.created_at),
            format_time_wib(&s.created_at)
        );
        HistorySoapView {
            revision_no: s.revision_no,
            doctor_name: doc,
            recorded_at_display,
            subjective: s.subjective,
            objective: s.objective,
            assessment: s.assessment,
            icd10_code: s.icd10_code,
            plan: s.plan,
        }
    });

    let doctor_name = soap
        .as_ref()
        .map(|s| s.doctor_name.clone())
        .filter(|n| n != "-")
        .or_else(|| {
            detail
                .visit_doctor_name
                .clone()
                .filter(|n| !n.trim().is_empty())
        })
        .unwrap_or_else(|| "-".to_string());

    let services = service_rows
        .into_iter()
        .map(|s| HistoryServiceItemView {
            name: s.item_name,
            price_label: format_rupiah(s.unit_price),
        })
        .collect();

    let rx_status_label = match rx_status_raw.as_deref() {
        Some(raw) => {
            let parsed = PrescriptionStatus::parse(raw)
                .ok_or_else(|| AppError::Internal("Status resep tidak dikenali.".to_string()))?;
            Some(parsed.display_id())
        }
        None => None,
    };

    let rx_items = rx_rows
        .into_iter()
        .map(|r| HistoryRxItemView {
            medicine_name: r.medicine_name,
            qty_unit: format!("{} {}", r.qty, r.unit),
            dosage_instruction: r.dosage_instruction,
        })
        .collect();

    let letters = letter_rows
        .into_iter()
        .map(|l| HistoryLetterLinkView {
            id: l.id,
            letter_number: l.letter_number,
            type_label: l.type_label,
        })
        .collect();

    let today = today_wib();
    let gender_age = format_gender_age(&detail.gender, &detail.birth_date, &today);
    let blood_type_label = if detail.blood_type.trim().is_empty() {
        "-".to_string()
    } else {
        detail.blood_type.clone()
    };
    let vitals_meta_label = match (
        detail.vitals_recorder_name.as_deref(),
        detail.vitals_recorded_at.as_deref(),
    ) {
        (Some(name), Some(ts)) => format!(
            "Pemeriksaan awal dicatat oleh {name} pukul {}",
            format_time_wib(ts)
        ),
        _ => format!("Kunjungan {}", format_date_short_id(&detail.visit_date)),
    };
    let has_allergies = !detail.allergies.trim().is_empty();
    let vitals_summary = build_vitals_snapshot(&detail);
    let visit_date_display = format_date_short_id(&detail.visit_date);
    let (back_url, back_label, active_nav) = resolve_history_navigation(
        query.from.as_deref(),
        query.from_visit.as_deref(),
        detail.patient_id,
        user.role,
    );

    Ok(HtmlTemplate(EmrHistoryDetailTemplate {
        shell: ShellContext::from_user(clinic_name, &user, active_nav),
        flash_message: None,
        visit_id: detail.visit_id,
        patient_id: detail.patient_id,
        rm_number: detail.rm_number,
        patient_name: detail.patient_name,
        gender_age,
        blood_type_label,
        has_allergies,
        allergies: detail.allergies,
        visit_date_display,
        queue_number: detail.queue_number,
        status_label: status.display_id(),
        badge_class: status.badge_class(),
        chief_complaint: detail.chief_complaint,
        doctor_name,
        vitals_meta_label,
        vitals_summary,
        soap,
        services,
        rx_status_label,
        rx_items,
        is_paid: status == VisitStatus::Paid,
        letters,
        back_url,
        back_label,
    })
    .into_response())
}

pub async fn emr_submit(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    raw_form: RawForm,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    let pairs = parse_form_pairs(&raw_form.0);
    verify_csrf(&user, &headers, first_opt_value(&pairs, "_csrf"))?;

    let subjective = first_value(&pairs, "subjective");
    let objective = first_value(&pairs, "objective");
    let assessment = first_value(&pairs, "assessment");
    let icd10_code = first_value(&pairs, "icd10_code");
    let plan = first_value(&pairs, "plan");
    let raw_tariffs = all_values(&pairs, "service_tariff_id");
    let raw_custom_names = all_values(&pairs, "custom_service_name");
    let raw_custom_prices = all_values(&pairs, "custom_service_price");
    let raw_med_ids = all_values(&pairs, "medicine_id");
    let raw_qtys = all_values(&pairs, "rx_qty");
    let raw_dosages = all_values(&pairs, "rx_dosage");

    let draft_for_error = || DraftFormValues {
        subjective: subjective.clone(),
        objective: objective.clone(),
        assessment: assessment.clone(),
        icd10_code: icd10_code.clone(),
        plan: plan.clone(),
        service_rows: build_draft_service_preview(&raw_custom_names, &raw_custom_prices),
        rx_items: build_draft_rx_preview(&raw_med_ids, &raw_qtys, &raw_dosages),
    };

    let service_tariff_ids = match parse_tariff_ids(&raw_tariffs) {
        Ok(ids) => ids,
        Err(AppError::Validation(msg)) => {
            return render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                DetailRenderOverrides {
                    draft: Some(draft_for_error()),
                    form_error: Some(msg),
                    ..DetailRenderOverrides::default()
                },
                StatusCode::BAD_REQUEST,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    let custom_services: Vec<CustomServiceInput> =
        match parse_custom_service_rows(&raw_custom_names, &raw_custom_prices) {
            Ok(items) => items,
            Err(AppError::Validation(msg)) => {
                return render_detail_response(
                    &state,
                    &user,
                    VisitId(visit_id),
                    DetailRenderOverrides {
                        draft: Some(draft_for_error()),
                        form_error: Some(msg),
                        ..DetailRenderOverrides::default()
                    },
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
                DetailRenderOverrides {
                    draft: Some(draft_for_error()),
                    form_error: Some(msg),
                    ..DetailRenderOverrides::default()
                },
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
        service_tariff_ids,
        custom_services,
        rx_items,
    };

    match repo::save_emr_and_rx(&state.pool, VisitId(visit_id), &input, user.user_id).await {
        Ok(_) => Ok(Redirect::to("/?msg=emr_saved").into_response()),
        Err(AppError::Validation(msg)) => {
            render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                DetailRenderOverrides {
                    draft: Some(draft_for_error()),
                    form_error: Some(msg),
                    ..DetailRenderOverrides::default()
                },
                StatusCode::BAD_REQUEST,
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_detail_response(
                &state,
                &user,
                VisitId(visit_id),
                DetailRenderOverrides {
                    draft: Some(draft_for_error()),
                    form_error: Some(msg),
                    ..DetailRenderOverrides::default()
                },
                StatusCode::CONFLICT,
            )
            .await
        }
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_detail(weight_kg: Option<f64>, height_cm: Option<f64>) -> EmrVisitDetailRow {
        EmrVisitDetailRow {
            visit_id: 1,
            queue_number: "A-001".to_string(),
            visit_date: "2026-12-25".to_string(),
            status: "VITALS_DONE".to_string(),
            chief_complaint: String::new(),
            patient_id: 1,
            rm_number: "RM-000001".to_string(),
            patient_name: "Pasien Uji".to_string(),
            birth_date: "1990-01-01".to_string(),
            gender: "L".to_string(),
            blood_type: "O".to_string(),
            allergies: String::new(),
            has_vitals: 1,
            systolic_mmhg: Some(120),
            diastolic_mmhg: Some(80),
            heart_rate_bpm: Some(78),
            temperature_c: Some(36.7),
            respiratory_rate: Some(18),
            weight_kg,
            height_cm,
            spo2_pct: Some(98),
            vitals_notes: None,
            vitals_recorded_at: None,
            vitals_recorder_name: None,
            visit_doctor_name: None,
        }
    }

    #[test]
    fn formats_weight_and_height_consistently() {
        let both = build_vitals_snapshot(&sample_detail(Some(60.5), Some(170.0))).unwrap();
        assert_eq!(both.weight_height, "60.5 kg / 170 cm");

        let only_w = build_vitals_snapshot(&sample_detail(Some(60.5), None)).unwrap();
        assert_eq!(only_w.weight_height, "60.5 kg / - cm");

        let only_h = build_vitals_snapshot(&sample_detail(None, Some(165.0))).unwrap();
        assert_eq!(only_h.weight_height, "- kg / 165 cm");

        let neither = build_vitals_snapshot(&sample_detail(None, None)).unwrap();
        assert_eq!(neither.weight_height, "-");
    }

    #[test]
    fn formats_inline_vitals_summary() {
        let row = PriorVisitRow {
            visit_id: 1,
            visit_date: "2026-12-20".to_string(),
            doctor_name: None,
            subjective: None,
            objective: None,
            assessment: None,
            icd10_code: None,
            plan: None,
            systolic_mmhg: Some(120),
            diastolic_mmhg: Some(80),
            heart_rate_bpm: None,
            temperature_c: Some(36.8),
            respiratory_rate: None,
            weight_kg: Some(60.0),
            height_cm: None,
            spo2_pct: None,
        };
        assert_eq!(
            format_vitals_inline(&row),
            "TD 120/80 mmHg · Suhu 36.8 °C · BB 60.0 kg"
        );

        let empty = PriorVisitRow {
            systolic_mmhg: None,
            diastolic_mmhg: None,
            temperature_c: None,
            weight_kg: None,
            ..row
        };
        assert_eq!(format_vitals_inline(&empty), "");
    }

    #[test]
    fn resolves_history_navigation_and_blocks_invalid_from_visit() {
        assert_eq!(
            resolve_history_navigation(Some("vitals"), Some("12"), 7, Role::Assistant),
            (
                "/vitals/12".to_string(),
                "Kembali ke Pemeriksaan Awal",
                "vitals"
            )
        );
        assert_eq!(
            resolve_history_navigation(Some("emr"), Some("15"), 7, Role::Doctor),
            ("/emr/15".to_string(), "Kembali ke Ruang Dokter", "emr")
        );
        assert_eq!(
            resolve_history_navigation(Some("emr"), Some("15"), 7, Role::Admin),
            ("/emr/15".to_string(), "Kembali ke Ruang Dokter", "emr")
        );
        assert_eq!(
            resolve_history_navigation(Some("emr"), Some("15"), 7, Role::Assistant),
            (
                "/patients/7".to_string(),
                "Kembali ke Profil Pasien",
                "patients"
            )
        );
        assert_eq!(
            resolve_history_navigation(Some("vitals"), Some("0"), 7, Role::Doctor),
            (
                "/patients/7".to_string(),
                "Kembali ke Profil Pasien",
                "vitals"
            )
        );
        assert_eq!(
            resolve_history_navigation(Some("vitals"), Some("-3"), 7, Role::Doctor),
            (
                "/patients/7".to_string(),
                "Kembali ke Profil Pasien",
                "vitals"
            )
        );
        assert_eq!(
            resolve_history_navigation(Some("https://evil.test"), Some("9"), 7, Role::Doctor),
            (
                "/patients/7".to_string(),
                "Kembali ke Profil Pasien",
                "patients"
            )
        );
        assert_eq!(
            resolve_history_navigation(None, None, 7, Role::Doctor),
            (
                "/patients/7".to_string(),
                "Kembali ke Profil Pasien",
                "patients"
            )
        );
    }
}
