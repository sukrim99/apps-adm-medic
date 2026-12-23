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

    // 4. RBAC: Receptionist 403 on GET /pharmacy; Doctor has full management access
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
        StatusCode::SEE_OTHER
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
        StatusCode::SEE_OTHER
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
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn pharmacy_quick_stock_in_edit_soft_deactivate_and_activate() {
    let (app, pool) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let ed = today_wib_plus_days(180);

    // Create medicine as Admin
    let create_resp = post_form(
        &app,
        "/pharmacy/medicines",
        &admin_cookie,
        format!("_csrf={admin_csrf}&name=Ibuprofen+400mg&code=&unit=tablet&category=Analgesik&sell_price=4000&min_stock=10"),
    )
    .await;
    assert_eq!(create_resp.status(), StatusCode::SEE_OTHER);

    // Quick stock-in works for Admin, Doctor, and Assistant
    for (cookie, csrf, batch, qty) in [
        (&admin_cookie, &admin_csrf, "B-ADM", 10),
        (&doc_cookie, &doc_csrf, "B-DOC", 15),
        (&asst_cookie, &asst_csrf, "B-AST", 20),
    ] {
        let resp = post_form(
            &app,
            "/pharmacy/stock-in",
            cookie,
            format!("_csrf={csrf}&medicine_id=1&batch_number={batch}&expiry_date={ed}&buy_price=2000&qty={qty}"),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER, "batch {batch}");
    }

    // Receptionist forbidden on quick stock-in, edit, deactivate, activate
    assert_eq!(
        post_form(
            &app,
            "/pharmacy/stock-in",
            &resep_cookie,
            format!("_csrf={resep_csrf}&medicine_id=1&batch_number=B-RSP&expiry_date={ed}&buy_price=2000&qty=5"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_form(
            &app,
            "/pharmacy/medicines/1/edit",
            &resep_cookie,
            format!("_csrf={resep_csrf}&name=Blocked&unit=tablet&category=Umum&sell_price=1000&min_stock=1"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_form(
            &app,
            "/pharmacy/medicines/1/deactivate",
            &resep_cookie,
            format!("_csrf={resep_csrf}"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_form(
            &app,
            "/pharmacy/medicines/1/activate",
            &resep_cookie,
            format!("_csrf={resep_csrf}"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // Edit medicine as Assistant (index source) and Doctor (detail source)
    let edit_idx = post_form(
        &app,
        "/pharmacy/medicines/1/edit",
        &asst_cookie,
        format!("_csrf={asst_csrf}&name=Ibuprofen+400+MG&unit=kaplet&category=Antinyeri&sell_price=4500&min_stock=12&source=index"),
    )
    .await;
    assert_eq!(edit_idx.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        edit_idx.headers().get(header::LOCATION).unwrap(),
        "/pharmacy?tab=stok&msg=updated"
    );

    let edit_detail = post_form(
        &app,
        "/pharmacy/medicines/1/edit",
        &doc_cookie,
        format!("_csrf={doc_csrf}&name=Ibuprofen+400mg+Klinik&unit=kaplet&category=Analgesik&sell_price=5000&min_stock=8"),
    )
    .await;
    assert_eq!(edit_detail.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        edit_detail.headers().get(header::LOCATION).unwrap(),
        "/pharmacy/medicines/1?msg=updated"
    );

    // Seed an existing prescription item referencing medicine #1 to confirm soft-deactivate keeps it intact
    let now = apps_adm_medic::domain::now_wib();
    let today = apps_adm_medic::domain::today_wib();
    let patient_id: i64 = sqlx::query_scalar(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES ('RM-000100', 'Pasien Resep', '1990-01-01', 'L', ?1, ?1) RETURNING id;",
    )
    .bind(&now)
    .fetch_one(&pool)
    .await
    .unwrap();
    let visit_id: i64 = sqlx::query_scalar(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES (?1, 'A-001', ?2, 'EXAMINED', 1, ?3, ?3) RETURNING id;",
    )
    .bind(&today)
    .bind(patient_id)
    .bind(&now)
    .fetch_one(&pool)
    .await
    .unwrap();
    let rx_id: i64 = sqlx::query_scalar(
        "INSERT INTO prescriptions (visit_id, status, created_by, created_at)
         VALUES (?1, 'PENDING', 1, ?2) RETURNING id;",
    )
    .bind(visit_id)
    .bind(&now)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prescription_items (prescription_id, medicine_id, qty, dosage_instruction, unit_price_snapshot)
         VALUES (?1, 1, 6, '3x1', 5000);",
    )
    .bind(rx_id)
    .execute(&pool)
    .await
    .unwrap();

    // Soft-deactivate medicine #1
    let deact = post_form(
        &app,
        "/pharmacy/medicines/1/deactivate",
        &admin_cookie,
        format!("_csrf={admin_csrf}"),
    )
    .await;
    assert_eq!(deact.status(), StatusCode::SEE_OTHER);

    let is_active_after_deact: i64 =
        sqlx::query_scalar("SELECT is_active FROM medicines WHERE id = 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(is_active_after_deact, 0);

    // Existing prescription item remains intact
    let rx_item_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM prescription_items WHERE medicine_id = 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rx_item_count, 1);

    // Stock-in rejected with 409 while inactive (both detail and quick routes)
    let blocked_detail = post_form(
        &app,
        "/pharmacy/medicines/1/stock-in",
        &asst_cookie,
        format!("_csrf={asst_csrf}&batch_number=B-OFF&expiry_date={ed}&buy_price=2000&qty=5"),
    )
    .await;
    assert_eq!(blocked_detail.status(), StatusCode::CONFLICT);

    let blocked_quick = post_form(
        &app,
        "/pharmacy/stock-in",
        &doc_cookie,
        format!("_csrf={doc_csrf}&medicine_id=1&batch_number=B-OFF2&expiry_date={ed}&buy_price=2000&qty=5"),
    )
    .await;
    assert_eq!(blocked_quick.status(), StatusCode::CONFLICT);

    // Reactivate medicine #1 -> stock-in works again
    let react = post_form(
        &app,
        "/pharmacy/medicines/1/activate",
        &doc_cookie,
        format!("_csrf={doc_csrf}"),
    )
    .await;
    assert_eq!(react.status(), StatusCode::SEE_OTHER);

    let is_active_after_react: i64 =
        sqlx::query_scalar("SELECT is_active FROM medicines WHERE id = 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(is_active_after_react, 1);

    let stock_after_react = post_form(
        &app,
        "/pharmacy/stock-in",
        &asst_cookie,
        format!("_csrf={asst_csrf}&medicine_id=1&batch_number=B-BACK&expiry_date={ed}&buy_price=2000&qty=5"),
    )
    .await;
    assert_eq!(stock_after_react.status(), StatusCode::SEE_OTHER);

    // Audit trail contains update/deactivate/activate actions
    let audit_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs WHERE action IN ('MEDICINE_UPDATE', 'MEDICINE_DEACTIVATE', 'MEDICINE_ACTIVATE') ORDER BY id ASC;",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        audit_actions,
        vec![
            "MEDICINE_UPDATE",
            "MEDICINE_UPDATE",
            "MEDICINE_DEACTIVATE",
            "MEDICINE_ACTIVATE"
        ]
    );
}
