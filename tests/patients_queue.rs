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

#[tokio::test]
async fn patient_detail_shows_reprint_links_for_paid_visit_and_letter() {
    let (app, pool) = setup().await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;

    let created = post_form(
        &app,
        "/patients",
        &doc_cookie,
        format!("_csrf={doc_csrf}&full_name=Pasien+Cetak&birth_date=1992-01-15&gender=P"),
    )
    .await;
    assert_eq!(created.status(), StatusCode::SEE_OTHER);

    let today = apps_adm_medic::domain::today_wib();
    let now = apps_adm_medic::domain::now_wib();
    let doc_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'dokter';")
        .fetch_one(&pool)
        .await
        .unwrap();

    let visit_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-099', 1, 'PAID', 'Kontrol', ?2, ?3, ?3);",
    )
    .bind(&today)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let letter_id = sqlx::query(
        "INSERT INTO medical_letters (letter_number, visit_id, letter_type, sick_days, start_date, end_date, issued_by, issued_at)
         VALUES ('SKD-20261224-001', ?1, 'SICK_LEAVE', 2, ?2, ?2, ?3, ?4);",
    )
    .bind(visit_id)
    .bind(&today)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let (status, html) = get_text(&app, "/patients/1", &doc_cookie).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        html.contains(&format!("/billing/{visit_id}/receipt")),
        "expected receipt reprint link for PAID visit"
    );
    assert!(
        html.contains(&format!("/letters/{letter_id}/print")),
        "expected letter reprint link when medical letter exists"
    );
}

#[tokio::test]
async fn paid_patient_can_register_second_visit_same_day() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let created = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Budi+Ulang&birth_date=1991-06-10&gender=L"),
    )
    .await;
    assert_eq!(created.status(), StatusCode::SEE_OTHER);

    // First visit today -> active in queue
    let first_visit = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Kunjungan+pagi"),
    )
    .await;
    assert_eq!(first_visit.status(), StatusCode::SEE_OTHER);

    let (st_active, rows_active) =
        get_text(&app, "/patients/search?q=Budi+Ulang", &resep_cookie).await;
    assert_eq!(st_active, StatusCode::OK);
    assert!(
        rows_active.contains("Sudah di Antrean A-001"),
        "active visit should show Sudah di Antrean"
    );

    // Complete payment on visit 1 -> PAID
    sqlx::query("UPDATE visits SET status = 'PAID' WHERE id = 1;")
        .execute(&pool)
        .await
        .unwrap();

    // Patient with PAID visit today must show "Daftarkan Kunjungan", not "Sudah di Antrean"
    let (st_paid, rows_paid) = get_text(&app, "/patients/search?q=Budi+Ulang", &resep_cookie).await;
    assert_eq!(st_paid, StatusCode::OK);
    assert!(
        rows_paid.contains("Daftarkan Kunjungan"),
        "paid patient should show Daftarkan Kunjungan button"
    );
    assert!(
        !rows_paid.contains("Sudah di Antrean"),
        "paid patient must not be blocked as Sudah di Antrean"
    );

    // Register second visit on the same day -> succeeds with A-002
    let second_visit = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Kontrol+sore"),
    )
    .await;
    assert_eq!(second_visit.status(), StatusCode::SEE_OTHER);

    let visits: Vec<(String, String)> = sqlx::query_as(
        "SELECT queue_number, status FROM visits WHERE patient_id = 1 ORDER BY id ASC;",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        visits,
        vec![
            ("A-001".to_string(), "PAID".to_string()),
            ("A-002".to_string(), "REGISTERED".to_string()),
        ]
    );

    let (st_after, rows_after) =
        get_text(&app, "/patients/search?q=Budi+Ulang", &resep_cookie).await;
    assert_eq!(st_after, StatusCode::OK);
    assert!(rows_after.contains("Sudah di Antrean A-002"));
}
