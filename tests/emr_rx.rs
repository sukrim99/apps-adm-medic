use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{now_wib, today_wib, today_wib_plus_days, Role};
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::modules::patients_queue::repo as patients_repo;
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::SqlitePool;
use tower::ServiceExt;

struct SeededClinic {
    app: axum::Router,
    pool: SqlitePool,
    patient_id: i64,
    visit_id: i64,
    visit_no_rx_id: i64,
    tariff_consult_id: i64,
    tariff_action_id: i64,
    med_paracetamol_id: i64,
    med_amox_id: i64,
}

async fn setup() -> SeededClinic {
    let pool = init_memory_pool().await.expect("init memory pool");
    let app = build_router(AppState::new(pool.clone(), AppConfig::default()));

    let hash = password::hash_password("Rahasia123").expect("hash");
    let admin_id = auth_repo::create_initial_setup(
        &pool,
        auth_repo::SetupData {
            clinic_name: "Klinik Uji EMR",
            doctor_name: "dr. Uji",
            doctor_sip: "SIP-EMR-1",
            address: "Jl. Sehat No. 1",
            phone: "08123456789",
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
    auth_repo::create_user(
        &pool,
        "dokter",
        "dr. Dokter Uji",
        Role::Doctor,
        &hash,
        admin_id,
    )
    .await
    .expect("create doctor");

    let (patient_id, _) = patients_repo::create_patient(
        &pool,
        patients_repo::PatientInput {
            nik: None,
            full_name: "Budi Rahasia",
            birth_date: "1988-07-20",
            gender: "L",
            phone: "0812000111",
            address: "Jl. Melati",
            allergies: "Sulfa",
            blood_type: "O",
        },
        admin_id,
    )
    .await
    .expect("create patient");

    let (visit_id, _) =
        patients_repo::create_visit(&pool, patient_id, &today_wib(), "Demam tinggi", admin_id)
            .await
            .expect("create visit 1");
    let (visit_no_rx_id, _) =
        patients_repo::create_visit(&pool, patient_id, &today_wib(), "Kontrol ringan", admin_id)
            .await
            .expect("create visit 2");

    let now = now_wib();
    let exp_future = today_wib_plus_days(180);

    let tariff_consult_id = sqlx::query(
        "INSERT INTO service_tariffs (code, name, price, is_active) VALUES ('TRF-UJI-1', 'Konsultasi Dokter', 50000, 1);",
    )
    .execute(&pool)
    .await
    .expect("insert tariff 1")
    .last_insert_rowid();

    let tariff_action_id = sqlx::query(
        "INSERT INTO service_tariffs (code, name, price, is_active) VALUES ('TRF-UJI-2', 'Tindakan Rawat Luka', 75000, 1);",
    )
    .execute(&pool)
    .await
    .expect("insert tariff 2")
    .last_insert_rowid();

    let med_paracetamol_id = sqlx::query(
        "INSERT INTO medicines (code, name, unit, category, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-UJI-1', 'Paracetamol 500mg', 'tablet', 'Analgesik', 2000, 10, 1, ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .expect("insert paracetamol")
    .last_insert_rowid();

    let med_amox_id = sqlx::query(
        "INSERT INTO medicines (code, name, unit, category, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-UJI-2', 'Amoxicillin 500mg', 'kapsul', 'Antibiotik', 5000, 10, 1, ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .expect("insert amox")
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'B-PCM-1', ?2, 1000, 100, 100, ?3);",
    )
    .bind(med_paracetamol_id)
    .bind(&exp_future)
    .bind(&now)
    .execute(&pool)
    .await
    .expect("insert batch pcm");

    sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'B-AMX-1', ?2, 3000, 50, 50, ?3);",
    )
    .bind(med_amox_id)
    .bind(&exp_future)
    .bind(&now)
    .execute(&pool)
    .await
    .expect("insert batch amx");

    SeededClinic {
        app,
        pool,
        patient_id: patient_id.0,
        visit_id: visit_id.0,
        visit_no_rx_id: visit_no_rx_id.0,
        tariff_consult_id,
        tariff_action_id,
        med_paracetamol_id,
        med_amox_id,
    }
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

async fn get_status(app: &axum::Router, uri: &str, cookie: &str) -> StatusCode {
    get_text(app, uri, cookie).await.0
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
async fn emr_rbac_csrf_and_rx_row_enforced() {
    let clinic = setup().await;
    let (admin_cookie, admin_csrf) = login(&clinic.app, "admin").await;
    let (resep_cookie, resep_csrf) = login(&clinic.app, "resep").await;
    let (asst_cookie, asst_csrf) = login(&clinic.app, "asisten").await;
    let (doc_cookie, _) = login(&clinic.app, "dokter").await;

    for (cookie, csrf, label) in [
        (&resep_cookie, &resep_csrf, "resep"),
        (&asst_cookie, &asst_csrf, "asisten"),
    ] {
        assert_eq!(
            get_status(&clinic.app, "/emr", cookie).await,
            StatusCode::FORBIDDEN,
            "{label} GET /emr"
        );
        assert_eq!(
            get_status(&clinic.app, "/emr/rx-row", cookie).await,
            StatusCode::FORBIDDEN,
            "{label} GET /emr/rx-row"
        );
        assert_eq!(
            get_status(&clinic.app, &format!("/emr/{}", clinic.visit_id), cookie).await,
            StatusCode::FORBIDDEN,
            "{label} GET /emr/id"
        );
        let post_resp = post_form(
            &clinic.app,
            &format!("/emr/{}", clinic.visit_id),
            cookie,
            format!("_csrf={csrf}&assessment=ISPA"),
        )
        .await;
        assert_eq!(
            post_resp.status(),
            StatusCode::FORBIDDEN,
            "{label} POST /emr/id"
        );
    }

    // Admin and Doctor can access all GET endpoints
    for (cookie, label) in [(&admin_cookie, "admin"), (&doc_cookie, "dokter")] {
        assert_eq!(
            get_status(&clinic.app, "/emr", cookie).await,
            StatusCode::OK,
            "{label} GET /emr"
        );
        assert_eq!(
            get_status(&clinic.app, "/emr/rx-row", cookie).await,
            StatusCode::OK,
            "{label} GET /emr/rx-row"
        );
        assert_eq!(
            get_status(&clinic.app, &format!("/emr/{}", clinic.visit_id), cookie).await,
            StatusCode::OK,
            "{label} GET /emr/id"
        );
    }

    // Missing CSRF -> 403
    let no_csrf = post_form(
        &clinic.app,
        &format!("/emr/{}", clinic.visit_id),
        &doc_cookie,
        "assessment=ISPA".to_string(),
    )
    .await;
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);

    // Admin can also submit EMR with valid CSRF
    let admin_submit = post_form(
        &clinic.app,
        &format!("/emr/{}", clinic.visit_id),
        &admin_cookie,
        format!("_csrf={admin_csrf}&assessment=ISPA+ringan"),
    )
    .await;
    assert_eq!(admin_submit.status(), StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn emr_validation_rejects_bad_rx_and_empty_assessment() {
    let clinic = setup().await;
    let (doc_cookie, doc_csrf) = login(&clinic.app, "dokter").await;
    let uri = format!("/emr/{}", clinic.visit_id);

    let payloads = [
        // empty assessment
        format!("_csrf={doc_csrf}&subjective=Demam&assessment=+++"),
        // qty = 0
        format!(
            "_csrf={doc_csrf}&assessment=ISPA&medicine_id={}&rx_qty=0&rx_dosage=3x1",
            clinic.med_paracetamol_id
        ),
        // negative qty
        format!(
            "_csrf={doc_csrf}&assessment=ISPA&medicine_id={}&rx_qty=-3&rx_dosage=3x1",
            clinic.med_paracetamol_id
        ),
        // empty dosage
        format!(
            "_csrf={doc_csrf}&assessment=ISPA&medicine_id={}&rx_qty=5&rx_dosage=+",
            clinic.med_paracetamol_id
        ),
        // non-existent medicine
        format!("_csrf={doc_csrf}&assessment=ISPA&medicine_id=9999&rx_qty=2&rx_dosage=2x1"),
    ];

    for payload in payloads {
        let resp = post_form(&clinic.app, &uri, &doc_cookie, payload.clone()).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "payload: {payload}");
    }

    let rev_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM medical_records WHERE visit_id = ?1;")
            .bind(clinic.visit_id)
            .fetch_one(&clinic.pool)
            .await
            .unwrap();
    assert_eq!(rev_count, 0);
}

#[tokio::test]
async fn emr_append_only_with_rx_invoice_and_audit_without_phi() {
    let clinic = setup().await;
    let (doc_cookie, doc_csrf) = login(&clinic.app, "dokter").await;
    let uri = format!("/emr/{}", clinic.visit_id);

    // Revision 1: consult + paracetamol (10 x 2000 = 20000) -> subtotal 70000
    let body_rev1 = format!(
        "_csrf={doc_csrf}&subjective=Demam+2+hari&objective=Suhu+38.5&assessment=Faringitis+akut&icd10_code=J02.9&plan=Istirahat&service_tariff_id={}&medicine_id={}&rx_qty=10&rx_dosage=3x1+sesudah+makan&medicine_id=&rx_qty=&rx_dosage=",
        clinic.tariff_consult_id, clinic.med_paracetamol_id
    );
    let resp1 = post_form(&clinic.app, &uri, &doc_cookie, body_rev1).await;
    assert_eq!(resp1.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp1
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/?msg=emr_saved"
    );

    // Check status EXAMINED and prescription PENDING
    let status1: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(clinic.visit_id)
        .fetch_one(&clinic.pool)
        .await
        .unwrap();
    assert_eq!(status1, "EXAMINED");

    let rx_status: String =
        sqlx::query_scalar("SELECT status FROM prescriptions WHERE visit_id = ?1;")
            .bind(clinic.visit_id)
            .fetch_one(&clinic.pool)
            .await
            .unwrap();
    assert_eq!(rx_status, "PENDING");

    // Revision 2: consult + action + paracetamol (5x2000=10000) + amox (10x5000=50000) -> subtotal 185000
    let body_rev2 = format!(
        "_csrf={doc_csrf}&subjective=Demam+dan+batuk&objective=Faring+hiperemis&assessment=Tonsilofaringitis+bakterial&icd10_code=J03.9&plan=Kontrol+3+hari&service_tariff_id={}&service_tariff_id={}&medicine_id={}&rx_qty=5&rx_dosage=3x1&medicine_id={}&rx_qty=10&rx_dosage=2x1",
        clinic.tariff_consult_id,
        clinic.tariff_action_id,
        clinic.med_paracetamol_id,
        clinic.med_amox_id
    );
    let resp2 = post_form(&clinic.app, &uri, &doc_cookie, body_rev2).await;
    assert_eq!(resp2.status(), StatusCode::SEE_OTHER);

    // SOAP is append-only: both revision 1 and revision 2 preserved
    let revs: Vec<(i64, String)> = sqlx::query_as(
        "SELECT revision_no, assessment FROM medical_records WHERE visit_id = ?1 ORDER BY revision_no ASC;",
    )
    .bind(clinic.visit_id)
    .fetch_all(&clinic.pool)
    .await
    .unwrap();
    assert_eq!(revs.len(), 2);
    assert_eq!(revs[0], (1, "Faringitis akut".to_string()));
    assert_eq!(revs[1], (2, "Tonsilofaringitis bakterial".to_string()));

    // Invoice items contain SERVICE and MEDICINE with exact i64 subtotal
    let (inv_id, inv_subtotal, inv_total, inv_status): (i64, i64, i64, String) = sqlx::query_as(
        "SELECT id, subtotal, total_amount, status FROM invoices WHERE visit_id = ?1;",
    )
    .bind(clinic.visit_id)
    .fetch_one(&clinic.pool)
    .await
    .unwrap();
    assert_eq!(inv_status, "UNPAID");
    assert_eq!(inv_subtotal, 50_000 + 75_000 + 10_000 + 50_000);
    assert_eq!(inv_total, inv_subtotal);

    let service_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM invoice_items WHERE invoice_id = ?1 AND item_type = 'SERVICE';",
    )
    .bind(inv_id)
    .fetch_one(&clinic.pool)
    .await
    .unwrap();
    let med_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM invoice_items WHERE invoice_id = ?1 AND item_type = 'MEDICINE';",
    )
    .bind(inv_id)
    .fetch_one(&clinic.pool)
    .await
    .unwrap();
    assert_eq!(service_count, 2);
    assert_eq!(med_count, 2);

    // Check unit_price_snapshot came from DB
    let snap: i64 = sqlx::query_scalar(
        "SELECT pi.unit_price_snapshot FROM prescription_items pi
         INNER JOIN prescriptions pr ON pr.id = pi.prescription_id
         WHERE pr.visit_id = ?1 AND pi.medicine_id = ?2;",
    )
    .bind(clinic.visit_id)
    .bind(clinic.med_amox_id)
    .fetch_one(&clinic.pool)
    .await
    .unwrap();
    assert_eq!(snap, 5000);

    // Audit logs EMR_CREATE & EMR_REVISE contain zero PHI
    let audits: Vec<(String, String)> = sqlx::query_as(
        "SELECT action, summary FROM audit_logs WHERE action IN ('EMR_CREATE', 'EMR_REVISE') ORDER BY id ASC;",
    )
    .fetch_all(&clinic.pool)
    .await
    .unwrap();
    assert_eq!(audits.len(), 2);
    assert_eq!(audits[0].0, "EMR_CREATE");
    assert_eq!(audits[1].0, "EMR_REVISE");
    for (_, summary) in &audits {
        assert!(!summary.contains("Budi"));
        assert!(!summary.contains("Sulfa"));
        assert!(!summary.contains("Faringitis"));
        assert!(!summary.contains("Tonsilofaringitis"));
        assert!(!summary.contains("Paracetamol"));
        assert!(!summary.contains("Amoxicillin"));
    }
}

#[tokio::test]
async fn emr_without_prescription_jumps_to_dispensed_and_blocks_reedit() {
    let clinic = setup().await;
    let (doc_cookie, doc_csrf) = login(&clinic.app, "dokter").await;
    let uri = format!("/emr/{}", clinic.visit_no_rx_id);

    let body = format!(
        "_csrf={doc_csrf}&subjective=Kontrol+sehat&objective=Normal&assessment=Sehat&plan=Edukasi&service_tariff_id={}",
        clinic.tariff_consult_id
    );
    let resp = post_form(&clinic.app, &uri, &doc_cookie, body.clone()).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);

    let status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(clinic.visit_no_rx_id)
        .fetch_one(&clinic.pool)
        .await
        .unwrap();
    assert_eq!(status, "DISPENSED");

    let rx_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM prescriptions WHERE visit_id = ?1;")
            .bind(clinic.visit_no_rx_id)
            .fetch_one(&clinic.pool)
            .await
            .unwrap();
    assert_eq!(rx_count, 0);

    let subtotal: i64 = sqlx::query_scalar("SELECT subtotal FROM invoices WHERE visit_id = ?1;")
        .bind(clinic.visit_no_rx_id)
        .fetch_one(&clinic.pool)
        .await
        .unwrap();
    assert_eq!(subtotal, 50_000);

    // Editing a DISPENSED visit returns 409 Conflict
    let conflict = post_form(&clinic.app, &uri, &doc_cookie, body).await;
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn emr_history_rbac_and_full_read_only_view() {
    let clinic = setup().await;
    let (admin_cookie, _) = login(&clinic.app, "admin").await;
    let (doc_cookie, doc_csrf) = login(&clinic.app, "dokter").await;
    let (asst_cookie, asst_csrf) = login(&clinic.app, "asisten").await;
    let (resep_cookie, _) = login(&clinic.app, "resep").await;

    // Record vitals on visit 1 (weight only, no height -> verifies "60.5 kg / - cm")
    let vitals_resp = post_form(
        &clinic.app,
        &format!("/vitals/{}", clinic.visit_id),
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&systolic_mmhg=120&diastolic_mmhg=80&temperature_c=36.8&weight_kg=60.5&chief_complaint=Batuk+3+hari&allergies=Sulfa"
        ),
    )
    .await;
    assert_eq!(vitals_resp.status(), StatusCode::SEE_OTHER);

    // Record SOAP + service + prescription on visit 1
    let emr_resp = post_form(
        &clinic.app,
        &format!("/emr/{}", clinic.visit_id),
        &doc_cookie,
        format!(
            "_csrf={doc_csrf}&subjective=Batuk+kering+3+hari&objective=Faring+tenang&assessment=Bronkitis+akut&icd10_code=J20.9&plan=Banyak+minum+hangat&service_tariff_id={}&medicine_id={}&rx_qty=10&rx_dosage=3x1+sesudah+makan",
            clinic.tariff_consult_id, clinic.med_paracetamol_id
        ),
    )
    .await;
    assert_eq!(emr_resp.status(), StatusCode::SEE_OTHER);

    // Seed a medical letter & mark visit 1 PAID to verify document links
    let doc_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'dokter';")
        .fetch_one(&clinic.pool)
        .await
        .unwrap();
    let letter_id = sqlx::query(
        "INSERT INTO medical_letters (letter_number, visit_id, letter_type, purpose, issued_by, issued_at)
         VALUES ('SKS/2026/12/001', ?1, 'HEALTH_CERT', 'Kontrol', ?2, ?3);",
    )
    .bind(clinic.visit_id)
    .bind(doc_id)
    .bind(now_wib())
    .execute(&clinic.pool)
    .await
    .unwrap()
    .last_insert_rowid();
    sqlx::query("UPDATE visits SET status = 'PAID' WHERE id = ?1;")
        .bind(clinic.visit_id)
        .execute(&clinic.pool)
        .await
        .unwrap();

    let history_uri = format!("/emr/history/{}", clinic.visit_id);

    // Receptionist is strictly blocked with 403 Forbidden
    assert_eq!(
        get_status(&clinic.app, &history_uri, &resep_cookie).await,
        StatusCode::FORBIDDEN
    );

    // Admin, Doctor, and Assistant can view complete read-only clinical history
    for (label, cookie) in [
        ("admin", &admin_cookie),
        ("dokter", &doc_cookie),
        ("asisten", &asst_cookie),
    ] {
        let (status, html) = get_text(&clinic.app, &history_uri, cookie).await;
        assert_eq!(status, StatusCode::OK, "{label} GET {history_uri}");
        assert!(html.contains("120/80 mmHg"), "{label} missing BP");
        assert!(html.contains("60.5 kg / - cm"), "{label} missing BB/TB");
        assert!(html.contains("Batuk kering 3 hari"), "{label} missing S");
        assert!(html.contains("Faring tenang"), "{label} missing O");
        assert!(html.contains("Bronkitis akut"), "{label} missing A");
        assert!(html.contains("J20.9"), "{label} missing ICD-10");
        assert!(html.contains("Banyak minum hangat"), "{label} missing P");
        assert!(
            html.contains("Konsultasi Dokter"),
            "{label} missing service"
        );
        assert!(html.contains("Paracetamol 500mg"), "{label} missing rx med");
        assert!(html.contains("10 tablet"), "{label} missing rx qty/unit");
        assert!(html.contains("3x1 sesudah makan"), "{label} missing dosage");
        assert!(
            html.contains(&format!("/letters/{letter_id}/print")),
            "{label} missing letter link"
        );
        assert!(
            html.contains(&format!("/billing/{}/receipt", clinic.visit_id)),
            "{label} missing receipt link"
        );
        let main_idx = html.find("<main").expect("main element");
        let main_html = &html[main_idx..];
        assert!(
            !main_html.contains("<form"),
            "{label} history detail must be read-only without edit forms inside <main>"
        );
    }

    // Context-aware back links & safe fallback against invalid from_visit
    let (st_v, html_v) = get_text(
        &clinic.app,
        &format!(
            "/emr/history/{}?from=vitals&from_visit={}",
            clinic.visit_id, clinic.visit_no_rx_id
        ),
        &asst_cookie,
    )
    .await;
    assert_eq!(st_v, StatusCode::OK);
    assert!(html_v.contains(&format!("/vitals/{}", clinic.visit_no_rx_id)));
    assert!(html_v.contains("Kembali ke Pemeriksaan Awal"));

    let (st_e, html_e) = get_text(
        &clinic.app,
        &format!(
            "/emr/history/{}?from=emr&from_visit={}",
            clinic.visit_id, clinic.visit_no_rx_id
        ),
        &doc_cookie,
    )
    .await;
    assert_eq!(st_e, StatusCode::OK);
    assert!(html_e.contains(&format!("/emr/{}", clinic.visit_no_rx_id)));
    assert!(html_e.contains("Kembali ke Ruang Dokter"));

    let (st_bad, html_bad) = get_text(
        &clinic.app,
        &format!("/emr/history/{}?from=vitals&from_visit=-5", clinic.visit_id),
        &doc_cookie,
    )
    .await;
    assert_eq!(st_bad, StatusCode::OK);
    assert!(html_bad.contains(&format!("/patients/{}", clinic.patient_id)));
    assert!(html_bad.contains("Kembali ke Profil Pasien"));

    // Nonexistent visit -> 404
    assert_eq!(
        get_status(&clinic.app, "/emr/history/99999", &doc_cookie).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn emr_history_handles_partial_vitals_only_visit() {
    let clinic = setup().await;
    let (doc_cookie, _) = login(&clinic.app, "dokter").await;
    let (asst_cookie, asst_csrf) = login(&clinic.app, "asisten").await;

    // Record vitals ONLY without doctor SOAP
    let vitals_resp = post_form(
        &clinic.app,
        &format!("/vitals/{}", clinic.visit_id),
        &asst_cookie,
        format!("_csrf={asst_csrf}&systolic_mmhg=118&diastolic_mmhg=76&weight_kg=55.0"),
    )
    .await;
    assert_eq!(vitals_resp.status(), StatusCode::SEE_OTHER);

    for (label, cookie) in [("dokter", &doc_cookie), ("asisten", &asst_cookie)] {
        let (status, html) = get_text(
            &clinic.app,
            &format!("/emr/history/{}", clinic.visit_id),
            cookie,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{label} partial visit history");
        assert!(html.contains("118/76 mmHg"), "{label} missing vitals");
        let main_idx = html.find("<main").expect("main element");
        let main_lower = html[main_idx..].to_ascii_lowercase();
        assert!(
            main_lower.contains("belum"),
            "{label} should show friendly notice when doctor SOAP is not recorded yet"
        );
    }
}

#[tokio::test]
async fn emr_history_entry_points_patients_vitals_and_emr() {
    let clinic = setup().await;
    let (admin_cookie, _) = login(&clinic.app, "admin").await;
    let (doc_cookie, doc_csrf) = login(&clinic.app, "dokter").await;
    let (asst_cookie, asst_csrf) = login(&clinic.app, "asisten").await;
    let (resep_cookie, _) = login(&clinic.app, "resep").await;

    // Visit 1 has vitals + SOAP + Rx; Visit 2 remains REGISTERED
    assert_eq!(
        post_form(
            &clinic.app,
            &format!("/vitals/{}", clinic.visit_id),
            &asst_cookie,
            format!(
                "_csrf={asst_csrf}&systolic_mmhg=122&diastolic_mmhg=82&temperature_c=37.1&weight_kg=62.0"
            ),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        post_form(
            &clinic.app,
            &format!("/emr/{}", clinic.visit_id),
            &doc_cookie,
            format!(
                "_csrf={doc_csrf}&subjective=Pusing&objective=Stabil&assessment=Cephalgia&icd10_code=R51&plan=Istirahat&service_tariff_id={}&medicine_id={}&rx_qty=6&rx_dosage=3x1",
                clinic.tariff_consult_id, clinic.med_paracetamol_id
            ),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // 1. Patient profile: Admin/Doctor/Assistant see "Lihat RM", Receptionist does not
    let patient_uri = format!("/patients/{}", clinic.patient_id);
    for (label, cookie) in [
        ("admin", &admin_cookie),
        ("dokter", &doc_cookie),
        ("asisten", &asst_cookie),
    ] {
        let (st, html) = get_text(&clinic.app, &patient_uri, cookie).await;
        assert_eq!(st, StatusCode::OK, "{label} GET {patient_uri}");
        assert!(html.contains("Lihat RM"), "{label} missing Lihat RM link");
        assert!(
            html.contains(&format!("/emr/history/{}", clinic.visit_id)),
            "{label} missing history URL"
        );
    }
    let (resep_st, resep_html) = get_text(&clinic.app, &patient_uri, &resep_cookie).await;
    assert_eq!(resep_st, StatusCode::OK);
    assert!(
        !resep_html.contains("Lihat RM"),
        "receptionist must not see Lihat RM"
    );
    assert!(
        !resep_html.contains("/emr/history/"),
        "receptionist must not receive /emr/history link"
    );

    // 2. Vitals form on visit 2 shows "Riwayat RM" linking to visit 1
    let vitals_uri = format!("/vitals/{}", clinic.visit_no_rx_id);
    let (v_st, v_html) = get_text(&clinic.app, &vitals_uri, &asst_cookie).await;
    assert_eq!(v_st, StatusCode::OK);
    assert!(
        v_html.contains("Riwayat RM"),
        "vitals banner missing Riwayat RM"
    );
    assert!(
        v_html.contains(&format!(
            "/emr/history/{}?from=vitals&amp;from_visit={}",
            clinic.visit_id, clinic.visit_no_rx_id
        )),
        "vitals Riwayat RM link missing expected query params"
    );

    // 3. Doctor EMR on visit 2 renders inline <details> prior clinical history
    let emr_uri = format!("/emr/{}", clinic.visit_no_rx_id);
    let (e_st, e_html) = get_text(&clinic.app, &emr_uri, &doc_cookie).await;
    assert_eq!(e_st, StatusCode::OK);
    assert!(
        e_html.contains("<details"),
        "EMR history panel missing <details>"
    );
    assert!(
        e_html.contains("Cephalgia"),
        "EMR history missing prior assessment"
    );
    assert!(
        e_html.contains("TD 122/82 mmHg"),
        "EMR history missing prior vitals"
    );
    assert!(
        e_html.contains("Paracetamol 500mg"),
        "EMR history missing prior prescription"
    );
    assert!(
        e_html.contains(&format!("/emr/history/{}", clinic.visit_id)),
        "EMR history missing full-screen link"
    );
}

#[tokio::test]
async fn doctor_can_record_and_update_vitals_from_emr_with_htmx_rbac_and_audit() {
    let clinic = setup().await;
    let (doc_cookie, doc_csrf) = login(&clinic.app, "dokter").await;
    let (asst_cookie, asst_csrf) = login(&clinic.app, "asisten").await;
    let (resep_cookie, resep_csrf) = login(&clinic.app, "resep").await;

    let vitals_uri = format!("/emr/{}/vitals", clinic.visit_id);

    // 1. RBAC: Assistant and Receptionist must receive 403 on POST /emr/{visit_id}/vitals
    for (label, cookie, csrf) in [
        ("asisten", &asst_cookie, &asst_csrf),
        ("resep", &resep_cookie, &resep_csrf),
    ] {
        let resp = post_form(
            &clinic.app,
            &vitals_uri,
            cookie,
            format!("_csrf={csrf}&systolic_mmhg=120&diastolic_mmhg=80"),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{label} must get 403");
    }

    // Missing CSRF -> 403
    let no_csrf = post_form(
        &clinic.app,
        &vitals_uri,
        &doc_cookie,
        "systolic_mmhg=120&diastolic_mmhg=80".to_string(),
    )
    .await;
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);

    // 2. Doctor records vitals directly on a REGISTERED visit (non-HTMX -> 303 ?vitals_ok=1)
    let first_resp = post_form(
        &clinic.app,
        &vitals_uri,
        &doc_cookie,
        format!(
            "_csrf={doc_csrf}&systolic_mmhg=125&diastolic_mmhg=82&heart_rate_bpm=78&temperature_c=37.6&respiratory_rate=20&weight_kg=64.5&height_cm=168&spo2_pct=98&notes=Pasien+langsung+masuk"
        ),
    )
    .await;
    assert_eq!(first_resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        first_resp
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        format!("/emr/{}?vitals_ok=1", clinic.visit_id)
    );

    let status_after_first: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(clinic.visit_id)
        .fetch_one(&clinic.pool)
        .await
        .unwrap();
    assert_eq!(status_after_first, "VITALS_DONE");

    let (sys1, dia1, temp1): (Option<i64>, Option<i64>, Option<f64>) = sqlx::query_as(
        "SELECT systolic_mmhg, diastolic_mmhg, temperature_c FROM vitals WHERE visit_id = ?1;",
    )
    .bind(clinic.visit_id)
    .fetch_one(&clinic.pool)
    .await
    .unwrap();
    assert_eq!((sys1, dia1, temp1), (Some(125), Some(82), Some(37.6)));

    // 3. Doctor corrects existing vitals via HTMX (HX-Request: true -> 200 OK partial without wiping SOAP)
    let htmx_ok = clinic
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&vitals_uri)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(COOKIE, &doc_cookie)
                .header("HX-Request", "true")
                .body(Body::from(format!(
                    "_csrf={doc_csrf}&systolic_mmhg=118&diastolic_mmhg=76&temperature_c=36.9&notes=Koreksi+tensi"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(htmx_ok.status(), StatusCode::OK);
    let htmx_ok_html = String::from_utf8(
        htmx_ok
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(htmx_ok_html.contains("118/76 mmHg"));
    assert!(htmx_ok_html.contains("Tanda vital berhasil disimpan."));

    let (sys2, dia2): (Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT systolic_mmhg, diastolic_mmhg FROM vitals WHERE visit_id = ?1;")
            .bind(clinic.visit_id)
            .fetch_one(&clinic.pool)
            .await
            .unwrap();
    assert_eq!((sys2, dia2), (Some(118), Some(76)));

    // 4. Invalid vitals: non-HTMX -> 400 Bad Request; HTMX -> 200 OK with error message & DB unchanged
    let bad_non_htmx = post_form(
        &clinic.app,
        &vitals_uri,
        &doc_cookie,
        format!("_csrf={doc_csrf}&systolic_mmhg=80&diastolic_mmhg=90"),
    )
    .await;
    assert_eq!(bad_non_htmx.status(), StatusCode::BAD_REQUEST);

    let bad_htmx = clinic
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&vitals_uri)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(COOKIE, &doc_cookie)
                .header("HX-Request", "true")
                .body(Body::from(format!(
                    "_csrf={doc_csrf}&systolic_mmhg=80&diastolic_mmhg=90"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_htmx.status(), StatusCode::OK);
    let bad_htmx_html = String::from_utf8(
        bad_htmx
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(bad_htmx_html.contains("Tekanan darah sistolik harus lebih tinggi dari diastolik."));

    // DB remains unchanged after invalid submissions
    let (sys_after_err, dia_after_err): (Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT systolic_mmhg, diastolic_mmhg FROM vitals WHERE visit_id = ?1;")
            .bind(clinic.visit_id)
            .fetch_one(&clinic.pool)
            .await
            .unwrap();
    assert_eq!((sys_after_err, dia_after_err), (Some(118), Some(76)));

    // 5. Audit logs for VITALS_RECORD contain zero PHI
    let audit_summaries: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'VITALS_RECORD' AND entity_id = ?1 ORDER BY id ASC;",
    )
    .bind(clinic.visit_id)
    .fetch_all(&clinic.pool)
    .await
    .unwrap();
    assert_eq!(audit_summaries.len(), 2);
    for summary in &audit_summaries {
        assert!(!summary.contains("Budi"));
        assert!(!summary.contains("Rahasia"));
        assert!(!summary.contains("Sulfa"));
        assert!(!summary.contains("125"));
        assert!(!summary.contains("118"));
    }

    // 6. Visit already DISPENSED -> 409 Conflict
    sqlx::query("UPDATE visits SET status = 'DISPENSED' WHERE id = ?1;")
        .bind(clinic.visit_no_rx_id)
        .execute(&clinic.pool)
        .await
        .unwrap();
    let conflict_resp = post_form(
        &clinic.app,
        &format!("/emr/{}/vitals", clinic.visit_no_rx_id),
        &doc_cookie,
        format!("_csrf={doc_csrf}&systolic_mmhg=120&diastolic_mmhg=80"),
    )
    .await;
    assert_eq!(conflict_resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn emr_vitals_submit_rejects_all_empty_payload_and_preserves_existing_vitals() {
    let clinic = setup().await;
    let (doc_cookie, doc_csrf) = login(&clinic.app, "dokter").await;
    let vitals_uri = format!("/emr/{}/vitals", clinic.visit_id);

    // Seed initial vitals on a visit that already has chief_complaint = "Demam tinggi"
    let seed_resp = post_form(
        &clinic.app,
        &vitals_uri,
        &doc_cookie,
        format!(
            "_csrf={doc_csrf}&systolic_mmhg=122&diastolic_mmhg=80&temperature_c=37.4&notes=Kondisi+awal"
        ),
    )
    .await;
    assert_eq!(seed_resp.status(), StatusCode::SEE_OTHER);

    // Submitting ALL empty vital fields must be rejected (400 Bad Request) despite existing chief_complaint
    let empty_non_htmx = post_form(
        &clinic.app,
        &vitals_uri,
        &doc_cookie,
        format!(
            "_csrf={doc_csrf}&systolic_mmhg=&diastolic_mmhg=&heart_rate_bpm=&temperature_c=&respiratory_rate=&weight_kg=&height_cm=&spo2_pct=&notes="
        ),
    )
    .await;
    assert_eq!(empty_non_htmx.status(), StatusCode::BAD_REQUEST);
    let empty_html = String::from_utf8(
        empty_non_htmx
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(
        empty_html.contains("Isi minimal satu angka tanda vital atau catatan pemeriksaan vital.")
    );

    // HTMX empty submit must also show validation error without wiping DB
    let empty_htmx = clinic
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&vitals_uri)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(COOKIE, &doc_cookie)
                .header("HX-Request", "true")
                .body(Body::from(format!("_csrf={doc_csrf}&notes=+++")))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(empty_htmx.status(), StatusCode::OK);
    let empty_htmx_html = String::from_utf8(
        empty_htmx
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(empty_htmx_html
        .contains("Isi minimal satu angka tanda vital atau catatan pemeriksaan vital."));

    // Existing vitals in DB must remain completely intact
    let (sys, dia, temp, notes): (Option<i64>, Option<i64>, Option<f64>, String) = sqlx::query_as(
        "SELECT systolic_mmhg, diastolic_mmhg, temperature_c, notes FROM vitals WHERE visit_id = ?1;",
    )
    .bind(clinic.visit_id)
    .fetch_one(&clinic.pool)
    .await
    .unwrap();
    assert_eq!((sys, dia, temp), (Some(122), Some(80), Some(37.4)));
    assert_eq!(notes, "Kondisi awal");
}
