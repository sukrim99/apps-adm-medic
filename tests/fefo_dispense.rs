use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{now_wib, today_wib, today_wib_plus_days, Role, UserId, VisitId};
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::modules::pharmacy_stock::dispense::{
    count_pending_prescriptions, restore_dispensed_stock_on_cancel,
};
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::SqlitePool;
use tower::ServiceExt;

struct TestUsers {
    admin_id: i64,
    doctor_id: i64,
}

async fn setup() -> (axum::Router, SqlitePool, TestUsers) {
    let pool = init_memory_pool().await.expect("init memory pool");
    let app = build_router(AppState::new(pool.clone(), AppConfig::default()));

    let hash = password::hash_password("Rahasia123").expect("hash");
    let admin_id = auth_repo::create_initial_setup(
        &pool,
        auth_repo::SetupData {
            clinic_name: "Klinik Uji FEFO",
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

    let doctor_id =
        auth_repo::create_user(&pool, "dokter", "Dokter Uji", Role::Doctor, &hash, admin_id)
            .await
            .expect("create doctor");

    (
        app,
        pool,
        TestUsers {
            admin_id: admin_id.0,
            doctor_id: doctor_id.0,
        },
    )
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

async fn seed_patient_and_visit(
    pool: &SqlitePool,
    rm_number: &str,
    queue_number: &str,
    allergies: &str,
    doctor_id: i64,
    created_by: i64,
) -> i64 {
    let now = now_wib();
    let today = today_wib();
    let patient_id = sqlx::query(
        "INSERT INTO patients (rm_number, full_name, birth_date, gender, allergies, created_at, updated_at)
         VALUES (?1, 'Budi Uji', '1990-01-01', 'L', ?2, ?3, ?3);",
    )
    .bind(rm_number)
    .bind(allergies)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, doctor_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'EXAMINED', 'Demam', ?5, ?6, ?6);",
    )
    .bind(&today)
    .bind(queue_number)
    .bind(patient_id)
    .bind(doctor_id)
    .bind(created_by)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid()
}

async fn seed_medicine(pool: &SqlitePool, code: &str, name: &str, unit: &str, price: i64) -> i64 {
    let now = now_wib();
    sqlx::query(
        "INSERT INTO medicines (code, name, unit, category, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'Umum', ?4, 5, 1, ?5, ?5);",
    )
    .bind(code)
    .bind(name)
    .bind(unit)
    .bind(price)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid()
}

async fn seed_batch(
    pool: &SqlitePool,
    medicine_id: i64,
    batch_number: &str,
    expiry_date: &str,
    qty: i64,
) -> i64 {
    let now = now_wib();
    sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, ?2, ?3, 1000, ?4, ?4, ?5);",
    )
    .bind(medicine_id)
    .bind(batch_number)
    .bind(expiry_date)
    .bind(qty)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid()
}

async fn seed_prescription(pool: &SqlitePool, visit_id: i64, created_by: i64) -> i64 {
    let now = now_wib();
    sqlx::query(
        "INSERT INTO prescriptions (visit_id, status, created_by, created_at)
         VALUES (?1, 'PENDING', ?2, ?3);",
    )
    .bind(visit_id)
    .bind(created_by)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid()
}

async fn seed_prescription_item(
    pool: &SqlitePool,
    prescription_id: i64,
    medicine_id: i64,
    qty: i64,
    dosage: &str,
    unit_price: i64,
) {
    sqlx::query(
        "INSERT INTO prescription_items (prescription_id, medicine_id, qty, dosage_instruction, unit_price_snapshot)
         VALUES (?1, ?2, ?3, ?4, ?5);",
    )
    .bind(prescription_id)
    .bind(medicine_id)
    .bind(qty)
    .bind(dosage)
    .bind(unit_price)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn fefo_dispense_skips_expired_splits_batches_and_restores_on_cancel() {
    let (app, pool, users) = setup().await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;

    let visit_id = seed_patient_and_visit(
        &pool,
        "RM-001",
        "A-001",
        "Penisilin",
        users.doctor_id,
        users.admin_id,
    )
    .await;
    let med_id = seed_medicine(&pool, "OB-001", "Paracetamol 500mg", "tablet", 5000).await;

    let expired_ed = today_wib_plus_days(-1);
    let early_ed = today_wib_plus_days(15);
    let late_ed = today_wib_plus_days(90);

    let b_exp = seed_batch(&pool, med_id, "B-EXP", &expired_ed, 10).await;
    let b_early = seed_batch(&pool, med_id, "B-01", &early_ed, 5).await;
    let b_late = seed_batch(&pool, med_id, "B-02", &late_ed, 10).await;

    let rx_id = seed_prescription(&pool, visit_id, users.doctor_id).await;
    seed_prescription_item(&pool, rx_id, med_id, 8, "3x1 sesudah makan", 5000).await;

    assert_eq!(count_pending_prescriptions(&pool).await.unwrap(), 1);

    // List & detail views render properly with planned FEFO split
    let (list_st, list_html) = get_text(&app, "/pharmacy/dispense", &asst_cookie).await;
    assert_eq!(list_st, StatusCode::OK);
    assert!(list_html.contains("A-001"));

    let (detail_st, detail_html) = get_text(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asst_cookie,
    )
    .await;
    assert_eq!(detail_st, StatusCode::OK);
    assert!(detail_html.contains("B-01 (-5), B-02 (-3)"));
    assert!(!detail_html.contains("B-EXP"));

    // Dispense executes FEFO atomically
    let resp = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asst_cookie,
        format!("_csrf={asst_csrf}"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/pharmacy/dispense?msg=dispensed"
    );

    let rem_exp: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b_exp)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem_early: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b_early)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem_late: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b_late)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_exp, 10, "expired batch must never be deducted");
    assert_eq!(rem_early, 0, "earliest active batch must be emptied first");
    assert_eq!(
        rem_late, 7,
        "remainder must be taken from next active batch"
    );

    let movements: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT batch_id, qty_delta FROM stock_movements
         WHERE movement_type = 'DISPENSE_OUT' AND reference_type = 'prescription' AND reference_id = ?1
         ORDER BY id ASC;",
    )
    .bind(rx_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(movements, vec![(b_early, -5), (b_late, -3)]);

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
    assert_eq!(visit_status, "DISPENSED");
    assert_eq!(rx_status, "DISPENSED");
    assert_eq!(count_pending_prescriptions(&pool).await.unwrap(), 0);

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'STOCK_DISPENSE' AND entity_type = 'visit' AND entity_id = ?1;",
    )
    .bind(visit_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 1);

    // Restore dispensed stock on cancel inside a transaction
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    restore_dispensed_stock_on_cancel(
        &mut tx,
        VisitId(visit_id),
        "Pasien batal ambil obat",
        UserId(users.admin_id),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let rem_early_after: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b_early)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem_late_after: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b_late)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_early_after, 5);
    assert_eq!(rem_late_after, 10);

    let rx_status_after: String =
        sqlx::query_scalar("SELECT status FROM prescriptions WHERE id = ?1;")
            .bind(rx_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rx_status_after, "CANCELLED");

    let adj_movements: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT batch_id, qty_delta FROM stock_movements
         WHERE movement_type = 'ADJUSTMENT_IN' AND reference_type = 'prescription' AND reference_id = ?1
         ORDER BY id ASC;",
    )
    .bind(rx_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(adj_movements, vec![(b_early, 5), (b_late, 3)]);

    // Calling restore a second time must be idempotent (no double-restore)
    let mut tx2 = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    restore_dispensed_stock_on_cancel(
        &mut tx2,
        VisitId(visit_id),
        "Duplikat batal",
        UserId(users.admin_id),
    )
    .await
    .unwrap();
    tx2.commit().await.unwrap();

    let rem_early_final: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(b_early)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_early_final, 5);
}

#[tokio::test]
async fn fefo_dispense_rolls_back_atomically_when_second_item_short() {
    let (app, pool, users) = setup().await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;

    let visit_id = seed_patient_and_visit(
        &pool,
        "RM-002",
        "A-002",
        "",
        users.doctor_id,
        users.admin_id,
    )
    .await;
    let med1_id = seed_medicine(&pool, "OB-101", "Obat Pertama", "tablet", 2000).await;
    let med2_id = seed_medicine(&pool, "OB-102", "Obat Kedua", "kapsul", 3000).await;

    let future_ed = today_wib_plus_days(120);
    let b1 = seed_batch(&pool, med1_id, "B-M1", &future_ed, 20).await;
    let b2 = seed_batch(&pool, med2_id, "B-M2", &future_ed, 2).await;

    let rx_id = seed_prescription(&pool, visit_id, users.doctor_id).await;
    seed_prescription_item(&pool, rx_id, med1_id, 5, "3x1", 2000).await;
    seed_prescription_item(&pool, rx_id, med2_id, 6, "2x1", 3000).await;

    let (detail_st, detail_html) = get_text(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asst_cookie,
    )
    .await;
    assert_eq!(detail_st, StatusCode::OK);
    assert!(detail_html.contains("Stok aktif kurang"));

    let resp = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asst_cookie,
        format!("_csrf={asst_csrf}"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    let rem1: i64 = sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
        .bind(b1)
        .fetch_one(&pool)
        .await
        .unwrap();
    let rem2: i64 = sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
        .bind(b2)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        rem1, 20,
        "first medicine batch must remain untouched after rollback"
    );
    assert_eq!(rem2, 2);

    let dispense_movements: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_movements WHERE movement_type = 'DISPENSE_OUT';",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(dispense_movements, 0);

    let visit_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(visit_status, "EXAMINED");
}

#[tokio::test]
async fn fefo_dispense_enforces_rbac_and_csrf() {
    let (app, pool, users) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (asst_cookie, _) = login(&app, "asisten").await;

    let visit_id = seed_patient_and_visit(
        &pool,
        "RM-003",
        "A-003",
        "",
        users.doctor_id,
        users.admin_id,
    )
    .await;
    let med_id = seed_medicine(&pool, "OB-201", "Obat Uji", "tablet", 1000).await;
    let future_ed = today_wib_plus_days(60);
    seed_batch(&pool, med_id, "B-U1", &future_ed, 10).await;
    let rx_id = seed_prescription(&pool, visit_id, users.doctor_id).await;
    seed_prescription_item(&pool, rx_id, med_id, 2, "1x1", 1000).await;

    // Receptionist denied on all dispense routes
    let (list_st, _) = get_text(&app, "/pharmacy/dispense", &resep_cookie).await;
    assert_eq!(list_st, StatusCode::FORBIDDEN);

    let (detail_st, _) = get_text(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &resep_cookie,
    )
    .await;
    assert_eq!(detail_st, StatusCode::FORBIDDEN);

    let post_resep = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &resep_cookie,
        format!("_csrf={resep_csrf}"),
    )
    .await;
    assert_eq!(post_resep.status(), StatusCode::FORBIDDEN);

    // Authorized role without CSRF token is rejected with 403
    let missing_csrf = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asst_cookie,
        String::new(),
    )
    .await;
    assert_eq!(missing_csrf.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn fefo_dispense_allows_dispensing_when_active_stock_is_below_min_stock() {
    let (app, pool, users) = setup().await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;

    let visit_id = seed_patient_and_visit(
        &pool,
        "RM-004",
        "A-004",
        "",
        users.doctor_id,
        users.admin_id,
    )
    .await;

    // Seed medicine with min_stock = 10, active_stock = 5, rx qty = 3 (qty <= active_stock <= min_stock)
    let now = now_wib();
    let med_id = sqlx::query(
        "INSERT INTO medicines (code, name, unit, category, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES ('OB-LOW-1', 'Cefadroxil 500mg', 'kapsul', 'Antibiotik', 4000, 10, 1, ?1, ?1);",
    )
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_rowid();

    let future_ed = today_wib_plus_days(90);
    let batch_id = seed_batch(&pool, med_id, "B-LOW-1", &future_ed, 5).await;

    let rx_id = seed_prescription(&pool, visit_id, users.doctor_id).await;
    seed_prescription_item(&pool, rx_id, med_id, 3, "2x1 sesudah makan", 4000).await;

    let (detail_st, detail_html) = get_text(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asst_cookie,
    )
    .await;
    assert_eq!(detail_st, StatusCode::OK);
    assert!(detail_html.contains("B-LOW-1 (-3)"));
    assert!(!detail_html.contains("Stok aktif kurang"));

    // Dispense MUST succeed (303) even though active_stock (5) <= min_stock (10)
    let resp = post_form(
        &app,
        &format!("/pharmacy/dispense/{visit_id}"),
        &asst_cookie,
        format!("_csrf={asst_csrf}"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/pharmacy/dispense?msg=dispensed"
    );

    let remaining: i64 =
        sqlx::query_scalar("SELECT qty_remaining FROM medicine_batches WHERE id = ?1;")
            .bind(batch_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(remaining, 2);

    let visit_status: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(visit_status, "DISPENSED");
}

#[tokio::test]
async fn fefo_dispense_auto_advances_to_next_pending_prescription_with_flash() {
    let (app, pool, users) = setup().await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;

    let v1 = seed_patient_and_visit(
        &pool,
        "RM-010",
        "A-010",
        "",
        users.doctor_id,
        users.admin_id,
    )
    .await;
    let v2 = seed_patient_and_visit(
        &pool,
        "RM-011",
        "A-011",
        "Sulfa",
        users.doctor_id,
        users.admin_id,
    )
    .await;

    let med1 = seed_medicine(&pool, "OB-301", "Paracetamol 500mg", "tablet", 2000).await;
    let med2 = seed_medicine(&pool, "OB-302", "Ambroxol 30mg", "tablet", 3000).await;
    let future_ed = today_wib_plus_days(120);
    seed_batch(&pool, med1, "B-P1", &future_ed, 20).await;
    seed_batch(&pool, med2, "B-P2", &future_ed, 20).await;

    let rx1 = seed_prescription(&pool, v1, users.doctor_id).await;
    seed_prescription_item(&pool, rx1, med1, 4, "3x1", 2000).await;
    let rx2 = seed_prescription(&pool, v2, users.doctor_id).await;
    seed_prescription_item(&pool, rx2, med2, 6, "3x1 sesudah makan", 3000).await;

    // Dispense first prescription -> auto-advances to second pending prescription with flash
    let resp1 = post_form(
        &app,
        &format!("/pharmacy/dispense/{v1}"),
        &asst_cookie,
        format!("_csrf={asst_csrf}"),
    )
    .await;
    assert_eq!(resp1.status(), StatusCode::SEE_OTHER);
    let expected_next = format!("/pharmacy/dispense/{v2}?msg=dispensed");
    assert_eq!(
        resp1
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        expected_next
    );

    let (next_st, next_html) = get_text(&app, &expected_next, &asst_cookie).await;
    assert_eq!(next_st, StatusCode::OK);
    assert!(next_html.contains("Obat berhasil diserahkan"));
    assert!(next_html.contains("Pasien siap menuju Kasir."));
    assert!(next_html.contains("A-011"));
    assert!(next_html.contains("RM-011"));
    assert!(next_html.contains("Ambroxol 30mg"));

    // Dispense last remaining prescription -> redirects to queue list with flash
    let resp2 = post_form(
        &app,
        &format!("/pharmacy/dispense/{v2}"),
        &asst_cookie,
        format!("_csrf={asst_csrf}"),
    )
    .await;
    assert_eq!(resp2.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp2
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/pharmacy/dispense?msg=dispensed"
    );

    let (empty_st, empty_html) =
        get_text(&app, "/pharmacy/dispense?msg=dispensed", &asst_cookie).await;
    assert_eq!(empty_st, StatusCode::OK);
    assert!(empty_html.contains("Obat berhasil diserahkan"));
    assert!(empty_html.contains("Tidak ada resep yang menunggu"));
}
