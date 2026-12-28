use askama::Template;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::domain::{now_wib_plus_hours, Role, UserId};
use crate::error::AppError;
use crate::modules::core_auth::{audit, password, repo};
use crate::web::auth::{
    append_set_cookie, build_browser_session_cookie, build_session_cookie, clear_session_cookie,
    generate_random_token, hash_token, require_role, AuthUser, OptionalAuthUser,
};
use crate::web::csrf::verify_csrf;
use crate::web::template::HtmlTemplate;
use crate::web::{AppState, FlashMessage, ShellContext};

#[derive(Template)]
#[template(path = "auth/setup.html")]
struct SetupTemplate {
    error_message: Option<String>,
    clinic_name: String,
    doctor_name: String,
    doctor_sip: String,
    address: String,
    phone: String,
    thermal_width_mm: i64,
    admin_full_name: String,
    admin_username: String,
}

#[derive(Template)]
#[template(path = "auth/login.html")]
struct LoginTemplate {
    clinic_name: String,
    lan_address: String,
    error_message: Option<String>,
    username: String,
}

struct UserListItem {
    id: i64,
    username: String,
    full_name: String,
    role_label: &'static str,
    role_badge_class: &'static str,
    is_active: bool,
    is_self: bool,
}

#[derive(Template)]
#[template(path = "auth/users.html")]
struct UsersTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    users: Vec<UserListItem>,
    form_error: Option<String>,
    form_full_name: String,
    form_username: String,
    form_role: String,
}

struct LanCandidateView {
    address: String,
    iface: String,
}

#[derive(Template)]
#[template(path = "auth/settings.html")]
struct SettingsTemplate {
    shell: ShellContext,
    flash_message: Option<FlashMessage>,
    can_edit: bool,
    clinic_name: String,
    doctor_name: String,
    doctor_sip: String,
    address: String,
    phone: String,
    receipt_footer: String,
    thermal_width_mm: i64,
    lan_candidates: Vec<LanCandidateView>,
    database_path_display: String,
    form_error: Option<String>,
}

#[derive(Deserialize)]
pub struct SetupForm {
    clinic_name: String,
    doctor_name: String,
    doctor_sip: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    thermal_width_mm: Option<String>,
    admin_full_name: String,
    admin_username: String,
    admin_password: String,
    admin_password_confirm: String,
}

#[derive(Deserialize)]
pub struct LoginForm {
    username: String,
    password: String,
    remember_present: Option<String>,
    remember_shift: Option<String>,
    shared_device: Option<String>,
}

#[derive(Deserialize)]
pub struct CsrfForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateUserForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    full_name: String,
    username: String,
    role: String,
    password: String,
}

#[derive(Deserialize)]
pub struct ResetPasswordForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    new_password: String,
}

#[derive(Deserialize)]
pub struct SettingsForm {
    #[serde(rename = "_csrf")]
    csrf: Option<String>,
    clinic_name: String,
    doctor_name: String,
    doctor_sip: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    receipt_footer: Option<String>,
    thermal_width_mm: Option<String>,
}

fn is_valid_username(raw: &str) -> bool {
    raw.len() >= 3
        && raw.len() <= 32
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-')
}

async fn load_clinic_name(state: &AppState) -> Result<String, AppError> {
    Ok(repo::get_clinic_settings(&state.pool)
        .await?
        .map(|s| s.clinic_name)
        .unwrap_or_else(|| "Klinik Praktik Mandiri".to_string()))
}

#[derive(Clone, Copy)]
enum SessionMode {
    SharedDevice,
    RememberShift,
    BrowserSession,
}

async fn issue_session_cookie(
    state: &AppState,
    user_id: UserId,
    mode: SessionMode,
) -> Result<HeaderMap, AppError> {
    let raw_token = generate_random_token();
    let token_hash = hash_token(&raw_token);
    let csrf_token = generate_random_token();
    let (ttl_hours, cookie) = match mode {
        SessionMode::SharedDevice => (1, build_session_cookie(&raw_token, 3600)?),
        SessionMode::RememberShift => {
            let ttl = state.config.session_ttl_hours;
            (ttl, build_session_cookie(&raw_token, ttl * 3600)?)
        }
        SessionMode::BrowserSession => (4, build_browser_session_cookie(&raw_token)?),
    };
    let expires_at = now_wib_plus_hours(ttl_hours);

    repo::create_session(&state.pool, user_id, &token_hash, &csrf_token, &expires_at).await?;

    let mut headers = HeaderMap::new();
    append_set_cookie(&mut headers, cookie);
    Ok(headers)
}

pub async fn setup_page(State(state): State<AppState>) -> Result<Response, AppError> {
    if repo::count_users(&state.pool).await? > 0 {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(HtmlTemplate(SetupTemplate {
        error_message: None,
        clinic_name: String::new(),
        doctor_name: String::new(),
        doctor_sip: String::new(),
        address: String::new(),
        phone: String::new(),
        thermal_width_mm: 80,
        admin_full_name: String::new(),
        admin_username: String::new(),
    })
    .into_response())
}

pub async fn setup_submit(
    State(state): State<AppState>,
    Form(form): Form<SetupForm>,
) -> Result<Response, AppError> {
    if repo::count_users(&state.pool).await? > 0 {
        return Ok(Redirect::to("/login").into_response());
    }

    let clinic_name = form.clinic_name.trim().to_string();
    let doctor_name = form.doctor_name.trim().to_string();
    let doctor_sip = form.doctor_sip.unwrap_or_default().trim().to_string();
    let address = form.address.unwrap_or_default().trim().to_string();
    let phone = form.phone.unwrap_or_default().trim().to_string();
    let thermal_width_mm = match form.thermal_width_mm.as_deref() {
        Some("58") => 58,
        Some("80") | None | Some("") => 80,
        Some(_) => {
            return Ok((
                StatusCode::BAD_REQUEST,
                HtmlTemplate(SetupTemplate {
                    error_message: Some("Lebar kertas struk harus 58 mm atau 80 mm.".to_string()),
                    clinic_name,
                    doctor_name,
                    doctor_sip,
                    address,
                    phone,
                    thermal_width_mm: 80,
                    admin_full_name: form.admin_full_name.trim().to_string(),
                    admin_username: form.admin_username.trim().to_string(),
                }),
            )
                .into_response());
        }
    };
    let admin_full_name = form.admin_full_name.trim().to_string();
    let admin_username = form.admin_username.trim().to_ascii_lowercase();

    let validation_err = if clinic_name.is_empty() {
        Some("Nama klinik wajib diisi.")
    } else if doctor_name.is_empty() {
        Some("Nama dokter penanggung jawab wajib diisi.")
    } else if admin_full_name.is_empty() {
        Some("Nama lengkap Admin wajib diisi.")
    } else if !is_valid_username(&admin_username) {
        Some("Nama pengguna Admin minimal 3 karakter (huruf, angka, titik, garis bawah, atau tanda hubung).")
    } else if form.admin_password.len() < 8 {
        Some("Kata sandi Admin minimal 8 karakter.")
    } else if form.admin_password != form.admin_password_confirm {
        Some("Konfirmasi kata sandi tidak cocok.")
    } else {
        None
    };

    if let Some(msg) = validation_err {
        return Ok((
            StatusCode::BAD_REQUEST,
            HtmlTemplate(SetupTemplate {
                error_message: Some(msg.to_string()),
                clinic_name,
                doctor_name,
                doctor_sip,
                address,
                phone,
                thermal_width_mm,
                admin_full_name,
                admin_username,
            }),
        )
            .into_response());
    }

    let plain = form.admin_password;
    let password_hash = tokio::task::spawn_blocking(move || password::hash_password(&plain))
        .await
        .map_err(|e| AppError::Internal(format!("Task hash gagal: {e}")))??;

    let admin_id = repo::create_initial_setup(
        &state.pool,
        repo::SetupData {
            clinic_name: &clinic_name,
            doctor_name: &doctor_name,
            doctor_sip: &doctor_sip,
            address: &address,
            phone: &phone,
            thermal_width_mm,
            admin_username: &admin_username,
            admin_full_name: &admin_full_name,
            admin_password_hash: &password_hash,
        },
    )
    .await?;

    let cookie_headers = issue_session_cookie(&state, admin_id, SessionMode::RememberShift).await?;
    Ok((cookie_headers, Redirect::to("/")).into_response())
}

pub async fn login_page(
    State(state): State<AppState>,
    OptionalAuthUser(maybe_user): OptionalAuthUser,
) -> Result<Response, AppError> {
    if repo::count_users(&state.pool).await? == 0 {
        return Ok(Redirect::to("/setup").into_response());
    }
    if maybe_user.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let clinic_name = load_clinic_name(&state).await?;
    Ok(HtmlTemplate(LoginTemplate {
        clinic_name,
        lan_address: crate::web::lan_address_display(),
        error_message: None,
        username: String::new(),
    })
    .into_response())
}

pub async fn login_submit(
    State(state): State<AppState>,
    Form(form): Form<LoginForm>,
) -> Result<Response, AppError> {
    if repo::count_users(&state.pool).await? == 0 {
        return Ok(Redirect::to("/setup").into_response());
    }
    let clinic_name = load_clinic_name(&state).await?;
    let username = form.username.trim().to_ascii_lowercase();
    let plain_password = form.password;

    if state.login_limiter.check_locked(&username) {
        if state.login_limiter.should_log_locked(&username) {
            tracing::warn!("percobaan masuk diblokir sementara oleh batas percobaan login");
        }
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            HtmlTemplate(LoginTemplate {
                clinic_name,
                lan_address: crate::web::lan_address_display(),
                error_message: Some(
                    "Terlalu banyak percobaan masuk gagal. Tunggu 15 menit lalu coba lagi."
                        .to_string(),
                ),
                username,
            }),
        )
            .into_response());
    }

    let maybe_user = repo::find_user_by_username(&state.pool, &username).await?;
    let Some(user_row) = maybe_user else {
        state.login_limiter.record_failure(&username);
        audit::record_audit(
            &state.pool,
            None,
            "LOGIN_FAIL",
            "user",
            None,
            "Percobaan masuk gagal: akun tidak ditemukan",
        )
        .await?;
        return Ok((
            StatusCode::UNAUTHORIZED,
            HtmlTemplate(LoginTemplate {
                clinic_name,
                lan_address: crate::web::lan_address_display(),
                error_message: Some("Nama pengguna atau kata sandi salah.".to_string()),
                username,
            }),
        )
            .into_response());
    };

    let stored_hash = user_row.password_hash.clone();
    let ok = tokio::task::spawn_blocking(move || {
        password::verify_password(&plain_password, &stored_hash)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Task verifikasi password gagal: {e}")))?;

    if !ok || user_row.is_active != 1 {
        state.login_limiter.record_failure(&username);
        let reason = if user_row.is_active != 1 {
            "Percobaan masuk gagal: akun nonaktif"
        } else {
            "Percobaan masuk gagal: kata sandi salah"
        };
        audit::record_audit(
            &state.pool,
            Some(UserId(user_row.id)),
            "LOGIN_FAIL",
            "user",
            Some(user_row.id),
            reason,
        )
        .await?;
        let user_msg = if user_row.is_active != 1 {
            "Akun Anda sedang dinonaktifkan. Hubungi Admin klinik."
        } else {
            "Nama pengguna atau kata sandi salah."
        };
        return Ok((
            StatusCode::UNAUTHORIZED,
            HtmlTemplate(LoginTemplate {
                clinic_name,
                lan_address: crate::web::lan_address_display(),
                error_message: Some(user_msg.to_string()),
                username,
            }),
        )
            .into_response());
    }

    state.login_limiter.clear(&username);
    let user_id = UserId(user_row.id);
    let is_shared_device = form
        .shared_device
        .as_deref()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on"));
    let session_mode = if is_shared_device {
        SessionMode::SharedDevice
    } else if form.remember_present.as_deref() == Some("1") && form.remember_shift.is_none() {
        SessionMode::BrowserSession
    } else {
        SessionMode::RememberShift
    };
    let cookie_headers = issue_session_cookie(&state, user_id, session_mode).await?;
    audit::record_audit(
        &state.pool,
        Some(user_id),
        "LOGIN_OK",
        "user",
        Some(user_row.id),
        "Pengguna berhasil masuk ke sistem",
    )
    .await?;

    Ok((cookie_headers, Redirect::to("/")).into_response())
}

pub async fn logout_submit(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Result<Response, AppError> {
    verify_csrf(&user, &headers, form.csrf.as_deref())?;
    repo::delete_session_by_hash(&state.pool, &user.token_hash).await?;
    audit::record_audit(
        &state.pool,
        Some(user.user_id),
        "LOGOUT",
        "user",
        Some(user.user_id.0),
        "Pengguna keluar dari sistem",
    )
    .await?;

    let mut resp_headers = HeaderMap::new();
    append_set_cookie(&mut resp_headers, clear_session_cookie());
    Ok((resp_headers, Redirect::to("/login")).into_response())
}

struct UsersPageView {
    status: StatusCode,
    flash_message: Option<FlashMessage>,
    form_error: Option<String>,
    form_full_name: String,
    form_username: String,
    form_role: String,
}

impl UsersPageView {
    fn ok() -> Self {
        Self {
            status: StatusCode::OK,
            flash_message: None,
            form_error: None,
            form_full_name: String::new(),
            form_username: String::new(),
            form_role: "RECEPTIONIST".to_string(),
        }
    }

    fn success(text: &str) -> Self {
        Self {
            flash_message: Some(FlashMessage {
                kind: "success",
                text: text.to_string(),
            }),
            ..Self::ok()
        }
    }

    fn error(
        status: StatusCode,
        msg: String,
        full_name: String,
        username: String,
        role: String,
    ) -> Self {
        Self {
            status,
            flash_message: None,
            form_error: Some(msg),
            form_full_name: full_name,
            form_username: username,
            form_role: role,
        }
    }
}

async fn render_users_page(
    state: &AppState,
    user: &AuthUser,
    view: UsersPageView,
) -> Result<Response, AppError> {
    let clinic_name = load_clinic_name(state).await?;
    let rows = repo::list_users(&state.pool).await?;
    let users = rows
        .into_iter()
        .map(|r| {
            let parsed_role = Role::parse(&r.role);
            let role_badge_class = match parsed_role {
                Some(Role::Admin) => "badge-brand",
                Some(Role::Doctor) => "badge-info",
                Some(Role::Assistant) => "badge-warning",
                Some(Role::Receptionist) | None => "badge-neutral",
            };
            UserListItem {
                id: r.id,
                username: r.username,
                full_name: r.full_name,
                role_label: parsed_role
                    .map(Role::display_id)
                    .unwrap_or("Tidak diketahui"),
                role_badge_class,
                is_active: r.is_active == 1,
                is_self: r.id == user.user_id.0,
            }
        })
        .collect();

    Ok((
        view.status,
        HtmlTemplate(UsersTemplate {
            shell: ShellContext::from_user(clinic_name, user, "users"),
            flash_message: view.flash_message,
            users,
            form_error: view.form_error,
            form_full_name: view.form_full_name,
            form_username: view.form_username,
            form_role: view.form_role,
        }),
    )
        .into_response())
}

pub async fn users_page(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    render_users_page(&state, &user, UsersPageView::ok()).await
}

pub async fn users_create(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<CreateUserForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let full_name = form.full_name.trim().to_string();
    let username = form.username.trim().to_ascii_lowercase();
    let Some(role) = Role::parse(&form.role) else {
        return render_users_page(
            &state,
            &user,
            UsersPageView::error(
                StatusCode::BAD_REQUEST,
                "Pilih peran staf yang valid.".to_string(),
                full_name,
                username,
                form.role,
            ),
        )
        .await;
    };

    if full_name.is_empty() {
        return render_users_page(
            &state,
            &user,
            UsersPageView::error(
                StatusCode::BAD_REQUEST,
                "Nama lengkap staf wajib diisi.".to_string(),
                full_name,
                username,
                role.as_str().to_string(),
            ),
        )
        .await;
    }
    if !is_valid_username(&username) {
        return render_users_page(
            &state,
            &user,
            UsersPageView::error(
                StatusCode::BAD_REQUEST,
                "Nama pengguna minimal 3 karakter (huruf, angka, titik, garis bawah, atau tanda hubung).".to_string(),
                full_name,
                username,
                role.as_str().to_string(),
            ),
        )
        .await;
    }
    if form.password.len() < 8 {
        return render_users_page(
            &state,
            &user,
            UsersPageView::error(
                StatusCode::BAD_REQUEST,
                "Kata sandi sementara minimal 8 karakter.".to_string(),
                full_name,
                username,
                role.as_str().to_string(),
            ),
        )
        .await;
    }

    let plain = form.password;
    let password_hash = tokio::task::spawn_blocking(move || password::hash_password(&plain))
        .await
        .map_err(|e| AppError::Internal(format!("Task hash gagal: {e}")))??;

    if let Err(err) = repo::create_user(
        &state.pool,
        &username,
        &full_name,
        role,
        &password_hash,
        user.user_id,
    )
    .await
    {
        if let AppError::Conflict(msg) = err {
            return render_users_page(
                &state,
                &user,
                UsersPageView::error(
                    StatusCode::CONFLICT,
                    msg,
                    full_name,
                    username,
                    role.as_str().to_string(),
                ),
            )
            .await;
        }
        return Err(err);
    }

    render_users_page(
        &state,
        &user,
        UsersPageView::success("Akun staf baru berhasil ditambahkan."),
    )
    .await
}

pub async fn users_toggle(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(target_id): Path<i64>,
    Form(form): Form<CsrfForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    if target_id == user.user_id.0 {
        return Err(AppError::Conflict(
            "Anda tidak dapat menonaktifkan akun yang sedang dipakai.".to_string(),
        ));
    }

    let active_now = repo::toggle_user_active(&state.pool, UserId(target_id), user.user_id).await?;
    let text = if active_now {
        "Akun staf berhasil diaktifkan kembali."
    } else {
        "Akun staf berhasil dinonaktifkan."
    };

    render_users_page(&state, &user, UsersPageView::success(text)).await
}

pub async fn users_reset_password(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Path(target_id): Path<i64>,
    Form(form): Form<ResetPasswordForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    if form.new_password.trim().chars().count() < 8 {
        return render_users_page(
            &state,
            &user,
            UsersPageView {
                status: StatusCode::BAD_REQUEST,
                flash_message: Some(FlashMessage {
                    kind: "danger",
                    text: "Kata sandi baru minimal 8 karakter.".to_string(),
                }),
                ..UsersPageView::ok()
            },
        )
        .await;
    }

    let plain = form.new_password;
    let password_hash = tokio::task::spawn_blocking(move || password::hash_password(&plain))
        .await
        .map_err(|e| AppError::Internal(format!("Task hash gagal: {e}")))??;

    let target_username =
        repo::reset_user_password(&state.pool, UserId(target_id), &password_hash, user.user_id)
            .await?;
    state.login_limiter.clear(&target_username);

    render_users_page(
        &state,
        &user,
        UsersPageView::success("Kata sandi staf berhasil direset dan sesi lama telah dicabut."),
    )
    .await
}

fn load_lan_candidates(port: u16) -> Vec<LanCandidateView> {
    let candidates = crate::launcher::detect_lan_ipv4_candidates_offline();
    if candidates.len() <= 1 {
        return Vec::new();
    }
    candidates
        .into_iter()
        .map(|(iface, ip)| LanCandidateView {
            address: format!("{ip}:{port}"),
            iface,
        })
        .collect()
}

fn clean_display_path(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
}

fn format_database_path_display(path: &std::path::Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    clean_display_path(&resolved)
}

async fn load_settings_system_info(
    port: u16,
    db_path: std::path::PathBuf,
) -> Result<(Vec<LanCandidateView>, String), AppError> {
    tokio::task::spawn_blocking(move || {
        let lan_candidates = load_lan_candidates(port);
        let database_path_display = format_database_path_display(&db_path);
        (lan_candidates, database_path_display)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Gagal memuat informasi sistem klinik: {e}")))
}

pub async fn settings_page(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    let settings = repo::get_clinic_settings(&state.pool).await?;
    let (lan_candidates, database_path_display) =
        load_settings_system_info(state.config.port, state.config.database_path.clone()).await?;
    let (clinic_name, doctor_name, doctor_sip, address, phone, receipt_footer, thermal_width_mm) =
        match settings {
            Some(s) => (
                s.clinic_name,
                s.doctor_name,
                s.doctor_sip,
                s.address,
                s.phone,
                s.receipt_footer,
                s.thermal_width_mm,
            ),
            None => (
                "Klinik Praktik Mandiri".to_string(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                "Semoga lekas sembuh".to_string(),
                80,
            ),
        };

    Ok(HtmlTemplate(SettingsTemplate {
        shell: ShellContext::from_user(clinic_name.clone(), &user, "settings"),
        flash_message: None,
        can_edit: user.role.can_edit_settings(),
        clinic_name,
        doctor_name,
        doctor_sip,
        address,
        phone,
        receipt_footer,
        thermal_width_mm,
        lan_candidates,
        database_path_display,
        form_error: None,
    })
    .into_response())
}

pub async fn settings_update(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Form(form): Form<SettingsForm>,
) -> Result<Response, AppError> {
    require_role(&user, &[Role::Admin, Role::Doctor])?;
    verify_csrf(&user, &headers, form.csrf.as_deref())?;

    let clinic_name = form.clinic_name.trim().to_string();
    let doctor_name = form.doctor_name.trim().to_string();
    let doctor_sip = form.doctor_sip.unwrap_or_default().trim().to_string();
    let address = form.address.unwrap_or_default().trim().to_string();
    let phone = form.phone.unwrap_or_default().trim().to_string();
    let receipt_footer = form
        .receipt_footer
        .unwrap_or_else(|| "Semoga lekas sembuh".to_string())
        .trim()
        .to_string();
    let (lan_candidates, database_path_display) =
        load_settings_system_info(state.config.port, state.config.database_path.clone()).await?;
    let thermal_width_mm = match form.thermal_width_mm.as_deref() {
        Some("58") => 58,
        Some("80") | None | Some("") => 80,
        Some(_) => {
            return Ok((
                StatusCode::BAD_REQUEST,
                HtmlTemplate(SettingsTemplate {
                    shell: ShellContext::from_user(clinic_name.clone(), &user, "settings"),
                    flash_message: None,
                    can_edit: true,
                    clinic_name,
                    doctor_name,
                    doctor_sip,
                    address,
                    phone,
                    receipt_footer,
                    thermal_width_mm: 80,
                    lan_candidates,
                    database_path_display,
                    form_error: Some("Lebar kertas struk harus 58 mm atau 80 mm.".to_string()),
                }),
            )
                .into_response());
        }
    };

    if clinic_name.is_empty() || doctor_name.is_empty() {
        return Ok((
            StatusCode::BAD_REQUEST,
            HtmlTemplate(SettingsTemplate {
                shell: ShellContext::from_user(clinic_name.clone(), &user, "settings"),
                flash_message: None,
                can_edit: true,
                clinic_name,
                doctor_name,
                doctor_sip,
                address,
                phone,
                receipt_footer,
                thermal_width_mm,
                lan_candidates,
                database_path_display,
                form_error: Some("Nama klinik dan nama dokter wajib diisi.".to_string()),
            }),
        )
            .into_response());
    }

    repo::upsert_clinic_settings(
        &state.pool,
        repo::ClinicSettingsInput {
            clinic_name: &clinic_name,
            doctor_name: &doctor_name,
            doctor_sip: &doctor_sip,
            address: &address,
            phone: &phone,
            receipt_footer: &receipt_footer,
            thermal_width_mm,
        },
        user.user_id,
    )
    .await?;

    Ok(HtmlTemplate(SettingsTemplate {
        shell: ShellContext::from_user(clinic_name.clone(), &user, "settings"),
        flash_message: Some(FlashMessage {
            kind: "success",
            text: "Profil klinik berhasil disimpan.".to_string(),
        }),
        can_edit: true,
        clinic_name,
        doctor_name,
        doctor_sip,
        address,
        phone,
        receipt_footer,
        thermal_width_mm,
        lan_candidates,
        database_path_display,
        form_error: None,
    })
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_display_path_strips_windows_verbatim_prefixes() {
        assert_eq!(
            clean_display_path(std::path::Path::new(r"\\?\C:\KlinikServer\data\clinic.db")),
            r"C:\KlinikServer\data\clinic.db"
        );
        assert_eq!(
            clean_display_path(std::path::Path::new(r"\\?\UNC\server\share\data\clinic.db")),
            r"\\server\share\data\clinic.db"
        );
        assert_eq!(
            clean_display_path(std::path::Path::new(r"C:\KlinikServer\data\clinic.db")),
            r"C:\KlinikServer\data\clinic.db"
        );
        assert_eq!(
            clean_display_path(std::path::Path::new("data/clinic.db")),
            "data/clinic.db"
        );
    }

    #[test]
    fn format_database_path_display_strips_windows_verbatim_prefix() {
        let displayed = format_database_path_display(std::path::Path::new("Cargo.toml"));
        assert!(
            !displayed.starts_with(r"\\?\"),
            "display path must not include Windows verbatim prefix: {displayed}"
        );
        assert!(displayed.ends_with("Cargo.toml"));
    }
}
