use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{
    format_date_short_id, format_gender_age, format_rupiah, format_time_wib, today_wib,
    InvoiceStatus, PaymentMethod, Role, VisitId, VisitStatus,
};
use crate::error::AppError;
use crate::modules::billing_print::repo;
use crate::modules::core_auth::repo as auth_repo;
use crate::web::auth::{require_role, AuthUser};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{load_clinic_name, AppState, FlashMessage, ShellContext};

#[derive(Deserialize)]
pub struct MsgQuery {
    msg: Option<String>,
}

#[derive(Deserialize)]
pub struct ReceiptQuery {
    mode: Option<String>,
}

#[derive(Deserialize)]
pub struct PayForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    discount_amount: Option<String>,
    payment_method: String,
    paid_amount: String,
}

#[derive(Deserialize)]
pub struct VoidInvoiceForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    reason: String,
}

#[derive(Deserialize)]
pub struct NewTariffForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    code: Option<String>,
    name: String,
    price: String,
}

struct BillingQueueItem {
    visit_id: i64,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    total_label: String,
}

struct PaidInvoiceItem {
    visit_id: i64,
    invoice_number: String,
    patient_name: String,
    total_label: String,
    method_label: &'static str,
    paid_at: String,
}

struct InvoiceItemView {
    item_type_label: &'static str,
    item_name: String,
    qty: i64,
    unit_price_label: String,
    line_total_label: String,
}

struct TariffListItem {
    code: String,
    name: String,
    price_label: String,
    is_active: bool,
}

#[derive(Template)]
#[template(path = "billing/index.html")]
struct BillingIndexTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    can_manage_tariffs: bool,
    can_pay: bool,
    pending: Vec<BillingQueueItem>,
    paid_today: Vec<PaidInvoiceItem>,
}

#[derive(Template)]
#[template(path = "billing/pay.html")]
struct BillingPayTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    can_pay: bool,
    can_void: bool,
    visit_id: i64,
    invoice_number: String,
    queue_number: String,
    rm_number: String,
    patient_name: String,
    gender_age: String,
    visit_status: String,
    invoice_status_label: &'static str,
    latest_letter_id: Option<i64>,
    can_issue_letters: bool,
    is_paid: bool,
    items: Vec<InvoiceItemView>,
    subtotal: i64,
    subtotal_label: String,
    discount_amount: String,
    payment_method: String,
    paid_amount: String,
}

#[derive(Template)]
#[template(path = "billing/receipt.html")]
struct ReceiptTemplate {
    clinic_name: String,
    clinic_address: String,
    clinic_phone: String,
    receipt_footer: String,
    visit_id: i64,
    invoice_number: String,
    paid_at: String,
    rm_number: String,
    patient_name: String,
    cashier_name: String,
    mode: String,
    print_class: &'static str,
    items: Vec<InvoiceItemView>,
    subtotal_label: String,
    discount_label: String,
    total_label: String,
    paid_label: String,
    change_label: String,
    method_label: &'static str,
    has_discount: bool,
}

#[derive(Template)]
#[template(path = "billing/tariffs.html")]
struct TariffsTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    can_edit: bool,
    tariffs: Vec<TariffListItem>,
}

fn can_manage_tariffs(role: Role) -> bool {
    match role {
        Role::Admin | Role::Doctor => true,
        Role::Receptionist | Role::Assistant => false,
    }
}

fn can_edit_tariffs(role: Role) -> bool {
    match role {
        Role::Admin | Role::Doctor => true,
        Role::Receptionist | Role::Assistant => false,
    }
}

fn can_accept_payment(role: Role) -> bool {
    match role {
        Role::Admin | Role::Doctor | Role::Assistant | Role::Receptionist => true,
    }
}

fn item_type_label(raw: &str) -> &'static str {
    match raw {
        "SERVICE" => "Jasa",
        "MEDICINE" => "Obat",
        _ => "Item",
    }
}

fn payment_method_label(raw: Option<&str>) -> &'static str {
    match raw.and_then(PaymentMethod::parse) {
        Some(PaymentMethod::Cash) => PaymentMethod::Cash.display_id(),
        Some(PaymentMethod::Qris) => PaymentMethod::Qris.display_id(),
        Some(PaymentMethod::Transfer) => PaymentMethod::Transfer.display_id(),
        None => "-",
    }
}

fn format_timestamp_display(raw: &str) -> String {
    let date = format_date_short_id(raw);
    let time = format_time_wib(raw);
    if time != "-" {
        format!("{date} {time}")
    } else {
        date
    }
}

fn parse_non_negative_i64(raw: &str, label: &str, allow_empty_zero: bool) -> Result<i64, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        if allow_empty_zero {
            return Ok(0);
        }
        return Err(AppError::Validation(format!("{label} wajib diisi.")));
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

fn flash_from_code(code: Option<&str>) -> Option<FlashMessage> {
    match code {
        Some("paid") => Some(FlashMessage {
            kind: "success",
            text: "Pembayaran berhasil disimpan. Struk siap dicetak.".to_string(),
        }),
        Some("voided") => Some(FlashMessage {
            kind: "success",
            text: "Pembayaran dibatalkan untuk koreksi. Anda dapat memproses pembayaran ulang."
                .to_string(),
        }),
        Some("created") => Some(FlashMessage {
            kind: "success",
            text: "Tarif jasa baru berhasil ditambahkan.".to_string(),
        }),
        _ => None,
    }
}

pub async fn billing_index(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<MsgQuery>,
) -> Result<Response, AppError> {
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Receptionist,
            Role::Assistant,
            Role::Doctor,
        ],
    )?;

    let clinic_name = load_clinic_name(&state.pool).await?;
    let today = today_wib();

    let pending = repo::list_pending_billing(&state.pool)
        .await?
        .into_iter()
        .map(|row| BillingQueueItem {
            visit_id: row.visit_id,
            queue_number: row.queue_number,
            rm_number: row.rm_number,
            patient_name: row.patient_name,
            total_label: format_rupiah(row.total_amount),
        })
        .collect();

    let paid_today = repo::list_paid_today(&state.pool, &today)
        .await?
        .into_iter()
        .map(|row| PaidInvoiceItem {
            visit_id: row.visit_id,
            invoice_number: row.invoice_number,
            patient_name: row.patient_name,
            total_label: format_rupiah(row.total_amount),
            method_label: payment_method_label(row.payment_method.as_deref()),
            paid_at: row
                .paid_at
                .as_deref()
                .map(format_timestamp_display)
                .unwrap_or_else(|| "-".to_string()),
        })
        .collect();

    Ok(HtmlTemplate(BillingIndexTemplate {
        shell: ShellContext::from_user(clinic_name, &user, "billing"),
        flash_message: flash_from_code(query.msg.as_deref()),
        can_manage_tariffs: can_manage_tariffs(user.role),
        can_pay: can_accept_payment(user.role),
        pending,
        paid_today,
    })
    .into_response())
}

struct PayFormState {
    discount_amount: String,
    payment_method: String,
    paid_amount: String,
}

async fn render_pay(
    state: &AppState,
    user: &AuthUser,
    visit_id: VisitId,
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    form_override: Option<PayFormState>,
) -> Result<Response, AppError> {
    let header = repo::get_visit_billing_header(&state.pool, visit_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;

    let visit_status_enum = VisitStatus::parse(&header.visit_status)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
    let invoice_status_enum = match header.invoice_status.as_deref() {
        Some(raw) => Some(
            InvoiceStatus::parse(raw)
                .ok_or_else(|| AppError::Internal("Status tagihan tidak dikenali.".to_string()))?,
        ),
        None => None,
    };

    let item_rows = match header.invoice_id {
        Some(inv_id) => repo::list_invoice_items(&state.pool, inv_id).await?,
        None => Vec::new(),
    };

    let computed_subtotal: i64 = item_rows
        .iter()
        .try_fold(0i64, |acc, i| acc.checked_add(i.line_total))
        .ok_or_else(|| AppError::Internal("Total tagihan melebihi batas sistem.".to_string()))?;
    let is_paid = matches!(invoice_status_enum, Some(InvoiceStatus::Paid))
        || matches!(visit_status_enum, VisitStatus::Paid);
    let subtotal = if is_paid {
        header.subtotal
    } else {
        computed_subtotal
    };

    let items = item_rows
        .into_iter()
        .map(|it| InvoiceItemView {
            item_type_label: item_type_label(&it.item_type),
            item_name: it.item_name,
            qty: it.qty,
            unit_price_label: format_rupiah(it.unit_price),
            line_total_label: format_rupiah(it.line_total),
        })
        .collect();

    let (discount_amount, payment_method, paid_amount) = match form_override {
        Some(f) => (f.discount_amount, f.payment_method, f.paid_amount),
        None if is_paid => (
            header.discount_amount.to_string(),
            header
                .payment_method
                .unwrap_or_else(|| PaymentMethod::Cash.as_str().to_string()),
            header.paid_amount.to_string(),
        ),
        None => (
            "0".to_string(),
            PaymentMethod::Cash.as_str().to_string(),
            subtotal.to_string(),
        ),
    };

    let can_pay = can_accept_payment(user.role)
        && matches!(visit_status_enum, VisitStatus::Dispensed)
        && !is_paid;
    let can_void = matches!(user.role, Role::Admin | Role::Doctor);

    let clinic_name = load_clinic_name(&state.pool).await?;
    let today = today_wib();
    let gender_age = format_gender_age(&header.gender, &header.birth_date, &today);
    let invoice_status_label = match invoice_status_enum {
        Some(InvoiceStatus::Paid) => "Lunas",
        Some(InvoiceStatus::Void) => "Dibatalkan (Koreksi)",
        Some(InvoiceStatus::Unpaid) | None => {
            if is_paid {
                "Lunas"
            } else {
                "Belum Lunas"
            }
        }
    };

    Ok((
        status,
        HtmlTemplate(BillingPayTemplate {
            shell: ShellContext::from_user(clinic_name, user, "billing"),
            flash_message,
            form_error,
            can_pay,
            can_void,
            visit_id: header.visit_id,
            invoice_number: header.invoice_number.unwrap_or_else(|| "-".to_string()),
            queue_number: header.queue_number,
            rm_number: header.rm_number,
            patient_name: header.patient_name,
            gender_age,
            visit_status: visit_status_enum.display_id().to_string(),
            invoice_status_label,
            latest_letter_id: header.latest_letter_id,
            can_issue_letters: user.role.can_issue_letters(),
            is_paid,
            items,
            subtotal,
            subtotal_label: format_rupiah(subtotal),
            discount_amount,
            payment_method,
            paid_amount,
        }),
    )
        .into_response())
}

pub async fn billing_detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
    Query(query): Query<MsgQuery>,
) -> Result<Response, AppError> {
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Receptionist,
            Role::Assistant,
            Role::Doctor,
        ],
    )?;

    render_pay(
        &state,
        &user,
        VisitId(visit_id),
        StatusCode::OK,
        flash_from_code(query.msg.as_deref()),
        None,
        None,
    )
    .await
}

pub async fn billing_pay(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    Form(form): Form<PayForm>,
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

    let raw_discount = form.discount_amount.unwrap_or_default().trim().to_string();
    let raw_method = form.payment_method.trim().to_ascii_uppercase();
    let raw_paid = form.paid_amount.trim().to_string();

    let make_override = || {
        Some(PayFormState {
            discount_amount: raw_discount.clone(),
            payment_method: raw_method.clone(),
            paid_amount: raw_paid.clone(),
        })
    };

    let Some(method) = PaymentMethod::parse(&raw_method) else {
        return render_pay(
            &state,
            &user,
            VisitId(visit_id),
            StatusCode::BAD_REQUEST,
            None,
            Some("Metode pembayaran tidak dikenal. Pilih Tunai, QRIS, atau Transfer.".to_string()),
            make_override(),
        )
        .await;
    };

    let discount_amount = match parse_non_negative_i64(&raw_discount, "Diskon", true) {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_pay(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                make_override(),
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    let paid_amount = match parse_non_negative_i64(&raw_paid, "Jumlah bayar", false) {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_pay(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                make_override(),
            )
            .await;
        }
        Err(err) => return Err(err),
    };

    match repo::pay_invoice(
        &state.pool,
        VisitId(visit_id),
        discount_amount,
        paid_amount,
        method,
        user.user_id,
    )
    .await
    {
        Ok(_) => Ok(Redirect::to(&format!("/billing/{visit_id}?msg=paid")).into_response()),
        Err(AppError::Validation(msg)) => {
            render_pay(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                make_override(),
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_pay(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::CONFLICT,
                None,
                Some(msg),
                make_override(),
            )
            .await
        }
        Err(err) => Err(err),
    }
}

pub async fn billing_void(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(visit_id): Path<i64>,
    Form(form): Form<VoidInvoiceForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    match repo::void_invoice(&state.pool, VisitId(visit_id), &form.reason, user.user_id).await {
        Ok(()) => Ok(Redirect::to(&format!("/billing/{visit_id}?msg=voided")).into_response()),
        Err(AppError::Validation(msg)) => {
            render_pay(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::BAD_REQUEST,
                None,
                Some(msg),
                None,
            )
            .await
        }
        Err(AppError::Conflict(msg)) => {
            render_pay(
                &state,
                &user,
                VisitId(visit_id),
                StatusCode::CONFLICT,
                None,
                Some(msg),
                None,
            )
            .await
        }
        Err(err) => Err(err),
    }
}

pub async fn billing_receipt(
    State(state): State<AppState>,
    user: AuthUser,
    Path(visit_id): Path<i64>,
    Query(query): Query<ReceiptQuery>,
) -> Result<Response, AppError> {
    require_role(
        &user,
        &[
            Role::Admin,
            Role::Receptionist,
            Role::Assistant,
            Role::Doctor,
        ],
    )?;

    let header = repo::get_visit_billing_header(&state.pool, VisitId(visit_id))
        .await?
        .ok_or_else(|| AppError::NotFound("Data kunjungan tidak ditemukan.".to_string()))?;

    let (Some(invoice_id), Some(invoice_number), Some(invoice_status_raw)) = (
        header.invoice_id,
        header.invoice_number,
        header.invoice_status,
    ) else {
        return Err(AppError::Conflict(
            "Struk hanya dapat dicetak untuk tagihan yang sudah lunas.".to_string(),
        ));
    };

    let invoice_status = InvoiceStatus::parse(&invoice_status_raw)
        .ok_or_else(|| AppError::Internal("Status tagihan tidak dikenali.".to_string()))?;

    match invoice_status {
        InvoiceStatus::Paid => {}
        InvoiceStatus::Unpaid => {
            return Err(AppError::Conflict(
                "Struk hanya dapat dicetak untuk tagihan yang sudah lunas.".to_string(),
            ));
        }
        InvoiceStatus::Void => {
            return Err(AppError::Conflict(
                "Tagihan ini sudah dibatalkan sehingga struk tidak dapat dicetak.".to_string(),
            ));
        }
    }

    let settings = auth_repo::get_clinic_settings(&state.pool).await?;
    let (clinic_name, clinic_address, clinic_phone, receipt_footer, thermal_width_mm) =
        match settings {
            Some(s) => (
                s.clinic_name,
                s.address,
                s.phone,
                s.receipt_footer,
                s.thermal_width_mm,
            ),
            None => (
                "Klinik Praktik Mandiri".to_string(),
                String::new(),
                String::new(),
                "Semoga lekas sembuh".to_string(),
                80,
            ),
        };

    let raw_mode = query
        .mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let default_mode = if thermal_width_mm == 58 {
        "thermal58"
    } else {
        "thermal80"
    };
    let (mode, print_class) = match raw_mode.as_deref().unwrap_or(default_mode) {
        "thermal58" => ("thermal58".to_string(), "print-thermal-58"),
        "thermal80" => ("thermal80".to_string(), "print-thermal-80"),
        "a4" => ("a4".to_string(), "print-letter"),
        _ => {
            return Err(AppError::Validation(
                "Mode cetak struk tidak dikenal. Pilih thermal58, thermal80, atau a4.".to_string(),
            ));
        }
    };

    let items = repo::list_invoice_items(&state.pool, invoice_id)
        .await?
        .into_iter()
        .map(|it| InvoiceItemView {
            item_type_label: item_type_label(&it.item_type),
            item_name: it.item_name,
            qty: it.qty,
            unit_price_label: format_rupiah(it.unit_price),
            line_total_label: format_rupiah(it.line_total),
        })
        .collect();

    Ok(HtmlTemplate(ReceiptTemplate {
        clinic_name,
        clinic_address,
        clinic_phone,
        receipt_footer,
        visit_id: header.visit_id,
        invoice_number,
        paid_at: header
            .paid_at
            .as_deref()
            .map(format_timestamp_display)
            .unwrap_or_else(|| "-".to_string()),
        rm_number: header.rm_number,
        patient_name: header.patient_name,
        cashier_name: header.cashier_name.unwrap_or_else(|| "-".to_string()),
        mode,
        print_class,
        items,
        subtotal_label: format_rupiah(header.subtotal),
        discount_label: format_rupiah(header.discount_amount),
        total_label: format_rupiah(header.total_amount),
        paid_label: format_rupiah(header.paid_amount),
        change_label: format_rupiah(header.change_amount),
        method_label: payment_method_label(header.payment_method.as_deref()),
        has_discount: header.discount_amount > 0,
    })
    .into_response())
}

async fn render_tariffs(
    state: &AppState,
    user: &AuthUser,
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
) -> Result<Response, AppError> {
    let clinic_name = load_clinic_name(&state.pool).await?;
    let tariffs = repo::list_service_tariffs(&state.pool)
        .await?
        .into_iter()
        .map(|t| TariffListItem {
            code: t.code,
            name: t.name,
            price_label: format_rupiah(t.price),
            is_active: t.is_active == 1,
        })
        .collect();

    Ok((
        status,
        HtmlTemplate(TariffsTemplate {
            shell: ShellContext::from_user(clinic_name, user, "billing"),
            flash_message,
            form_error,
            can_edit: can_edit_tariffs(user.role),
            tariffs,
        }),
    )
        .into_response())
}

pub async fn tariffs_index(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<MsgQuery>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    render_tariffs(
        &state,
        &user,
        StatusCode::OK,
        flash_from_code(query.msg.as_deref()),
        None,
    )
    .await
}

pub async fn tariff_create(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<NewTariffForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let code = form.code.unwrap_or_default();
    let name = form.name.trim().to_string();
    if name.is_empty() {
        return render_tariffs(
            &state,
            &user,
            StatusCode::BAD_REQUEST,
            None,
            Some("Nama tarif jasa wajib diisi.".to_string()),
        )
        .await;
    }

    let price = match parse_non_negative_i64(&form.price, "Harga tarif jasa", false) {
        Ok(v) => v,
        Err(AppError::Validation(msg)) => {
            return render_tariffs(&state, &user, StatusCode::BAD_REQUEST, None, Some(msg)).await;
        }
        Err(err) => return Err(err),
    };

    match repo::create_service_tariff(&state.pool, &code, &name, price, user.user_id).await {
        Ok(_) => Ok(Redirect::to("/billing/tariffs?msg=created").into_response()),
        Err(AppError::Validation(msg)) => {
            render_tariffs(&state, &user, StatusCode::BAD_REQUEST, None, Some(msg)).await
        }
        Err(AppError::Conflict(msg)) => {
            render_tariffs(&state, &user, StatusCode::CONFLICT, None, Some(msg)).await
        }
        Err(err) => Err(err),
    }
}
