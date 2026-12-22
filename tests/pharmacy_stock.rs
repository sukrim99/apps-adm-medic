use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{today_wib_plus_days, Role};
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::SqlitePool;
use tower::ServiceExt;

async fn setup() -> (axum::Router, SqlitePool) {
    let pool = init_memory_pool().await.expect("init memory pool");
    let app = build_router(AppState::new(pool.clone(), AppConfig::default()));

    let hash = password::hash_password("Rahasia123").expect("hash");
    let admin_id = auth_repo::create_initial_setup(
        &pool,
        auth_repo::SetupData {
            clinic_name: "Klinik Uji",
            doctor_name: "dr. Uji",
            doctor_sip: "SIP-1",
            address: "Jl. Uji",
            phone: "08123",
            thermal_width_mm: 80,
            admin_username: "admin",
            admin_full_name: "Admin Uji",
            admin_password_hash: &hash,
        },
    )
    .await
    .expect("setup");

    auth_repo::create_user(
        &pool,
        "asisten",
        "Asisten Uji",
        Role::Assistant,
        &hash,
        admin_id,
    )
    .await
    .expect("create assistant");
    auth_repo::create_user(
        &pool,
        "resep",
        "Resepsionis Uji",
        Role::Receptionist,
        &hash,
        admin_id,
    )
    .await
    .expect("create receptionist");
    auth_repo::create_user(&pool, "dokter", "Dokter Uji", Role::Doctor, &hash, admin_id)
        .await
        .expect("create doctor");

    (app, pool)
}

async fn login(app: &axum::Router, username: &str) -> (String, String) {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/login")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(format!(
                    "username={username}&password=Rahasia123"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    let cookie = resp
        .headers()
        .get(SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let dash = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let html = String::from_utf8(
        dash.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    let needle = "name=\"_csrf\" value=\"";
    let start = html.find(needle).unwrap() + needle.len();
    let end = html[start..].find('"').unwrap();
    (cookie, html[start..start + end].to_string())
}

async fn post_form(
    app: &axum::Router,
    uri: &str,
    cookie: &str,
    body: String,
) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(COOKIE, cookie)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn get_text(app: &axum::Router, uri: &str, cookie: &str) -> (StatusCode, String) {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let body = String::from_utf8(
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    (status, body)
}

#[tokio::test]
async fn pharmacy_batches_opname_alerts_and_rbac() {
    let (app, pool) = setup().await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;
    let (resep_cookie, _) = login(&app, "resep").await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;

    // 1. Create medicine (min_stock = 15)
    let r = post_form(
        &app,
        "/pharmacy/medicines",
        &asst_cookie,
        format!("_csrf={asst_csrf}&name=Paracetamol+500mg&code=&unit=tablet&category=Analgesik&sell_price=5000&min_stock=15"),
    )
    .await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);

    // 2. Receive 2 batches: 1 expiring in 30 days (qty 10), 1 expiring in 180 days (qty 20)
    let ed_soon = today_wib_plus_days(30);
    let ed_later = today_wib_plus_days(180);

    let b1 = post_form(
        &app,
        "/pharmacy/medicines/1/stock-in",
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&batch_number=B-SOON&expiry_date={ed_soon}&buy_price=2000&qty=10"
        ),
    )
    .await;
    assert_eq!(b1.status(), StatusCode::SEE_OTHER);

    let b2 = post_form(
        &app,
        "/pharmacy/medicines/1/stock-in",
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&batch_number=B-LATER&expiry_date={ed_later}&buy_price=2000&qty=20"
        ),
    )
    .await;
    assert_eq!(b2.status(), StatusCode::SEE_OTHER);

    // Dashboard shows expiring soon alert (1 batch <= 60 days)
    let (dash_st, dash_html) = get_text(&app, "/", &asst_cookie).await;
    assert_eq!(dash_st, StatusCode::OK);
    assert!(dash_html.contains("Peringatan Stok Obat"));
    assert!(dash_html.contains("1 batch kedaluwarsa"));

    // 3. Opname out > remaining is rejected, stock never goes negative
    let too_much = post_form(
        &app,
        "/pharmacy/medicines/1/adjust",
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&batch_id=1&movement_type=ADJUSTMENT_OUT&qty=50&reason=Tes+lebih"
        ),
    )
    .await;
    assert_eq!(too_much.status(), StatusCode::CONFLICT);

    // Missing reason rejected
    let no_reason = post_form(
        &app,
        "/pharmacy/medicines/1/adjust",
        &asst_cookie,
        format!("_csrf={asst_csrf}&batch_id=1&movement_type=ADJUSTMENT_OUT&qty=2&reason="),
    )
    .await;
    assert_eq!(no_reason.status(), StatusCode::BAD_REQUEST);

    // Valid opname reduces stock from 30 -> 12 (<= min_stock 15 -> triggers low stock alert!)
    let adj_ok = post_form(
        &app,
        "/pharmacy/medicines/1/adjust",
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&batch_id=2&movement_type=ADJUSTMENT_OUT&qty=18&reason=Hitung+fisik"
        ),
    )
    .await;
    assert_eq!(adj_ok.status(), StatusCode::SEE_OTHER);

    let remaining_b2: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = 2;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(remaining_b2, 2);

    let movements_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stock_movements;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(movements_count, 3);

    let (_, dash_after) = get_text(&app, "/", &asst_cookie).await;
    assert!(dash_after.contains("1 obat stok menipis"));

    // 4. RBAC: Receptionist 403 on GET /pharmacy; Doctor read-only (200 GET, 403 POST)
    let (resep_st, _) = get_text(&app, "/pharmacy", &resep_cookie).await;
    assert_eq!(resep_st, StatusCode::FORBIDDEN);

    let (doc_get, _) = get_text(&app, "/pharmacy", &doc_cookie).await;
    assert_eq!(doc_get, StatusCode::OK);

    assert_eq!(
        post_form(
            &app,
            "/pharmacy/medicines",
            &doc_cookie,
            format!("_csrf={doc_csrf}&name=Amox&unit=kapsul&sell_price=1000&min_stock=5"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_form(
            &app,
            "/pharmacy/medicines/1/stock-in",
            &doc_cookie,
            format!("_csrf={doc_csrf}&batch_number=B-DOC&expiry_date={ed_later}&qty=5"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_form(
            &app,
            "/pharmacy/medicines/1/adjust",
            &doc_cookie,
            format!("_csrf={doc_csrf}&batch_id=1&movement_type=ADJUSTMENT_OUT&qty=1&reason=Tes"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
}
