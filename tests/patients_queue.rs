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

#[tokio::test]
async fn patient_create_and_edit_accept_age_years_and_reject_invalid_age() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    // 1. Register new patient using age_years=35
    let create_ok = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Rina+Umur&age_years=35&gender=P&phone=08123456"),
    )
    .await;
    assert_eq!(create_ok.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        create_ok.headers().get(LOCATION).unwrap(),
        "/patients/1?baru=1"
    );

    let today = apps_adm_medic::domain::today_wib();
    let stored_dob: String = sqlx::query_scalar("SELECT birth_date FROM patients WHERE id = 1;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        apps_adm_medic::domain::calculate_age_years(&stored_dob, &today),
        Some(35)
    );
    assert!(stored_dob.ends_with("-01-01"));

    let (detail_st, detail_html) = get_text(&app, "/patients/1", &resep_cookie).await;
    assert_eq!(detail_st, StatusCode::OK);
    assert!(detail_html.contains("35 thn"));

    // 2. Edit patient age_years=40
    let edit_ok = post_form(
        &app,
        "/patients/1/edit",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Rina+Umur&age_years=40&gender=P"),
    )
    .await;
    assert_eq!(edit_ok.status(), StatusCode::SEE_OTHER);
    assert_eq!(edit_ok.headers().get(LOCATION).unwrap(), "/patients/1?ok=1");

    let stored_dob2: String = sqlx::query_scalar("SELECT birth_date FROM patients WHERE id = 1;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        apps_adm_medic::domain::calculate_age_years(&stored_dob2, &today),
        Some(40)
    );

    // 3. Invalid age inputs -> 400 Bad Request
    for bad_payload in [
        format!("_csrf={resep_csrf}&full_name=Bad+Neg&age_years=-1&gender=L"),
        format!("_csrf={resep_csrf}&full_name=Bad+High&age_years=151&gender=L"),
        format!("_csrf={resep_csrf}&full_name=Bad+Text&age_years=abc&gender=L"),
        format!("_csrf={resep_csrf}&full_name=Bad+Empty&gender=L"),
    ] {
        let resp = post_form(&app, "/patients", &resep_cookie, bad_payload.clone()).await;
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "payload: {bad_payload}"
        );
    }
}

#[tokio::test]
async fn delete_cancelled_visit_removes_clean_visit_and_blocks_clinical_or_paid_data() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;

    // Seed patient
    let created = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Pasien+Rahasia+Hapus&age_years=30&gender=L"),
    )
    .await;
    assert_eq!(created.status(), StatusCode::SEE_OTHER);

    // Register visit 1 (REGISTERED)
    let reg1 = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Demam+Rahasia"),
    )
    .await;
    assert_eq!(reg1.status(), StatusCode::SEE_OTHER);

    // 1.2 check: Doctor sees "Cek Tensi & Vital" while REGISTERED
    let (q_st1, q_html1) = get_text(&app, "/queue/partial", &doc_cookie).await;
    assert_eq!(q_st1, StatusCode::OK);
    assert!(q_html1.contains("Cek Tensi &amp; Vital"));

    // Cancel visit 1 (no clinical/invoice data)
    let cancel1 = post_form(
        &app,
        "/visits/1/cancel",
        &resep_cookie,
        format!("_csrf={resep_csrf}&reason=Batal+mendadak"),
    )
    .await;
    assert_eq!(cancel1.status(), StatusCode::SEE_OTHER);

    // Missing CSRF on delete -> 403
    let no_csrf = post_form(&app, "/visits/1/delete", &resep_cookie, String::new()).await;
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);

    // Delete clean CANCELLED visit -> 303 /?msg=deleted, row removed, audit without PHI
    let del_ok = post_form(
        &app,
        "/visits/1/delete",
        &resep_cookie,
        format!("_csrf={resep_csrf}"),
    )
    .await;
    assert_eq!(del_ok.status(), StatusCode::SEE_OTHER);
    assert_eq!(del_ok.headers().get(LOCATION).unwrap(), "/?msg=deleted");

    let count_v1: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM visits WHERE id = 1;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count_v1, 0);

    let audit_summary: String = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'VISIT_DELETE' AND entity_id = 1;",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!audit_summary.contains("Rahasia"));
    assert!(!audit_summary.contains("Demam"));

    // Flash message renders on /?msg=deleted
    let (dash_st, dash_html) = get_text(&app, "/?msg=deleted", &resep_cookie).await;
    assert_eq!(dash_st, StatusCode::OK);
    assert!(dash_html.contains("Kunjungan batal telah dihapus dari papan antrean hari ini."));

    // Now test guardrails: create visit 2 with vitals (VITALS_DONE -> CANCELLED)
    let reg2 = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Batuk"),
    )
    .await;
    assert_eq!(reg2.status(), StatusCode::SEE_OTHER);
    let visit2_id: i64 = sqlx::query_scalar("SELECT MAX(id) FROM visits;")
        .fetch_one(&pool)
        .await
        .unwrap();

    let doc_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'dokter';")
        .fetch_one(&pool)
        .await
        .unwrap();
    let now = apps_adm_medic::domain::now_wib();
    sqlx::query(
        "INSERT INTO vitals (visit_id, systolic_mmhg, diastolic_mmhg, recorded_by, recorded_at)
         VALUES (?1, 120, 80, ?2, ?3);",
    )
    .bind(visit2_id)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE visits SET status = 'VITALS_DONE' WHERE id = ?1;")
        .bind(visit2_id)
        .execute(&pool)
        .await
        .unwrap();

    // 1.2 check: Once VITALS_DONE, "Cek Tensi & Vital" button must disappear from queue
    let (q_st2, q_html2) = get_text(&app, "/queue/partial", &doc_cookie).await;
    assert_eq!(q_st2, StatusCode::OK);
    assert!(!q_html2.contains("Cek Tensi &amp; Vital"));

    // Even if cancelled afterwards, visit with vitals MUST be blocked with 409 Conflict
    sqlx::query("UPDATE visits SET status = 'CANCELLED' WHERE id = ?1;")
        .bind(visit2_id)
        .execute(&pool)
        .await
        .unwrap();
    let del_with_vitals = post_form(
        &app,
        &format!("/visits/{visit2_id}/delete"),
        &doc_cookie,
        format!("_csrf={doc_csrf}"),
    )
    .await;
    assert_eq!(del_with_vitals.status(), StatusCode::CONFLICT);

    // Visit with medical_records or PAID status -> 409 Conflict
    let today = apps_adm_medic::domain::today_wib();
    let visit3_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-090', 1, 'CANCELLED', 'Pusing', ?2, ?3, ?3);",
    )
    .bind(&today)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();
    sqlx::query(
        "INSERT INTO medical_records (visit_id, revision_no, doctor_id, subjective, objective, assessment, plan, created_at)
         VALUES (?1, 1, ?2, 'S', 'O', 'A', 'P', ?3);",
    )
    .bind(visit3_id)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap();
    let del_with_emr = post_form(
        &app,
        &format!("/visits/{visit3_id}/delete"),
        &doc_cookie,
        format!("_csrf={doc_csrf}"),
    )
    .await;
    assert_eq!(del_with_emr.status(), StatusCode::CONFLICT);

    let visit4_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-091', 1, 'PAID', 'Kontrol', ?2, ?3, ?3);",
    )
    .bind(&today)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();
    let del_paid = post_form(
        &app,
        &format!("/visits/{visit4_id}/delete"),
        &doc_cookie,
        format!("_csrf={doc_csrf}"),
    )
    .await;
    assert_eq!(del_paid.status(), StatusCode::CONFLICT);

    let visit5_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-092', 1, 'CANCELLED', 'Kontrol', ?2, ?3, ?3);",
    )
    .bind(&today)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();
    sqlx::query(
        "INSERT INTO invoices (invoice_number, visit_id, subtotal, discount_amount, total_amount, paid_amount, change_amount, status, created_at)
         VALUES ('INV-DEL-001', ?1, 50000, 0, 50000, 0, 0, 'VOID', ?2);",
    )
    .bind(visit5_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap();
    let del_with_inv = post_form(
        &app,
        &format!("/visits/{visit5_id}/delete"),
        &doc_cookie,
        format!("_csrf={doc_csrf}"),
    )
    .await;
    assert_eq!(del_with_inv.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn prior_unfinished_queue_displays_only_unfinished_prior_visits_on_dashboard_and_partial() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (doc_cookie, _doc_csrf) = login(&app, "dokter").await;

    // Seed 2 patients
    let p1 = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Pasien+Kemarin+Satu&age_years=40&gender=L&allergies=Amoxicillin"),
    )
    .await;
    assert_eq!(p1.status(), StatusCode::SEE_OTHER);

    let p2 = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Pasien+Kemarin+Dua&age_years=28&gender=P"),
    )
    .await;
    assert_eq!(p2.status(), StatusCode::SEE_OTHER);

    let doc_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'dokter';")
        .fetch_one(&pool)
        .await
        .unwrap();
    let yesterday = apps_adm_medic::domain::today_wib_plus_days(-1);
    let yesterday_display = apps_adm_medic::domain::format_date_short_id(&yesterday);
    let now = apps_adm_medic::domain::now_wib();

    // Seed yesterday's visits: EXAMINED, DISPENSED (unfinished -> must show), PAID, CANCELLED (must hide)
    for (qnum, patient_id, status) in [
        ("A-001", 1_i64, "EXAMINED"),
        ("A-002", 2_i64, "DISPENSED"),
        ("A-003", 1_i64, "PAID"),
        ("A-004", 2_i64, "CANCELLED"),
    ] {
        sqlx::query(
            "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'Kontrol kemarin', ?5, ?6, ?6);",
        )
        .bind(&yesterday)
        .bind(qnum)
        .bind(patient_id)
        .bind(status)
        .bind(doc_id)
        .bind(&now)
        .execute(&pool)
        .await
        .unwrap();
    }

    for uri in ["/", "/queue/partial"] {
        let (st_resep, html_resep) = get_text(&app, uri, &resep_cookie).await;
        assert_eq!(st_resep, StatusCode::OK, "GET {uri} as receptionist");
        assert!(
            html_resep.contains("id=\"prior-unfinished-section\""),
            "{uri} must render #prior-unfinished-section"
        );
        assert!(html_resep.contains("2 kunjungan"));
        assert!(html_resep.contains(&yesterday_display));
        assert!(html_resep.contains("A-001"));
        assert!(html_resep.contains("A-002"));
        assert!(html_resep.contains("Alergi: Amoxicillin"));
        assert!(html_resep.contains("Bayar &amp; Cetak Struk"));
        assert!(
            !html_resep.contains("A-003"),
            "{uri} must not show yesterday PAID visit"
        );
        assert!(
            !html_resep.contains("A-004"),
            "{uri} must not show yesterday CANCELLED visit"
        );

        let (st_doc, html_doc) = get_text(&app, uri, &doc_cookie).await;
        assert_eq!(st_doc, StatusCode::OK, "GET {uri} as doctor");
        assert!(html_doc.contains("id=\"prior-unfinished-section\""));
        assert!(html_doc.contains("Serahkan Obat"));
    }
}

#[tokio::test]
async fn patient_create_warns_non_blocking_on_possible_duplicate_and_allows_confirm() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    // 1. Seed initial patient
    let first = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Budi+Santoso&age_years=35&gender=L&phone=0812-3456-7890&address=Jl.+Melati"
        ),
    )
    .await;
    assert_eq!(first.status(), StatusCode::SEE_OTHER);

    // 2. Same name + age, different phone -> 200 OK warning with confirm_duplicate & preserved inputs
    let warn_name = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Budi+Santoso&age_years=35&gender=L&phone=08990000111&address=Jl.+Baru&allergies=Sulfa"
        ),
    )
    .await;
    assert_eq!(warn_name.status(), StatusCode::OK);
    let warn_name_html = String::from_utf8(
        warn_name
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(warn_name_html.contains("Kemungkinan Pasien Sudah Terdaftar"));
    assert!(warn_name_html.contains("RM-000001"));
    assert!(warn_name_html.contains("Nama &#38; umur sama"));
    assert!(warn_name_html.contains("name=\"confirm_duplicate\" value=\"1\""));
    assert!(warn_name_html.contains("Jl. Baru"));
    assert!(warn_name_html.contains("Sulfa"));

    let count_after_warn: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM patients;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count_after_warn, 1);

    // 3. Different name + age, same normalized phone -> 200 OK warning "No. HP sama"
    let warn_phone = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Siti+Rahma&age_years=22&gender=P&phone=0812+3456+7890"
        ),
    )
    .await;
    assert_eq!(warn_phone.status(), StatusCode::OK);
    let warn_phone_html = String::from_utf8(
        warn_phone
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(warn_phone_html.contains("No. HP sama"));
    assert!(warn_phone_html.contains("RM-000001"));

    // 4. Both name+age and phone match -> "Nama, umur, & No. HP sama"
    let warn_both = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Budi&age_years=35&gender=L&phone=081234567890"),
    )
    .await;
    assert_eq!(warn_both.status(), StatusCode::OK);
    let warn_both_html = String::from_utf8(
        warn_both
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(warn_both_html.contains("Nama, umur, &#38; No. HP sama"));

    // 5. Re-submitting with confirm_duplicate=1 proceeds with 303 SEE_OTHER
    let confirmed = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&confirm_duplicate=1&full_name=Budi+Santoso&age_years=35&gender=L&phone=08990000111&address=Jl.+Baru&allergies=Sulfa"
        ),
    )
    .await;
    assert_eq!(confirmed.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        confirmed.headers().get(LOCATION).unwrap(),
        "/patients/2?baru=1"
    );

    let count_after_confirm: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM patients;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count_after_confirm, 2);
}

#[tokio::test]
async fn admin_merge_patients_atomic_moves_records_merges_allergies_and_enforces_admin_only_rbac() {
    let (app, pool) = setup().await;
    let hash = password::hash_password("Rahasia123").expect("hash");
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin';")
        .fetch_one(&pool)
        .await
        .unwrap();
    auth_repo::create_user(
        &pool,
        "asisten",
        "Asisten Uji",
        Role::Assistant,
        &hash,
        apps_adm_medic::domain::UserId(admin_id),
    )
    .await
    .expect("create assistant");

    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    // Seed target patient (id=1, RM-000001): empty nik/phone/blood_type, has allergy Amoxicillin
    let p_target = post_form(
        &app,
        "/patients",
        &admin_cookie,
        format!(
            "_csrf={admin_csrf}&full_name=Andi+Utama&age_years=38&gender=L&phone=&address=Jl.+Utama&nik=&blood_type=&allergies=Amoxicillin"
        ),
    )
    .await;
    assert_eq!(p_target.status(), StatusCode::SEE_OTHER);

    // Seed duplicate source patient (id=2, RM-000002): has NIK, phone, blood_type, overlapping + new allergy
    let p_source = post_form(
        &app,
        "/patients",
        &admin_cookie,
        format!(
            "_csrf={admin_csrf}&confirm_duplicate=1&full_name=Andi+Duplikat&age_years=38&gender=L&phone=0812999888&address=Jl.+Duplikat&nik=3201010101880099&blood_type=AB&allergies=amoxicillin,+Ibuprofen"
        ),
    )
    .await;
    assert_eq!(p_source.status(), StatusCode::SEE_OTHER);

    // Seed visit + medical_records + medical_letters under source patient (id=2)
    let doc_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'dokter';")
        .fetch_one(&pool)
        .await
        .unwrap();
    let today = apps_adm_medic::domain::today_wib();
    let now = apps_adm_medic::domain::now_wib();
    let visit_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-001', 2, 'PAID', 'Demam tinggi', ?2, ?3, ?3);",
    )
    .bind(&today)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO medical_records (visit_id, revision_no, doctor_id, subjective, objective, assessment, plan, created_at)
         VALUES (?1, 1, ?2, 'Demam 3 hari', 'T 38.5C', 'ISPA', 'Istirahat', ?3);",
    )
    .bind(visit_id)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap();

    let letter_id = sqlx::query(
        "INSERT INTO medical_letters (letter_number, visit_id, letter_type, sick_days, start_date, end_date, issued_by, issued_at)
         VALUES ('SKD/2026/12/001', ?1, 'SICK_LEAVE', 2, ?2, ?2, ?3, ?4);",
    )
    .bind(visit_id)
    .bind(&today)
    .bind(doc_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    // Non-Admin roles MUST NOT see merge form and MUST receive 403 Forbidden on POST /patients/{id}/merge
    for (label, cookie, csrf) in [
        ("doctor", &doc_cookie, &doc_csrf),
        ("assistant", &asst_cookie, &asst_csrf),
        ("receptionist", &resep_cookie, &resep_csrf),
    ] {
        let (st_page, html_page) = get_text(&app, "/patients/2", cookie).await;
        assert_eq!(st_page, StatusCode::OK, "GET /patients/2 for {label}");
        assert!(
            !html_page.contains("/patients/2/merge"),
            "{label} must not see admin-only merge form"
        );

        let resp = post_form(
            &app,
            "/patients/2/merge",
            cookie,
            format!("_csrf={csrf}&target_rm_number=RM-000001"),
        )
        .await;
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "{label} must receive 403 Forbidden on merge"
        );
    }

    // Admin sees merge form
    let (st_admin, html_admin) = get_text(&app, "/patients/2", &admin_cookie).await;
    assert_eq!(st_admin, StatusCode::OK);
    assert!(html_admin.contains("/patients/2/merge"));

    // Admin missing CSRF -> 403
    let no_csrf = post_form(
        &app,
        "/patients/2/merge",
        &admin_cookie,
        "target_rm_number=RM-000001".to_string(),
    )
    .await;
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);

    // Self-merge -> 400 Bad Request with merge_error
    let self_merge = post_form(
        &app,
        "/patients/2/merge",
        &admin_cookie,
        format!("_csrf={admin_csrf}&target_rm_number=RM-000002"),
    )
    .await;
    assert_eq!(self_merge.status(), StatusCode::BAD_REQUEST);
    let self_html = String::from_utf8(
        self_merge
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(self_html.contains("id=\"merge-error-msg\""));
    assert!(self_html.contains("tidak boleh sama"));

    // Non-existent target RM -> 404 Not Found with merge_error
    let missing_target = post_form(
        &app,
        "/patients/2/merge",
        &admin_cookie,
        format!("_csrf={admin_csrf}&target_rm_number=RM-999999"),
    )
    .await;
    assert_eq!(missing_target.status(), StatusCode::NOT_FOUND);
    let missing_html = String::from_utf8(
        missing_target
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(missing_html.contains("id=\"merge-error-msg\""));
    assert!(missing_html.contains("tidak ditemukan"));

    // Valid Admin merge (case-insensitive rm_number) -> 303 /patients/1?msg=merged
    let merged = post_form(
        &app,
        "/patients/2/merge",
        &admin_cookie,
        format!("_csrf={admin_csrf}&target_rm_number=rm-000001"),
    )
    .await;
    assert_eq!(merged.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        merged.headers().get(LOCATION).unwrap(),
        "/patients/1?msg=merged"
    );

    // Source patient removed
    let source_exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM patients WHERE id = 2;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(source_exists, 0);

    // Target patient received merged allergies, NIK, phone, blood_type, while preserving existing address
    let target_row: (Option<String>, String, String, String, String) = sqlx::query_as(
        "SELECT nik, phone, address, allergies, blood_type FROM patients WHERE id = 1;",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(target_row.0.as_deref(), Some("3201010101880099"));
    assert_eq!(target_row.1, "0812999888");
    assert_eq!(target_row.2, "Jl. Utama");
    assert_eq!(target_row.3, "Amoxicillin, Ibuprofen");
    assert_eq!(target_row.4, "AB");

    // Visits, medical_records, and medical_letters moved cleanly to target patient 1
    let moved_patient_id: i64 = sqlx::query_scalar("SELECT patient_id FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(moved_patient_id, 1);

    let emr_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM medical_records WHERE visit_id = ?1;")
            .bind(visit_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(emr_count, 1);

    let letter_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM medical_letters WHERE id = ?1 AND visit_id = ?2;")
            .bind(letter_id)
            .bind(visit_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(letter_count, 1);

    // Target detail page renders merged flash + moved visit links
    let (st_after, html_after) = get_text(&app, "/patients/1?msg=merged", &admin_cookie).await;
    assert_eq!(st_after, StatusCode::OK);
    assert!(html_after.contains("Data pasien duplikat berhasil digabungkan secara utuh"));
    assert!(html_after.contains(&format!("/emr/history/{visit_id}")));
    assert!(html_after.contains(&format!("/letters/{letter_id}/print")));

    // Audit log recorded WITHOUT any PHI (no name, NIK, or allergy text)
    let audit_summary: String = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'PATIENT_MERGE' AND entity_type = 'patient' AND entity_id = 1;",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(audit_summary.contains("source_id=2"));
    assert!(audit_summary.contains("target_id=1"));
    assert!(audit_summary.contains("visits_moved=1"));
    assert!(!audit_summary.contains("Andi"));
    assert!(!audit_summary.contains("3201010101880099"));
    assert!(!audit_summary.contains("Amoxicillin"));
    assert!(!audit_summary.contains("Ibuprofen"));
}

#[tokio::test]
async fn fts5_patient_search_handles_rm_phone_special_chars_update_and_merge() {
    let (app, pool) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;

    // 1. Seed 2 patients (p1 without NIK, p2 with NIK & phone)
    let p1 = post_form(
        &app,
        "/patients",
        &admin_cookie,
        format!(
            "_csrf={admin_csrf}&full_name=Budi+Santoso&age_years=34&gender=L&phone=081234567890&address=Jl.+Melati&nik="
        ),
    )
    .await;
    assert_eq!(p1.status(), StatusCode::SEE_OTHER);

    let p2 = post_form(
        &app,
        "/patients",
        &admin_cookie,
        format!(
            "_csrf={admin_csrf}&full_name=Citra+Kencana&age_years=29&gender=P&phone=085611223344&address=Jl.+Kenanga&nik=3201099988770002"
        ),
    )
    .await;
    assert_eq!(p2.status(), StatusCode::SEE_OTHER);

    // 2. Search via HTTP (/patients/search) using name, RM with hyphen, phone prefix, phone suffix fallback, and NIK
    for (raw_q, expected) in [
        ("Budi", "RM-000001"),
        ("Budi+Santoso", "RM-000001"),
        ("RM-000001", "Budi Santoso"),
        ("RM-000002", "Citra Kencana"),
        ("08123456", "Budi Santoso"),
        ("7890", "Budi Santoso"),
        ("3201099988770002", "Citra Kencana"),
    ] {
        let (st, html) =
            get_text(&app, &format!("/patients/search?q={raw_q}"), &admin_cookie).await;
        assert_eq!(st, StatusCode::OK, "query={raw_q}");
        assert!(
            html.contains(expected),
            "query '{raw_q}' should match '{expected}'"
        );
    }

    // 3. Dangerous FTS5 operators & punctuation must never cause 500 error
    for encoded_q in [
        "NOT+%22OR%22+%2A+%28test%29+-+%5E+%3A",
        "---",
        "%22%22%22",
        "NEAR%28a+b%29",
        "full_name%3ABudi",
    ] {
        let (st, _html) = get_text(
            &app,
            &format!("/patients/search?q={encoded_q}"),
            &admin_cookie,
        )
        .await;
        assert_eq!(
            st,
            StatusCode::OK,
            "special FTS5 input '{encoded_q}' must return 200 OK"
        );
    }

    // Direct repo::search_patients check with dangerous FTS5 string + normal RM query
    let direct_special = apps_adm_medic::modules::patients_queue::repo::search_patients(
        &pool,
        "NOT \"OR\" * (test) - ^ :",
        50,
    )
    .await
    .expect("special chars search_patients must not fail");
    assert!(direct_special.is_empty());

    let direct_rm =
        apps_adm_medic::modules::patients_queue::repo::search_patients(&pool, "RM-000001", 50)
            .await
            .expect("RM search_patients");
    assert_eq!(direct_rm.len(), 1);
    assert_eq!(direct_rm[0].full_name, "Budi Santoso");

    // 4. Update patient 1 name -> FTS5 trigger keeps index synchronized
    let edit_resp = post_form(
        &app,
        "/patients/1/edit",
        &admin_cookie,
        format!(
            "_csrf={admin_csrf}&full_name=Budi+Pratama&age_years=34&gender=L&phone=081234567890&address=Jl.+Melati&nik="
        ),
    )
    .await;
    assert_eq!(edit_resp.status(), StatusCode::SEE_OTHER);

    let (st_old, html_old) = get_text(&app, "/patients/search?q=Santoso", &admin_cookie).await;
    assert_eq!(st_old, StatusCode::OK);
    assert!(
        !html_old.contains("RM-000001"),
        "old name must no longer match after update"
    );

    let (st_new, html_new) = get_text(&app, "/patients/search?q=Pratama", &admin_cookie).await;
    assert_eq!(st_new, StatusCode::OK);
    assert!(
        html_new.contains("Budi Pratama"),
        "updated name must match via FTS5"
    );

    // 5. Admin Merge RM (patient 2 -> RM-000001) -> FTS5 triggers sync DELETE + UPDATE
    let merge_resp = post_form(
        &app,
        "/patients/2/merge",
        &admin_cookie,
        format!("_csrf={admin_csrf}&target_rm_number=RM-000001"),
    )
    .await;
    assert_eq!(merge_resp.status(), StatusCode::SEE_OTHER);

    let (st_src, html_src) = get_text(&app, "/patients/search?q=Citra", &admin_cookie).await;
    assert_eq!(st_src, StatusCode::OK);
    assert!(
        !html_src.contains("RM-000002"),
        "merged source patient must be removed from FTS5"
    );

    let (st_nik, html_nik) =
        get_text(&app, "/patients/search?q=3201099988770002", &admin_cookie).await;
    assert_eq!(st_nik, StatusCode::OK);
    assert!(
        html_nik.contains("Budi Pratama") && html_nik.contains("RM-000001"),
        "merged NIK transferred to target patient must be searchable via FTS5"
    );

    // 6. SQLite FTS5 internal integrity check must succeed after INSERT, UPDATE, and DELETE/merge
    sqlx::query("INSERT INTO patients_fts(patients_fts) VALUES('integrity-check');")
        .execute(&pool)
        .await
        .expect("patients_fts integrity-check must succeed after updates and merge");
}

#[tokio::test]
async fn registering_visit_after_deleting_earlier_visit_uses_next_max_queue_number() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let p1 = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Pasien+Antrean&age_years=30&gender=L"),
    )
    .await;
    assert_eq!(p1.status(), StatusCode::SEE_OTHER);

    // Register A-001 and A-002
    let v1_resp = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Kontrol+1"),
    )
    .await;
    assert_eq!(v1_resp.status(), StatusCode::SEE_OTHER);

    let v2_resp = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Kontrol+2"),
    )
    .await;
    assert_eq!(v2_resp.status(), StatusCode::SEE_OTHER);

    let v1_id: i64 =
        sqlx::query_scalar("SELECT id FROM visits WHERE queue_number = 'A-001' LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();

    // Delete A-001
    let del_resp = post_form(
        &app,
        &format!("/visits/{v1_id}/delete"),
        &resep_cookie,
        format!("_csrf={resep_csrf}"),
    )
    .await;
    assert_eq!(del_resp.status(), StatusCode::SEE_OTHER);

    // Register 3rd visit today -> must succeed (303) and receive A-003 (not collide with A-002!)
    let v3_resp = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Kontrol+3"),
    )
    .await;
    assert_eq!(v3_resp.status(), StatusCode::SEE_OTHER);

    let q3: String =
        sqlx::query_scalar("SELECT queue_number FROM visits ORDER BY id DESC LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(q3, "A-003");

    // Also verify create_patient_and_visit gets A-004
    let v4_resp = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Pasien+Baru+Antre&age_years=25&gender=P&register_visit=1&chief_complaint=Flu"
        ),
    )
    .await;
    assert_eq!(v4_resp.status(), StatusCode::SEE_OTHER);

    let q4: String =
        sqlx::query_scalar("SELECT queue_number FROM visits ORDER BY id DESC LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(q4, "A-004");
}

#[tokio::test]
async fn create_patient_after_admin_merge_does_not_reuse_merged_rm_number() {
    let (app, pool) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;

    // Seed RM-000001 and RM-000002
    assert_eq!(
        post_form(
            &app,
            "/patients",
            &admin_cookie,
            format!("_csrf={admin_csrf}&full_name=Pasien+Satu&age_years=40&gender=L"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        post_form(
            &app,
            "/patients",
            &admin_cookie,
            format!("_csrf={admin_csrf}&full_name=Pasien+Dua&age_years=41&gender=P"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // Merge RM-000002 (id=2) into RM-000001
    let merge_resp = post_form(
        &app,
        "/patients/2/merge",
        &admin_cookie,
        format!("_csrf={admin_csrf}&target_rm_number=RM-000001"),
    )
    .await;
    assert_eq!(merge_resp.status(), StatusCode::SEE_OTHER);

    // Next RM preview on /patients must already show RM-000003
    let (st_idx, html_idx) = get_text(&app, "/patients", &admin_cookie).await;
    assert_eq!(st_idx, StatusCode::OK);
    assert!(
        html_idx.contains("RM-000003"),
        "next_rm_preview must advance past merged RM-000002"
    );

    // Creating a new patient must receive RM-000003 (never reuse RM-000002!)
    let p3 = post_form(
        &app,
        "/patients",
        &admin_cookie,
        format!("_csrf={admin_csrf}&full_name=Pasien+Tiga&age_years=27&gender=L"),
    )
    .await;
    assert_eq!(p3.status(), StatusCode::SEE_OTHER);

    let rm3: String =
        sqlx::query_scalar("SELECT rm_number FROM patients ORDER BY id DESC LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rm3, "RM-000003");
}

#[tokio::test]
async fn patient_edit_preserves_legacy_birth_date_and_duplicate_confirm_keeps_chief_complaint() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let now = apps_adm_medic::domain::now_wib();
    let today = apps_adm_medic::domain::today_wib();
    let legacy_dob = "1990-07-15";
    let expected_age = apps_adm_medic::domain::calculate_age_years(legacy_dob, &today)
        .expect("calculate legacy age");

    // Seed legacy patient with exact month/day birth_date and formatted phone
    let patient_id = sqlx::query(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, phone, address, created_at, updated_at)
         VALUES ('RM-000001', 'Pasien Legacy', ?1, 'L', '0812-9988-7766', 'Jl. Lama', ?2, ?2);",
    )
    .bind(legacy_dob)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    // Edit phone & address while keeping age_years unchanged -> exact birth_date MUST remain 1990-07-15
    let edit_same_age = post_form(
        &app,
        &format!("/patients/{patient_id}/edit"),
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Pasien+Legacy&age_years={expected_age}&gender=L&phone=0812-9988-7766&address=Jl.+Baru"
        ),
    )
    .await;
    assert_eq!(edit_same_age.status(), StatusCode::SEE_OTHER);

    let dob_after_same_age: String =
        sqlx::query_scalar("SELECT birth_date FROM patients WHERE id = ?1;")
            .bind(patient_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        dob_after_same_age, legacy_dob,
        "editing unrelated fields must preserve exact legacy birth_date"
    );

    // Edit with a DIFFERENT age_years -> birth_date updates accordingly
    let new_age = expected_age + 2;
    let edit_new_age = post_form(
        &app,
        &format!("/patients/{patient_id}/edit"),
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Pasien+Legacy&age_years={new_age}&gender=L&phone=0812-9988-7766&address=Jl.+Baru"
        ),
    )
    .await;
    assert_eq!(edit_new_age.status(), StatusCode::SEE_OTHER);

    let dob_after_new_age: String =
        sqlx::query_scalar("SELECT birth_date FROM patients WHERE id = ?1;")
            .bind(patient_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_ne!(dob_after_new_age, legacy_dob);
    assert!(dob_after_new_age.ends_with("-01-01"));

    // Duplicate detection via SQL-filtered normalized phone + chief_complaint preservation
    let dup_warn = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Keluarga+Legacy&age_years=25&gender=P&phone=%2B0812+9988.7766&register_visit=1&chief_complaint=Batuk+kering+5+hari"
        ),
    )
    .await;
    assert_eq!(dup_warn.status(), StatusCode::OK);
    let warn_html = String::from_utf8(
        dup_warn
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(warn_html.contains("No. HP sama"));
    assert!(
        warn_html.contains("name=\"chief_complaint\" value=\"Batuk kering 5 hari\""),
        "duplicate confirmation form must preserve chief_complaint hidden input"
    );

    let dup_confirmed = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&confirm_duplicate=1&full_name=Keluarga+Legacy&age_years=25&gender=P&phone=%2B0812+9988.7766&register_visit=1&chief_complaint=Batuk+kering+5+hari"
        ),
    )
    .await;
    assert_eq!(dup_confirmed.status(), StatusCode::SEE_OTHER);

    let saved_complaint: String =
        sqlx::query_scalar("SELECT chief_complaint FROM visits ORDER BY id DESC LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(saved_complaint, "Batuk kering 5 hari");
}

#[tokio::test]
async fn deleting_last_queue_number_does_not_reuse_number_for_next_visit() {
    let (app, pool) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let p1 = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!("_csrf={resep_csrf}&full_name=Pasien+Rahasia+Antre&age_years=32&gender=L"),
    )
    .await;
    assert_eq!(p1.status(), StatusCode::SEE_OTHER);

    // Register A-001 and A-002 today
    let v1_resp = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Keluhan+Satu"),
    )
    .await;
    assert_eq!(v1_resp.status(), StatusCode::SEE_OTHER);

    let v2_resp = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Keluhan+Rahasia+Dua"),
    )
    .await;
    assert_eq!(v2_resp.status(), StatusCode::SEE_OTHER);

    let v2_id: i64 =
        sqlx::query_scalar("SELECT id FROM visits WHERE queue_number = 'A-002' LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();

    // Cancel and delete the LAST queue number (A-002)
    let cancel_v2 = post_form(
        &app,
        &format!("/visits/{v2_id}/cancel"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&reason=Salah+daftar"),
    )
    .await;
    assert_eq!(cancel_v2.status(), StatusCode::SEE_OTHER);

    let del_v2 = post_form(
        &app,
        &format!("/visits/{v2_id}/delete"),
        &resep_cookie,
        format!("_csrf={resep_csrf}"),
    )
    .await;
    assert_eq!(del_v2.status(), StatusCode::SEE_OTHER);

    // Audit log must record visit_date and queue without any PHI
    let today = apps_adm_medic::domain::today_wib();
    let audit_summary: String = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'VISIT_DELETE' AND entity_id = ?1;",
    )
    .bind(v2_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        audit_summary.contains(&format!("visit_date={today}, queue=A-002")),
        "expected visit_date and queue metadata in VISIT_DELETE audit summary, got: {audit_summary}"
    );
    assert!(!audit_summary.contains("Rahasia"));
    assert!(!audit_summary.contains("Keluhan"));

    // Seed a deleted visit audit from yesterday with a high queue number (must not affect today)
    let yesterday = apps_adm_medic::domain::today_wib_plus_days(-1);
    let now = apps_adm_medic::domain::now_wib();
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin';")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'VISIT_DELETE', 'visit', 9999, ?2, ?3);",
    )
    .bind(admin_id)
    .bind(format!(
        "Kunjungan batal tanpa data klinis dihapus dari antrean (visit_date={yesterday}, queue=A-099)"
    ))
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap();

    // Register 3rd visit today -> MUST receive A-003 (never reuse A-002 and ignore yesterday's A-099)
    let v3_resp = post_form(
        &app,
        "/visits",
        &resep_cookie,
        format!("_csrf={resep_csrf}&patient_id=1&chief_complaint=Keluhan+Tiga"),
    )
    .await;
    assert_eq!(v3_resp.status(), StatusCode::SEE_OTHER);

    let q3: String =
        sqlx::query_scalar("SELECT queue_number FROM visits ORDER BY id DESC LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(q3, "A-003");

    // Delete remaining visits today (A-001 and A-003) so visits table is empty for today,
    // then create_patient_and_visit must still advance monotonically to A-004
    let remaining_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM visits WHERE visit_date = ?1 ORDER BY id ASC;")
            .bind(&today)
            .fetch_all(&pool)
            .await
            .unwrap();
    for vid in remaining_ids {
        let del = post_form(
            &app,
            &format!("/visits/{vid}/delete"),
            &resep_cookie,
            format!("_csrf={resep_csrf}"),
        )
        .await;
        assert_eq!(del.status(), StatusCode::SEE_OTHER);
    }

    let v4_resp = post_form(
        &app,
        "/patients",
        &resep_cookie,
        format!(
            "_csrf={resep_csrf}&full_name=Pasien+Keempat&age_years=27&gender=P&register_visit=1&chief_complaint=Flu"
        ),
    )
    .await;
    assert_eq!(v4_resp.status(), StatusCode::SEE_OTHER);

    let q4: String =
        sqlx::query_scalar("SELECT queue_number FROM visits ORDER BY id DESC LIMIT 1;")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(q4, "A-004");
}
