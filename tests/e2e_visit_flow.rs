use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{today_wib_plus_days, Role};
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::SqlitePool;
use tower::ServiceExt;

async fn setup_clinic() -> (axum::Router, SqlitePool) {
    let pool = init_memory_pool().await.expect("init memory pool");
    let app = build_router(AppState::new(pool.clone(), AppConfig::default()));

    let hash = password::hash_password("Rahasia123").expect("hash");
    let admin_id = auth_repo::create_initial_setup(
        &pool,
        auth_repo::SetupData {
            clinic_name: "Klinik E2E Sehat",
            doctor_name: "dr. Budi Santoso",
            doctor_sip: "SIP-503/E2E",
            address: "Jl. Merdeka No. 10",
            phone: "08123456789",
            thermal_width_mm: 80,
            admin_username: "admin",
            admin_full_name: "Admin Klinik",
            admin_password_hash: &hash,
        },
    )
    .await
    .expect("setup");

    for (u, n, r) in [
        ("resep", "Siti Resepsionis", Role::Receptionist),
        ("asisten", "Ani Asisten", Role::Assistant),
        ("dokter", "dr. Budi Santoso", Role::Doctor),
    ] {
        auth_repo::create_user(&pool, u, n, r, &hash, admin_id)
            .await
            .expect("create user");
    }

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
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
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
    let st = resp.status();
    let text = String::from_utf8(
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    (st, text)
}

#[tokio::test]
async fn full_patient_journey_registered_to_paid_across_four_roles() {
    let (app, pool) = setup_clinic().await;
    let (admin_c, admin_csrf) = login(&app, "admin").await;
    let (resep_c, resep_csrf) = login(&app, "resep").await;
    let (asst_c, asst_csrf) = login(&app, "asisten").await;
    let (doc_c, doc_csrf) = login(&app, "dokter").await;

    // Admin adds service tariff (Rp 50.000) & medicine (Paracetamol Rp 3.000/tab)
    assert_eq!(
        post_form(
            &app,
            "/billing/tariffs",
            &admin_c,
            format!("_csrf={admin_csrf}&name=Konsultasi+Dokter+Umum&code=JS-001&price=50000"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        post_form(
            &app,
            "/pharmacy/medicines",
            &admin_c,
            format!("_csrf={admin_csrf}&name=Paracetamol+500mg&code=OB-001&unit=tablet&category=Umum&sell_price=3000&min_stock=5"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // 3 batches: 1 expired (qty 50 - MUST BE SKIPPED), 1 active soon (qty 6), 1 active later (qty 20)
    let ed_expired = today_wib_plus_days(-10);
    let ed_soon = today_wib_plus_days(20);
    let ed_later = today_wib_plus_days(200);
    for (batch, ed, qty) in [
        ("B-EXP", ed_expired, 50),
        ("B-SOON", ed_soon, 6),
        ("B-LATER", ed_later, 20),
    ] {
        assert_eq!(
            post_form(
                &app,
                "/pharmacy/medicines/1/stock-in",
                &asst_c,
                format!("_csrf={asst_csrf}&batch_number={batch}&expiry_date={ed}&buy_price=1500&qty={qty}"),
            )
            .await
            .status(),
            StatusCode::SEE_OTHER
        );
    }

    // Step 1: Receptionist registers patient & daily visit -> REGISTERED (RM-000001, A-001)
    let p_resp = post_form(
        &app,
        "/patients",
        &resep_c,
        format!("_csrf={resep_csrf}&full_name=Budi+Pratama&birth_date=1988-06-15&gender=L&phone=0812555111&address=Jl.+Pahlawan"),
    )
    .await;
    assert_eq!(p_resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        p_resp.headers().get(LOCATION).unwrap(),
        "/patients/1?baru=1"
    );

    assert_eq!(
        post_form(
            &app,
            "/visits",
            &resep_c,
            format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Demam+2+hari"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // Step 2: Assistant records vitals & allergy -> VITALS_DONE
    assert_eq!(
        post_form(
            &app,
            "/vitals/1",
            &asst_c,
            format!("_csrf={asst_csrf}&systolic_mmhg=120&diastolic_mmhg=80&heart_rate_bpm=82&temperature_c=38.1&spo2_pct=98&chief_complaint=Demam+2+hari&allergies=Amoxicillin"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // Step 3: Doctor opens EMR (sees allergy banner), saves SOAP rev 1 + rev 2 + tariff + 10 tab Paracetamol -> EXAMINED
    let (emr_st, emr_html) = get_text(&app, "/emr/1", &doc_c).await;
    assert_eq!(emr_st, StatusCode::OK);
    assert!(emr_html.contains("Amoxicillin"));

    for assessment in ["Febris akut", "ISPA ringan"] {
        assert_eq!(
            post_form(
                &app,
                "/emr/1",
                &doc_c,
                format!("_csrf={doc_csrf}&subjective=Demam&objective=Suhu+38.1&assessment={assessment}&plan=Istirahat&service_tariff_id=1&medicine_id=1&rx_qty=10&rx_dosage=3x1+sesudah+makan"),
            )
            .await
            .status(),
            StatusCode::SEE_OTHER
        );
    }
    let rev_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM medical_records WHERE visit_id = 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rev_count, 2);

    // Step 4: Assistant dispenses 10 tablets via FEFO -> B-EXP untouched (50), B-SOON depleted (0), B-LATER deducted 4 (16)
    let (disp_st, disp_html) = get_text(&app, "/pharmacy/dispense/1", &asst_c).await;
    assert_eq!(disp_st, StatusCode::OK);
    assert!(disp_html.contains("Amoxicillin"));

    assert_eq!(
        post_form(
            &app,
            "/pharmacy/dispense/1",
            &asst_c,
            format!("_csrf={asst_csrf}"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    let b_exp: i64 = sqlx::query_scalar(
        "SELECT qty_remaining FROM medicine_batches WHERE batch_number = 'B-EXP';",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let b_soon: i64 = sqlx::query_scalar(
        "SELECT qty_remaining FROM medicine_batches WHERE batch_number = 'B-SOON';",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let b_later: i64 = sqlx::query_scalar(
        "SELECT qty_remaining FROM medicine_batches WHERE batch_number = 'B-LATER';",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((b_exp, b_soon, b_later), (50, 0, 16));

    // Step 5: Receptionist checks bill (50.000 + 10*3.000 = 80.000), discount 5.000 -> total 75.000, pays 100.000 CASH -> change 25.000
    assert_eq!(
        post_form(
            &app,
            "/billing/1/pay",
            &resep_c,
            format!(
                "_csrf={resep_csrf}&discount_amount=5000&payment_method=CASH&paid_amount=100000"
            ),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    let final_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = 1;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(final_status, "PAID");

    let (total_amt, change_amt): (i64, i64) =
        sqlx::query_as("SELECT total_amount, change_amount FROM invoices WHERE visit_id = 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((total_amt, change_amt), (75_000, 25_000));

    // Print receipts (thermal58, thermal80, a4)
    for mode in ["thermal58", "thermal80", "a4"] {
        let (st, html) = get_text(&app, &format!("/billing/1/receipt?mode={mode}"), &resep_c).await;
        assert_eq!(st, StatusCode::OK, "receipt mode {mode}");
        assert!(html.contains("Klinik E2E Sehat"));
        assert!(html.contains("75.000"));
        assert!(html.contains("25.000"));
    }

    // Verify critical audit trail entries exist and contain zero patient PHI
    let summaries: Vec<String> = sqlx::query_scalar("SELECT summary FROM audit_logs;")
        .fetch_all(&pool)
        .await
        .unwrap();
    for s in summaries {
        assert!(!s.contains("Budi"), "PHI leak in audit summary: {s}");
        assert!(!s.contains("Amoxicillin"), "PHI leak in audit summary: {s}");
    }
}
