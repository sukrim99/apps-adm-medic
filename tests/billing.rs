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

#[tokio::test]
async fn formatted_rupiah_paid_and_discount_amounts_are_parsed_strictly() {
    let (app, pool, admin_id) = setup().await;
    let (cookie, csrf) = login(&app, "resep").await;
    let (visit_id, invoice_id) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-008",
        "Pasien Format Rupiah",
        "RM-000008",
        "DISPENSED",
    )
    .await;

    // Invalid formatted amounts -> 400 Bad Request
    for bad_body in [
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=10.abc"),
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=-5.000"),
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=65,50"),
        format!("_csrf={csrf}&discount_amount=5.abc&payment_method=CASH&paid_amount=100.000"),
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=50.00"),
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=50.5"),
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=1..000"),
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=.500"),
    ] {
        let resp = post_form(
            &app,
            &format!("/billing/{visit_id}/pay"),
            &cookie,
            bad_body.clone(),
        )
        .await;
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "expected 400 for {bad_body}"
        );
    }

    // Valid Indonesian thousand-dot formatted amounts: subtotal 65.000, discount 5.000 -> total 60.000, paid 100.000 -> change 40.000
    let ok_resp = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=5.000&payment_method=CASH&paid_amount=100.000"),
    )
    .await;
    assert_eq!(ok_resp.status(), StatusCode::SEE_OTHER);

    let (discount, total, paid, change, status): (i64, i64, i64, i64, String) = sqlx::query_as(
        "SELECT discount_amount, total_amount, paid_amount, change_amount, status FROM invoices WHERE id = ?1;",
    )
    .bind(invoice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(discount, 5_000);
    assert_eq!(total, 60_000);
    assert_eq!(paid, 100_000);
    assert_eq!(change, 40_000);
    assert_eq!(status, "PAID");
}

#[tokio::test]
async fn billing_pay_auto_advances_to_next_pending_and_shows_previous_receipt_link() {
    let (app, pool, admin_id) = setup().await;
    let (cookie, csrf) = login(&app, "resep").await;
    let (v1, _inv1) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-020",
        "Pasien Antre Satu",
        "RM-000020",
        "DISPENSED",
    )
    .await;
    let (v2, _inv2) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-021",
        "Pasien Antre Dua",
        "RM-000021",
        "DISPENSED",
    )
    .await;

    let pay_resp = post_form(
        &app,
        &format!("/billing/{v1}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=0&payment_method=CASH&paid_amount=65000"),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::SEE_OTHER);
    let expected_location = format!("/billing/{v2}?msg=paid&paid_visit={v1}");
    assert_eq!(
        pay_resp.headers().get(LOCATION).unwrap().to_str().unwrap(),
        expected_location
    );

    let next_page = get_page(&app, &expected_location, &cookie).await;
    assert_eq!(next_page.status(), StatusCode::OK);
    let html = read_body(next_page).await;
    assert!(html.contains("pending-queue-list"));
    assert!(html.contains("A-021"));
    assert!(html.contains("Pasien Antre Dua"));
    assert!(html.contains("Cetak Struk Pasien Sebelumnya"));
    assert!(html.contains(&format!("/billing/{v1}/receipt?mode=thermal80")));
    assert!(html.contains("Pasien Antre Satu"));
}

#[tokio::test]
async fn billing_invoice_detail_modal_returns_items_and_404_when_missing() {
    let (app, pool, admin_id) = setup().await;
    let (cookie, csrf) = login(&app, "resep").await;
    let (visit_id, invoice_id) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-022",
        "Pasien Modal Detail",
        "RM-000022",
        "DISPENSED",
    )
    .await;

    let pay_resp = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &cookie,
        format!("_csrf={csrf}&discount_amount=5000&payment_method=CASH&paid_amount=100000"),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::SEE_OTHER);

    let detail_resp = get_page(
        &app,
        &format!("/billing/invoices/{invoice_id}/detail"),
        &cookie,
    )
    .await;
    assert_eq!(detail_resp.status(), StatusCode::OK);
    let html = read_body(detail_resp).await;
    assert!(html.contains("Pasien Modal Detail"));
    assert!(html.contains("RM-000022"));
    assert!(html.contains("Konsultasi Dokter Umum"));
    assert!(html.contains("Paracetamol 500mg"));
    assert!(html.contains("Rp 60.000"));
    assert!(html.contains(&format!("/billing/{visit_id}/receipt?mode=thermal80")));

    let missing_resp = get_page(&app, "/billing/invoices/999999/detail", &cookie).await;
    assert_eq!(missing_resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn void_invoice_with_return_stock_restores_fefo_batches_and_prevents_double_return() {
    let (app, pool, admin_id) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (asisten_cookie, asisten_csrf) = login(&app, "asisten").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let now = now_wib();
    let today = today_wib();
    let exp_1 = apps_adm_medic::domain::today_wib_plus_days(60);
    let exp_2 = apps_adm_medic::domain::today_wib_plus_days(180);

    // 1. Seed patient, medicine with 2 FEFO batches (B-1 qty 3, B-2 qty 10), visit (EXAMINED), prescription (PENDING qty 5), and invoice
    let patient_id = sqlx::query(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES ('RM-000099', 'Pasien Retur Rahasia', '1991-03-10', 'L', ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let med_id = sqlx::query(
        "INSERT INTO medicines (code, name, unit, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-RET-1', 'Amoxicillin Rahasia 500mg', 'kaplet', 4000, 5, 1, ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let b1_id = sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'B-1', ?2, 2000, 3, 3, ?3);",
    )
    .bind(med_id)
    .bind(&exp_1)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let b2_id = sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'B-2', ?2, 2000, 10, 10, ?3);",
    )
    .bind(med_id)
    .bind(&exp_2)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let visit_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-099', ?2, 'EXAMINED', 'Radang tenggorokan', ?3, ?4, ?4);",
    )
    .bind(&today)
    .bind(patient_id)
    .bind(admin_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let rx_id = sqlx::query(
        "INSERT INTO prescriptions (visit_id, status, created_by, created_at)
         VALUES (?1, 'PENDING', ?2, ?3);",
    )
    .bind(visit_id)
    .bind(admin_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO prescription_items (prescription_id, medicine_id, qty, dosage_instruction, unit_price_snapshot)
         VALUES (?1, ?2, 5, '3x1 sesudah makan', 4000);",
    )
    .bind(rx_id)
    .bind(med_id)
    .execute(&pool)
    .await
    .unwrap();

    let invoice_id = sqlx::query(
        "INSERT INTO invoices (
            invoice_number, visit_id, subtotal, discount_amount, total_amount,
            paid_amount, change_amount, status, created_at
        ) VALUES ('INV-RET-001', ?1, 20000, 0, 20000, 0, 0, 'UNPAID', ?2);",
    )
    .bind(visit_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO invoice_items (invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total)
         VALUES (?1, 'MEDICINE', ?2, 'Amoxicillin Rahasia 500mg', 5, 4000, 20000);",
    )
    .bind(invoice_id)
    .bind(med_id)
    .execute(&pool)
    .await
    .unwrap();

    // 2. Cycle 1: Dispense FEFO (B-1: 3 -> 0, B-2: 10 -> 8)
    let disp1 = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asisten_cookie,
        format!("_csrf={asisten_csrf}"),
    )
    .await;
    assert_eq!(disp1.status(), StatusCode::SEE_OTHER);

    let b1_after_disp1: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let b2_after_disp1: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(b1_after_disp1, 0);
    assert_eq!(b2_after_disp1, 8);

    // 3. Pay invoice -> PAID
    let pay1 = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=0&payment_method=CASH&paid_amount=20000"),
    )
    .await;
    assert_eq!(pay1.status(), StatusCode::SEE_OTHER);

    // Paid detail page shows return_stock checkbox because prescription is DISPENSED
    let paid_page = get_page(&app, &format!("/billing/{visit_id}"), &admin_cookie).await;
    assert_eq!(paid_page.status(), StatusCode::OK);
    let paid_html = read_body(paid_page).await;
    assert!(
        paid_html.contains("name=\"return_stock\""),
        "paid visit with dispensed rx must show return_stock checkbox"
    );

    // 4. Void WITH return_stock=1 -> 303 ?msg=voided_returned
    let void1 = post_form(
        &app,
        &format!("/billing/{visit_id}/void"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&return_stock=1&reason=Pasien+batal+tebus+obat"),
    )
    .await;
    assert_eq!(void1.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        void1.headers().get(LOCATION).unwrap().to_str().unwrap(),
        format!("/billing/{visit_id}?msg=voided_returned")
    );

    let flash_page = get_page(
        &app,
        &format!("/billing/{visit_id}?msg=voided_returned"),
        &admin_cookie,
    )
    .await;
    assert_eq!(flash_page.status(), StatusCode::OK);
    let flash_html = read_body(flash_page).await;
    assert!(flash_html.contains(
        "Pembayaran dibatalkan dan stok obat dikembalikan ke batch asal. Pasien kembali ke antrean Farmasi."
    ));

    // Verify DB states after Cycle 1 void+return
    let inv_status: String = sqlx::query_scalar("SELECT status FROM invoices WHERE id = ?1;")
        .bind(invoice_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inv_status, "VOID");

    let visit_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(visit_status, "EXAMINED");

    let (rx_status, dispensed_by, dispensed_at): (String, Option<i64>, Option<String>) =
        sqlx::query_as(
            "SELECT status, dispensed_by, dispensed_at FROM prescriptions WHERE id = ?1;",
        )
        .bind(rx_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rx_status, "PENDING");
    assert!(dispensed_by.is_none());
    assert!(dispensed_at.is_none());

    let b1_after_void1: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let b2_after_void1: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(b1_after_void1, 3);
    assert_eq!(b2_after_void1, 10);

    let return_movements: Vec<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT batch_id, movement_type, qty_delta, reason
         FROM stock_movements
         WHERE reference_type = 'invoice_void_return' AND reference_id = ?1
         ORDER BY id ASC;",
    )
    .bind(rx_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(return_movements.len(), 2);
    assert_eq!(return_movements[0].0, b1_id);
    assert_eq!(return_movements[0].1, "ADJUSTMENT_IN");
    assert_eq!(return_movements[0].2, 3);
    assert!(return_movements[0]
        .3
        .contains("Retur obat pembatalan pembayaran (VOID): Pasien batal tebus obat"));
    assert_eq!(return_movements[1].0, b2_id);
    assert_eq!(return_movements[1].1, "ADJUSTMENT_IN");
    assert_eq!(return_movements[1].2, 2);

    // Audit log must record stock_returned=true & batches_restored=2 WITHOUT any PHI or free-text reason
    let audit_summary: String = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'INVOICE_VOID' AND entity_id = ?1 ORDER BY id DESC LIMIT 1;",
    )
    .bind(invoice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(audit_summary.contains("stock_returned=true"));
    assert!(audit_summary.contains("batches_restored=2"));
    assert!(!audit_summary.contains("Pasien Retur Rahasia"));
    assert!(!audit_summary.contains("RM-000099"));
    assert!(!audit_summary.contains("Amoxicillin"));
    assert!(!audit_summary.contains("Pasien batal tebus obat"));

    // 5. Cycle 2: Re-dispense (B-1: 0, B-2: 8) -> Re-pay -> Re-void with return_stock=1 (anti-double-return!)
    let disp2 = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asisten_cookie,
        format!("_csrf={asisten_csrf}"),
    )
    .await;
    assert_eq!(disp2.status(), StatusCode::SEE_OTHER);

    let b1_after_disp2: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let b2_after_disp2: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(b1_after_disp2, 0);
    assert_eq!(b2_after_disp2, 8);

    let pay2 = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=0&payment_method=QRIS&paid_amount=20000"),
    )
    .await;
    assert_eq!(pay2.status(), StatusCode::SEE_OTHER);

    let void2 = post_form(
        &app,
        &format!("/billing/{visit_id}/void"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&return_stock=1&reason=Retur+siklus+kedua"),
    )
    .await;
    assert_eq!(void2.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        void2.headers().get(LOCATION).unwrap().to_str().unwrap(),
        format!("/billing/{visit_id}?msg=voided_returned")
    );

    // Anti-double-return: B-1 must be EXACTLY 3 and B-2 EXACTLY 10 (NOT 6 and 12!)
    let b1_after_void2: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let b2_after_void2: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(b1_after_void2, 3, "B-1 must not be double-returned");
    assert_eq!(b2_after_void2, 10, "B-2 must not be double-returned");

    let total_return_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_movements WHERE reference_type = 'invoice_void_return' AND reference_id = ?1;",
    )
    .bind(rx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(total_return_rows, 4);

    // 6. Safety check: service-only visit (no dispensed rx) ignores return_stock=1 and reopens as DISPENSED
    let (svc_visit_id, _) = seed_dispensed_visit_with_invoice(
        &pool,
        admin_id,
        "A-098",
        "Pasien Jasa Saja",
        "RM-000098",
        "DISPENSED",
    )
    .await;
    let pay_svc = post_form(
        &app,
        &format!("/billing/{svc_visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=0&payment_method=CASH&paid_amount=65000"),
    )
    .await;
    assert_eq!(pay_svc.status(), StatusCode::SEE_OTHER);

    let svc_page = get_page(&app, &format!("/billing/{svc_visit_id}"), &admin_cookie).await;
    let svc_html = read_body(svc_page).await;
    assert!(
        !svc_html.contains("name=\"return_stock\""),
        "service-only visit must not show return_stock checkbox"
    );

    let void_svc = post_form(
        &app,
        &format!("/billing/{svc_visit_id}/void"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&return_stock=1&reason=Koreksi+jasa"),
    )
    .await;
    assert_eq!(void_svc.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        void_svc.headers().get(LOCATION).unwrap().to_str().unwrap(),
        format!("/billing/{svc_visit_id}?msg=voided")
    );
    let svc_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(svc_visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(svc_status, "DISPENSED");
}

#[tokio::test]
async fn cancel_visit_after_void_return_and_redispense_does_not_double_return_stock() {
    let (app, pool, admin_id) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (asisten_cookie, asisten_csrf) = login(&app, "asisten").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let now = now_wib();
    let today = today_wib();
    let exp_1 = apps_adm_medic::domain::today_wib_plus_days(60);
    let exp_2 = apps_adm_medic::domain::today_wib_plus_days(180);

    let patient_id = sqlx::query(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES ('RM-000110', 'Pasien Cancel Watermark', '1992-05-12', 'P', ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let med_id = sqlx::query(
        "INSERT INTO medicines (code, name, unit, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-WM-1', 'Cefadroxil 500mg', 'kapsul', 5000, 5, 1, ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let b1_id = sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'WM-B1', ?2, 2500, 3, 3, ?3);",
    )
    .bind(med_id)
    .bind(&exp_1)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let b2_id = sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'WM-B2', ?2, 2500, 10, 10, ?3);",
    )
    .bind(med_id)
    .bind(&exp_2)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let visit_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-110', ?2, 'EXAMINED', 'Infeksi', ?3, ?4, ?4);",
    )
    .bind(&today)
    .bind(patient_id)
    .bind(admin_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let rx_id = sqlx::query(
        "INSERT INTO prescriptions (visit_id, status, created_by, created_at)
         VALUES (?1, 'PENDING', ?2, ?3);",
    )
    .bind(visit_id)
    .bind(admin_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO prescription_items (prescription_id, medicine_id, qty, dosage_instruction, unit_price_snapshot)
         VALUES (?1, ?2, 5, '2x1 sesudah makan', 5000);",
    )
    .bind(rx_id)
    .bind(med_id)
    .execute(&pool)
    .await
    .unwrap();

    let invoice_id = sqlx::query(
        "INSERT INTO invoices (
            invoice_number, visit_id, subtotal, discount_amount, total_amount,
            paid_amount, change_amount, status, created_at
        ) VALUES ('INV-WM-001', ?1, 25000, 0, 25000, 0, 0, 'UNPAID', ?2);",
    )
    .bind(visit_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO invoice_items (invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total)
         VALUES (?1, 'MEDICINE', ?2, 'Cefadroxil 500mg', 5, 5000, 25000);",
    )
    .bind(invoice_id)
    .bind(med_id)
    .execute(&pool)
    .await
    .unwrap();

    // 1. Dispense -> B1=0, B2=8
    let disp1 = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asisten_cookie,
        format!("_csrf={asisten_csrf}"),
    )
    .await;
    assert_eq!(disp1.status(), StatusCode::SEE_OTHER);

    // 2. Pay -> PAID
    let pay1 = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=0&payment_method=CASH&paid_amount=25000"),
    )
    .await;
    assert_eq!(pay1.status(), StatusCode::SEE_OTHER);

    // 3. Void with return_stock=1 -> B1=3, B2=10
    let void1 = post_form(
        &app,
        &format!("/billing/{visit_id}/void"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&return_stock=1&reason=Koreksi+penyerahan"),
    )
    .await;
    assert_eq!(void1.status(), StatusCode::SEE_OTHER);

    // 4. Re-dispense -> B1=0, B2=8
    let disp2 = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asisten_cookie,
        format!("_csrf={asisten_csrf}"),
    )
    .await;
    assert_eq!(disp2.status(), StatusCode::SEE_OTHER);

    // 5. Cancel Visit -> must restore ONLY Cycle 2 (B1=3, B2=10; NOT 6 and 12!)
    let cancel_resp = post_form(
        &app,
        &format!("/visits/{visit_id}/cancel"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&reason=Pasien+membatalkan+kunjungan"),
    )
    .await;
    assert_eq!(cancel_resp.status(), StatusCode::SEE_OTHER);

    let b1_final: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let b2_final: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(b1_final, 3, "B-1 must return to exact initial qty 3");
    assert_eq!(b2_final, 10, "B-2 must return to exact initial qty 10");

    let visit_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let rx_status: String = sqlx::query_scalar("SELECT status FROM prescriptions WHERE id = ?1;")
        .bind(rx_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(visit_status, "CANCELLED");
    assert_eq!(rx_status, "CANCELLED");
}

#[tokio::test]
async fn emr_revision_after_void_with_return_stock_reopens_invoice_and_completes_redispense_and_repay(
) {
    let (app, pool, admin_id) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;
    let (asisten_cookie, asisten_csrf) = login(&app, "asisten").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;

    let now = now_wib();
    let today = today_wib();
    let exp_future = apps_adm_medic::domain::today_wib_plus_days(180);

    let patient_id = sqlx::query(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES ('RM-000111', 'Pasien Revisi Pasca Void', '1990-08-20', 'L', ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let tariff_consult_id = sqlx::query(
        "INSERT INTO service_tariffs (code, name, price, is_active) VALUES ('TRF-RV-1', 'Konsultasi Dokter', 50000, 1);",
    )
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let tariff_action_id = sqlx::query(
        "INSERT INTO service_tariffs (code, name, price, is_active) VALUES ('TRF-RV-2', 'Nebulizer', 30000, 1);",
    )
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let med_id = sqlx::query(
        "INSERT INTO medicines (code, name, unit, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-RV-1', 'Paracetamol 500mg', 'tablet', 4000, 5, 1, ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let batch_id = sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'RV-B1', ?2, 2000, 20, 20, ?3);",
    )
    .bind(med_id)
    .bind(&exp_future)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let visit_id = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-111', ?2, 'VITALS_DONE', 'Demam dan sesak', ?3, ?4, ?4);",
    )
    .bind(&today)
    .bind(patient_id)
    .bind(admin_id)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    // 1. Initial EMR + Rx (Consult 50_000 + 5x4_000 = 70_000)
    let emr1 = post_form(
        &app,
        &format!("/emr/{visit_id}"),
        &doc_cookie,
        format!(
            "_csrf={doc_csrf}&subjective=Demam&objective=Stabil&assessment=ISPA&plan=Obat&service_tariff_id={tariff_consult_id}&medicine_id={med_id}&rx_qty=5&rx_dosage=3x1"
        ),
    )
    .await;
    assert_eq!(emr1.status(), StatusCode::SEE_OTHER);

    // 2. Dispense -> batch 20 -> 15
    let disp1 = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asisten_cookie,
        format!("_csrf={asisten_csrf}"),
    )
    .await;
    assert_eq!(disp1.status(), StatusCode::SEE_OTHER);

    // 3. Pay with discount 5_000 -> total 65_000, PAID
    let pay1 = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=5000&payment_method=CASH&paid_amount=65000"),
    )
    .await;
    assert_eq!(pay1.status(), StatusCode::SEE_OTHER);

    // 4. Void with return_stock=1 -> invoice=VOID, visit=EXAMINED, batch=20
    let void1 = post_form(
        &app,
        &format!("/billing/{visit_id}/void"),
        &admin_cookie,
        format!("_csrf={admin_csrf}&return_stock=1&reason=Revisi+tindakan+dan+resep"),
    )
    .await;
    assert_eq!(void1.status(), StatusCode::SEE_OTHER);

    // 5. Doctor revises EMR + Rx (Consult 50_000 + Nebulizer 30_000 + 3x4_000 = 92_000)
    let emr2 = post_form(
        &app,
        &format!("/emr/{visit_id}"),
        &doc_cookie,
        format!(
            "_csrf={doc_csrf}&subjective=Demam+dan+sesak&objective=Wheezing&assessment=ISPA+ringan&plan=Nebulizer+dan+obat&service_tariff_id={tariff_consult_id}&service_tariff_id={tariff_action_id}&medicine_id={med_id}&rx_qty=3&rx_dosage=3x1"
        ),
    )
    .await;
    assert_eq!(emr2.status(), StatusCode::SEE_OTHER);

    let (inv_status, inv_subtotal, inv_discount, inv_total): (String, i64, i64, i64) =
        sqlx::query_as(
            "SELECT status, subtotal, discount_amount, total_amount FROM invoices WHERE visit_id = ?1;",
        )
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inv_status, "UNPAID");
    assert_eq!(inv_subtotal, 92_000);
    assert_eq!(inv_discount, 0);
    assert_eq!(inv_total, 92_000);

    let max_rev: i64 =
        sqlx::query_scalar("SELECT MAX(revision_no) FROM medical_records WHERE visit_id = ?1;")
            .bind(visit_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(max_rev, 2);

    // 6. Re-dispense revised qty (3) -> batch 20 -> 17
    let disp2 = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asisten_cookie,
        format!("_csrf={asisten_csrf}"),
    )
    .await;
    assert_eq!(disp2.status(), StatusCode::SEE_OTHER);

    let batch_after_disp2: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(batch_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(batch_after_disp2, 17);

    // 7. Re-pay -> 303 SEE_OTHER, final invoice PAID with exact total 92_000 & change 8_000
    let pay2 = post_form(
        &app,
        &format!("/billing/{visit_id}/pay"),
        &resep_cookie,
        format!("_csrf={resep_csrf}&discount_amount=0&payment_method=CASH&paid_amount=100000"),
    )
    .await;
    assert_eq!(pay2.status(), StatusCode::SEE_OTHER);

    let (final_inv_status, final_total, final_change): (String, i64, i64) = sqlx::query_as(
        "SELECT status, total_amount, change_amount FROM invoices WHERE visit_id = ?1;",
    )
    .bind(visit_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(final_inv_status, "PAID");
    assert_eq!(final_total, 92_000);
    assert_eq!(final_change, 8_000);

    let final_visit_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(final_visit_status, "PAID");
}
