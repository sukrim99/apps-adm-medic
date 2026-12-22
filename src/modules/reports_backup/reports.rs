use askama::Template;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::Router;
use chrono::NaiveDate;
use serde::Deserialize;
use sqlx::{FromRow, SqlitePool};

use crate::domain::{
    format_rupiah, today_wib, today_wib_plus_days, PaymentMethod, Role, VisitStatus,
};
use crate::error::AppError;
use crate::web::auth::{require_role, AuthUser};
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

const EXPIRING_SOON_DAYS: i64 = 60;

#[derive(Debug, Deserialize)]
pub struct ReportsQuery {
    start: Option<String>,
    end: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VisitReportRowView {
    pub visit_date: String,
    pub queue_number: String,
    pub rm_number: String,
    pub patient_name: String,
    pub status_label: String,
}

#[derive(Debug, Clone)]
pub struct RevenueRowView {
    pub paid_date: String,
    pub invoice_number: String,
    pub method_label: String,
    pub subtotal_label: String,
    pub discount_label: String,
    pub total_label: String,
}

#[derive(Debug, Clone)]
pub struct StockAlertRowView {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub active_stock: i64,
    pub min_stock: i64,
    pub nearest_expiry: String,
}

#[derive(Debug, Clone)]
pub struct ExpiringAlertRowView {
    pub medicine_name: String,
    pub batch_number: String,
    pub expiry_date: String,
    pub qty_remaining: i64,
    pub unit: String,
    pub is_expired: bool,
}

#[derive(Debug, Clone, Default)]
pub struct VisitsReportData {
    pub total: i64,
    pub paid: i64,
    pub cancelled: i64,
    pub rows: Vec<VisitReportRowView>,
}

#[derive(Debug, Clone)]
pub struct RevenueReportRow {
    pub paid_date: String,
    pub invoice_number: String,
    pub method_label: String,
    pub subtotal: i64,
    pub discount_amount: i64,
    pub total_amount: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RevenueReportData {
    pub total: i64,
    pub cash: i64,
    pub qris: i64,
    pub transfer: i64,
    pub service_total: i64,
    pub medicine_total: i64,
    pub subtotal_sum: i64,
    pub discount_sum: i64,
    pub rows: Vec<RevenueReportRow>,
}

#[derive(Debug, Clone, Default)]
pub struct StockReportData {
    pub low_stock_rows: Vec<StockAlertRowView>,
    pub expiring_rows: Vec<ExpiringAlertRowView>,
}

#[derive(Debug, FromRow)]
struct VisitDbRow {
    visit_date: String,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    status: String,
}

#[derive(Debug, FromRow)]
struct InvoiceDbRow {
    paid_date: String,
    invoice_number: String,
    payment_method: String,
    subtotal: i64,
    discount_amount: i64,
    total_amount: i64,
}

#[derive(Debug, FromRow)]
struct ItemTypeSumRow {
    item_type: String,
    amount: i64,
}

#[derive(Debug, FromRow)]
struct LowStockDbRow {
    code: String,
    name: String,
    unit: String,
    active_stock: i64,
    min_stock: i64,
    nearest_expiry: Option<String>,
}

#[derive(Debug, FromRow)]
struct ExpiringDbRow {
    medicine_name: String,
    batch_number: String,
    expiry_date: String,
    qty_remaining: i64,
    unit: String,
}

#[derive(Template)]
#[template(path = "reports/index.html")]
pub struct ReportsIndexTemplate {
    pub shell: ShellContext,
    pub flash_message: Option<FlashMessage>,
    pub form_error: Option<String>,
    pub start_date: String,
    pub end_date: String,
    pub can_visits: bool,
    pub can_revenue: bool,
    pub can_stock: bool,
    pub visits_total: i64,
    pub visits_paid: i64,
    pub visits_cancelled: i64,
    pub visit_rows: Vec<VisitReportRowView>,
    pub revenue_total_label: String,
    pub revenue_cash_label: String,
    pub revenue_qris_label: String,
    pub revenue_transfer_label: String,
    pub revenue_service_label: String,
    pub revenue_medicine_label: String,
    pub revenue_rows: Vec<RevenueRowView>,
    pub low_stock_rows: Vec<StockAlertRowView>,
    pub expiring_rows: Vec<ExpiringAlertRowView>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/reports", get(reports_index))
}

pub fn checked_add_i64(acc: i64, val: i64) -> Result<i64, AppError> {
    acc.checked_add(val)
        .ok_or_else(|| AppError::Internal("Perhitungan total laporan melebihi batas.".to_string()))
}

fn parse_iso_date(raw: &str, label: &str) -> Result<NaiveDate, AppError> {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| {
        AppError::Validation(format!(
            "Format {label} tidak valid. Gunakan format YYYY-MM-DD."
        ))
    })
}

pub fn parse_date_range(
    start_opt: Option<&str>,
    end_opt: Option<&str>,
) -> Result<(String, String), AppError> {
    let today = today_wib();
    let start_raw = start_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(today.as_str());
    let end_raw = end_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(today.as_str());

    let start_date = parse_iso_date(start_raw, "tanggal mulai")?;
    let end_date = parse_iso_date(end_raw, "tanggal selesai")?;

    if start_date > end_date {
        return Err(AppError::Validation(
            "Tanggal mulai tidak boleh lebih besar dari tanggal selesai.".to_string(),
        ));
    }

    Ok((
        start_date.format("%Y-%m-%d").to_string(),
        end_date.format("%Y-%m-%d").to_string(),
    ))
}

pub async fn load_visits_report(
    pool: &SqlitePool,
    start_date: &str,
    end_date: &str,
) -> Result<VisitsReportData, AppError> {
    let db_rows = sqlx::query_as::<_, VisitDbRow>(
        "SELECT v.visit_date, v.queue_number, p.rm_number, p.full_name AS patient_name, v.status
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         WHERE v.visit_date >= ?1 AND v.visit_date <= ?2
         ORDER BY v.visit_date DESC, v.queue_number ASC;",
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_all(pool)
    .await?;

    let mut total: i64 = 0;
    let mut paid: i64 = 0;
    let mut cancelled: i64 = 0;
    let mut rows = Vec::with_capacity(db_rows.len());

    for row in db_rows {
        total = checked_add_i64(total, 1)?;
        let status_label = match VisitStatus::parse(&row.status) {
            Some(status) => match status {
                VisitStatus::Paid => {
                    paid = checked_add_i64(paid, 1)?;
                    status.display_id().to_string()
                }
                VisitStatus::Cancelled => {
                    cancelled = checked_add_i64(cancelled, 1)?;
                    status.display_id().to_string()
                }
                VisitStatus::Registered
                | VisitStatus::VitalsDone
                | VisitStatus::Examined
                | VisitStatus::Dispensed => status.display_id().to_string(),
            },
            None => "Tidak Diketahui".to_string(),
        };

        rows.push(VisitReportRowView {
            visit_date: row.visit_date,
            queue_number: row.queue_number,
            rm_number: row.rm_number,
            patient_name: row.patient_name,
            status_label,
        });
    }

    Ok(VisitsReportData {
        total,
        paid,
        cancelled,
        rows,
    })
}

pub async fn load_revenue_report(
    pool: &SqlitePool,
    start_date: &str,
    end_date: &str,
) -> Result<RevenueReportData, AppError> {
    let invoice_rows = sqlx::query_as::<_, InvoiceDbRow>(
        "SELECT substr(paid_at, 1, 10) AS paid_date,
                invoice_number,
                COALESCE(payment_method, '') AS payment_method,
                subtotal,
                discount_amount,
                total_amount
         FROM invoices
         WHERE status = 'PAID'
           AND paid_at IS NOT NULL
           AND substr(paid_at, 1, 10) >= ?1
           AND substr(paid_at, 1, 10) <= ?2
         ORDER BY paid_at DESC, id DESC;",
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_all(pool)
    .await?;

    let breakdown_rows = sqlx::query_as::<_, ItemTypeSumRow>(
        "SELECT ii.item_type, COALESCE(SUM(ii.line_total), 0) AS amount
         FROM invoice_items ii
         INNER JOIN invoices i ON i.id = ii.invoice_id
         WHERE i.status = 'PAID'
           AND i.paid_at IS NOT NULL
           AND substr(i.paid_at, 1, 10) >= ?1
           AND substr(i.paid_at, 1, 10) <= ?2
         GROUP BY ii.item_type;",
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_all(pool)
    .await?;

    let mut total: i64 = 0;
    let mut cash: i64 = 0;
    let mut qris: i64 = 0;
    let mut transfer: i64 = 0;
    let mut subtotal_sum: i64 = 0;
    let mut discount_sum: i64 = 0;
    let mut rows = Vec::with_capacity(invoice_rows.len());

    for row in invoice_rows {
        total = checked_add_i64(total, row.total_amount)?;
        subtotal_sum = checked_add_i64(subtotal_sum, row.subtotal)?;
        discount_sum = checked_add_i64(discount_sum, row.discount_amount)?;

        let method_label = match PaymentMethod::parse(&row.payment_method) {
            Some(method) => match method {
                PaymentMethod::Cash => {
                    cash = checked_add_i64(cash, row.total_amount)?;
                    method.display_id().to_string()
                }
                PaymentMethod::Qris => {
                    qris = checked_add_i64(qris, row.total_amount)?;
                    method.display_id().to_string()
                }
                PaymentMethod::Transfer => {
                    transfer = checked_add_i64(transfer, row.total_amount)?;
                    method.display_id().to_string()
                }
            },
            None => {
                return Err(AppError::Internal(
                    "Metode pembayaran pada tagihan lunas tidak valid.".to_string(),
                ));
            }
        };

        rows.push(RevenueReportRow {
            paid_date: row.paid_date,
            invoice_number: row.invoice_number,
            method_label,
            subtotal: row.subtotal,
            discount_amount: row.discount_amount,
            total_amount: row.total_amount,
        });
    }

    let mut service_total: i64 = 0;
    let mut medicine_total: i64 = 0;
    for item in breakdown_rows {
        match item.item_type.as_str() {
            "SERVICE" => service_total = checked_add_i64(service_total, item.amount)?,
            "MEDICINE" => medicine_total = checked_add_i64(medicine_total, item.amount)?,
            _ => {
                return Err(AppError::Internal(
                    "Jenis item tagihan tidak dikenali pada laporan pendapatan.".to_string(),
                ));
            }
        }
    }

    Ok(RevenueReportData {
        total,
        cash,
        qris,
        transfer,
        service_total,
        medicine_total,
        subtotal_sum,
        discount_sum,
        rows,
    })
}

pub async fn load_stock_report(pool: &SqlitePool) -> Result<StockReportData, AppError> {
    let today = today_wib();
    let cutoff = today_wib_plus_days(EXPIRING_SOON_DAYS);

    let low_rows = sqlx::query_as::<_, LowStockDbRow>(
        "SELECT m.code,
                m.name,
                m.unit,
                COALESCE(SUM(CASE WHEN b.expiry_date >= ?1 THEN b.qty_remaining ELSE 0 END), 0) AS active_stock,
                m.min_stock,
                MIN(CASE WHEN b.qty_remaining > 0 AND b.expiry_date >= ?1 THEN b.expiry_date END) AS nearest_expiry
         FROM medicines m
         LEFT JOIN medicine_batches b ON b.medicine_id = m.id
         WHERE m.is_active = 1
         GROUP BY m.id
         HAVING COALESCE(SUM(CASE WHEN b.expiry_date >= ?1 THEN b.qty_remaining ELSE 0 END), 0) <= m.min_stock
         ORDER BY active_stock ASC, m.name ASC;",
    )
    .bind(&today)
    .fetch_all(pool)
    .await?;

    let exp_rows = sqlx::query_as::<_, ExpiringDbRow>(
        "SELECT m.name AS medicine_name,
                b.batch_number,
                b.expiry_date,
                b.qty_remaining,
                m.unit
         FROM medicine_batches b
         INNER JOIN medicines m ON m.id = b.medicine_id
         WHERE b.qty_remaining > 0 AND b.expiry_date <= ?1
         ORDER BY b.expiry_date ASC, b.id ASC;",
    )
    .bind(&cutoff)
    .fetch_all(pool)
    .await?;

    let low_stock_rows = low_rows
        .into_iter()
        .map(|row| StockAlertRowView {
            code: row.code,
            name: row.name,
            unit: row.unit,
            active_stock: row.active_stock,
            min_stock: row.min_stock,
            nearest_expiry: row.nearest_expiry.unwrap_or_else(|| "-".to_string()),
        })
        .collect();

    let expiring_rows = exp_rows
        .into_iter()
        .map(|row| {
            let is_expired = row.expiry_date.as_str() < today.as_str();
            ExpiringAlertRowView {
                medicine_name: row.medicine_name,
                batch_number: row.batch_number,
                expiry_date: row.expiry_date,
                qty_remaining: row.qty_remaining,
                unit: row.unit,
                is_expired,
            }
        })
        .collect();

    Ok(StockReportData {
        low_stock_rows,
        expiring_rows,
    })
}

async fn reports_index(
    user: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ReportsQuery>,
) -> Result<HtmlTemplate<ReportsIndexTemplate>, AppError> {
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Receptionist,
            Role::Assistant,
            Role::Doctor,
        ],
    )?;

    let (start_date, end_date) = parse_date_range(query.start.as_deref(), query.end.as_deref())?;

    let can_visits = user.role.can_view_visits_report();
    let can_revenue = user.role.can_view_revenue_report();
    let can_stock = user.role.can_view_stock_report();

    let visits = if can_visits {
        load_visits_report(&state.pool, &start_date, &end_date).await?
    } else {
        VisitsReportData::default()
    };

    let revenue = if can_revenue {
        load_revenue_report(&state.pool, &start_date, &end_date).await?
    } else {
        RevenueReportData::default()
    };

    let stock = if can_stock {
        load_stock_report(&state.pool).await?
    } else {
        StockReportData::default()
    };

    let revenue_rows = revenue
        .rows
        .into_iter()
        .map(|row| RevenueRowView {
            paid_date: row.paid_date,
            invoice_number: row.invoice_number,
            method_label: row.method_label,
            subtotal_label: format_rupiah(row.subtotal),
            discount_label: format_rupiah(row.discount_amount),
            total_label: format_rupiah(row.total_amount),
        })
        .collect();

    let clinic_name = load_clinic_name(&state.pool).await?;
    let shell = ShellContext::from_user(clinic_name, &user, "reports");

    Ok(HtmlTemplate(ReportsIndexTemplate {
        shell,
        flash_message: None,
        form_error: None,
        start_date,
        end_date,
        can_visits,
        can_revenue,
        can_stock,
        visits_total: visits.total,
        visits_paid: visits.paid,
        visits_cancelled: visits.cancelled,
        visit_rows: visits.rows,
        revenue_total_label: format_rupiah(revenue.total),
        revenue_cash_label: format_rupiah(revenue.cash),
        revenue_qris_label: format_rupiah(revenue.qris),
        revenue_transfer_label: format_rupiah(revenue.transfer),
        revenue_service_label: format_rupiah(revenue.service_total),
        revenue_medicine_label: format_rupiah(revenue.medicine_total),
        revenue_rows,
        low_stock_rows: stock.low_stock_rows,
        expiring_rows: stock.expiring_rows,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_date_range_accepts_valid_and_rejects_invalid() {
        let (s, e) = parse_date_range(Some("2026-01-01"), Some("2026-01-31"))
            .expect("valid range should pass");
        assert_eq!(s, "2026-01-01");
        assert_eq!(e, "2026-01-31");

        assert!(parse_date_range(Some("2026-02-01"), Some("2026-01-31")).is_err());
        assert!(parse_date_range(Some("01-01-2026"), Some("2026-01-31")).is_err());
        assert!(parse_date_range(Some("2026-01-01"), Some("not-a-date")).is_err());
    }

    #[test]
    fn parse_date_range_defaults_empty_to_today() {
        let today = today_wib();
        let (s, e) = parse_date_range(None, Some("")).expect("defaults should pass");
        assert_eq!(s, today);
        assert_eq!(e, today);
    }
}
