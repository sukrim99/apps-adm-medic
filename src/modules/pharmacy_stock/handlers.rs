use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{
    format_date_short_id, format_rupiah, format_time_wib, today_wib, today_wib_plus_days,
    MedicineId, Role,
};
use crate::error::AppError;
use crate::modules::pharmacy_stock::{dispense, repo};
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

#[derive(Deserialize)]
pub struct PharmacyQuery {
    msg: Option<String>,
    tab: Option<String>,
}

#[derive(Deserialize)]
pub struct NewMedicineForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    code: Option<String>,
    name: String,
    unit: String,
    category: Option<String>,
    sell_price: String,
    min_stock: String,
}

#[derive(Deserialize)]
pub struct StockInForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    batch_number: String,
    expiry_date: String,
    buy_price: Option<String>,
    qty: String,
}

#[derive(Deserialize)]
pub struct QuickStockInForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    medicine_id: i64,
    batch_number: String,
    expiry_date: String,
    buy_price: Option<String>,
    qty: String,
}

#[derive(Deserialize)]
pub struct UpdateMedicineForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    name: String,
    unit: String,
    category: Option<String>,
    sell_price: String,
    min_stock: String,
    source: Option<String>,
}

#[derive(Deserialize)]
pub struct CsrfOnlyForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
}

#[derive(Deserialize)]
pub struct StockAdjustForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    batch_id: i64,
    movement_type: String,
    qty: String,
    reason: String,
}

struct MedicineListItem {
    id: i64,
    code: String,
    name: String,
    unit: String,
    category: String,
    sell_price: i64,
    sell_price_label: String,
    min_stock: i64,
    active_stock: i64,
    expired_stock: i64,
    nearest_expiry: String,
    is_expiring_soon: bool,
    is_low_stock: bool,
}

struct InactiveMedicineItem {
    id: i64,
    code: String,
    name: String,
    unit: String,
    category: String,
    sell_price_label: String,
}

struct ExpiringBatchItem {
    medicine_id: i64,
    medicine_name: String,
    unit: String,
    batch_number: String,
    expiry_date: String,
    qty_remaining: i64,
    is_expired: bool,
}

struct BatchView {
    id: i64,
    batch_number: String,
    expiry_date: String,
    buy_price_label: String,
    qty_initial: i64,
    qty_remaining: i64,
    status_label: &'static str,
    badge_class: &'static str,
}

struct MovementView {
    created_at: String,
    batch_number: String,
    type_label: &'static str,
    qty_delta_label: String,
    reason: String,
    actor_name: String,
}

#[derive(Template)]
#[template(path = "pharmacy/index.html")]
struct PharmacyIndexTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    can_manage: bool,
    active_tab: &'static str,
    pending_rx: Vec<dispense::PendingPrescriptionView>,
    selected_rx: Option<dispense::SelectedDispenseDetail>,
    low_stock_count: i64,
    expiring_soon_count: i64,
    expired_stock_count: i64,
    expiring_batches: Vec<ExpiringBatchItem>,
    medicines: Vec<MedicineListItem>,
    inactive_medicines: Vec<InactiveMedicineItem>,
    form_error: Option<String>,
}

#[derive(Template)]
#[template(path = "pharmacy/detail.html")]
struct PharmacyDetailTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    can_manage: bool,
    medicine_id: i64,
    code: String,
    name: String,
    unit: String,
    category: String,
    sell_price: i64,
    sell_price_label: String,
    min_stock: i64,
    is_active: bool,
    batches: Vec<BatchView>,
    movements: Vec<MovementView>,
    form_error: Option<String>,
}

fn parse_non_negative_i64(raw: &str, label: &str, allow_empty_zero: bool) -> Result<i64, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return if allow_empty_zero {
            Ok(0)
        } else {
            Err(AppError::Validation(format!("{label} wajib diisi.")))
        };
    }
    let val = trimmed
        .parse::<i64>()
        .map_err(|_| AppError::Validation(format!("{label} harus berupa angka bulat.")))?;
    if val < 0 {
        return Err(AppError::Validation(format!(
            "{label} tidak boleh negatif."
        )));
    }
    Ok(val)
}

fn parse_positive_i64(raw: &str, label: &str) -> Result<i64, AppError> {
    let val = parse_non_negative_i64(raw, label, true)?;
    if val <= 0 {
        return Err(AppError::Validation(format!("{label} harus lebih dari 0.")));
    }
    Ok(val)
}

fn movement_label(raw: &str) -> &'static str {
    match raw {
        "STOCK_IN" => "Stok Masuk",
        "DISPENSE_OUT" => "Serah Obat",
        "ADJUSTMENT_IN" => "Penyesuaian (+)",
        "ADJUSTMENT_OUT" => "Penyesuaian (-)",
        "EXPIRED_OUT" => "Kedaluwarsa (-)",
        _ => "Mutasi",
    }
}

fn flash_from_code(code: Option<&str>) -> Option<FlashMessage> {
    match code {
        Some("created") => Some(FlashMessage {
            kind: "success",
            text: "Master obat baru berhasil ditambahkan.".to_string(),
        }),
        Some("stock_in") => Some(FlashMessage {
            kind: "success",
            text: "Stok masuk batch baru berhasil dicatat.".to_string(),
        }),
        Some("adjusted") => Some(FlashMessage {
            kind: "success",
            text: "Penyesuaian stok berhasil dicatat pada kartu stok.".to_string(),
        }),
        Some("updated") => Some(FlashMessage {
            kind: "success",
            text: "Data master obat berhasil diperbarui.".to_string(),
        }),
        Some("deactivated") => Some(FlashMessage {
            kind: "success",
            text: "Obat berhasil dinonaktifkan. Riwayat resep lama tetap aman.".to_string(),
        }),
        Some("activated") => Some(FlashMessage {
            kind: "success",
            text: "Obat berhasil diaktifkan kembali.".to_string(),
        }),
        _ => None,
    }
}

async fn render_index(
    state: &AppState,
    user: &AuthUser,
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    tab_param: Option<&str>,
) -> Result<Response, AppError> {
    let clinic_name = load_clinic_name(&state.pool).await?;
    let today = today_wib();
    let cutoff = today_wib_plus_days(60);
    let alerts = repo::get_alert_summary(&state.pool, &today, &cutoff).await?;
    let (pending_rx, selected_rx) =
        dispense::load_pending_dispense_workspace(&state.pool, None).await?;
    let active_tab = match tab_param {
        Some("stok") => "stok",
        Some("resep") => "resep",
        _ if form_error.is_some() => "stok",
        _ if !pending_rx.is_empty() => "resep",
        _ => "stok",
    };
    let expiring = repo::list_expiring_batches(&state.pool, &cutoff)
        .await?
        .into_iter()
        .map(|b| ExpiringBatchItem {
            medicine_id: b.medicine_id,
            medicine_name: b.medicine_name,
            unit: b.unit,
            batch_number: b.batch_number,
            is_expired: b.expiry_date < today,
            expiry_date: format_date_short_id(&b.expiry_date),
            qty_remaining: b.qty_remaining,
        })
        .collect();
    let medicines = repo::list_medicines_with_stock(&state.pool, &today)
        .await?
        .into_iter()
        .map(|m| {
            let is_expiring_soon = m
                .nearest_expiry
                .as_deref()
                .map(|d| d >= today.as_str() && d <= cutoff.as_str())
                .unwrap_or(false);
            MedicineListItem {
                id: m.id,
                code: m.code,
                name: m.name,
                unit: m.unit,
                category: m.category,
                sell_price: m.sell_price,
                sell_price_label: format_rupiah(m.sell_price),
                min_stock: m.min_stock,
                is_low_stock: m.active_stock <= m.min_stock,
                active_stock: m.active_stock,
                expired_stock: m.expired_stock,
                nearest_expiry: m
                    .nearest_expiry
                    .as_deref()
                    .map(format_date_short_id)
                    .unwrap_or_else(|| "-".to_string()),
                is_expiring_soon,
            }
        })
        .collect();
    let inactive_medicines = repo::list_inactive_medicines(&state.pool)
        .await?
        .into_iter()
        .map(|m| InactiveMedicineItem {
            id: m.id,
            code: m.code,
            name: m.name,
            unit: m.unit,
            category: m.category,
            sell_price_label: format_rupiah(m.sell_price),
        })
        .collect();

    Ok((
        status,
        HtmlTemplate(PharmacyIndexTemplate {
            shell: ShellContext::from_user(clinic_name, user, "pharmacy"),
            flash_message,
            can_manage: user.role.can_manage_pharmacy(),
            active_tab,
            pending_rx,
            selected_rx,
            low_stock_count: alerts.low_stock_count,
            expiring_soon_count: alerts.expiring_soon_count,
            expired_stock_count: alerts.expired_stock_count,
            expiring_batches: expiring,
            medicines,
            inactive_medicines,
            form_error,
        }),
    )
        .into_response())
}

pub async fn pharmacy_index(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<PharmacyQuery>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Assistant, Role::Doctor])?;
    render_index(
        &state,
        &user,
        StatusCode::OK,
        flash_from_code(query.msg.as_deref()),
        None,
        query.tab.as_deref(),
    )
    .await
}

pub async fn medicine_create(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<NewMedicineForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let name = form.name.trim().to_string();
    let unit = form.unit.trim().to_string();
    let category = form
        .category
        .unwrap_or_else(|| "Umum".to_string())
        .trim()
        .to_string();
    let category = if category.is_empty() {
        "Umum".to_string()
    } else {
        category
    };
    let code = form.code.unwrap_or_default().trim().to_string();

    if name.is_empty() || unit.is_empty() {
        return render_index(
            &state,
            &user,
            StatusCode::BAD_REQUEST,
            None,
            Some("Nama obat dan satuan wajib diisi.".to_string()),
            Some("stok"),
        )
        .await;
    }

    let sell_price = match parse_non_negative_i64(&form.sell_price, "Harga jual", false) {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_index(
                &state,
                &user,
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                Some("stok"),
            )
            .await;
        }
        Err(err) => return Err(err),
    };
    let min_stock = match parse_non_negative_i64(&form.min_stock, "Batas stok minimum", false) {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_index(
                &state,
                &user,
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                Some("stok"),
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    match repo::create_medicine(
        &state.pool,
        repo::NewMedicineInput {
            code: &code,
            name: &name,
            unit: &unit,
            category: &category,
            sell_price,
            min_stock,
        },
        user.user_id,
    )
    .await
    {
        Ok(_) => Ok(Redirect::to("/pharmacy?tab=stok&msg=created").into_response()),
        Err(AppError::Conflict(msg)) => {
            render_index(
                &state,
                &user,
                StatusCode::CONFLICT,
                None,
                Some(msg),
                Some("stok"),
            )
            .await
        }
        Err(err) => Err(err),
    }
}

async fn render_detail(
    state: &AppState,
    user: &AuthUser,
    medicine_id: MedicineId,
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
) -> Result<Response, AppError> {
    let med = repo::get_medicine(&state.pool, medicine_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data obat tidak ditemukan.".to_string()))?;
    let clinic_name = load_clinic_name(&state.pool).await?;
    let today = today_wib();
    let cutoff = today_wib_plus_days(60);

    let batches = repo::list_batches_for_medicine(&state.pool, medicine_id)
        .await?
        .into_iter()
        .map(|b| {
            let (status_label, badge_class) = if b.qty_remaining == 0 {
                ("Habis", "badge-neutral")
            } else if b.expiry_date < today {
                ("ED", "badge-danger")
            } else if b.expiry_date <= cutoff {
                ("Segera ED", "badge-warning")
            } else {
                ("Aktif", "badge-success")
            };
            BatchView {
                id: b.id,
                batch_number: b.batch_number,
                expiry_date: format_date_short_id(&b.expiry_date),
                buy_price_label: format_rupiah(b.buy_price),
                qty_initial: b.qty_initial,
                qty_remaining: b.qty_remaining,
                status_label,
                badge_class,
            }
        })
        .collect();

    let movements = repo::list_movements_for_medicine(&state.pool, medicine_id)
        .await?
        .into_iter()
        .map(|m| {
            let date_part = format_date_short_id(&m.created_at);
            let time_part = format_time_wib(&m.created_at);
            let created_at = if time_part != "-" {
                format!("{date_part} {time_part}")
            } else {
                date_part
            };
            MovementView {
                created_at,
                batch_number: m.batch_number.unwrap_or_else(|| "-".to_string()),
                type_label: movement_label(&m.movement_type),
                qty_delta_label: if m.qty_delta > 0 {
                    format!("+{}", m.qty_delta)
                } else {
                    m.qty_delta.to_string()
                },
                reason: m.reason,
                actor_name: m.actor_name,
            }
        })
        .collect();

    Ok((
        status,
        HtmlTemplate(PharmacyDetailTemplate {
            shell: ShellContext::from_user(clinic_name, user, "pharmacy"),
            flash_message,
            can_manage: user.role.can_manage_pharmacy(),
            medicine_id: med.id,
            code: med.code,
            name: med.name,
            unit: med.unit,
            category: med.category,
            sell_price: med.sell_price,
            sell_price_label: format_rupiah(med.sell_price),
            min_stock: med.min_stock,
            is_active: med.is_active == 1,
            batches,
            movements,
            form_error,
        }),
    )
        .into_response())
}

pub async fn medicine_detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Query(query): Query<PharmacyQuery>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Assistant, Role::Doctor])?;
    render_detail(
        &state,
        &user,
        MedicineId(id),
        StatusCode::OK,
        flash_from_code(query.msg.as_deref()),
        None,
    )
    .await
}

pub async fn quick_stock_in(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<QuickStockInForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let batch_number = form.batch_number.trim().to_string();
    let expiry_date = form.expiry_date.trim().to_string();
    if batch_number.is_empty() {
        return render_index(
            &state,
            &user,
            StatusCode::BAD_REQUEST,
            None,
            Some("Nomor batch wajib diisi.".to_string()),
            Some("stok"),
        )
        .await;
    }

    let qty = match parse_positive_i64(&form.qty, "Jumlah stok masuk") {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_index(
                &state,
                &user,
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                Some("stok"),
            )
            .await;
        }
        Err(err) => return Err(err),
    };
    let buy_price =
        match parse_non_negative_i64(form.buy_price.as_deref().unwrap_or(""), "Harga beli", true) {
            Ok(v) => v,
            Err(AppError::Validation(msg)) => {
                return render_index(
                    &state,
                    &user,
                    StatusCode::BAD_REQUEST,
                    None,
                    Some(msg),
                    Some("stok"),
                )
                .await;
            }
            Err(err) => return Err(err),
        };

    match repo::receive_stock_batch(
        &state.pool,
        MedicineId(form.medicine_id),
        repo::StockInInput {
            batch_number: &batch_number,
            expiry_date: &expiry_date,
            buy_price,
            qty,
        },
        user.user_id,
    )
    .await
    {
        Ok(_) => Ok(Redirect::to("/pharmacy?tab=stok&msg=stock_in").into_response()),
        Err(AppError::Validation(msg)) => {
            render_index(
                &state,
                &user,
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                Some("stok"),
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_index(
                &state,
                &user,
                StatusCode::CONFLICT,
                None,
                Some(msg),
                Some("stok"),
            )
            .await
        }
        Err(AppError::NotFound(msg)) => {
            render_index(
                &state,
                &user,
                StatusCode::NOT_FOUND,
                None,
                Some(msg),
                Some("stok"),
            )
            .await
        }
        Err(err) => Err(err),
    }
}

async fn render_update_error(
    state: &AppState,
    user: &AuthUser,
    medicine_id: MedicineId,
    from_index: bool,
    status: StatusCode,
    msg: String,
) -> Result<Response, AppError> {
    if from_index {
        render_index(state, user, status, None, Some(msg), Some("stok")).await
    } else {
        render_detail(state, user, medicine_id, status, None, Some(msg)).await
    }
}

pub async fn medicine_update(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<UpdateMedicineForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let from_index = form.source.as_deref() == Some("index");

    let name = form.name.trim().to_string();
    let unit = form.unit.trim().to_string();
    let category_raw = form.category.unwrap_or_default();
    let category = if category_raw.trim().is_empty() {
        "Umum".to_string()
    } else {
        category_raw.trim().to_string()
    };

    if name.is_empty() || unit.is_empty() {
        return render_update_error(
            &state,
            &user,
            MedicineId(id),
            from_index,
            StatusCode::BAD_REQUEST,
            "Nama obat dan satuan wajib diisi.".to_string(),
        )
        .await;
    }

    let sell_price = match parse_non_negative_i64(&form.sell_price, "Harga jual", false) {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_update_error(
                &state,
                &user,
                MedicineId(id),
                from_index,
                StatusCode::BAD_REQUEST,
                msg,
            )
            .await;
        }
        Err(err) => return Err(err),
    };
    let min_stock = match parse_non_negative_i64(&form.min_stock, "Batas stok minimum", false) {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_update_error(
                &state,
                &user,
                MedicineId(id),
                from_index,
                StatusCode::BAD_REQUEST,
                msg,
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    match repo::update_medicine(
        &state.pool,
        MedicineId(id),
        repo::UpdateMedicineInput {
            name: &name,
            unit: &unit,
            category: &category,
            sell_price,
            min_stock,
        },
        user.user_id,
    )
    .await
    {
        Ok(()) => {
            let target = if from_index {
                "/pharmacy?tab=stok&msg=updated".to_string()
            } else {
                format!("/pharmacy/medicines/{id}?msg=updated")
            };
            Ok(Redirect::to(&target).into_response())
        }
        Err(AppError::Validation(msg)) => {
            render_update_error(
                &state,
                &user,
                MedicineId(id),
                from_index,
                StatusCode::BAD_REQUEST,
                msg,
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_update_error(
                &state,
                &user,
                MedicineId(id),
                from_index,
                StatusCode::CONFLICT,
                msg,
            )
            .await
        }
        Err(AppError::NotFound(msg)) if from_index => {
            render_update_error(
                &state,
                &user,
                MedicineId(id),
                from_index,
                StatusCode::NOT_FOUND,
                msg,
            )
            .await
        }
        Err(err) => Err(err),
    }
}

pub async fn medicine_deactivate(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<CsrfOnlyForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    repo::set_medicine_active(&state.pool, MedicineId(id), false, user.user_id).await?;
    Ok(Redirect::to("/pharmacy?tab=stok&msg=deactivated").into_response())
}

pub async fn medicine_activate(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<CsrfOnlyForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    repo::set_medicine_active(&state.pool, MedicineId(id), true, user.user_id).await?;
    Ok(Redirect::to("/pharmacy?tab=stok&msg=activated").into_response())
}

pub async fn stock_in(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<StockInForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let batch_number = form.batch_number.trim().to_string();
    let expiry_date = form.expiry_date.trim().to_string();
    if batch_number.is_empty() {
        return render_detail(
            &state,
            &user,
            MedicineId(id),
            StatusCode::BAD_REQUEST,
            None,
            Some("Nomor batch wajib diisi.".to_string()),
        )
        .await;
    }

    let qty = match parse_positive_i64(&form.qty, "Jumlah stok masuk") {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_detail(
                &state,
                &user,
                MedicineId(id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
            )
            .await;
        }
        Err(err) => return Err(err),
    };
    let buy_price =
        match parse_non_negative_i64(form.buy_price.as_deref().unwrap_or(""), "Harga beli", true) {
            Ok(v) => v,
            Err(AppError::Validation(msg)) => {
                return render_detail(
                    &state,
                    &user,
                    MedicineId(id),
                    StatusCode::BAD_REQUEST,
                    None,
                    Some(msg),
                )
                .await;
            }
            Err(err) => return Err(err),
        };

    match repo::receive_stock_batch(
        &state.pool,
        MedicineId(id),
        repo::StockInInput {
            batch_number: &batch_number,
            expiry_date: &expiry_date,
            buy_price,
            qty,
        },
        user.user_id,
    )
    .await
    {
        Ok(_) => {
            Ok(Redirect::to(&format!("/pharmacy/medicines/{id}?msg=stock_in")).into_response())
        }
        Err(AppError::Validation(msg)) => {
            render_detail(
                &state,
                &user,
                MedicineId(id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_detail(
                &state,
                &user,
                MedicineId(id),
                StatusCode::CONFLICT,
                None,
                Some(msg),
            )
            .await
        }
        Err(err) => Err(err),
    }
}

pub async fn stock_adjust(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(form): Form<StockAdjustForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor, Role::Assistant])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let qty = match parse_positive_i64(&form.qty, "Jumlah penyesuaian") {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_detail(
                &state,
                &user,
                MedicineId(id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    match repo::adjust_stock(
        &state.pool,
        MedicineId(id),
        repo::StockAdjustInput {
            batch_id: form.batch_id,
            movement_type: form.movement_type.trim(),
            qty,
            reason: form.reason.trim(),
        },
        user.user_id,
    )
    .await
    {
        Ok(()) => {
            Ok(Redirect::to(&format!("/pharmacy/medicines/{id}?msg=adjusted")).into_response())
        }
        Err(AppError::Validation(msg)) => {
            render_detail(
                &state,
                &user,
                MedicineId(id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_detail(
                &state,
                &user,
                MedicineId(id),
                StatusCode::CONFLICT,
                None,
                Some(msg),
            )
            .await
        }
        Err(err) => Err(err),
    }
}
