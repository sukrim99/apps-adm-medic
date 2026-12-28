use askama::Template;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

use crate::domain::{
    format_date_short_id, format_gender_age, format_rupiah, format_time_wib, today_wib,
    today_wib_plus_days, PaymentMethod, Role, VisitStatus,
};
use crate::error::AppError;
use crate::modules::{core_auth, patients_queue, pharmacy_stock};
use crate::web::auth::{AuthUser, OptionalAuthUser};
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

#[derive(Deserialize)]
pub struct DashboardQuery {
    msg: Option<String>,
}

struct QueueItemView {
    visit_id: i64,
    queue_number: String,
    patient_id: i64,
    patient_name: String,
    gender_age: String,
    allergies: String,
    has_allergies: bool,
    meta_summary: String,
    chief_complaint: String,
    status_code: &'static str,
    status_label: &'static str,
    badge_class: &'static str,
    registered_time: String,
    search_haystack: String,
    can_vitals: bool,
    can_emr: bool,
    can_dispense: bool,
    can_pay: bool,
    can_receipt: bool,
    can_cancel: bool,
    can_delete: bool,
}

struct PriorUnfinishedItemView {
    visit_id: i64,
    visit_date_display: String,
    queue_number: String,
    patient_id: i64,
    patient_name: String,
    gender_age: String,
    has_allergies: bool,
    allergies: String,
    meta_summary: String,
    status_label: &'static str,
    badge_class: &'static str,
    can_vitals: bool,
    can_emr: bool,
    can_dispense: bool,
    can_pay: bool,
    can_cancel: bool,
    can_delete: bool,
}

struct QueueBoardData {
    stats: patients_queue::repo::QueueStats,
    items: Vec<QueueItemView>,
    prior_unfinished_items: Vec<PriorUnfinishedItemView>,
}

struct QueueActionPermissions {
    can_vitals: bool,
    can_emr: bool,
    can_dispense: bool,
    can_pay: bool,
    can_receipt: bool,
    can_cancel: bool,
    can_delete: bool,
}

fn queue_action_permissions(
    role: Role,
    status: VisitStatus,
    has_clinical_or_invoice_data: i64,
) -> QueueActionPermissions {
    QueueActionPermissions {
        can_vitals: role.can_input_vitals() && matches!(status, VisitStatus::Registered),
        can_emr: role.can_write_emr()
            && matches!(
                status,
                VisitStatus::Registered | VisitStatus::VitalsDone | VisitStatus::Examined
            ),
        can_dispense: role.can_dispense_medicine() && matches!(status, VisitStatus::Examined),
        can_pay: role.can_use_billing() && matches!(status, VisitStatus::Dispensed),
        can_receipt: role.can_view_billing() && matches!(status, VisitStatus::Paid),
        can_cancel: role.can_register_patient()
            && matches!(
                status,
                VisitStatus::Registered
                    | VisitStatus::VitalsDone
                    | VisitStatus::Examined
                    | VisitStatus::Dispensed
            ),
        can_delete: role.can_register_patient()
            && matches!(status, VisitStatus::Cancelled)
            && has_clinical_or_invoice_data == 0,
    }
}

#[derive(Template)]
#[template(path = "partials/queue_table.html")]
struct QueuePartialTemplate {
    stats_total: i64,
    stats_active: i64,
    stats_waiting_assistant: i64,
    stats_waiting_doctor: i64,
    stats_waiting_pharmacy: i64,
    stats_waiting_cashier: i64,
    stats_waiting_pharmacy_cashier: i64,
    stats_paid: i64,
    stats_cancelled: i64,
    count_all: usize,
    items: Vec<QueueItemView>,
    prior_unfinished_count: usize,
    prior_unfinished_items: Vec<PriorUnfinishedItemView>,
    csrf_token: String,
    can_register_patient: bool,
}

#[derive(Template)]
#[template(path = "dashboard.html")]
struct DashboardTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    stats_total: i64,
    stats_active: i64,
    stats_waiting_assistant: i64,
    stats_waiting_doctor: i64,
    stats_waiting_pharmacy: i64,
    stats_waiting_cashier: i64,
    stats_waiting_pharmacy_cashier: i64,
    stats_paid: i64,
    stats_cancelled: i64,
    count_all: usize,
    items: Vec<QueueItemView>,
    prior_unfinished_count: usize,
    prior_unfinished_items: Vec<PriorUnfinishedItemView>,
    csrf_token: String,
    can_register_patient: bool,
    show_pharmacy_alert: bool,
    low_stock_count: i64,
    expiring_soon_count: i64,
    expired_stock_count: i64,
    can_view_pharmacy: bool,
}

fn flash_from_code(code: Option<&str>) -> Option<FlashMessage> {
    match code {
        Some("registered") => Some(FlashMessage {
            kind: "success",
            text: "Pasien berhasil didaftarkan ke antrean hari ini.".to_string(),
        }),
        Some("cancelled") => Some(FlashMessage {
            kind: "info",
            text: "Kunjungan telah dibatalkan.".to_string(),
        }),
        Some("deleted") => Some(FlashMessage {
            kind: "info",
            text: "Kunjungan batal telah dihapus dari papan antrean hari ini.".to_string(),
        }),
        Some("vitals_saved") => Some(FlashMessage {
            kind: "success",
            text: "Pemeriksaan awal tersimpan. Pasien masuk antrean dokter.".to_string(),
        }),
        Some("emr_saved") => Some(FlashMessage {
            kind: "success",
            text: "Rekam medis dan rencana terapi berhasil disimpan.".to_string(),
        }),
        Some("dispensed") => Some(FlashMessage {
            kind: "success",
            text: "Obat berhasil diserahkan (FEFO) dan stok diperbarui.".to_string(),
        }),
        Some("paid") => Some(FlashMessage {
            kind: "success",
            text: "Pembayaran selesai. Struk siap dicetak.".to_string(),
        }),
        _ => None,
    }
}

fn build_meta_summary(r: &patients_queue::repo::QueueItemRow, status: VisitStatus) -> String {
    let mut parts = vec![r.rm_number.clone()];
    match status {
        VisitStatus::VitalsDone => {
            if let (Some(sys), Some(dia)) = (r.systolic_mmhg, r.diastolic_mmhg) {
                parts.push(format!("TD {sys}/{dia}"));
            }
            if let Some(temp) = r.temperature_c {
                parts.push(format!("{temp:.1}°C"));
            }
        }
        VisitStatus::Examined => {
            if r.rx_item_count > 0 {
                parts.push(format!("{} item resep", r.rx_item_count));
            }
        }
        VisitStatus::Dispensed => {
            if let Some(total) = r.invoice_total {
                parts.push(format!("Total {}", format_rupiah(total)));
            }
        }
        VisitStatus::Paid => {
            let method = r
                .payment_method
                .as_deref()
                .and_then(PaymentMethod::parse)
                .map(PaymentMethod::display_id)
                .unwrap_or("Lunas");
            parts.push(format!("Lunas {method}"));
        }
        VisitStatus::Registered | VisitStatus::Cancelled => {}
    }
    parts.join(" · ")
}

async fn load_queue_views(state: &AppState, user: &AuthUser) -> Result<QueueBoardData, AppError> {
    let today = today_wib();
    let stats = patients_queue::repo::get_queue_stats(&state.pool, &today).await?;
    let rows = patients_queue::repo::list_today_queue(&state.pool, &today).await?;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let status = VisitStatus::parse(&r.status)
            .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
        let perms = queue_action_permissions(user.role, status, r.has_clinical_or_invoice_data);
        let meta_summary = build_meta_summary(&r, status);
        let gender_age = format_gender_age(&r.gender, &r.birth_date, &today);
        let registered_time = format_time_wib(&r.created_at);
        let search_haystack = format!(
            "{} {} {} {}",
            r.queue_number, r.patient_name, r.rm_number, r.chief_complaint
        )
        .to_lowercase();
        let allergies = r.allergies.trim().to_string();
        let has_allergies = !allergies.is_empty();
        items.push(QueueItemView {
            visit_id: r.visit_id,
            queue_number: r.queue_number,
            patient_id: r.patient_id,
            patient_name: r.patient_name,
            gender_age,
            allergies,
            has_allergies,
            meta_summary,
            chief_complaint: r.chief_complaint,
            status_code: status.as_str(),
            status_label: status.display_id(),
            badge_class: status.badge_class(),
            registered_time,
            search_haystack,
            can_vitals: perms.can_vitals,
            can_emr: perms.can_emr,
            can_dispense: perms.can_dispense,
            can_pay: perms.can_pay,
            can_receipt: perms.can_receipt,
            can_cancel: perms.can_cancel,
            can_delete: perms.can_delete,
        });
    }

    let prior_rows = patients_queue::repo::list_prior_unfinished_queue(&state.pool, &today).await?;
    let mut prior_unfinished_items = Vec::with_capacity(prior_rows.len());
    for r in prior_rows {
        let status = VisitStatus::parse(&r.status)
            .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
        let perms = queue_action_permissions(user.role, status, r.has_clinical_or_invoice_data);
        let meta_summary = build_meta_summary(&r, status);
        let gender_age = format_gender_age(&r.gender, &r.birth_date, &today);
        let visit_date_display = format_date_short_id(&r.visit_date);
        let allergies = r.allergies.trim().to_string();
        let has_allergies = !allergies.is_empty();
        prior_unfinished_items.push(PriorUnfinishedItemView {
            visit_id: r.visit_id,
            visit_date_display,
            queue_number: r.queue_number,
            patient_id: r.patient_id,
            patient_name: r.patient_name,
            gender_age,
            has_allergies,
            allergies,
            meta_summary,
            status_label: status.display_id(),
            badge_class: status.badge_class(),
            can_vitals: perms.can_vitals,
            can_emr: perms.can_emr,
            can_dispense: perms.can_dispense,
            can_pay: perms.can_pay,
            can_cancel: perms.can_cancel,
            can_delete: perms.can_delete,
        });
    }

    Ok(QueueBoardData {
        stats,
        items,
        prior_unfinished_items,
    })
}

pub async fn index(
    State(state): State<AppState>,
    OptionalAuthUser(maybe_user): OptionalAuthUser,
    Query(query): Query<DashboardQuery>,
) -> Result<Response, AppError> {
    if core_auth::repo::count_users(&state.pool).await? == 0 {
        return Ok(Redirect::to("/setup").into_response());
    }
    let Some(user) = maybe_user else {
        return Ok(Redirect::to("/login").into_response());
    };
    let clinic_name = load_clinic_name(&state.pool).await?;
    let board = load_queue_views(&state, &user).await?;
    let count_all = board.items.len();
    let prior_unfinished_count = board.prior_unfinished_items.len();

    let today = today_wib();
    let cutoff = today_wib_plus_days(60);
    let alerts = pharmacy_stock::repo::get_alert_summary(&state.pool, &today, &cutoff).await?;
    let show_pharmacy_alert = user.role.can_view_pharmacy()
        && (alerts.low_stock_count > 0
            || alerts.expiring_soon_count > 0
            || alerts.expired_stock_count > 0);

    Ok(HtmlTemplate(DashboardTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "home"),
        flash_message: flash_from_code(query.msg.as_deref()),
        stats_total: board.stats.total,
        stats_active: board.stats.active_count,
        stats_waiting_assistant: board.stats.waiting_assistant,
        stats_waiting_doctor: board.stats.waiting_doctor,
        stats_waiting_pharmacy: board.stats.waiting_pharmacy,
        stats_waiting_cashier: board.stats.waiting_cashier,
        stats_waiting_pharmacy_cashier: board.stats.waiting_pharmacy_cashier,
        stats_paid: board.stats.paid_count,
        stats_cancelled: board.stats.cancelled_count,
        count_all,
        items: board.items,
        prior_unfinished_count,
        prior_unfinished_items: board.prior_unfinished_items,
        csrf_token: user.csrf_token.clone(),
        can_register_patient: user.role.can_register_patient(),
        show_pharmacy_alert,
        low_stock_count: alerts.low_stock_count,
        expiring_soon_count: alerts.expiring_soon_count,
        expired_stock_count: alerts.expired_stock_count,
        can_view_pharmacy: user.role.can_view_pharmacy(),
    })
    .into_response())
}

pub async fn queue_partial(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    let board = load_queue_views(&state, &user).await?;
    let count_all = board.items.len();
    let prior_unfinished_count = board.prior_unfinished_items.len();
    Ok(HtmlTemplate(QueuePartialTemplate {
        stats_total: board.stats.total,
        stats_active: board.stats.active_count,
        stats_waiting_assistant: board.stats.waiting_assistant,
        stats_waiting_doctor: board.stats.waiting_doctor,
        stats_waiting_pharmacy: board.stats.waiting_pharmacy,
        stats_waiting_cashier: board.stats.waiting_cashier,
        stats_waiting_pharmacy_cashier: board.stats.waiting_pharmacy_cashier,
        stats_paid: board.stats.paid_count,
        stats_cancelled: board.stats.cancelled_count,
        count_all,
        items: board.items,
        prior_unfinished_count,
        prior_unfinished_items: board.prior_unfinished_items,
        csrf_token: user.csrf_token.clone(),
        can_register_patient: user.role.can_register_patient(),
    })
    .into_response())
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(index))
        .route("/queue/partial", get(queue_partial))
}
