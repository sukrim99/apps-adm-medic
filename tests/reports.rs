use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{now_wib, today_wib_plus_days, Role};
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::modules::reports_backup::export::csv_safe_cell;
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, SET_COOKIE};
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
            clinic_name: "Klinik Laporan Uji",
            doctor_name: "dr. Laporan",
            doctor_sip: "SIP-LAP-001",
            address: "Jl. Kenanga No. 5",
            phone: "08120000001",
            thermal_width_mm: 80,
            admin_username: "admin",
            admin_full_name: "Admin Utama",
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

async fn login(app: &axum::Router, username: &str) -> String {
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
    resp.headers()
        .get(SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

async fn get_bytes(
    app: &axum::Router,
    uri: &str,
    cookie: &str,
) -> (axum::http::HeaderMap, StatusCode, Vec<u8>) {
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
    let headers = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (headers, status, bytes)
}

async fn seed_report_data(pool: &SqlitePool, actor_id: i64) {
    let now = now_wib();
    let expired_date = today_wib_plus_days(-10);
    let soon_date = today_wib_plus_days(20);
    let safe_date = today_wib_plus_days(180);

    // Patients (one with formula-trigger prefix to test CSV injection mitigation end-to-end)
    let p1: i64 = sqlx::query_scalar(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES ('RM-0001', 'Budi Santoso', '1990-01-10', 'L', ?1, ?1) RETURNING id;",
    )
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    let p2: i64 = sqlx::query_scalar(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES ('RM-0002', '=SUM(1+1) Ani', '1992-05-20', 'P', ?1, ?1) RETURNING id;",
    )
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    let p3: i64 = sqlx::query_scalar(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, created_at, updated_at)
         VALUES ('RM-0003', 'Candra Wijaya', '1988-08-08', 'L', ?1, ?1) RETURNING id;",
    )
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    // Visits: 3 inside Jan 2026 range (2 PAID, 1 CANCELLED) + 1 PAID outside range (Feb 2026)
    let v1: i64 = sqlx::query_scalar(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES ('2026-01-10', 'A-001', ?1, 'PAID', ?2, ?3, ?3) RETURNING id;",
    )
    .bind(p1)
    .bind(actor_id)
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    let v2: i64 = sqlx::query_scalar(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES ('2026-01-15', 'A-001', ?1, 'PAID', ?2, ?3, ?3) RETURNING id;",
    )
    .bind(p2)
    .bind(actor_id)
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    let v3: i64 = sqlx::query_scalar(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES ('2026-01-20', 'A-001', ?1, 'PAID', ?2, ?3, ?3) RETURNING id;",
    )
    .bind(p3)
    .bind(actor_id)
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES ('2026-01-22', 'A-002', ?1, 'CANCELLED', ?2, ?3, ?3);",
    )
    .bind(p1)
    .bind(actor_id)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap();

    let v_out: i64 = sqlx::query_scalar(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES ('2026-02-05', 'A-001', ?1, 'PAID', ?2, ?3, ?3) RETURNING id;",
    )
    .bind(p1)
    .bind(actor_id)
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    // Paid invoices inside range: CASH 55.000 (after 5.000 discount), QRIS 40.000, TRANSFER 80.000
    let inv1: i64 = sqlx::query_scalar(
        "INSERT INTO invoices (invoice_number, visit_id, subtotal, discount_amount, total_amount, paid_amount, change_amount, payment_method, status, cashier_id, paid_at, created_at)
         VALUES ('INV-20260110-001', ?1, 60000, 5000, 55000, 60000, 5000, 'CASH', 'PAID', ?2, '2026-01-10T09:15:00+07:00', ?3) RETURNING id;",
    )
    .bind(v1)
    .bind(actor_id)
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO invoice_items (invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total)
         VALUES (?1, 'SERVICE', 1, 'Konsultasi Dokter', 1, 50000, 50000),
                (?1, 'MEDICINE', 1, 'Paracetamol', 2, 5000, 10000);",
    )
    .bind(inv1)
    .execute(pool)
    .await
    .unwrap();

    let inv2: i64 = sqlx::query_scalar(
        "INSERT INTO invoices (invoice_number, visit_id, subtotal, discount_amount, total_amount, paid_amount, change_amount, payment_method, status, cashier_id, paid_at, created_at)
         VALUES ('INV-20260115-001', ?1, 40000, 0, 40000, 40000, 0, 'QRIS', 'PAID', ?2, '2026-01-15T10:30:00+07:00', ?3) RETURNING id;",
    )
    .bind(v2)
    .bind(actor_id)
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO invoice_items (invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total)
         VALUES (?1, 'SERVICE', 1, 'Konsultasi Dokter', 1, 25000, 25000),
                (?1, 'MEDICINE', 2, 'Amoxicillin', 1, 15000, 15000);",
    )
    .bind(inv2)
    .execute(pool)
    .await
    .unwrap();

    let inv3: i64 = sqlx::query_scalar(
        "INSERT INTO invoices (invoice_number, visit_id, subtotal, discount_amount, total_amount, paid_amount, change_amount, payment_method, status, cashier_id, paid_at, created_at)
         VALUES ('INV-20260120-001', ?1, 80000, 0, 80000, 80000, 0, 'TRANSFER', 'PAID', ?2, '2026-01-20T14:00:00+07:00', ?3) RETURNING id;",
    )
    .bind(v3)
    .bind(actor_id)
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO invoice_items (invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total)
         VALUES (?1, 'SERVICE', 2, 'Tindakan Ringan', 1, 80000, 80000);",
    )
    .bind(inv3)
    .execute(pool)
    .await
    .unwrap();

    // Paid invoice outside range (should NOT appear in Jan 2026 report)
    sqlx::query(
        "INSERT INTO invoices (invoice_number, visit_id, subtotal, discount_amount, total_amount, paid_amount, change_amount, payment_method, status, cashier_id, paid_at, created_at)
         VALUES ('INV-20260205-001', ?1, 999000, 0, 999000, 999000, 0, 'CASH', 'PAID', ?2, '2026-02-05T11:00:00+07:00', ?3);",
    )
    .bind(v_out)
    .bind(actor_id)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap();

    // Medicines & batches for stock report
    let m_low: i64 = sqlx::query_scalar(
        "INSERT INTO medicines (code, name, unit, category, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-001', 'Paracetamol 500mg', 'Strip', 'Analgesik', 5000, 10, 1, ?1, ?1) RETURNING id;",
    )
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    let m_safe: i64 = sqlx::query_scalar(
        "INSERT INTO medicines (code, name, unit, category, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-002', 'Vitamin C', 'Botol', 'Suplemen', 15000, 5, 1, ?1, ?1) RETURNING id;",
    )
    .bind(&now)
    .fetch_one(pool)
    .await
    .unwrap();

    // Expired batch (excluded from active stock) + soon-expiring active batch of qty 4 (<= min_stock 10)
    sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'B-EXP-01', ?2, 3000, 20, 8, ?4),
                (?1, 'B-SOON-01', ?3, 3000, 10, 4, ?4);",
    )
    .bind(m_low)
    .bind(&expired_date)
    .bind(&soon_date)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap();

    // Safe medicine with plenty of non-expiring stock
    sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, 'B-SAFE-01', ?2, 10000, 50, 50, ?3);",
    )
    .bind(m_safe)
    .bind(&safe_date)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap();
}

#[test]
fn csv_safe_cell_helper_neutralizes_dangerous_prefixes() {
    assert_eq!(csv_safe_cell("=1+1"), "'=1+1");
    assert_eq!(csv_safe_cell("+cmd"), "'+cmd");
    assert_eq!(csv_safe_cell("-cmd"), "'-cmd");
    assert_eq!(csv_safe_cell("@SUM(A1)"), "'@SUM(A1)");
    assert_eq!(csv_safe_cell("\tfoo"), "'\tfoo");
    assert_eq!(csv_safe_cell("\rfoo"), "'\rfoo");
    assert_eq!(csv_safe_cell("Aman"), "Aman");
}

#[tokio::test]
async fn reports_page_filters_dates_and_shows_breakdowns_for_admin() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;
    let cookie = login(&app, "admin").await;

    let (_headers, status, body) =
        get_bytes(&app, "/reports?start=2026-01-01&end=2026-01-31", &cookie).await;
    assert_eq!(status, StatusCode::OK);
    let html = String::from_utf8(body).unwrap();

    // Visit rows & out-of-range exclusion (Indonesian short dates on HTML)
    assert!(html.contains("10 Jan 2026"));
    assert!(html.contains("Budi Santoso"));
    assert!(html.contains("Candra Wijaya"));
    assert!(html.contains("Dibatalkan"));
    assert!(html.contains("INV-20260110-001"));
    assert!(!html.contains("INV-20260205-001"));

    // Revenue totals: total 175.000, cash 55.000, qris 40.000, transfer 80.000
    assert!(html.contains("Rp 175.000"));
    assert!(html.contains("Rp 55.000"));
    assert!(html.contains("Rp 40.000"));
    assert!(html.contains("Rp 80.000"));

    // Service vs medicine: service 155.000 (50k + 25k + 80k), medicine 25.000 (10k + 15k)
    assert!(html.contains("Rp 155.000"));
    assert!(html.contains("Rp 25.000"));

    // Stock alerts: Paracetamol low stock & both expired/expiring batches; Vitamin C not low stock
    assert!(html.contains("Paracetamol 500mg"));
    assert!(html.contains("B-EXP-01"));
    assert!(html.contains("B-SOON-01"));
    assert!(html.contains(&apps_adm_medic::domain::format_date_short_id(
        &today_wib_plus_days(-10)
    )));
    assert!(html.contains(&apps_adm_medic::domain::format_date_short_id(
        &today_wib_plus_days(20)
    )));
    assert!(html.contains("Kedaluwarsa"));
    assert!(html.contains("Segera Kedaluwarsa"));
    assert!(!html.contains("B-SAFE-01"));
}

#[tokio::test]
async fn reports_page_respects_role_visibility() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;

    // Receptionist: visits & revenue yes, stock no
    let resep_cookie = login(&app, "resep").await;
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &resep_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let resep_html = String::from_utf8(body).unwrap();
    assert!(resep_html.contains("Laporan Kunjungan Pasien"));
    assert!(resep_html.contains("Detail Transaksi"));
    assert!(!resep_html.contains("Laporan Stok Obat"));
    assert!(!resep_html.contains("B-EXP-01"));

    // Assistant: full reports access matching Doctor (visits, revenue, stock, daily recap)
    let asisten_cookie = login(&app, "asisten").await;
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &asisten_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let asisten_html = String::from_utf8(body).unwrap();
    assert!(asisten_html.contains("Laporan Stok Obat"));
    assert!(asisten_html.contains("Paracetamol 500mg"));
    assert!(asisten_html.contains("Laporan Kunjungan Pasien"));
    assert!(asisten_html.contains("Detail Transaksi"));
    assert!(asisten_html.contains("Rp 175.000"));
}

#[tokio::test]
async fn export_xlsx_returns_valid_zip_headers_and_filename() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;
    let dokter_cookie = login(&app, "dokter").await;

    for (report_type, query_key) in [
        ("visits", "report_type"),
        ("revenue", "type"),
        ("stock", "report_type"),
    ] {
        let uri = format!(
            "/reports/export?{query_key}={report_type}&format=xlsx&start=2026-01-01&end=2026-01-31"
        );
        let (headers, status, bytes) = get_bytes(&app, &uri, &dokter_cookie).await;
        assert_eq!(status, StatusCode::OK, "export {report_type} xlsx");
        assert_eq!(
            headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
        );
        let expected_disp =
            format!("attachment; filename=\"laporan-{report_type}-2026-01-01-2026-01-31.xlsx\"");
        assert_eq!(
            headers
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok()),
            Some(expected_disp.as_str())
        );
        assert!(
            bytes.starts_with(b"PK\x03\x04"),
            "xlsx bytes should start with ZIP magic for {report_type}"
        );
    }
}

#[tokio::test]
async fn export_csv_contains_expected_headers_values_and_neutralizes_formulas() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;
    let admin_cookie = login(&app, "admin").await;

    // Visits CSV: formula-injection patient name is prefixed with single quote
    let (headers, status, bytes) = get_bytes(
        &app,
        "/reports/export?report_type=visits&format=csv&start=2026-01-01&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("text/csv; charset=utf-8")
    );
    assert_eq!(
        headers
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok()),
        Some("attachment; filename=\"laporan-visits-2026-01-01-2026-01-31.csv\"")
    );
    let visits_csv = String::from_utf8(bytes).unwrap();
    assert!(visits_csv.starts_with("Tanggal,No. Antrean,No. RM,Nama Pasien,Status"));
    assert!(visits_csv.contains("2026-01-10,A-001,RM-0001,Budi Santoso"));
    assert!(visits_csv.contains("Budi Santoso"));
    assert!(visits_csv.contains("'=SUM(1+1) Ani"));
    assert!(!visits_csv.contains(",=SUM(1+1) Ani"));

    // Revenue CSV
    let (_h, status, bytes) = get_bytes(
        &app,
        "/reports/export?type=revenue&format=csv&start=2026-01-01&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let revenue_csv = String::from_utf8(bytes).unwrap();
    assert!(revenue_csv
        .starts_with("Tanggal Bayar,No. Struk,Metode,Subtotal (Rp),Diskon (Rp),Total (Rp)"));
    assert!(revenue_csv.contains("INV-20260110-001,Tunai,60000,5000,55000"));
    assert!(revenue_csv.contains("INV-20260115-001,QRIS,40000,0,40000"));
    assert!(revenue_csv.contains("INV-20260120-001,Transfer,80000,0,80000"));
    assert!(!revenue_csv.contains("INV-20260205-001"));

    // Audit log recorded without PHI
    let audit_summaries: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'REPORT_EXPORT' ORDER BY id ASC;",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audit_summaries.len(), 2);
    for s in audit_summaries {
        assert!(!s.contains("Budi"));
        assert!(!s.contains("Ani"));
    }
}

#[tokio::test]
async fn export_rbac_and_invalid_dates_are_enforced() {
    let (app, _pool, _admin_id) = setup().await;

    // Unauthenticated
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/reports")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    let asisten_cookie = login(&app, "asisten").await;
    let resep_cookie = login(&app, "resep").await;
    let admin_cookie = login(&app, "admin").await;

    // Assistant allowed on revenue, visits, and stock exports (matches Doctor authority)
    let (_h, status, _b) = get_bytes(
        &app,
        "/reports/export?report_type=revenue&format=csv&start=2026-01-01&end=2026-01-31",
        &asisten_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_h, status, _b) = get_bytes(
        &app,
        "/reports/export?report_type=visits&format=xlsx&start=2026-01-01&end=2026-01-31",
        &asisten_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Assistant allowed on stock export
    let (_h, status, _b) = get_bytes(
        &app,
        "/reports/export?report_type=stock&format=csv&start=2026-01-01&end=2026-01-31",
        &asisten_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Receptionist forbidden on stock export
    let (_h, status, _b) = get_bytes(
        &app,
        "/reports/export?report_type=stock&format=csv&start=2026-01-01&end=2026-01-31",
        &resep_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Invalid date ranges -> 400
    let (_h, status, _b) = get_bytes(
        &app,
        "/reports?start=2026-02-01&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_h, status, _b) = get_bytes(
        &app,
        "/reports?start=bukan-tanggal&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_h, status, _b) = get_bytes(
        &app,
        "/reports/export?report_type=visits&format=csv&start=2026-03-01&end=2026-01-01",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Invalid report_type / format -> 400
    let (_h, status, _b) = get_bytes(
        &app,
        "/reports/export?report_type=unknown&format=csv",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_h, status, _b) = get_bytes(
        &app,
        "/reports/export?report_type=visits&format=pdf",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reports_page_shows_discount_reconciliation_only_when_discount_positive() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;
    let admin_cookie = login(&app, "admin").await;

    // Jan 2026 has INV-20260110-001 with discount_amount = 5000
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let jan_html = String::from_utf8(body).unwrap();
    assert!(jan_html.contains("Potongan Diskon"));
    assert!(jan_html.contains("-Rp 5.000"));

    // Feb 2026 has INV-20260205-001 with discount_amount = 0
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-02-01&end=2026-02-28",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let feb_html = String::from_utf8(body).unwrap();
    assert!(!feb_html.contains("Potongan Diskon"));
}

#[tokio::test]
async fn reports_page_shows_cancelled_visit_counts_and_daily_recap_note() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;
    let admin_cookie = login(&app, "admin").await;

    // Jan 2026 has 3 PAID visits and 1 CANCELLED visit
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let html = String::from_utf8(body).unwrap();
    assert!(html.contains("3 selesai"));
    assert!(html.contains("1 batal"));
    assert!(html.contains("(tidak termasuk batal)"));
}

#[tokio::test]
async fn reports_page_shows_role_specific_primary_export_labels() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;

    let admin_cookie = login(&app, "admin").await;
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let admin_html = String::from_utf8(body).unwrap();
    assert!(admin_html.contains("Ekspor Pendapatan"));

    let resep_cookie = login(&app, "resep").await;
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &resep_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let resep_html = String::from_utf8(body).unwrap();
    assert!(resep_html.contains("Ekspor Pendapatan"));

    let asisten_cookie = login(&app, "asisten").await;
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &asisten_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let asisten_html = String::from_utf8(body).unwrap();
    assert!(asisten_html.contains("Ekspor Pendapatan"));
}

#[tokio::test]
async fn reports_page_shows_detail_transaksi_controls_and_modal_endpoint() {
    let (app, pool, admin_id) = setup().await;
    seed_report_data(&pool, admin_id).await;

    let inv1_id: i64 =
        sqlx::query_scalar("SELECT id FROM invoices WHERE invoice_number = 'INV-20260110-001';")
            .fetch_one(&pool)
            .await
            .unwrap();

    // Seed an UNPAID invoice to verify /reports/transactions/{id} only exposes PAID invoices
    let now = now_wib();
    let p1_id: i64 = sqlx::query_scalar("SELECT id FROM patients WHERE rm_number = 'RM-0001';")
        .fetch_one(&pool)
        .await
        .unwrap();
    let unpaid_visit_id: i64 = sqlx::query_scalar(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES ('2026-01-25', 'A-099', ?1, 'DISPENSED', ?2, ?3, ?3) RETURNING id;",
    )
    .bind(p1_id)
    .bind(admin_id)
    .bind(&now)
    .fetch_one(&pool)
    .await
    .unwrap();
    let unpaid_inv_id: i64 = sqlx::query_scalar(
        "INSERT INTO invoices (invoice_number, visit_id, subtotal, discount_amount, total_amount, paid_amount, change_amount, status, created_at)
         VALUES ('INV-20260125-099', ?1, 30000, 0, 30000, 0, 0, 'UNPAID', ?2) RETURNING id;",
    )
    .bind(unpaid_visit_id)
    .bind(&now)
    .fetch_one(&pool)
    .await
    .unwrap();

    let admin_cookie = login(&app, "admin").await;
    let doctor_cookie = login(&app, "dokter").await;
    let assistant_cookie = login(&app, "asisten").await;
    let resep_cookie = login(&app, "resep").await;

    // Reports index shows Detail Transaksi table, search, Excel export button, patient info & modal trigger
    let (_h, status, body) = get_bytes(
        &app,
        "/reports?start=2026-01-01&end=2026-01-31",
        &admin_cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let html = String::from_utf8(body).unwrap();
    assert!(html.contains("Detail Transaksi"));
    assert!(html.contains("id=\"tx-search\""));
    assert!(html.contains("id=\"export-tx-excel-btn\""));
    assert!(html.contains("Budi Santoso"));
    assert!(html.contains("RM-0001"));
    assert!(html.contains(&format!("/reports/transactions/{inv1_id}")));

    // Unauthenticated request to transaction modal returns 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/reports/transactions/{inv1_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Roles with can_view_revenue_report() get 200 OK with service & medicine items + patient info
    for (label, cookie) in [
        ("admin", &admin_cookie),
        ("dokter", &doctor_cookie),
        ("asisten", &assistant_cookie),
        ("resep", &resep_cookie),
    ] {
        let (_h, st, bytes) =
            get_bytes(&app, &format!("/reports/transactions/{inv1_id}"), cookie).await;
        assert_eq!(st, StatusCode::OK, "expected 200 OK for {label}");
        let modal_html = String::from_utf8(bytes).unwrap();
        assert!(modal_html.contains("INV-20260110-001"));
        assert!(modal_html.contains("Budi Santoso"));
        assert!(modal_html.contains("RM-0001"));
        assert!(modal_html.contains("Konsultasi Dokter"));
        assert!(modal_html.contains("Paracetamol"));
        assert!(modal_html.contains("Rp 55.000"));
        assert!(modal_html.contains("Cetak Struk"));
    }

    // UNPAID or non-existent invoice returns 404 Not Found
    let (_h, unpaid_st, _) = get_bytes(
        &app,
        &format!("/reports/transactions/{unpaid_inv_id}"),
        &admin_cookie,
    )
    .await;
    assert_eq!(unpaid_st, StatusCode::NOT_FOUND);

    let (_h, missing_st, _) = get_bytes(&app, "/reports/transactions/999999", &admin_cookie).await;
    assert_eq!(missing_st, StatusCode::NOT_FOUND);
}
