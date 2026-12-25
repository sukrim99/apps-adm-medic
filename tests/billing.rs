use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{now_wib, today_wib, Role};
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::SqlitePool;
use tower::ServiceExt;

async fn setup() -> (axum::Router, SqlitePool, i64) {
    let pool = init_memory_pool().await.expect("init memory pool");
    let app = build_router(AppState::new(pool.clone(), AppConfig::default()));

    let hash = password::hash_password("Rahasia123").expect("hash");
    let admin_id = auth_repo::create_initial_setup(
        &pool,
        auth_repo::SetupData {
            clinic_name: "Klinik Sehat Mandiri",
            doctor_name: "dr. Uji Sehat",
            doctor_sip: "SIP-001",
            address: "Jl. Melati No. 10",
            phone: "08123456789",
            thermal_width_mm: 80,
            admin_username: "admin",
            admin_full_name: "Admin Kasir",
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
    auth_repo::create_user(&pool, "dokter", "Dokter Uji", Role::Doctor, &hash, admin_id)
        .await
        .expect("create doctor");

    (app, pool, admin_id.0)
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
    let html = read_body(dash).await;
    let needle = "name=\"_csrf\" value=\"";
    let start = html.find(needle).unwrap() + needle.len();
    let end = html[start..].find('"').unwrap();
    (cookie, html[start..start + end].to_string())
}

async fn read_body(resp: axum::response::Response) -> String {
    String::from_utf8(
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap()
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
                .header(COOKIE, cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn get_page(app: &axum::Router, uri: &str, cookie: &str) -> axum::response::Response {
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
}

async fn seed_dispensed_visit_with_invoice(
    pool: &SqlitePool,
    admin_id: i64,
    queue_number: &str,
    patient_name: &str,
    rm_number: &str,
    status: &str,
) -> (i64, i64) {
    let now = now_wib();
    let today = today_wib();

    let patient_id = sqlx::query(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES (?1, ?2, '1990-05-15', 'L', ?3, ?3);",
    )
    .bind(rm_number)
    .bind(patient_name)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let visit_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'Demam Rahasia PHI', ?5, ?6, ?6);",
    )
    .bind(&today)
    .bind(queue_number)
    .bind(patient_id)
    .bind(status)
    .bind(admin_id)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let tariff_id = sqlx::query(
        "INSERT OR IGNORE INTO service_tariffs (code, name, price, is_active)
         VALUES ('SRV-001', 'Konsultasi Dokter Umum', 50000, 1);",
    )
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid();
    let tariff_ref = if tariff_id > 0 {
        tariff_id
    } else {
        sqlx::query_scalar::<_, i64>("SELECT id FROM service_tariffs WHERE code = 'SRV-001';")
            .fetch_one(pool)
            .await
            .unwrap()
    };

    let med_id = sqlx::query(
        "INSERT OR IGNORE INTO medicines (code, name, unit, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-100', 'Paracetamol 500mg', 'tablet', 5000, 10, 1, ?1, ?1);",
    )
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid();
    let med_ref = if med_id > 0 {
        med_id
    } else {
        sqlx::query_scalar::<_, i64>("SELECT id FROM medicines WHERE code = 'OB-100';")
            .fetch_one(pool)
            .await
            .unwrap()
    };

    let date_compact = today.replace('-', "");
    let inv_no = format!("INV-{date_compact}-{queue_number}");
    let invoice_id = sqlx::query(
        "INSERT INTO invoices (
            invoice_number, visit_id, subtotal, discount_amount, total_amount,
            paid_amount, change_amount, status, created_at
        ) VALUES (?1, ?2, 65000, 0, 65000, 0, 0, 'UNPAID', ?3);",
    )
    .bind(&inv_no)
    .bind(visit_id)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO invoice_items (invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total)
         VALUES (?1, 'SERVICE', ?2, 'Konsultasi Dokter Umum', 1, 50000, 50000),
                (?1, 'MEDICINE', ?3, 'Paracetamol 500mg', 3, 5000, 15000);",
    )
    .bind(invoice_id)
    .bind(tariff_ref)
    .bind(med_ref)
    .execute(pool)
    .await
    .unwrap();

    (visit_id, invoice_id)
}

#[tokio::test]
async fn cash_payment_calculates_discount_change_updates_status_and_audits_without_phi() {
    let (app, pool, admin_id) = setup().await;
    let (cookie, csrf) = login(&app, "resep").await;
    let (visit_id, invoice_id) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-001",
        "Budi Santoso Rahasia",
        "RM-000001",
        "DISPENSED",
    )
    .await;

    let idx = get_page(&app, "/billing", &cookie).await;
    assert_eq!(idx.status(), StatusCode::OK);
    let idx_html = read_body(idx).await;
    assert!(idx_html.contains("Budi Santoso Rahasia"));
    assert!(idx_html.contains("Rp 65.000"));

    // Receipt before payment -> 409 Conflict
    let early_receipt = get_page(&app, &format!("/billing/{visit_id}/receipt"), &cookie).await;
    assert_eq!(early_receipt.status(), StatusCode::CONFLICT);

    // Detail page shows service + medicine items
    let detail = get_page(&app, &format!("/billing/{visit_id}"), &cookie).await;
    assert_eq!(detail.status(), StatusCode::OK);
    let detail_html = read_body(detail).await;
    assert!(detail_html.contains("Konsultasi Dokter Umum"));
    assert!(detail_html.contains("Paracetamol 500mg"));

    // Pay with CASH, discount 5000, paid 100000 (also attempt spoofed subtotal=1)
    let resp = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &cookie,
        format!(
            "_csrf={csrf}&subtotal=1&discount_amount=5000&payment_method=CASH&paid_amount=100000"
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers().get(LOCATION).unwrap().to_str().unwrap(),
        format!("/billing/{visit_id}?msg=paid")
    );

    let (subtotal, discount, total, paid, change, method, inv_status): (
        i64,
        i64,
        i64,
        i64,
        i64,
        String,
        String,
    ) = sqlx::query_as(
        "SELECT subtotal, discount_amount, total_amount, paid_amount, change_amount, payment_method, status
         FROM invoices WHERE id = ?1;",
    )
    .bind(invoice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(subtotal, 65_000);
    assert_eq!(discount, 5_000);
    assert_eq!(total, 60_000);
    assert_eq!(paid, 100_000);
    assert_eq!(change, 40_000);
    assert_eq!(method, "CASH");
    assert_eq!(inv_status, "PAID");

    let visit_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(visit_status, "PAID");

    // Audit log recorded without PHI and includes invoice number & total
    let summary: String = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'INVOICE_PAY' AND entity_id = ?1;",
    )
    .bind(invoice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(summary.contains("INV-"));
    assert!(summary.contains("total=Rp 60000"));
    assert!(!summary.contains("Budi"));
    assert!(!summary.contains("Santoso"));
    assert!(!summary.contains("RM-000001"));
    assert!(!summary.contains("Demam"));
    assert!(!summary.contains("Paracetamol"));

    // Receipts work in all 3 print modes
    for (mode, expected_class) in [
        ("thermal58", "print-thermal-58"),
        ("thermal80", "print-thermal-80"),
        ("a4", "print-letter"),
    ] {
        let r = get_page(
            &app,
            &format!("/billing/{visit_id}/receipt?mode={mode}"),
            &cookie,
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK, "mode={mode}");
        let html = read_body(r).await;
        assert!(html.contains(expected_class), "missing class for {mode}");
        assert!(html.contains("Rp 60.000"));
        assert!(html.contains("Rp 40.000"));
        assert!(html.contains("Konsultasi Dokter Umum"));
        assert!(html.contains("Paracetamol 500mg"));
        assert!(html.contains("WIB"));
        assert!(html.contains(&apps_adm_medic::domain::format_date_short_id(&today_wib())));
    }
}

#[tokio::test]
async fn qris_and_transfer_payments_succeed_and_invalid_amounts_return_400() {
    let (app, pool, admin_id) = setup().await;
    let (cookie, csrf) = login(&app, "asisten").await;
    let (visit_qris, inv_qris) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-002",
        "Siti Aminah",
        "RM-000002",
        "DISPENSED",
    )
    .await;
    let (visit_trf, inv_trf) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-003",
        "Agus Wijaya",
        "RM-000003",
        "DISPENSED",
    )
    .await;

    // Negative discount -> 400
    let neg_disc = post_form(
        &app,
        &format!("/billing/{visit_qris}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=-1000&payment_method=CASH&paid_amount=65000"),
    )
    .await;
    assert_eq!(neg_disc.status(), StatusCode::BAD_REQUEST);

    // Discount > subtotal -> 400
    let over_disc = post_form(
        &app,
        &format!("/billing/{visit_qris}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=70000&payment_method=CASH&paid_amount=0"),
    )
    .await;
    assert_eq!(over_disc.status(), StatusCode::BAD_REQUEST);

    // Paid < total -> 400 (including QRIS with 0)
    let under_qris = post_form(
        &app,
        &format!("/billing/{visit_qris}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=0&payment_method=QRIS&paid_amount=0"),
    )
    .await;
    assert_eq!(under_qris.status(), StatusCode::BAD_REQUEST);

    let under_cash = post_form(
        &app,
        &format!("/billing/{visit_qris}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=5000&payment_method=CASH&paid_amount=59999"),
    )
    .await;
    assert_eq!(under_cash.status(), StatusCode::BAD_REQUEST);

    // Valid QRIS
    let ok_qris = post_form(
        &app,
        &format!("/billing/{visit_qris}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=5000&payment_method=QRIS&paid_amount=60000"),
    )
    .await;
    assert_eq!(ok_qris.status(), StatusCode::SEE_OTHER);
    let (m1, c1): (String, i64) =
        sqlx::query_as("SELECT payment_method, change_amount FROM invoices WHERE id = ?1;")
            .bind(inv_qris)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(m1, "QRIS");
    assert_eq!(c1, 0);

    // Valid TRANSFER
    let ok_trf = post_form(
        &app,
        &format!("/billing/{visit_trf}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=0&payment_method=TRANSFER&paid_amount=65000"),
    )
    .await;
    assert_eq!(ok_trf.status(), StatusCode::SEE_OTHER);
    let (m2, c2): (String, i64) =
        sqlx::query_as("SELECT payment_method, change_amount FROM invoices WHERE id = ?1;")
            .bind(inv_trf)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(m2, "TRANSFER");
    assert_eq!(c2, 0);
}

#[tokio::test]
async fn rbac_csrf_and_tariff_management_enforced() {
    let (app, pool, admin_id) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (doctor_cookie, doctor_csrf) = login(&app, "dokter").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (asisten_cookie, asisten_csrf) = login(&app, "asisten").await;

    let (visit_id, _) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-004",
        "Dewi Lestari",
        "RM-000004",
        "DISPENSED",
    )
    .await;
    let (examined_visit_id, _) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-005",
        "Rudi Hartono",
        "RM-000005",
        "EXAMINED",
    )
    .await;

    // Non-DISPENSED visit -> 409
    let bad_state = post_form(
        &app,
        &format!("/billing/{examined_visit_id}/pay"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&discount_amount=0&payment_method=CASH&paid_amount=65000"),
    )
    .await;
    assert_eq!(bad_state.status(), StatusCode::CONFLICT);

    // Doctor can view /billing and /billing/tariffs and accept payment
    let (doctor_visit_id, _) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-006",
        "Hendra Gunawan",
        "RM-000006",
        "DISPENSED",
    )
    .await;
    assert_eq!(
        get_page(&app, "/billing", &doctor_cookie).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        get_page(&app, "/billing/tariffs", &doctor_cookie)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        post_form(
            &app,
            &format!("/billing/{doctor_visit_id}/pay"),
            &doctor_cookie,
            format!("_csrf={doctor_csrf}&discount_amount=0&payment_method=CASH&paid_amount=65000"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // Receptionist and Assistant get 403 on GET & POST /billing/tariffs
    for (cookie, csrf) in [
        (&resep_cookie, &resep_csrf),
        (&asisten_cookie, &asisten_csrf),
    ] {
        assert_eq!(
            get_page(&app, "/billing/tariffs", cookie).await.status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            post_form(
                &app,
                "/billing/tariffs",
                cookie,
                format!("_csrf={csrf}&name=Tindakan&price=30000"),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }

    // Missing CSRF -> 403
    assert_eq!(
        post_form(
            &app,
            &format!("/billing/{visit_id}/pay"),
            &resep_cookie,
            "discount_amount=0&payment_method=CASH&paid_amount=65000".to_string(),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_form(
            &app,
            "/billing/tariffs",
            &admin_cookie,
            "name=Tindakan&price=30000".to_string(),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // Admin creates tariff with auto-generated JS-NNN
    let ok_tariff = post_form(
        &app,
        "/billing/tariffs",
        &admin_cookie,
        format!("_csrf={admin_csrf}&code=&name=Nebulizer&price=40000"),
    )
    .await;
    assert_eq!(ok_tariff.status(), StatusCode::SEE_OTHER);

    let code: String =
        sqlx::query_scalar("SELECT code FROM service_tariffs WHERE name = 'Nebulizer';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(code, "JS-001");

    let tariff_audit_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'TARIFF_CREATE';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tariff_audit_count, 1);

    // Duplicate code -> 409
    let dup = post_form(
        &app,
        "/billing/tariffs",
        &admin_cookie,
        format!("_csrf={admin_csrf}&code=JS-001&name=Duplikat&price=20000"),
    )
    .await;
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // Doctor can also create tariffs
    let doc_tariff = post_form(
        &app,
        "/billing/tariffs",
        &doctor_cookie,
        format!("_csrf={doctor_csrf}&code=&name=Suntik&price=25000"),
    )
    .await;
    assert_eq!(doc_tariff.status(), StatusCode::SEE_OTHER);
    let tariff_audit_after_doc: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'TARIFF_CREATE';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tariff_audit_after_doc, 2);
}

#[tokio::test]
async fn void_paid_invoice_reopens_visit_audits_and_allows_repayment_with_rbac() {
    let (app, pool, admin_id) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (doctor_cookie, doctor_csrf) = login(&app, "dokter").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (asisten_cookie, asisten_csrf) = login(&app, "asisten").await;

    let (visit_id, invoice_id) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-007",
        "Rahasia Nama Pasien",
        "RM-000007",
        "DISPENSED",
    )
    .await;

    // Initial payment via CASH
    let pay_resp = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=0&payment_method=CASH&paid_amount=65000"),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::SEE_OTHER);

    // Receptionist and Assistant cannot void (403)
    for (cookie, csrf) in [
        (&resep_cookie, &resep_csrf),
        (&asisten_cookie, &asisten_csrf),
    ] {
        assert_eq!(
            post_form(
                &app,
                &format!("/billing/{visit_id}/void"),
                cookie,
                format!("_csrf={csrf}&reason=Salah+metode"),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }

    // Empty reason -> 400
    assert_eq!(
        post_form(
            &app,
            &format!("/billing/{visit_id}/void"),
            &admin_cookie,
            format!("_csrf={admin_csrf}&reason=+++"),
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );

    // Admin voids payment -> 303 redirect to ?msg=voided
    let void_resp = post_form(
        &app,
        &format!("/billing/{visit_id}/void"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&reason=Salah+pilih+metode+bayar"),
    )
    .await;
    assert_eq!(void_resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        void_resp.headers().get(LOCATION).unwrap().to_str().unwrap(),
        format!("/billing/{visit_id}?msg=voided")
    );

    // Visit is DISPENSED again, invoice is VOID with reset payment fields
    let visit_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(visit_status, "DISPENSED");

    let (inv_status, paid_amt, change_amt, method_opt): (String, i64, i64, Option<String>) =
        sqlx::query_as(
            "SELECT status, paid_amount, change_amount, payment_method FROM invoices WHERE id = ?1;",
        )
        .bind(invoice_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inv_status, "VOID");
    assert_eq!(paid_amt, 0);
    assert_eq!(change_amt, 0);
    assert!(method_opt.is_none());

    // Audit INVOICE_VOID recorded with structured fields only (no free-text reason or PHI)
    let summary: String = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'INVOICE_VOID' AND entity_id = ?1;",
    )
    .bind(invoice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(summary.contains("metode=CASH"));
    assert!(summary.contains("total=Rp 65000"));
    assert!(summary.contains("diskon=Rp 0"));
    assert!(summary.contains("bayar=Rp 65000"));
    assert!(summary.contains("kembali=Rp 0"));
    assert!(summary.contains("kasir=#"));
    assert!(!summary.contains("Salah pilih metode bayar"));
    assert!(!summary.contains("Rahasia Nama Pasien"));
    assert!(!summary.contains("Demam"));

    // Repay with QRIS -> succeeds and becomes PAID
    let repay_resp = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=0&payment_method=QRIS&paid_amount=65000"),
    )
    .await;
    assert_eq!(repay_resp.status(), StatusCode::SEE_OTHER);

    let (inv_status2, method2): (String, String) =
        sqlx::query_as("SELECT status, payment_method FROM invoices WHERE id = ?1;")
            .bind(invoice_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(inv_status2, "PAID");
    assert_eq!(method2, "QRIS");

    // Doctor can also void
    let doc_void = post_form(
        &app,
        &format!("/billing/{visit_id}/void"),
        &doctor_cookie,
        format!("_csrf={doctor_csrf}&reason=Koreksi+oleh+dokter"),
    )
    .await;
    assert_eq!(doc_void.status(), StatusCode::SEE_OTHER);
}
