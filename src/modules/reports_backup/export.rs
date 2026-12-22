use axum::extract::{Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rust_xlsxwriter::{Format, Workbook};
use serde::Deserialize;

use crate::error::AppError;
use crate::modules::core_auth::audit;
use crate::modules::reports_backup::reports::{
    load_revenue_report, load_stock_report, load_visits_report, parse_date_range,
    RevenueReportData, StockReportData, VisitsReportData,
};
use crate::web::auth::AuthUser;
use crate::web::AppState;

const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const CSV_MIME: &str = "text/csv; charset=utf-8";

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    report_type: Option<String>,
    #[serde(rename = "type")]
    type_alias: Option<String>,
    format: Option<String>,
    start: Option<String>,
    end: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReportKind {
    Visits,
    Revenue,
    Stock,
}

impl ReportKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "visits" => Some(ReportKind::Visits),
            "revenue" => Some(ReportKind::Revenue),
            "stock" => Some(ReportKind::Stock),
            _ => None,
        }
    }

    fn slug(self) -> &'static str {
        match self {
            ReportKind::Visits => "visits",
            ReportKind::Revenue => "revenue",
            ReportKind::Stock => "stock",
        }
    }

    fn label_id(self) -> &'static str {
        match self {
            ReportKind::Visits => "kunjungan",
            ReportKind::Revenue => "pendapatan",
            ReportKind::Stock => "stok",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportFormat {
    Xlsx,
    Csv,
}

impl ExportFormat {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "xlsx" => Some(ExportFormat::Xlsx),
            "csv" => Some(ExportFormat::Csv),
            _ => None,
        }
    }

    fn ext(self) -> &'static str {
        match self {
            ExportFormat::Xlsx => "xlsx",
            ExportFormat::Csv => "csv",
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            ExportFormat::Xlsx => XLSX_MIME,
            ExportFormat::Csv => CSV_MIME,
        }
    }
}

enum ExportPayload {
    Visits(VisitsReportData),
    Revenue(RevenueReportData),
    Stock(StockReportData),
}

pub fn router() -> Router<AppState> {
    Router::new().route("/reports/export", get(export_report))
}

/// Prefix cells starting with spreadsheet formula trigger characters to mitigate CSV injection.
pub fn csv_safe_cell(value: &str) -> String {
    let leading_control = matches!(value.chars().next(), Some('\t' | '\r' | '\n'));
    let leading_formula = matches!(
        value.trim_start().chars().next(),
        Some('=' | '+' | '-' | '@')
    );
    if leading_control || leading_formula {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

fn ensure_export_permission(user: &AuthUser, kind: ReportKind) -> Result<(), AppError> {
    let allowed = match kind {
        ReportKind::Visits => user.role.can_view_visits_report(),
        ReportKind::Revenue => user.role.can_view_revenue_report(),
        ReportKind::Stock => user.role.can_view_stock_report(),
    };
    if allowed {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "Peran akun Anda tidak memiliki izin untuk mengunduh laporan ini.".to_string(),
        ))
    }
}

async fn export_report(
    user: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let raw_type = query
        .report_type
        .as_deref()
        .or(query.type_alias.as_deref())
        .unwrap_or("");
    let kind = ReportKind::parse(raw_type).ok_or_else(|| {
        AppError::Validation(
            "Jenis laporan tidak valid. Pilih visits, revenue, atau stock.".to_string(),
        )
    })?;

    ensure_export_permission(&user, kind)?;

    let raw_format = query.format.as_deref().unwrap_or("");
    let format = ExportFormat::parse(raw_format).ok_or_else(|| {
        AppError::Validation("Format ekspor tidak valid. Pilih xlsx atau csv.".to_string())
    })?;

    let (start_date, end_date) = parse_date_range(query.start.as_deref(), query.end.as_deref())?;

    let payload = match kind {
        ReportKind::Visits => {
            ExportPayload::Visits(load_visits_report(&state.pool, &start_date, &end_date).await?)
        }
        ReportKind::Revenue => {
            ExportPayload::Revenue(load_revenue_report(&state.pool, &start_date, &end_date).await?)
        }
        ReportKind::Stock => ExportPayload::Stock(load_stock_report(&state.pool).await?),
    };

    let bytes = tokio::task::spawn_blocking(move || match format {
        ExportFormat::Xlsx => build_xlsx(payload),
        ExportFormat::Csv => build_csv(payload),
    })
    .await
    .map_err(|err| AppError::Internal(format!("Gagal memproses ekspor laporan: {err}")))??;

    let audit_summary = format!("Ekspor laporan {} ({})", kind.label_id(), format.ext());
    audit::record_audit(
        &state.pool,
        Some(user.user_id),
        "REPORT_EXPORT",
        "report",
        None,
        &audit_summary,
    )
    .await?;

    let filename = format!(
        "laporan-{}-{}-{}.{}",
        kind.slug(),
        start_date,
        end_date,
        format.ext()
    );
    let disposition_value = format!("attachment; filename=\"{filename}\"");
    let content_disposition = HeaderValue::from_str(&disposition_value)
        .map_err(|_| AppError::Internal("Gagal menyusun header unduhan.".to_string()))?;
    let content_type = HeaderValue::from_static(format.content_type());

    let mut response = (StatusCode::OK, bytes).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type);
    headers.insert(header::CONTENT_DISPOSITION, content_disposition);
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok(response)
}

fn xlsx_err(err: rust_xlsxwriter::XlsxError) -> AppError {
    AppError::Internal(format!("Gagal membuat berkas Excel: {err}"))
}

fn csv_err(err: csv::Error) -> AppError {
    AppError::Internal(format!("Gagal membuat berkas CSV: {err}"))
}

fn build_xlsx(payload: ExportPayload) -> Result<Vec<u8>, AppError> {
    let mut workbook = Workbook::new();
    let header_fmt = Format::new().set_bold();
    let int_fmt = Format::new().set_num_format("#,##0");
    let bold_int_fmt = Format::new().set_bold().set_num_format("#,##0");

    match payload {
        ExportPayload::Visits(data) => {
            let sheet = workbook.add_worksheet();
            sheet.set_name("Kunjungan").map_err(xlsx_err)?;

            let headers = ["Tanggal", "No. Antrean", "No. RM", "Nama Pasien", "Status"];
            for (col, title) in headers.iter().enumerate() {
                let col_idx = u16::try_from(col).map_err(|_| {
                    AppError::Internal("Jumlah kolom melebihi batas Excel.".to_string())
                })?;
                sheet
                    .write_string_with_format(0, col_idx, *title, &header_fmt)
                    .map_err(xlsx_err)?;
            }

            for (idx, row) in data.rows.iter().enumerate() {
                let r = u32::try_from(idx + 1).map_err(|_| {
                    AppError::Internal("Jumlah baris melebihi batas Excel.".to_string())
                })?;
                sheet
                    .write_string(r, 0, &row.visit_date)
                    .map_err(xlsx_err)?;
                sheet
                    .write_string(r, 1, &row.queue_number)
                    .map_err(xlsx_err)?;
                sheet.write_string(r, 2, &row.rm_number).map_err(xlsx_err)?;
                sheet
                    .write_string(r, 3, &row.patient_name)
                    .map_err(xlsx_err)?;
                sheet
                    .write_string(r, 4, &row.status_label)
                    .map_err(xlsx_err)?;
            }

            let summary_row = u32::try_from(data.rows.len() + 2).map_err(|_| {
                AppError::Internal("Jumlah baris melebihi batas Excel.".to_string())
            })?;
            sheet
                .write_string_with_format(summary_row, 0, "Total Kunjungan", &header_fmt)
                .map_err(xlsx_err)?;
            sheet
                .write_with_format(summary_row, 1, data.total, &bold_int_fmt)
                .map_err(xlsx_err)?;
            sheet
                .write_string_with_format(summary_row, 2, "Selesai / Lunas", &header_fmt)
                .map_err(xlsx_err)?;
            sheet
                .write_with_format(summary_row, 3, data.paid, &bold_int_fmt)
                .map_err(xlsx_err)?;
            sheet.autofit();
        }
        ExportPayload::Revenue(data) => {
            let sheet = workbook.add_worksheet();
            sheet.set_name("Pendapatan").map_err(xlsx_err)?;

            let headers = [
                "Tanggal Bayar",
                "No. Struk",
                "Metode",
                "Subtotal (Rp)",
                "Diskon (Rp)",
                "Total (Rp)",
            ];
            for (col, title) in headers.iter().enumerate() {
                let col_idx = u16::try_from(col).map_err(|_| {
                    AppError::Internal("Jumlah kolom melebihi batas Excel.".to_string())
                })?;
                sheet
                    .write_string_with_format(0, col_idx, *title, &header_fmt)
                    .map_err(xlsx_err)?;
            }

            for (idx, row) in data.rows.iter().enumerate() {
                let r = u32::try_from(idx + 1).map_err(|_| {
                    AppError::Internal("Jumlah baris melebihi batas Excel.".to_string())
                })?;
                sheet.write_string(r, 0, &row.paid_date).map_err(xlsx_err)?;
                sheet
                    .write_string(r, 1, &row.invoice_number)
                    .map_err(xlsx_err)?;
                sheet
                    .write_string(r, 2, &row.method_label)
                    .map_err(xlsx_err)?;
                sheet
                    .write_with_format(r, 3, row.subtotal, &int_fmt)
                    .map_err(xlsx_err)?;
                sheet
                    .write_with_format(r, 4, row.discount_amount, &int_fmt)
                    .map_err(xlsx_err)?;
                sheet
                    .write_with_format(r, 5, row.total_amount, &int_fmt)
                    .map_err(xlsx_err)?;
            }

            let summary_row = u32::try_from(data.rows.len() + 1).map_err(|_| {
                AppError::Internal("Jumlah baris melebihi batas Excel.".to_string())
            })?;
            sheet
                .write_string_with_format(summary_row, 0, "TOTAL", &header_fmt)
                .map_err(xlsx_err)?;
            sheet
                .write_with_format(summary_row, 3, data.subtotal_sum, &bold_int_fmt)
                .map_err(xlsx_err)?;
            sheet
                .write_with_format(summary_row, 4, data.discount_sum, &bold_int_fmt)
                .map_err(xlsx_err)?;
            sheet
                .write_with_format(summary_row, 5, data.total, &bold_int_fmt)
                .map_err(xlsx_err)?;
            sheet.autofit();
        }
        ExportPayload::Stock(data) => {
            let low_sheet = workbook.add_worksheet();
            low_sheet.set_name("Stok Menipis").map_err(xlsx_err)?;

            let low_headers = [
                "Kode",
                "Nama Obat",
                "Satuan",
                "Stok Aktif",
                "Stok Minimum",
                "Exp. Terdekat",
            ];
            for (col, title) in low_headers.iter().enumerate() {
                let col_idx = u16::try_from(col).map_err(|_| {
                    AppError::Internal("Jumlah kolom melebihi batas Excel.".to_string())
                })?;
                low_sheet
                    .write_string_with_format(0, col_idx, *title, &header_fmt)
                    .map_err(xlsx_err)?;
            }

            for (idx, row) in data.low_stock_rows.iter().enumerate() {
                let r = u32::try_from(idx + 1).map_err(|_| {
                    AppError::Internal("Jumlah baris melebihi batas Excel.".to_string())
                })?;
                low_sheet.write_string(r, 0, &row.code).map_err(xlsx_err)?;
                low_sheet.write_string(r, 1, &row.name).map_err(xlsx_err)?;
                low_sheet.write_string(r, 2, &row.unit).map_err(xlsx_err)?;
                low_sheet
                    .write_with_format(r, 3, row.active_stock, &int_fmt)
                    .map_err(xlsx_err)?;
                low_sheet
                    .write_with_format(r, 4, row.min_stock, &int_fmt)
                    .map_err(xlsx_err)?;
                low_sheet
                    .write_string(r, 5, &row.nearest_expiry)
                    .map_err(xlsx_err)?;
            }
            low_sheet.autofit();

            let exp_sheet = workbook.add_worksheet();
            exp_sheet.set_name("Batch Kedaluwarsa").map_err(xlsx_err)?;

            let exp_headers = [
                "Nama Obat",
                "No. Batch",
                "Tanggal Exp.",
                "Sisa Qty",
                "Satuan",
                "Status",
            ];
            for (col, title) in exp_headers.iter().enumerate() {
                let col_idx = u16::try_from(col).map_err(|_| {
                    AppError::Internal("Jumlah kolom melebihi batas Excel.".to_string())
                })?;
                exp_sheet
                    .write_string_with_format(0, col_idx, *title, &header_fmt)
                    .map_err(xlsx_err)?;
            }

            for (idx, row) in data.expiring_rows.iter().enumerate() {
                let r = u32::try_from(idx + 1).map_err(|_| {
                    AppError::Internal("Jumlah baris melebihi batas Excel.".to_string())
                })?;
                let status = if row.is_expired {
                    "Kedaluwarsa"
                } else {
                    "Segera Kedaluwarsa"
                };
                exp_sheet
                    .write_string(r, 0, &row.medicine_name)
                    .map_err(xlsx_err)?;
                exp_sheet
                    .write_string(r, 1, &row.batch_number)
                    .map_err(xlsx_err)?;
                exp_sheet
                    .write_string(r, 2, &row.expiry_date)
                    .map_err(xlsx_err)?;
                exp_sheet
                    .write_with_format(r, 3, row.qty_remaining, &int_fmt)
                    .map_err(xlsx_err)?;
                exp_sheet.write_string(r, 4, &row.unit).map_err(xlsx_err)?;
                exp_sheet.write_string(r, 5, status).map_err(xlsx_err)?;
            }
            exp_sheet.autofit();
        }
    }

    workbook.save_to_buffer().map_err(xlsx_err)
}

fn build_csv(payload: ExportPayload) -> Result<Vec<u8>, AppError> {
    let mut writer = csv::Writer::from_writer(Vec::new());

    match payload {
        ExportPayload::Visits(data) => {
            writer
                .write_record(["Tanggal", "No. Antrean", "No. RM", "Nama Pasien", "Status"])
                .map_err(csv_err)?;
            for row in data.rows {
                writer
                    .write_record([
                        csv_safe_cell(&row.visit_date),
                        csv_safe_cell(&row.queue_number),
                        csv_safe_cell(&row.rm_number),
                        csv_safe_cell(&row.patient_name),
                        csv_safe_cell(&row.status_label),
                    ])
                    .map_err(csv_err)?;
            }
        }
        ExportPayload::Revenue(data) => {
            writer
                .write_record([
                    "Tanggal Bayar",
                    "No. Struk",
                    "Metode",
                    "Subtotal (Rp)",
                    "Diskon (Rp)",
                    "Total (Rp)",
                ])
                .map_err(csv_err)?;
            for row in data.rows {
                writer
                    .write_record([
                        csv_safe_cell(&row.paid_date),
                        csv_safe_cell(&row.invoice_number),
                        csv_safe_cell(&row.method_label),
                        row.subtotal.to_string(),
                        row.discount_amount.to_string(),
                        row.total_amount.to_string(),
                    ])
                    .map_err(csv_err)?;
            }
        }
        ExportPayload::Stock(data) => {
            writer
                .write_record([
                    "Kategori",
                    "Kode",
                    "Nama Obat",
                    "No. Batch",
                    "Tanggal Exp.",
                    "Qty",
                    "Stok Minimum",
                    "Satuan",
                    "Status",
                ])
                .map_err(csv_err)?;
            for row in data.low_stock_rows {
                writer
                    .write_record([
                        "STOK_MENIPIS".to_string(),
                        csv_safe_cell(&row.code),
                        csv_safe_cell(&row.name),
                        String::new(),
                        csv_safe_cell(&row.nearest_expiry),
                        row.active_stock.to_string(),
                        row.min_stock.to_string(),
                        csv_safe_cell(&row.unit),
                        "Menipis".to_string(),
                    ])
                    .map_err(csv_err)?;
            }
            for row in data.expiring_rows {
                let status = if row.is_expired {
                    "Kedaluwarsa"
                } else {
                    "Segera Kedaluwarsa"
                };
                writer
                    .write_record([
                        "BATCH_EXP".to_string(),
                        String::new(),
                        csv_safe_cell(&row.medicine_name),
                        csv_safe_cell(&row.batch_number),
                        csv_safe_cell(&row.expiry_date),
                        row.qty_remaining.to_string(),
                        String::new(),
                        csv_safe_cell(&row.unit),
                        status.to_string(),
                    ])
                    .map_err(csv_err)?;
            }
        }
    }

    writer
        .into_inner()
        .map_err(|err| AppError::Internal(format!("Gagal menyelesaikan berkas CSV: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_safe_cell_neutralizes_formula_injection() {
        assert_eq!(csv_safe_cell("=SUM(A1:A2)"), "'=SUM(A1:A2)");
        assert_eq!(csv_safe_cell("+1+2"), "'+1+2");
        assert_eq!(csv_safe_cell("-100"), "'-100");
        assert_eq!(csv_safe_cell("@cmd"), "'@cmd");
        assert_eq!(csv_safe_cell("\tcmd"), "'\tcmd");
        assert_eq!(csv_safe_cell("\rcmd"), "'\rcmd");
        assert_eq!(csv_safe_cell("Budi Santoso"), "Budi Santoso");
        assert_eq!(csv_safe_cell("15000"), "15000");
        assert_eq!(csv_safe_cell(""), "");
    }

    #[test]
    fn report_kind_and_format_parse_strictly() {
        assert_eq!(ReportKind::parse("visits"), Some(ReportKind::Visits));
        assert_eq!(ReportKind::parse("REVENUE"), Some(ReportKind::Revenue));
        assert_eq!(ReportKind::parse("stock"), Some(ReportKind::Stock));
        assert_eq!(ReportKind::parse("patients"), None);

        assert_eq!(ExportFormat::parse("xlsx"), Some(ExportFormat::Xlsx));
        assert_eq!(ExportFormat::parse("CSV"), Some(ExportFormat::Csv));
        assert_eq!(ExportFormat::parse("pdf"), None);
    }
}
