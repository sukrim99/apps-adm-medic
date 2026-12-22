use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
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

    // 7. RBAC enforcement across all non-Admin roles
    let (resep_cookie, resep_csrf) = login_as(&app, "resepsionis", "Password123").await;
    let (asst_cookie, _) = login_as(&app, "asisten", "Password123").await;
    let (doc_cookie, doc_csrf) = login_as(&app, "dokter", "Password123").await;

    for cookie in [&resep_cookie, &asst_cookie, &doc_cookie] {
        assert_eq!(
            send_get(&app, "/admin/users", Some(cookie)).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        send_form(
            &app,
            "/admin/users",
            Some(&resep_cookie),
            &format!("_csrf={resep_csrf}&full_name=X&username=xxx&role=ADMIN&password=Password123")
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send_get(&app, "/admin/settings", Some(&resep_cookie))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send_get(&app, "/admin/settings", Some(&asst_cookie))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    // Doctor can view settings but cannot edit
    assert_eq!(
        send_get(&app, "/admin/settings", Some(&doc_cookie))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send_form(
            &app,
            "/admin/settings",
            Some(&doc_cookie),
            &format!("_csrf={doc_csrf}&clinic_name=Diubah&doctor_name=dr.+Budi")
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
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
