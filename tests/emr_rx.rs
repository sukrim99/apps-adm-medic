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
    app.clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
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
