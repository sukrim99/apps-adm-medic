use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{now_wib, now_wib_plus_hours, UserId};
use apps_adm_medic::error::AppError;
use apps_adm_medic::modules::core_auth::password;
use apps_adm_medic::modules::core_auth::repo::{
    create_session, delete_expired_sessions, find_valid_session_by_hash, reset_admin_password_cli,
};
use apps_adm_medic::web::auth::hash_token;
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::SqlitePool;
use tower::ServiceExt;

async fn setup_app() -> (axum::Router, SqlitePool) {
    let pool = init_memory_pool().await.expect("init memory pool");
    let app = build_router(AppState::new(pool.clone(), AppConfig::default()));
    (app, pool)
}

fn extract_cookie_pair(set_cookie_val: &str) -> String {
    set_cookie_val
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn extract_csrf_from_html(html: &str) -> String {
    let needle = "name=\"_csrf\" value=\"";
    let start = html.find(needle).expect("csrf hidden input in html") + needle.len();
    let rest = &html[start..];
    let end = rest.find('"').expect("closing quote for csrf value");
    rest[..end].to_string()
}

async fn send_form(
    app: &axum::Router,
    uri: &str,
    cookie: Option<&str>,
    body: &str,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(c) = cookie {
        builder = builder.header(COOKIE, c);
    }
    app.clone()
        .oneshot(builder.body(Body::from(body.to_string())).expect("req"))
        .await
        .expect("send form")
}

async fn send_get(app: &axum::Router, uri: &str, cookie: Option<&str>) -> axum::response::Response {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(c) = cookie {
        builder = builder.header(COOKIE, c);
    }
    app.clone()
        .oneshot(builder.body(Body::empty()).expect("req"))
        .await
        .expect("send get")
}

async fn read_html(resp: axum::response::Response) -> String {
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    String::from_utf8(bytes.to_vec()).expect("utf8 html")
}

async fn login_as(app: &axum::Router, username: &str, password: &str) -> (String, String) {
    let body = format!("username={username}&password={password}");
    let resp = send_form(app, "/login", None, &body).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let set_cookie = resp
        .headers()
        .get(SET_COOKIE)
        .expect("set-cookie header")
        .to_str()
        .expect("cookie utf8");
    let cookie = extract_cookie_pair(set_cookie);
    let dash = send_get(app, "/", Some(&cookie)).await;
    assert_eq!(dash.status(), StatusCode::OK);
    let csrf = extract_csrf_from_html(&read_html(dash).await);
    (cookie, csrf)
}

#[tokio::test]
async fn setup_login_csrf_rbac_deactivate_and_logout_flow() {
    let (app, pool) = setup_app().await;

    // 1. Empty DB redirects / and /login to /setup
    let r = send_get(&app, "/", None).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(r.headers().get(LOCATION).unwrap(), "/setup");

    let r = send_get(&app, "/login", None).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(r.headers().get(LOCATION).unwrap(), "/setup");

    // 2. Initial setup creates clinic_settings + Admin + hashed session cookie
    let setup_body = "clinic_name=Klinik+Sehat&doctor_name=dr.+Budi&doctor_sip=SIP-001&address=Jl.+Mawar&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Utama&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    let resp = send_form(&app, "/setup", None, setup_body).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers().get(LOCATION).unwrap(), "/");
    let set_cookie = resp
        .headers()
        .get(SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    let admin_cookie = extract_cookie_pair(&set_cookie);
    let raw_token = admin_cookie.strip_prefix("medic_session=").unwrap();

    // Ensure raw token is NOT stored in DB, only SHA-256 hash
    let stored_hash: String = sqlx::query_scalar("SELECT token_hash FROM sessions LIMIT 1;")
        .fetch_one(&pool)
        .await
        .expect("query session hash");
    assert_ne!(stored_hash, raw_token);
    assert_eq!(stored_hash, hash_token(raw_token));

    // Second setup attempt is redirected to /login
    let second_setup = send_form(&app, "/setup", None, setup_body).await;
    assert_eq!(second_setup.status(), StatusCode::SEE_OTHER);
    assert_eq!(second_setup.headers().get(LOCATION).unwrap(), "/login");

    // 3. Invalid login returns 401 and records LOGIN_FAIL
    let bad_login = send_form(
        &app,
        "/login",
        None,
        "username=admin&password=SalahPassword",
    )
    .await;
    assert_eq!(bad_login.status(), StatusCode::UNAUTHORIZED);
    let fail_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'LOGIN_FAIL';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(fail_count, 1);

    // 4. Valid login returns 303 and records LOGIN_OK
    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    let ok_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'LOGIN_OK';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ok_count, 1);

    // 5. CSRF missing or invalid is rejected with 403
    let no_csrf = send_form(
        &app,
        "/admin/users",
        Some(&admin_cookie),
        "full_name=Resep+1&username=resep1&role=RECEPTIONIST&password=Password123",
    )
    .await;
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);

    let bad_csrf = send_form(
        &app,
        "/admin/users",
        Some(&admin_cookie),
        "_csrf=wrong&full_name=Resep+1&username=resep1&role=RECEPTIONIST&password=Password123",
    )
    .await;
    assert_eq!(bad_csrf.status(), StatusCode::FORBIDDEN);

    // 6. Admin creates RECEPTIONIST, ASSISTANT, DOCTOR users with valid CSRF
    for (full_name, uname, role) in [
        ("Siti Resepsionis", "resepsionis", "RECEPTIONIST"),
        ("Ani Asisten", "asisten", "ASSISTANT"),
        ("dr. Budi", "dokter", "DOCTOR"),
    ] {
        let body = format!(
            "_csrf={admin_csrf}&full_name={}&username={uname}&role={role}&password=Password123",
            full_name.replace(' ', "+")
        );
        let resp = send_form(&app, "/admin/users", Some(&admin_cookie), &body).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    let created_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'USER_CREATE';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(created_count, 3);

    // 7. RBAC enforcement: Admin & Doctor full access; Receptionist & Assistant forbidden
    let (resep_cookie, resep_csrf) = login_as(&app, "resepsionis", "Password123").await;
    let (asst_cookie, asst_csrf) = login_as(&app, "asisten", "Password123").await;
    let (doc_cookie, doc_csrf) = login_as(&app, "dokter", "Password123").await;

    for cookie in [&resep_cookie, &asst_cookie] {
        assert_eq!(
            send_get(&app, "/admin/users", Some(cookie)).await.status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send_get(&app, "/admin/settings", Some(cookie))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    for (cookie, csrf) in [(&resep_cookie, &resep_csrf), (&asst_cookie, &asst_csrf)] {
        assert_eq!(
            send_form(
                &app,
                "/admin/users",
                Some(cookie),
                &format!("_csrf={csrf}&full_name=X&username=xxx&role=ADMIN&password=Password123")
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send_form(
                &app,
                "/admin/settings",
                Some(cookie),
                &format!("_csrf={csrf}&clinic_name=Diubah&doctor_name=dr.+Budi")
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }

    // Doctor has full access to staff management and clinic settings
    assert_eq!(
        send_get(&app, "/admin/users", Some(&doc_cookie))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send_get(&app, "/admin/settings", Some(&doc_cookie))
            .await
            .status(),
        StatusCode::OK
    );
    // Assistant can access full reports (aligned with Doctor) while staying blocked from admin pages
    assert_eq!(
        send_get(&app, "/reports", Some(&asst_cookie))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send_form(
            &app,
            "/admin/settings",
            Some(&doc_cookie),
            &format!("_csrf={doc_csrf}&clinic_name=Klinik+Sehat&doctor_name=dr.+Budi")
        )
        .await
        .status(),
        StatusCode::OK
    );

    // 8. Admin cannot deactivate own account; deactivating another user revokes active session
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin';")
        .fetch_one(&pool)
        .await
        .unwrap();
    let self_toggle = send_form(
        &app,
        &format!("/admin/users/{admin_id}/toggle"),
        Some(&admin_cookie),
        &format!("_csrf={admin_csrf}"),
    )
    .await;
    assert_eq!(self_toggle.status(), StatusCode::CONFLICT);

    let resep_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'resepsionis';")
        .fetch_one(&pool)
        .await
        .unwrap();
    let toggle_resp = send_form(
        &app,
        &format!("/admin/users/{resep_id}/toggle"),
        Some(&admin_cookie),
        &format!("_csrf={admin_csrf}"),
    )
    .await;
    assert_eq!(toggle_resp.status(), StatusCode::OK);

    // Revoked session redirects to /login and login fails with 401
    let after_revoke = send_get(&app, "/", Some(&resep_cookie)).await;
    assert_eq!(after_revoke.status(), StatusCode::SEE_OTHER);
    assert_eq!(after_revoke.headers().get(LOCATION).unwrap(), "/login");

    let deactivated_login = send_form(
        &app,
        "/login",
        None,
        "username=resepsionis&password=Password123",
    )
    .await;
    assert_eq!(deactivated_login.status(), StatusCode::UNAUTHORIZED);

    // 9. Logout removes session and redirects to /login
    let logout_resp = send_form(
        &app,
        "/logout",
        Some(&admin_cookie),
        &format!("_csrf={admin_csrf}"),
    )
    .await;
    assert_eq!(logout_resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(logout_resp.headers().get(LOCATION).unwrap(), "/login");

    let after_logout = send_get(&app, "/", Some(&admin_cookie)).await;
    assert_eq!(after_logout.status(), StatusCode::SEE_OTHER);
    assert_eq!(after_logout.headers().get(LOCATION).unwrap(), "/login");
}

#[tokio::test]
async fn login_respects_remember_shift_cookie_behavior() {
    let (app, _pool) = setup_app().await;

    let setup_body = "clinic_name=Klinik+Cookie&doctor_name=dr.+Cookie&doctor_sip=SIP-C1&address=Jl.+Cookie&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Cookie&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    let setup_resp = send_form(&app, "/setup", None, setup_body).await;
    assert_eq!(setup_resp.status(), StatusCode::SEE_OTHER);

    // Unchecked remember_shift -> browser session cookie (no Max-Age)
    let session_resp = send_form(
        &app,
        "/login",
        None,
        "username=admin&password=Rahasia123&remember_present=1",
    )
    .await;
    assert_eq!(session_resp.status(), StatusCode::SEE_OTHER);
    let session_cookie = session_resp
        .headers()
        .get(SET_COOKIE)
        .expect("set-cookie header")
        .to_str()
        .expect("utf8");
    assert!(session_cookie.contains("HttpOnly"));
    assert!(session_cookie.contains("SameSite=Lax"));
    assert!(
        !session_cookie.contains("Max-Age="),
        "browser session cookie must not contain Max-Age: {session_cookie}"
    );

    // Checked remember_shift -> persistent cookie with Max-Age
    let shift_resp = send_form(
        &app,
        "/login",
        None,
        "username=admin&password=Rahasia123&remember_present=1&remember_shift=1",
    )
    .await;
    assert_eq!(shift_resp.status(), StatusCode::SEE_OTHER);
    let shift_cookie = shift_resp
        .headers()
        .get(SET_COOKIE)
        .expect("set-cookie header")
        .to_str()
        .expect("utf8");
    assert!(shift_cookie.contains("HttpOnly"));
    assert!(shift_cookie.contains("SameSite=Lax"));
    assert!(
        shift_cookie.contains("Max-Age="),
        "remember_shift cookie must contain Max-Age: {shift_cookie}"
    );
}

#[tokio::test]
async fn password_reset_revokes_sessions_and_enforces_rbac_and_length() {
    let (app, pool) = setup_app().await;

    let setup_body = "clinic_name=Klinik+Reset&doctor_name=dr.+Reset&doctor_sip=SIP-R1&address=Jl.+Reset&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Reset&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    let setup_resp = send_form(&app, "/setup", None, setup_body).await;
    assert_eq!(setup_resp.status(), StatusCode::SEE_OTHER);

    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    for (full_name, uname, role) in [
        ("Siti Resepsionis", "resepsionis", "RECEPTIONIST"),
        ("Ani Asisten", "asisten", "ASSISTANT"),
        ("dr. Budi", "dokter", "DOCTOR"),
    ] {
        let body = format!(
            "_csrf={admin_csrf}&full_name={}&username={uname}&role={role}&password=Password123",
            full_name.replace(' ', "+")
        );
        assert_eq!(
            send_form(&app, "/admin/users", Some(&admin_cookie), &body)
                .await
                .status(),
            StatusCode::OK
        );
    }

    let (resep_cookie, resep_csrf) = login_as(&app, "resepsionis", "Password123").await;
    let (asst_cookie, asst_csrf) = login_as(&app, "asisten", "Password123").await;
    let (doc_cookie, doc_csrf) = login_as(&app, "dokter", "Password123").await;

    let resep_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'resepsionis';")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Receptionist and Assistant get 403
    for (cookie, csrf) in [(&resep_cookie, &resep_csrf), (&asst_cookie, &asst_csrf)] {
        assert_eq!(
            send_form(
                &app,
                &format!("/admin/users/{resep_id}/reset-password"),
                Some(cookie),
                &format!("_csrf={csrf}&new_password=BaruPassword123"),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }

    // Short password < 8 chars or whitespace-only -> 400
    for bad_pw in ["pendek", "++++++++"] {
        assert_eq!(
            send_form(
                &app,
                &format!("/admin/users/{resep_id}/reset-password"),
                Some(&admin_cookie),
                &format!("_csrf={admin_csrf}&new_password={bad_pw}"),
            )
            .await
            .status(),
            StatusCode::BAD_REQUEST
        );
    }

    // Lock receptionist account via 5 failed login attempts, verify 6th is 429
    for _ in 0..5 {
        assert_eq!(
            send_form(
                &app,
                "/login",
                None,
                "username=resepsionis&password=SalahPassword",
            )
            .await
            .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        send_form(
            &app,
            "/login",
            None,
            "username=resepsionis&password=Password123",
        )
        .await
        .status(),
        StatusCode::TOO_MANY_REQUESTS
    );

    // Admin resets receptionist password -> 200, old session returns 401, and rate limit clears
    let reset_ok = send_form(
        &app,
        &format!("/admin/users/{resep_id}/reset-password"),
        Some(&admin_cookie),
        &format!("_csrf={admin_csrf}&new_password=PasswordBaru99"),
    )
    .await;
    assert_eq!(reset_ok.status(), StatusCode::OK);

    assert_eq!(
        send_get(&app, "/patients", Some(&resep_cookie))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );

    // Old password fails, new password succeeds
    assert_eq!(
        send_form(
            &app,
            "/login",
            None,
            "username=resepsionis&password=Password123",
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
    let (_new_resep_cookie, _new_resep_csrf) =
        login_as(&app, "resepsionis", "PasswordBaru99").await;

    // Doctor can also reset password
    let doc_reset = send_form(
        &app,
        &format!("/admin/users/{resep_id}/reset-password"),
        Some(&doc_cookie),
        &format!("_csrf={doc_csrf}&new_password=PasswordDokter99"),
    )
    .await;
    assert_eq!(doc_reset.status(), StatusCode::OK);

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'USER_PASSWORD_RESET' AND entity_id = ?1;",
    )
    .bind(resep_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 2);
}

#[tokio::test]
async fn login_rate_limit_blocks_sixth_attempt_without_affecting_other_users() {
    let (app, pool) = setup_app().await;

    let setup_body = "clinic_name=Klinik+Limit&doctor_name=dr.+Limit&doctor_sip=SIP-L1&address=Jl.+Limit&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Limit&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    let setup_resp = send_form(&app, "/setup", None, setup_body).await;
    assert_eq!(setup_resp.status(), StatusCode::SEE_OTHER);

    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    let create_doc = format!(
        "_csrf={admin_csrf}&full_name=dr.+Lain&username=dokter&role=DOCTOR&password=Password123"
    );
    assert_eq!(
        send_form(&app, "/admin/users", Some(&admin_cookie), &create_doc)
            .await
            .status(),
        StatusCode::OK
    );

    // 5 failed attempts return 401
    for attempt in 1..=5 {
        let resp = send_form(
            &app,
            "/login",
            None,
            "username=admin&password=SalahPassword",
        )
        .await;
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "attempt {attempt} should return 401"
        );
    }

    // 6th attempt returns 429 even with correct password (without spamming audit_logs)
    let blocked = send_form(&app, "/login", None, "username=admin&password=Rahasia123").await;
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);

    let rate_limit_audit: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'LOGIN_RATE_LIMITED';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rate_limit_audit, 0);

    // Another username is NOT blocked
    let other_ok = send_form(&app, "/login", None, "username=dokter&password=Password123").await;
    assert_eq!(other_ok.status(), StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn delete_expired_sessions_removes_only_expired_and_preserves_active_session() {
    let (app, pool) = setup_app().await;

    let setup_body = "clinic_name=Klinik+Sesi&doctor_name=dr.+Sesi&doctor_sip=SIP-S1&address=Jl.+Sesi&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Sesi&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    let setup_resp = send_form(&app, "/setup", None, setup_body).await;
    assert_eq!(setup_resp.status(), StatusCode::SEE_OTHER);

    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin';")
        .fetch_one(&pool)
        .await
        .expect("query admin id");

    // Start from a clean sessions table to assert exact deletion counts.
    sqlx::query("DELETE FROM sessions;")
        .execute(&pool)
        .await
        .expect("clear initial session");

    let expired_raw = "expired-session-token-test";
    let expired_hash = hash_token(expired_raw);
    let active_raw = "active-session-token-test";
    let active_hash = hash_token(active_raw);

    create_session(
        &pool,
        UserId(admin_id),
        &expired_hash,
        "csrf-expired",
        &now_wib_plus_hours(-2),
    )
    .await
    .expect("insert expired session");
    create_session(
        &pool,
        UserId(admin_id),
        &active_hash,
        "csrf-active",
        &now_wib_plus_hours(4),
    )
    .await
    .expect("insert active session");

    let total_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions;")
        .fetch_one(&pool)
        .await
        .expect("count before cleanup");
    assert_eq!(total_before, 2);

    let deleted = delete_expired_sessions(&pool)
        .await
        .expect("delete expired sessions");
    assert_eq!(deleted, 1);

    let total_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions;")
        .fetch_one(&pool)
        .await
        .expect("count after cleanup");
    assert_eq!(total_after, 1);

    let expired_remaining: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE token_hash = ?1;")
            .bind(&expired_hash)
            .fetch_one(&pool)
            .await
            .expect("count expired remaining");
    assert_eq!(expired_remaining, 0);

    let active_session = find_valid_session_by_hash(&pool, &active_hash, &now_wib())
        .await
        .expect("find active session");
    assert!(active_session.is_some());

    // Active cookie still accesses protected dashboard; expired cookie is redirected to /login.
    let active_cookie = format!("medic_session={active_raw}");
    let expired_cookie = format!("medic_session={expired_raw}");
    assert_eq!(
        send_get(&app, "/", Some(&active_cookie)).await.status(),
        StatusCode::OK
    );
    let expired_resp = send_get(&app, "/", Some(&expired_cookie)).await;
    assert_eq!(expired_resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(expired_resp.headers().get(LOCATION).unwrap(), "/login");

    // Second run is idempotent with 0 rows affected.
    let deleted_again = delete_expired_sessions(&pool)
        .await
        .expect("second delete expired sessions");
    assert_eq!(deleted_again, 0);
}

#[tokio::test]
async fn login_shared_device_overrides_remember_shift_with_one_hour_session() {
    let (app, pool) = setup_app().await;

    let setup_body = "clinic_name=Klinik+Shared&doctor_name=dr.+Shared&doctor_sip=SIP-SH1&address=Jl.+Shared&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Shared&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );

    let resp = send_form(
        &app,
        "/login",
        None,
        "username=admin&password=Rahasia123&remember_present=1&remember_shift=1&shared_device=1",
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);

    let set_cookie = resp
        .headers()
        .get(SET_COOKIE)
        .expect("set-cookie header")
        .to_str()
        .expect("utf8");
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(
        set_cookie.contains("Max-Age=3600"),
        "shared_device=1 must override remember_shift with Max-Age=3600, got: {set_cookie}"
    );

    let cookie_pair = extract_cookie_pair(set_cookie);
    let raw_token = cookie_pair
        .strip_prefix("medic_session=")
        .expect("medic_session prefix");
    let token_hash = hash_token(raw_token);

    let (created_at, expires_at): (String, String) =
        sqlx::query_as("SELECT created_at, expires_at FROM sessions WHERE token_hash = ?1;")
            .bind(&token_hash)
            .fetch_one(&pool)
            .await
            .expect("query shared session timestamps");

    let created_dt = chrono::DateTime::parse_from_rfc3339(&created_at).expect("parse created_at");
    let expires_dt = chrono::DateTime::parse_from_rfc3339(&expires_at).expect("parse expires_at");
    let ttl_secs = (expires_dt - created_dt).num_seconds();
    assert!(
        (3590..=3610).contains(&ttl_secs),
        "expected ~3600s session TTL for shared device, got {ttl_secs}s"
    );
}

#[tokio::test]
async fn reset_admin_password_cli_resets_reactivates_revokes_sessions_and_rejects_non_admin() {
    let (app, pool) = setup_app().await;

    let setup_body = "clinic_name=Klinik+Cli&doctor_name=dr.+Cli&doctor_sip=SIP-CL1&address=Jl.+Cli&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Cli&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );

    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    let create_doc = format!(
        "_csrf={admin_csrf}&full_name=dr.+Bukan+Admin&username=dokter&role=DOCTOR&password=Password123"
    );
    assert_eq!(
        send_form(&app, "/admin/users", Some(&admin_cookie), &create_doc)
            .await
            .status(),
        StatusCode::OK
    );

    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin';")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Deactivate admin account directly in DB to verify CLI reset reactivates it
    sqlx::query("UPDATE users SET is_active = 0 WHERE id = ?1;")
        .bind(admin_id)
        .execute(&pool)
        .await
        .unwrap();

    let new_hash = password::hash_password("AdminBaru2026").expect("hash new password");

    // Non-admin username and unknown username are rejected with NotFound
    assert!(matches!(
        reset_admin_password_cli(&pool, Some("dokter"), &new_hash).await,
        Err(AppError::NotFound(_))
    ));
    assert!(matches!(
        reset_admin_password_cli(&pool, Some("tidak_ada"), &new_hash).await,
        Err(AppError::NotFound(_))
    ));

    // Default (None) resets first ADMIN account, reactivates it, revokes old sessions, and logs audit
    let reset_username = reset_admin_password_cli(&pool, None, &new_hash)
        .await
        .expect("reset first admin");
    assert_eq!(reset_username, "admin");

    let is_active: i64 = sqlx::query_scalar("SELECT is_active FROM users WHERE id = ?1;")
        .bind(admin_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(is_active, 1);

    let active_sessions: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = ?1;")
            .bind(admin_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(active_sessions, 0);

    // Old admin session is invalid
    assert_eq!(
        send_get(&app, "/patients", Some(&admin_cookie))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );

    // Old password rejected, new password succeeds
    assert_eq!(
        send_form(&app, "/login", None, "username=admin&password=Rahasia123")
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let (_new_cookie, _new_csrf) = login_as(&app, "admin", "AdminBaru2026").await;

    // Named reset (case-insensitive) also succeeds
    let new_hash2 = password::hash_password("AdminBaruKedua2026").expect("hash second");
    let reset_named = reset_admin_password_cli(&pool, Some("ADMIN"), &new_hash2)
        .await
        .expect("reset named admin");
    assert_eq!(reset_named, "admin");
    let (_new_cookie2, _new_csrf2) = login_as(&app, "admin", "AdminBaruKedua2026").await;

    // Audit log recorded twice without leaking any password/hash
    let audits: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'ADMIN_PASSWORD_RESET_CLI' AND entity_type = 'user' AND entity_id = ?1;",
    )
    .bind(admin_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audits.len(), 2);
    for summary in audits {
        assert!(!summary.contains("AdminBaru"));
        assert!(!summary.contains("$argon2"));
    }
}
