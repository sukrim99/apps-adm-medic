use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::Role;
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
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
    let body = format!("username={username}&password=Rahasia123");
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/login")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(body))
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
async fn patients_rm_search_queue_cancel_and_rbac() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;

    // 1. Create patient 1 without NIK -> RM-000001
    let r1 = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Budi+Santoso&birth_date=1990-04-12&gender=L&phone=081200001&address=Jl.+Melati&nik=&blood_type=O&allergies=Amoxicillin"),
    )
    .await;
    assert_eq!(r1.status(), StatusCode::SEE_OTHER);
    assert_eq!(r1.headers().get(LOCATION).unwrap(), "/patients/1?baru=1");

    // 2. Create patient 2 with NIK -> RM-000002
    let r2 = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Sari+Wulandari&birth_date=1994-08-20&gender=P&phone=081200002&address=Jl.+Anggrek&nik=3201010101940001&blood_type=A&allergies="),
    )
    .await;
    assert_eq!(r2.status(), StatusCode::SEE_OTHER);
    assert_eq!(r2.headers().get(LOCATION).unwrap(), "/patients/2?baru=1");

    // Duplicate NIK is rejected with 409 Conflict
    let dup = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Duplikat&birth_date=1995-01-01&gender=L&phone=&address=&nik=3201010101940001&blood_type=&allergies="),
    )
    .await;
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // 3. Search by name, RM, phone, and NIK
    for (q, expected) in [
        ("Budi", "RM-000001"),
        ("RM-000002", "Sari Wulandari"),
        ("081200001", "Budi Santoso"),
        ("3201010101940001", "Sari Wulandari"),
    ] {
        let (st, html) = get_text(&app, &format!("/patients/search?q={q}"), &resep_cookie).await;
        assert_eq!(st, StatusCode::OK);
        assert!(html.contains(expected), "search '{q}' missing '{expected}'");
    }

    // 4. Register visits -> A-001, A-002
    let v1 = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Demam"),
    )
    .await;
    assert_eq!(v1.status(), StatusCode::SEE_OTHER);
    let v2 = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=2&chief_complaint=Batuk"),
    )
    .await;
    assert_eq!(v2.status(), StatusCode::SEE_OTHER);

    let (st, queue_html) = get_text(&app, "/queue/partial", &resep_cookie).await;
    assert_eq!(st, StatusCode::OK);
    assert!(queue_html.contains("A-001"));
    assert!(queue_html.contains("A-002"));
    assert!(queue_html.contains("Baru Daftar"));

    // 5. Cancel visit 2 updates status & writes audit_logs
    let c2 = post_form(
        &app,
        "/visits/2/cancel",
        &resep_cookie,
        format!("_csrf={resep_csrf}&reason=Pasien+pulang+duluan"),
    )
    .await;
    assert_eq!(c2.status(), StatusCode::SEE_OTHER);
    let status_v2: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = 2;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status_v2, "CANCELLED");

    let cancel_audit: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'VISIT_CANCEL';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(cancel_audit, 1);

    // 6. RBAC & CSRF checks (Doctor now has full registration & queue access)
    let (doc_get, _) = get_text(&app, "/patients", &doc_cookie).await;
    assert_eq!(doc_get, StatusCode::OK);

    let doc_post_patient = post_form(
        &app,
        "/patients",
        &doc_cookie,
        format!("_csrf={doc_csrf}&full_name=Pasien+Dokter&birth_date=1990-01-01&gender=L"),
    )
    .await;
    assert_eq!(doc_post_patient.status(), StatusCode::SEE_OTHER);

    let doc_post_visit = post_form(
        &app,
        "/visits",
        &doc_cookie,
        format!("_csrf={doc_csrf}&patient_id=1&chief_complaint=Kontrol"),
    )
    .await;
    assert_eq!(doc_post_visit.status(), StatusCode::SEE_OTHER);

    let no_csrf = post_form(
        &app,
        "/patients",
        &resep_cookie,
        "full_name=NoCsrf&birth_date=1990-01-01&gender=L".to_string(),
    )
    .await;
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);
}
