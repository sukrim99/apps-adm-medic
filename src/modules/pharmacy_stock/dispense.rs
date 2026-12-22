use askama::Template;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use sqlx::{FromRow, SqlitePool};

use crate::domain::{now_wib, today_wib, PrescriptionStatus, Role, UserId, VisitId, VisitStatus};
use crate::error::AppError;
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

const DISPENSE_ROLES: [Role; 3] = [Role::Admin, Role::Assistant, Role::Doctor];

#[derive(Deserialize)]
pub struct DispenseForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
}

struct PendingPrescriptionView {
    visit_id: i64,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    has_allergies: bool,
    item_count: i64,
    created_at: String,
}

struct DispenseItemView {
    medicine_name: String,
    unit: String,
    qty: i64,
    dosage_instruction: String,
    available_stock: i64,
    is_short: bool,
    batch_plan: String,
}

#[derive(Template)]
#[template(path = "pharmacy/dispense_list.html")]
struct DispenseListTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    items: Vec<PendingPrescriptionView>,
}

#[derive(Template)]
#[template(path = "pharmacy/dispense.html")]
struct DispenseDetailTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    visit_id: i64,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    has_allergies: bool,
    allergies: String,
    prescription_status: String,
    can_dispense: bool,
    has_shortage: bool,
    items: Vec<DispenseItemView>,
}

#[derive(Debug, FromRow)]
struct PendingPrescriptionRow {
    visit_id: i64,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    allergies: String,
    item_count: i64,
    created_at: String,
}

#[derive(Debug, FromRow)]
struct VisitPrescriptionHeaderRow {
    visit_id: i64,
    visit_status: String,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    allergies: String,
    prescription_id: i64,
    prescription_status: String,
}

#[derive(Debug, FromRow)]
struct PrescriptionItemRow {
    medicine_id: i64,
    medicine_name: String,
    unit: String,
    qty: i64,
    dosage_instruction: String,
}

#[derive(Debug, FromRow)]
struct ActiveBatchRow {
    id: i64,
    batch_number: String,
    qty_remaining: i64,
}

#[derive(Debug, FromRow)]
struct VisitStatusRow {
    status: String,
}

#[derive(Debug, FromRow)]
struct PrescriptionLookupRow {
    id: i64,
    status: String,
}

#[derive(Debug, FromRow)]
struct DispenseMovementRow {
    medicine_id: i64,
    batch_id: Option<i64>,
    qty_delta: i64,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/pharmacy/dispense", get(dispense_list))
        .route(
            "/pharmacy/dispense/{visit_id}",
            get(dispense_detail).post(dispense_submit),
        )
}

pub fn plan_fefo_deductions(batches: &[(i64, i64)], needed: i64) -> Result<Vec<(i64, i64)>, i64> {
    if needed <= 0 {
        return Err(0);
    }

    let mut plan = Vec::new();
    let mut remaining_needed = needed;
    let mut total_available: i64 = 0;

    for &(batch_id, qty_remaining) in batches {
        if qty_remaining <= 0 {
            continue;
        }
        total_available = total_available.saturating_add(qty_remaining);
        if remaining_needed > 0 {
            let take = remaining_needed.min(qty_remaining);
            if take > 0 {
                plan.push((batch_id, take));
                remaining_needed -= take;
            }
        }
    }

    if remaining_needed > 0 {
        Err(total_available)
    } else {
        Ok(plan)
    }
}

pub async fn count_pending_prescriptions(pool: &SqlitePool) -> Result<i64, AppError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM prescriptions p
         INNER JOIN visits v ON v.id = p.visit_id
         WHERE p.status = 'PENDING' AND v.status = 'EXAMINED';",
    )
    .fetch_one(pool)
    .await?;
    Ok(count)
}

pub async fn restore_dispensed_stock_on_cancel(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    visit_id: VisitId,
    reason: &str,
    actor_id: UserId,
) -> Result<(), AppError> {
    let maybe_rx = sqlx::query_as::<_, PrescriptionLookupRow>(
        "SELECT id, status FROM prescriptions WHERE visit_id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(&mut **tx)
    .await?;

    let Some(rx) = maybe_rx else {
        return Ok(());
    };

    let status = PrescriptionStatus::parse(&rx.status)
        .ok_or_else(|| AppError::Internal("Status resep tidak dikenal.".to_string()))?;

    match status {
        PrescriptionStatus::Cancelled => return Ok(()),
        PrescriptionStatus::Pending => {}
        PrescriptionStatus::Dispensed => {
            let movements = sqlx::query_as::<_, DispenseMovementRow>(
                "SELECT medicine_id, batch_id, qty_delta
                 FROM stock_movements
                 WHERE movement_type = 'DISPENSE_OUT'
                   AND reference_type = 'prescription'
                   AND reference_id = ?1
                 ORDER BY id ASC;",
            )
            .bind(rx.id)
            .fetch_all(&mut **tx)
            .await?;

            let item_count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM prescription_items WHERE prescription_id = ?1;",
            )
            .bind(rx.id)
            .fetch_one(&mut **tx)
            .await?;
            if item_count > 0 && movements.is_empty() {
                return Err(AppError::Internal(
                    "Catatan mutasi penyerahan obat tidak ditemukan untuk pengembalian stok."
                        .to_string(),
                ));
            }

            let now = now_wib();
            let movement_reason = if reason.trim().is_empty() {
                "Pengembalian stok karena kunjungan dibatalkan"
            } else {
                reason.trim()
            };

            for mv in movements {
                let batch_id = mv.batch_id.ok_or_else(|| {
                    AppError::Internal(
                        "Referensi batch pada mutasi penyerahan obat kosong.".to_string(),
                    )
                })?;
                let restore_qty =
                    mv.qty_delta
                        .checked_neg()
                        .filter(|&q| q > 0)
                        .ok_or_else(|| {
                            AppError::Internal(
                                "Nilai mutasi pengembalian stok tidak valid.".to_string(),
                            )
                        })?;

                let update_res = sqlx::query(
                    "UPDATE medicine_batches
                     SET qty_remaining = qty_remaining + ?1
                     WHERE id = ?2;",
                )
                .bind(restore_qty)
                .bind(batch_id)
                .execute(&mut **tx)
                .await?;

                if update_res.rows_affected() != 1 {
                    return Err(AppError::Internal(
                        "Batch obat untuk pengembalian stok tidak ditemukan.".to_string(),
                    ));
                }

                sqlx::query(
                    "INSERT INTO stock_movements (
                        medicine_id, batch_id, movement_type, qty_delta,
                        reference_type, reference_id, reason, created_by, created_at
                    )
                    VALUES (?1, ?2, 'ADJUSTMENT_IN', ?3, 'prescription', ?4, ?5, ?6, ?7);",
                )
                .bind(mv.medicine_id)
                .bind(batch_id)
                .bind(restore_qty)
                .bind(rx.id)
                .bind(movement_reason)
                .bind(actor_id.0)
                .bind(&now)
                .execute(&mut **tx)
                .await?;
            }
        }
    }

    let upd = sqlx::query(
        "UPDATE prescriptions SET status = 'CANCELLED' WHERE id = ?1 AND status != 'CANCELLED';",
    )
    .bind(rx.id)
    .execute(&mut **tx)
    .await?;
    if upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status resep berubah saat dibatalkan. Silakan muat ulang halaman.".to_string(),
        ));
    }

    Ok(())
}

async fn execute_fefo_dispense(
    pool: &SqlitePool,
    visit_id: VisitId,
    actor_id: UserId,
) -> Result<(), AppError> {
    let today = today_wib();
    let now = now_wib();

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let visit = sqlx::query_as::<_, VisitStatusRow>("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id.0)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;

    let visit_status = VisitStatus::parse(&visit.status)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak valid.".to_string()))?;

    match visit_status {
        VisitStatus::Examined => {}
        VisitStatus::Registered
        | VisitStatus::VitalsDone
        | VisitStatus::Dispensed
        | VisitStatus::Paid
        | VisitStatus::Cancelled => {
            return Err(AppError::Conflict(
                "Kunjungan ini tidak berada pada tahap ambil obat.".to_string(),
            ));
        }
    }

    let rx = sqlx::query_as::<_, PrescriptionLookupRow>(
        "SELECT id, status FROM prescriptions WHERE visit_id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Resep untuk kunjungan ini tidak ditemukan.".to_string()))?;

    let rx_status = PrescriptionStatus::parse(&rx.status)
        .ok_or_else(|| AppError::Internal("Status resep tidak valid.".to_string()))?;

    match rx_status {
        PrescriptionStatus::Pending => {}
        PrescriptionStatus::Dispensed => {
            return Err(AppError::Conflict(
                "Resep ini sudah diserahkan sebelumnya.".to_string(),
            ));
        }
        PrescriptionStatus::Cancelled => {
            return Err(AppError::Conflict(
                "Resep ini sudah dibatalkan.".to_string(),
            ));
        }
    }

    let items = sqlx::query_as::<_, PrescriptionItemRow>(
        "SELECT pi.medicine_id, m.name AS medicine_name, m.unit, pi.qty, pi.dosage_instruction
         FROM prescription_items pi
         INNER JOIN medicines m ON m.id = pi.medicine_id
         WHERE pi.prescription_id = ?1
         ORDER BY pi.id ASC;",
    )
    .bind(rx.id)
    .fetch_all(&mut *tx)
    .await?;

    if items.is_empty() {
        return Err(AppError::Validation(
            "Daftar obat pada resep masih kosong.".to_string(),
        ));
    }

    for item in items {
        if item.qty <= 0 {
            return Err(AppError::Internal(
                "Jumlah obat pada resep tidak valid.".to_string(),
            ));
        }
        let batches = sqlx::query_as::<_, ActiveBatchRow>(
            "SELECT id, batch_number, qty_remaining
             FROM medicine_batches
             WHERE medicine_id = ?1 AND qty_remaining > 0 AND expiry_date >= ?2
             ORDER BY expiry_date ASC, id ASC;",
        )
        .bind(item.medicine_id)
        .bind(&today)
        .fetch_all(&mut *tx)
        .await?;

        let batch_pairs: Vec<(i64, i64)> =
            batches.iter().map(|b| (b.id, b.qty_remaining)).collect();

        let deductions = match plan_fefo_deductions(&batch_pairs, item.qty) {
            Ok(plan) => plan,
            Err(available) => {
                return Err(AppError::Conflict(format!(
                    "Stok {} tidak mencukupi (dibutuhkan {} {}, tersedia {} {}).",
                    item.medicine_name, item.qty, item.unit, available, item.unit
                )));
            }
        };

        for (batch_id, deduct) in deductions {
            let update_res = sqlx::query(
                "UPDATE medicine_batches
                 SET qty_remaining = qty_remaining - ?1
                 WHERE id = ?2 AND qty_remaining >= ?1;",
            )
            .bind(deduct)
            .bind(batch_id)
            .execute(&mut *tx)
            .await?;

            if update_res.rows_affected() != 1 {
                return Err(AppError::Conflict(format!(
                    "Stok {} berubah saat diproses. Silakan coba lagi.",
                    item.medicine_name
                )));
            }

            sqlx::query(
                "INSERT INTO stock_movements (
                    medicine_id, batch_id, movement_type, qty_delta,
                    reference_type, reference_id, reason, created_by, created_at
                )
                VALUES (?1, ?2, 'DISPENSE_OUT', ?3, 'prescription', ?4, 'Penyerahan resep pasien', ?5, ?6);",
            )
            .bind(item.medicine_id)
            .bind(batch_id)
            .bind(-deduct)
            .bind(rx.id)
            .bind(actor_id.0)
            .bind(&now)
            .execute(&mut *tx)
            .await?;
        }
    }

    let rx_update = sqlx::query(
        "UPDATE prescriptions
         SET status = 'DISPENSED', dispensed_by = ?1, dispensed_at = ?2
         WHERE id = ?3 AND status = 'PENDING';",
    )
    .bind(actor_id.0)
    .bind(&now)
    .bind(rx.id)
    .execute(&mut *tx)
    .await?;

    if rx_update.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status resep berubah saat diproses. Silakan muat ulang halaman.".to_string(),
        ));
    }

    if !VisitStatus::Examined.can_transition_to(VisitStatus::Dispensed) {
        return Err(AppError::Conflict(
            "Perubahan status kunjungan tidak diizinkan.".to_string(),
        ));
    }

    let visit_update = sqlx::query(
        "UPDATE visits
         SET status = 'DISPENSED', updated_at = ?1
         WHERE id = ?2 AND status = 'EXAMINED';",
    )
    .bind(&now)
    .bind(visit_id.0)
    .execute(&mut *tx)
    .await?;

    if visit_update.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status kunjungan berubah saat diproses. Silakan muat ulang halaman.".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'STOCK_DISPENSE', 'visit', ?2, 'Penyerahan obat resep pasien selesai', ?3);",
    )
    .bind(actor_id.0)
    .bind(visit_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

async fn render_dispense_detail(
    state: &AppState,
    user: &AuthUser,
    visit_id: VisitId,
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
) -> Result<Response, AppError> {
    let header = sqlx::query_as::<_, VisitPrescriptionHeaderRow>(
        "SELECT v.id AS visit_id,
                v.status AS visit_status,
                v.queue_number,
                pt.rm_number,
                pt.full_name AS patient_name,
                pt.allergies,
                p.id AS prescription_id,
                p.status AS prescription_status
         FROM visits v
         INNER JOIN patients pt ON pt.id = v.patient_id
         INNER JOIN prescriptions p ON p.visit_id = v.id
         WHERE v.id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Resep untuk kunjungan ini tidak ditemukan.".to_string()))?;

    let visit_status = VisitStatus::parse(&header.visit_status)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak valid.".to_string()))?;
    let rx_status = PrescriptionStatus::parse(&header.prescription_status)
        .ok_or_else(|| AppError::Internal("Status resep tidak valid.".to_string()))?;

    let is_actionable = match (visit_status, rx_status) {
        (VisitStatus::Examined, PrescriptionStatus::Pending) => true,
        (VisitStatus::Examined, PrescriptionStatus::Dispensed | PrescriptionStatus::Cancelled)
        | (
            VisitStatus::Registered
            | VisitStatus::VitalsDone
            | VisitStatus::Dispensed
            | VisitStatus::Paid
            | VisitStatus::Cancelled,
            PrescriptionStatus::Pending
            | PrescriptionStatus::Dispensed
            | PrescriptionStatus::Cancelled,
        ) => false,
    };

    let raw_items = sqlx::query_as::<_, PrescriptionItemRow>(
        "SELECT pi.medicine_id, m.name AS medicine_name, m.unit, pi.qty, pi.dosage_instruction
         FROM prescription_items pi
         INNER JOIN medicines m ON m.id = pi.medicine_id
         WHERE pi.prescription_id = ?1
         ORDER BY pi.id ASC;",
    )
    .bind(header.prescription_id)
    .fetch_all(&state.pool)
    .await?;

    let today = today_wib();
    let mut items = Vec::with_capacity(raw_items.len());
    let mut has_shortage = false;

    for item in raw_items {
        let batches = sqlx::query_as::<_, ActiveBatchRow>(
            "SELECT id, batch_number, qty_remaining
             FROM medicine_batches
             WHERE medicine_id = ?1 AND qty_remaining > 0 AND expiry_date >= ?2
             ORDER BY expiry_date ASC, id ASC;",
        )
        .bind(item.medicine_id)
        .bind(&today)
        .fetch_all(&state.pool)
        .await?;

        let available_stock: i64 = batches
            .iter()
            .fold(0i64, |acc, b| acc.saturating_add(b.qty_remaining));

        let (is_short, batch_plan) = if is_actionable {
            let pairs: Vec<(i64, i64)> = batches.iter().map(|b| (b.id, b.qty_remaining)).collect();
            match plan_fefo_deductions(&pairs, item.qty) {
                Ok(plan) => {
                    let labels: Vec<String> = plan
                        .into_iter()
                        .map(|(bid, deduct)| {
                            let batch_no = batches
                                .iter()
                                .find(|b| b.id == bid)
                                .map(|b| b.batch_number.as_str())
                                .unwrap_or("-");
                            format!("{batch_no} (-{deduct})")
                        })
                        .collect();
                    (false, labels.join(", "))
                }
                Err(_) => {
                    has_shortage = true;
                    (true, "Stok aktif kurang".to_string())
                }
            }
        } else {
            let status_note = match rx_status {
                PrescriptionStatus::Dispensed => "Sudah diserahkan",
                PrescriptionStatus::Cancelled => "Dibatalkan",
                PrescriptionStatus::Pending => "-",
            };
            (false, status_note.to_string())
        };

        items.push(DispenseItemView {
            medicine_name: item.medicine_name,
            unit: item.unit,
            qty: item.qty,
            dosage_instruction: item.dosage_instruction,
            available_stock,
            is_short,
            batch_plan,
        });
    }

    let can_dispense = is_actionable && !items.is_empty() && !has_shortage;
    let has_allergies = !header.allergies.trim().is_empty();
    let clinic_name = load_clinic_name(&state.pool).await?;

    Ok((
        status,
        HtmlTemplate(DispenseDetailTemplate {
            shell: ShellContext::from_user(clinic_name, user, "pharmacy"),
            flash_message,
            form_error,
            visit_id: header.visit_id,
            queue_number: header.queue_number,
            rm_number: header.rm_number,
            patient_name: header.patient_name,
            has_allergies,
            allergies: header.allergies,
            prescription_status: rx_status.display_id().to_string(),
            can_dispense,
            has_shortage,
            items,
        }),
    )
        .into_response())
}

pub async fn dispense_list(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(&user, &DISPENSE_ROLES)?;

    let clinic_name = load_clinic_name(&state.pool).await?;
    let rows = sqlx::query_as::<_, PendingPrescriptionRow>(
        "SELECT v.id AS visit_id,
                v.queue_number,
                pt.rm_number,
                pt.full_name AS patient_name,
                pt.allergies,
                COUNT(pi.id) AS item_count,
                p.created_at
         FROM prescriptions p
         INNER JOIN visits v ON v.id = p.visit_id
         INNER JOIN patients pt ON pt.id = v.patient_id
         LEFT JOIN prescription_items pi ON pi.prescription_id = p.id
         WHERE p.status = 'PENDING' AND v.status = 'EXAMINED'
         GROUP BY p.id
         ORDER BY p.created_at ASC, v.id ASC;",
    )
    .fetch_all(&state.pool)
    .await?;

    let items = rows
        .into_iter()
        .map(|r| PendingPrescriptionView {
            visit_id: r.visit_id,
            queue_number: r.queue_number,
            rm_number: r.rm_number,
            patient_name: r.patient_name,
            has_allergies: !r.allergies.trim().is_empty(),
            item_count: r.item_count,
            created_at: r.created_at,
        })
        .collect();

    Ok(HtmlTemplate(DispenseListTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "pharmacy"),
        flash_message: None,
        items,
    })
    .into_response())
}

pub async fn dispense_detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
) -> Result<Response, AppError> {
    require_role(&user, &DISPENSE_ROLES)?;
    render_dispense_detail(&state, &user, VisitId(visit_id), StatusCode::OK, None, None).await
}

pub async fn dispense_submit(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    Form(form): Form<DispenseForm>,
) -> Result<Response, AppError> {
    require_role(&user, &DISPENSE_ROLES)?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    match execute_fefo_dispense(&state.pool, VisitId(visit_id), user.user_id).await {
        Ok(()) => Ok(Redirect::to("/?msg=dispensed").into_response()),
        Err(AppError::Conflict(msg)) => {
            render_dispense_detail(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::CONFLICT,
                None,
                Some(msg),
            )
            .await
        }
        Err(AppError::Validation(msg)) => {
            render_dispense_detail(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
            )
            .await
        }
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_fefo_exact_fit_single_batch() {
        let batches = [(10, 5), (11, 10)];
        assert_eq!(plan_fefo_deductions(&batches, 5), Ok(vec![(10, 5)]));
    }

    #[test]
    fn plan_fefo_splits_across_multiple_batches() {
        let batches = [(1, 3), (2, 4), (3, 10)];
        assert_eq!(plan_fefo_deductions(&batches, 6), Ok(vec![(1, 3), (2, 3)]));
    }

    #[test]
    fn plan_fefo_skips_zero_and_negative_batches() {
        let batches = [(1, 0), (2, -2), (3, 4), (4, 0), (5, 5)];
        assert_eq!(plan_fefo_deductions(&batches, 6), Ok(vec![(3, 4), (5, 2)]));
    }

    #[test]
    fn plan_fefo_returns_total_available_on_shortage() {
        let batches = [(1, 0), (2, 3), (3, 4)];
        assert_eq!(plan_fefo_deductions(&batches, 10), Err(7));
        assert_eq!(plan_fefo_deductions(&[], 2), Err(0));
    }

    #[test]
    fn plan_fefo_non_positive_needed_returns_err() {
        let batches = [(1, 5)];
        assert_eq!(plan_fefo_deductions(&batches, 0), Err(0));
        assert_eq!(plan_fefo_deductions(&batches, -2), Err(0));
    }
}
