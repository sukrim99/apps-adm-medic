use sqlx::{FromRow, SqlitePool};

use crate::domain::{
    now_wib, today_wib, InvoiceStatus, PaymentMethod, UserId, VisitId, VisitStatus,
};
use crate::error::AppError;

#[derive(Debug, Clone, FromRow)]
pub struct PendingBillingRow {
    pub visit_id: i64,
    pub queue_number: String,
    pub rm_number: String,
    pub patient_name: String,
    pub total_amount: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct PaidInvoiceRow {
    pub invoice_id: i64,
    pub visit_id: i64,
    pub invoice_number: String,
    pub rm_number: String,
    pub patient_name: String,
    pub total_amount: i64,
    pub payment_method: Option<String>,
    pub paid_at: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct VisitBillingHeaderRow {
    pub visit_id: i64,
    pub queue_number: String,
    pub visit_status: String,
    pub rm_number: String,
    pub patient_name: String,
    pub gender: String,
    pub birth_date: String,
    pub latest_letter_id: Option<i64>,
    pub invoice_id: Option<i64>,
    pub invoice_number: Option<String>,
    pub invoice_status: Option<String>,
    pub subtotal: i64,
    pub discount_amount: i64,
    pub total_amount: i64,
    pub paid_amount: i64,
    pub change_amount: i64,
    pub payment_method: Option<String>,
    pub paid_at: Option<String>,
    pub cashier_name: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct InvoiceDetailRow {
    pub invoice_id: i64,
    pub visit_id: i64,
    pub invoice_number: String,
    pub invoice_status: String,
    pub patient_name: String,
    pub rm_number: String,
    pub payment_method: Option<String>,
    pub paid_at: Option<String>,
    pub subtotal: i64,
    pub discount_amount: i64,
    pub total_amount: i64,
    pub paid_amount: i64,
    pub change_amount: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct InvoiceItemRow {
    pub item_type: String,
    pub item_name: String,
    pub qty: i64,
    pub unit_price: i64,
    pub line_total: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct ServiceTariffRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub price: i64,
    pub is_active: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaymentResult {
    pub invoice_id: i64,
    pub total_amount: i64,
    pub change_amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoidInvoiceResult {
    pub stock_returned: bool,
    pub batches_restored: usize,
}

pub fn format_tariff_code(seq: i64) -> String {
    format!("JS-{seq:03}")
}

pub fn format_invoice_number(today_iso: &str, seq: i64) -> String {
    let date_compact = today_iso.replace('-', "");
    format!("INV-{date_compact}-{seq:03}")
}

pub fn calculate_payment(
    subtotal: i64,
    discount: i64,
    paid: i64,
    method: PaymentMethod,
) -> Result<(i64, i64), AppError> {
    if subtotal < 0 {
        return Err(AppError::Validation(
            "Subtotal tagihan tidak boleh negatif.".to_string(),
        ));
    }
    if discount < 0 {
        return Err(AppError::Validation(
            "Diskon tidak boleh negatif.".to_string(),
        ));
    }
    if discount > subtotal {
        return Err(AppError::Validation(
            "Diskon tidak boleh melebihi subtotal tagihan.".to_string(),
        ));
    }

    let total_amount = subtotal.checked_sub(discount).ok_or_else(|| {
        AppError::Validation("Perhitungan total tagihan tidak valid.".to_string())
    })?;

    if paid < total_amount {
        return Err(AppError::Validation(
            "Jumlah bayar kurang dari total tagihan yang harus dibayar.".to_string(),
        ));
    }

    let change_amount = match method {
        PaymentMethod::Cash | PaymentMethod::Qris | PaymentMethod::Transfer => {
            paid.checked_sub(total_amount).ok_or_else(|| {
                AppError::Validation("Perhitungan kembalian tidak valid.".to_string())
            })?
        }
    };

    Ok((total_amount, change_amount))
}

pub async fn list_pending_billing(pool: &SqlitePool) -> Result<Vec<PendingBillingRow>, AppError> {
    let rows = sqlx::query_as::<_, PendingBillingRow>(
        "SELECT v.id AS visit_id,
                v.queue_number,
                p.rm_number,
                p.full_name AS patient_name,
                COALESCE(
                    (SELECT SUM(ii.line_total) FROM invoice_items ii WHERE ii.invoice_id = i.id),
                    0
                ) AS total_amount
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         LEFT JOIN invoices i ON i.visit_id = v.id
         WHERE v.status = 'DISPENSED'
         ORDER BY v.updated_at ASC, v.id ASC;",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_paid_today(
    pool: &SqlitePool,
    today_iso: &str,
) -> Result<Vec<PaidInvoiceRow>, AppError> {
    let rows = sqlx::query_as::<_, PaidInvoiceRow>(
        "SELECT i.id AS invoice_id,
                i.visit_id,
                i.invoice_number,
                p.rm_number,
                p.full_name AS patient_name,
                i.total_amount,
                i.payment_method,
                i.paid_at
         FROM invoices i
         INNER JOIN visits v ON v.id = i.visit_id
         INNER JOIN patients p ON p.id = v.patient_id
         WHERE i.status = 'PAID' AND substr(i.paid_at, 1, 10) = ?1
         ORDER BY i.paid_at DESC, i.id DESC;",
    )
    .bind(today_iso)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_visit_billing_header(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Option<VisitBillingHeaderRow>, AppError> {
    let row = sqlx::query_as::<_, VisitBillingHeaderRow>(
        "SELECT v.id AS visit_id,
                v.queue_number,
                v.status AS visit_status,
                p.rm_number,
                p.full_name AS patient_name,
                p.gender,
                p.birth_date,
                (SELECT ml.id FROM medical_letters ml WHERE ml.visit_id = v.id ORDER BY ml.id DESC LIMIT 1) AS latest_letter_id,
                i.id AS invoice_id,
                i.invoice_number,
                i.status AS invoice_status,
                COALESCE(i.subtotal, 0) AS subtotal,
                COALESCE(i.discount_amount, 0) AS discount_amount,
                COALESCE(i.total_amount, 0) AS total_amount,
                COALESCE(i.paid_amount, 0) AS paid_amount,
                COALESCE(i.change_amount, 0) AS change_amount,
                i.payment_method,
                i.paid_at,
                u.full_name AS cashier_name
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         LEFT JOIN invoices i ON i.visit_id = v.id
         LEFT JOIN users u ON u.id = i.cashier_id
         WHERE v.id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn get_invoice_detail_by_id(
    pool: &SqlitePool,
    invoice_id: i64,
) -> Result<Option<InvoiceDetailRow>, AppError> {
    let row = sqlx::query_as::<_, InvoiceDetailRow>(
        "SELECT i.id AS invoice_id,
                i.visit_id,
                i.invoice_number,
                i.status AS invoice_status,
                p.full_name AS patient_name,
                p.rm_number,
                i.payment_method,
                i.paid_at,
                i.subtotal,
                i.discount_amount,
                i.total_amount,
                i.paid_amount,
                i.change_amount
         FROM invoices i
         INNER JOIN visits v ON v.id = i.visit_id
         INNER JOIN patients p ON p.id = v.patient_id
         WHERE i.id = ?1;",
    )
    .bind(invoice_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn list_invoice_items(
    pool: &SqlitePool,
    invoice_id: i64,
) -> Result<Vec<InvoiceItemRow>, AppError> {
    let rows = sqlx::query_as::<_, InvoiceItemRow>(
        "SELECT item_type, item_name, qty, unit_price, line_total
         FROM invoice_items
         WHERE invoice_id = ?1
         ORDER BY CASE WHEN item_type = 'SERVICE' THEN 0 ELSE 1 END, id ASC;",
    )
    .bind(invoice_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn pay_invoice(
    pool: &SqlitePool,
    visit_id: VisitId,
    discount_amount: i64,
    paid_amount: i64,
    method: PaymentMethod,
    actor_id: UserId,
) -> Result<PaymentResult, AppError> {
    let now = now_wib();
    let today = today_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let visit_status_raw: Option<String> =
        sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(visit_status_str) = visit_status_raw else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };

    let current_status = VisitStatus::parse(&visit_status_str)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;

    match current_status {
        VisitStatus::Dispensed => {}
        VisitStatus::Paid => {
            return Err(AppError::Conflict(
                "Kunjungan ini sudah dibayar lunas.".to_string(),
            ));
        }
        VisitStatus::Cancelled => {
            return Err(AppError::Conflict(
                "Kunjungan yang sudah dibatalkan tidak dapat dibayar.".to_string(),
            ));
        }
        VisitStatus::Registered | VisitStatus::VitalsDone | VisitStatus::Examined => {
            return Err(AppError::Conflict(
                "Pembayaran hanya dapat diproses setelah obat diserahkan (status Siap Bayar)."
                    .to_string(),
            ));
        }
    }

    if !current_status.can_transition_to(VisitStatus::Paid) {
        return Err(AppError::Conflict(
            "Status kunjungan tidak dapat diubah menjadi Selesai.".to_string(),
        ));
    }

    let existing_invoice: Option<(i64, String, String)> =
        sqlx::query_as("SELECT id, invoice_number, status FROM invoices WHERE visit_id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;

    let (invoice_id, invoice_number) = match existing_invoice {
        Some((id, inv_no, status_raw)) => {
            let status = InvoiceStatus::parse(&status_raw)
                .ok_or_else(|| AppError::Internal("Status tagihan tidak dikenali.".to_string()))?;
            match status {
                InvoiceStatus::Unpaid | InvoiceStatus::Void => (id, inv_no),
                InvoiceStatus::Paid => {
                    return Err(AppError::Conflict(
                        "Tagihan untuk kunjungan ini sudah lunas.".to_string(),
                    ));
                }
            }
        }
        None => {
            let date_compact = today.replace('-', "");
            let prefix = format!("INV-{date_compact}-");
            let pattern = format!("{prefix}%");
            let existing_numbers: Vec<String> = sqlx::query_scalar(
                "SELECT invoice_number FROM invoices WHERE invoice_number LIKE ?1;",
            )
            .bind(&pattern)
            .fetch_all(&mut *tx)
            .await?;
            let next_seq = existing_numbers
                .iter()
                .filter_map(|num| num.strip_prefix(&prefix))
                .filter_map(|s| s.parse::<i64>().ok())
                .max()
                .unwrap_or(0)
                + 1;
            let invoice_number = format_invoice_number(&today, next_seq);

            let res = sqlx::query(
                "INSERT INTO invoices (
                    invoice_number, visit_id, subtotal, discount_amount, total_amount,
                    paid_amount, change_amount, status, created_at
                ) VALUES (?1, ?2, 0, 0, 0, 0, 0, 'UNPAID', ?3);",
            )
            .bind(&invoice_number)
            .bind(visit_id.0)
            .bind(&now)
            .execute(&mut *tx)
            .await?;
            (res.last_insert_rowid(), invoice_number)
        }
    };

    let subtotal: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(line_total), 0) FROM invoice_items WHERE invoice_id = ?1;",
    )
    .bind(invoice_id)
    .fetch_one(&mut *tx)
    .await?;

    let (total_amount, change_amount) =
        calculate_payment(subtotal, discount_amount, paid_amount, method)?;

    let inv_upd = sqlx::query(
        "UPDATE invoices
         SET subtotal = ?1,
             discount_amount = ?2,
             total_amount = ?3,
             paid_amount = ?4,
             change_amount = ?5,
             payment_method = ?6,
             status = 'PAID',
             cashier_id = ?7,
             paid_at = ?8
         WHERE id = ?9 AND status IN ('UNPAID', 'VOID');",
    )
    .bind(subtotal)
    .bind(discount_amount)
    .bind(total_amount)
    .bind(paid_amount)
    .bind(change_amount)
    .bind(method.as_str())
    .bind(actor_id.0)
    .bind(&now)
    .bind(invoice_id)
    .execute(&mut *tx)
    .await?;
    if inv_upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status tagihan berubah saat diproses. Silakan muat ulang halaman.".to_string(),
        ));
    }

    let visit_upd = sqlx::query(
        "UPDATE visits SET status = 'PAID', updated_at = ?1 WHERE id = ?2 AND status = 'DISPENSED';",
    )
    .bind(&now)
    .bind(visit_id.0)
    .execute(&mut *tx)
    .await?;
    if visit_upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status kunjungan berubah saat pembayaran diproses. Silakan muat ulang halaman."
                .to_string(),
        ));
    }

    let summary = format!(
        "Pembayaran {invoice_number} selesai (metode={}, total=Rp {total_amount})",
        method.as_str()
    );
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'INVOICE_PAY', 'invoice', ?2, ?3, ?4);",
    )
    .bind(actor_id.0)
    .bind(invoice_id)
    .bind(&summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(PaymentResult {
        invoice_id,
        total_amount,
        change_amount,
    })
}

pub async fn has_dispensed_prescription(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<bool, AppError> {
    let exists: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM prescriptions WHERE visit_id = ?1 AND status = 'DISPENSED' LIMIT 1;",
    )
    .bind(visit_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(exists.is_some())
}

async fn restore_dispensed_prescription_on_void(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    visit_id: VisitId,
    trimmed_reason: &str,
    actor_id: UserId,
    now: &str,
) -> Result<Option<usize>, AppError> {
    let rx_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM prescriptions WHERE visit_id = ?1 AND status = 'DISPENSED' LIMIT 1;",
    )
    .bind(visit_id.0)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(rx_id) = rx_id else {
        return Ok(None);
    };

    #[derive(FromRow)]
    struct DispenseMovementRow {
        medicine_id: i64,
        batch_id: Option<i64>,
        qty_delta: i64,
    }

    // Fetch only DISPENSE_OUT movements from the latest dispense cycle (anti-double-return).
    let movements = sqlx::query_as::<_, DispenseMovementRow>(
        "SELECT medicine_id, batch_id, qty_delta
         FROM stock_movements
         WHERE movement_type = 'DISPENSE_OUT'
           AND reference_type = 'prescription'
           AND reference_id = ?1
           AND id > COALESCE(
             (SELECT MAX(id) FROM stock_movements
              WHERE movement_type = 'ADJUSTMENT_IN'
                AND reference_type IN ('invoice_void_return', 'prescription')
                AND reference_id = ?1),
             0
           )
         ORDER BY id ASC;",
    )
    .bind(rx_id)
    .fetch_all(&mut **tx)
    .await?;

    let item_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM prescription_items WHERE prescription_id = ?1;")
            .bind(rx_id)
            .fetch_one(&mut **tx)
            .await?;
    if item_count > 0 && movements.is_empty() {
        return Err(AppError::Internal(
            "Catatan mutasi penyerahan obat tidak ditemukan untuk retur stok.".to_string(),
        ));
    }

    let movement_reason = format!("Retur obat pembatalan pembayaran (VOID): {trimmed_reason}");
    for mv in &movements {
        let batch_id = mv.batch_id.ok_or_else(|| {
            AppError::Internal("Referensi batch pada mutasi penyerahan obat kosong.".to_string())
        })?;
        let restore_qty = mv
            .qty_delta
            .checked_neg()
            .filter(|&q| q > 0)
            .ok_or_else(|| {
                AppError::Internal("Nilai mutasi retur stok tidak valid.".to_string())
            })?;

        let batch_upd = sqlx::query(
            "UPDATE medicine_batches SET qty_remaining = qty_remaining + ?1 WHERE id = ?2;",
        )
        .bind(restore_qty)
        .bind(batch_id)
        .execute(&mut **tx)
        .await?;
        if batch_upd.rows_affected() != 1 {
            return Err(AppError::Internal(
                "Batch obat untuk retur stok tidak ditemukan.".to_string(),
            ));
        }

        sqlx::query(
            "INSERT INTO stock_movements (
                medicine_id, batch_id, movement_type, qty_delta,
                reference_type, reference_id, reason, created_by, created_at
            )
            VALUES (?1, ?2, 'ADJUSTMENT_IN', ?3, 'invoice_void_return', ?4, ?5, ?6, ?7);",
        )
        .bind(mv.medicine_id)
        .bind(batch_id)
        .bind(restore_qty)
        .bind(rx_id)
        .bind(&movement_reason)
        .bind(actor_id.0)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    }

    let rx_upd = sqlx::query(
        "UPDATE prescriptions
         SET status = 'PENDING', dispensed_by = NULL, dispensed_at = NULL
         WHERE id = ?1 AND status = 'DISPENSED';",
    )
    .bind(rx_id)
    .execute(&mut **tx)
    .await?;
    if rx_upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status resep berubah saat retur obat diproses. Silakan muat ulang halaman."
                .to_string(),
        ));
    }

    Ok(Some(movements.len()))
}

pub async fn void_invoice(
    pool: &SqlitePool,
    visit_id: VisitId,
    reason: &str,
    return_stock: bool,
    actor_id: UserId,
) -> Result<VoidInvoiceResult, AppError> {
    let trimmed_reason = reason.trim();
    if trimmed_reason.is_empty() {
        return Err(AppError::Validation(
            "Alasan pembatalan pembayaran wajib diisi.".to_string(),
        ));
    }

    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let visit_status_raw: Option<String> =
        sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(visit_status_str) = visit_status_raw else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };

    let current_visit_status = VisitStatus::parse(&visit_status_str)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
    if current_visit_status != VisitStatus::Paid {
        return Err(AppError::Conflict(
            "Hanya pembayaran untuk kunjungan berstatus Selesai (Lunas) yang dapat dibatalkan."
                .to_string(),
        ));
    }

    #[derive(FromRow)]
    struct InvoiceForVoidRow {
        id: i64,
        invoice_number: String,
        status: String,
        payment_method: Option<String>,
        total_amount: i64,
        discount_amount: i64,
        paid_amount: i64,
        change_amount: i64,
        cashier_id: Option<i64>,
    }

    let invoice_row = sqlx::query_as::<_, InvoiceForVoidRow>(
        "SELECT id, invoice_number, status, payment_method, total_amount,
                discount_amount, paid_amount, change_amount, cashier_id
         FROM invoices WHERE visit_id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(inv) = invoice_row else {
        return Err(AppError::Conflict(
            "Tagihan untuk kunjungan ini belum ditemukan.".to_string(),
        ));
    };

    let invoice_status = InvoiceStatus::parse(&inv.status)
        .ok_or_else(|| AppError::Internal("Status tagihan tidak dikenali.".to_string()))?;
    if invoice_status != InvoiceStatus::Paid {
        return Err(AppError::Conflict(
            "Hanya tagihan berstatus Lunas yang dapat dibatalkan.".to_string(),
        ));
    }

    let old_method = inv.payment_method.unwrap_or_else(|| "-".to_string());
    let old_cashier_label = match inv.cashier_id {
        Some(id) => format!("#{id}"),
        None => "-".to_string(),
    };

    let inv_upd = sqlx::query(
        "UPDATE invoices
         SET status = 'VOID',
             paid_amount = 0,
             change_amount = 0,
             payment_method = NULL,
             paid_at = NULL,
             cashier_id = NULL
         WHERE id = ?1 AND status = 'PAID';",
    )
    .bind(inv.id)
    .execute(&mut *tx)
    .await?;
    if inv_upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status tagihan berubah saat dibatalkan. Silakan muat ulang halaman.".to_string(),
        ));
    }

    let (next_visit_status, stock_returned, batches_restored) = if return_stock {
        match restore_dispensed_prescription_on_void(
            &mut tx,
            visit_id,
            trimmed_reason,
            actor_id,
            &now,
        )
        .await?
        {
            Some(count) => (VisitStatus::Examined, true, count),
            None => (VisitStatus::Dispensed, false, 0),
        }
    } else {
        (VisitStatus::Dispensed, false, 0)
    };

    let visit_upd = sqlx::query(
        "UPDATE visits SET status = ?1, updated_at = ?2 WHERE id = ?3 AND status = 'PAID';",
    )
    .bind(next_visit_status.as_str())
    .bind(&now)
    .bind(visit_id.0)
    .execute(&mut *tx)
    .await?;
    if visit_upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status kunjungan berubah saat pembayaran dibatalkan. Silakan muat ulang halaman."
                .to_string(),
        ));
    }

    // Structured PHI-free summary: never store free-text reason in immutable audit_logs.
    let summary = if stock_returned {
        format!(
            "Pembayaran {} dibatalkan untuk koreksi (metode={old_method}, total=Rp {}, diskon=Rp {}, bayar=Rp {}, kembali=Rp {}, kasir={old_cashier_label}, stock_returned=true, batches_restored={batches_restored})",
            inv.invoice_number, inv.total_amount, inv.discount_amount, inv.paid_amount, inv.change_amount
        )
    } else {
        format!(
            "Pembayaran {} dibatalkan untuk koreksi (metode={old_method}, total=Rp {}, diskon=Rp {}, bayar=Rp {}, kembali=Rp {}, kasir={old_cashier_label})",
            inv.invoice_number, inv.total_amount, inv.discount_amount, inv.paid_amount, inv.change_amount
        )
    };
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'INVOICE_VOID', 'invoice', ?2, ?3, ?4);",
    )
    .bind(actor_id.0)
    .bind(inv.id)
    .bind(&summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(VoidInvoiceResult {
        stock_returned,
        batches_restored,
    })
}

pub async fn list_service_tariffs(pool: &SqlitePool) -> Result<Vec<ServiceTariffRow>, AppError> {
    let rows = sqlx::query_as::<_, ServiceTariffRow>(
        "SELECT id, code, name, price, is_active
         FROM service_tariffs
         ORDER BY code ASC, id ASC;",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn create_service_tariff(
    pool: &SqlitePool,
    raw_code: &str,
    name: &str,
    price: i64,
    actor_id: UserId,
) -> Result<i64, AppError> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(AppError::Validation(
            "Nama tarif jasa wajib diisi.".to_string(),
        ));
    }
    if price < 0 {
        return Err(AppError::Validation(
            "Harga tarif jasa tidak boleh negatif.".to_string(),
        ));
    }

    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let code = if raw_code.trim().is_empty() {
        let existing_codes: Vec<String> =
            sqlx::query_scalar("SELECT code FROM service_tariffs WHERE code LIKE 'JS-%';")
                .fetch_all(&mut *tx)
                .await?;
        let next_seq = existing_codes
            .iter()
            .filter_map(|c| c.strip_prefix("JS-"))
            .filter_map(|s| s.parse::<i64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        format_tariff_code(next_seq)
    } else {
        raw_code.trim().to_ascii_uppercase()
    };

    let res = sqlx::query(
        "INSERT INTO service_tariffs (code, name, price, is_active)
         VALUES (?1, ?2, ?3, 1);",
    )
    .bind(&code)
    .bind(trimmed_name)
    .bind(price)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("Kode tarif jasa tersebut sudah digunakan.".to_string())
        }
        other => AppError::Database(other),
    })?;

    let tariff_id = res.last_insert_rowid();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'TARIFF_CREATE', 'service_tariff', ?2, 'Tarif jasa baru ditambahkan', ?3);",
    )
    .bind(actor_id.0)
    .bind(tariff_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(tariff_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculate_payment_cash_with_discount_and_change() {
        let (total, change) = calculate_payment(100_000, 15_000, 100_000, PaymentMethod::Cash)
            .expect("valid cash payment");
        assert_eq!(total, 85_000);
        assert_eq!(change, 15_000);
    }

    #[test]
    fn calculate_payment_qris_and_transfer_exact_amount() {
        let (total_qris, change_qris) =
            calculate_payment(50_000, 5_000, 45_000, PaymentMethod::Qris)
                .expect("valid qris payment");
        assert_eq!(total_qris, 45_000);
        assert_eq!(change_qris, 0);

        let (total_trf, change_trf) = calculate_payment(75_000, 0, 75_000, PaymentMethod::Transfer)
            .expect("valid transfer payment");
        assert_eq!(total_trf, 75_000);
        assert_eq!(change_trf, 0);
    }

    #[test]
    fn calculate_payment_rejects_zero_paid_for_qris_and_transfer() {
        assert!(matches!(
            calculate_payment(50_000, 0, 0, PaymentMethod::Qris),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            calculate_payment(50_000, 0, 0, PaymentMethod::Transfer),
            Err(AppError::Validation(_))
        ));
    }

    #[test]
    fn calculate_payment_rejects_invalid_amounts() {
        assert!(matches!(
            calculate_payment(-1, 0, 0, PaymentMethod::Cash),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            calculate_payment(10_000, -500, 20_000, PaymentMethod::Cash),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            calculate_payment(10_000, 15_000, 10_000, PaymentMethod::Cash),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            calculate_payment(20_000, 5_000, 10_000, PaymentMethod::Cash),
            Err(AppError::Validation(_))
        ));
    }

    #[test]
    fn formats_tariff_and_invoice_codes() {
        assert_eq!(format_tariff_code(1), "JS-001");
        assert_eq!(format_tariff_code(42), "JS-042");
        assert_eq!(format_invoice_number("2026-12-22", 7), "INV-20261222-007");
    }
}
