use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{
    calculate_age_years, now_wib, today_wib, today_wib_plus_days, Role, VisitId,
};
use apps_adm_medic::modules::billing_print::letters::list_letters_for_visit;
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
            doctor_name: "dr. Hendra Kusuma",
            doctor_sip: "SIP-445/2026/DKI",
            address: "Jl. Melati No. 10, Jakarta",
            phone: "08123456789",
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
    auth_repo::create_user(
        &pool,
        "dokter",
        "dr. Hendra Kusuma",
        Role::Doctor,
        &hash,
        admin_id,
    )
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

async fn post_form_with_csrf_header(
    app: &axum::Router,
    uri: &str,
    cookie: &str,
    csrf_header: &str,
    body: String,
) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header(COOKIE, cookie)
                .header("X-CSRF-Token", csrf_header)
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

async fn seed_visit(pool: &SqlitePool, created_by: i64) -> i64 {
    let now = now_wib();
    let today = today_wib();

    let patient_id = sqlx::query(
        "INSERT INTO patients (rm_number, nik, full_name, birth_date, gender, phone, address, allergies, created_at, updated_at)
         VALUES ('RM-000101', '3171011505900001', 'Budi Santoso Rahasia', '1990-05-15', 'L', '081299988877', 'Jl. Kenanga No. 5', 'Alergi Penisilin Rahasia', ?1, ?1);",
    )
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid();

    sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, chief_complaint, created_by, created_at, updated_at)
         VALUES (?1, 'A-001', ?2, 'EXAMINED', 'Demam Tinggi Rahasia', ?3, ?4, ?4);",
    )
    .bind(&today)
    .bind(patient_id)
    .bind(created_by)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid()
}

fn parse_letter_id_from_location(location: &str) -> i64 {
    location
        .strip_prefix("/letters/")
        .and_then(|s| s.strip_suffix("/print"))
        .and_then(|s| s.parse::<i64>().ok())
        .expect("redirect location /letters/{id}/print")
}

#[tokio::test]
async fn doctor_issues_all_three_letter_types_sequentially_and_audits_without_phi() {
    let (app, pool, admin_id) = setup().await;
    let (doctor_cookie, doctor_csrf) = login(&app, "dokter").await;
    let visit_id = seed_visit(&pool, admin_id).await;
    let today = today_wib();
    let yyyy = &today[0..4];
    let mm = &today[5..7];

    // Doctor can view letter form
    let expected_age = calculate_age_years("1990-05-15", &today).expect("valid patient age");
    let form_resp = get_page(&app, &format!("/letters/visit/{visit_id}"), &doctor_cookie).await;
    assert_eq!(form_resp.status(), StatusCode::OK);
    let form_html = read_body(form_resp).await;
    assert!(form_html.contains("Budi Santoso Rahasia"));
    assert!(form_html.contains("RM-000101"));
    assert!(form_html.contains(&format!("{expected_age} thn")));

    // 1. Sick leave -> SKD/YYYY/MM/001
    let day2 = today_wib_plus_days(1);
    let day3 = today_wib_plus_days(2);
    let r1 = post_form(
        &app,
        &format!("/letters/visit/{visit_id}"),
        &doctor_cookie,
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=3&start_date={today}&end_date={day3}&notes=Istirahat+Penuh+Rahasia"
        ),
    )
    .await;
    assert_eq!(r1.status(), StatusCode::SEE_OTHER);
    let loc1 = r1.headers().get(LOCATION).unwrap().to_str().unwrap();
    let id1 = parse_letter_id_from_location(loc1);

    // 2. Second sick leave -> SKD/YYYY/MM/002
    let r2 = post_form(
        &app,
        &format!("/letters/visit/{visit_id}"),
        &doctor_cookie,
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=2&start_date={today}&end_date={day2}"
        ),
    )
    .await;
    assert_eq!(r2.status(), StatusCode::SEE_OTHER);
    let id2 = parse_letter_id_from_location(r2.headers().get(LOCATION).unwrap().to_str().unwrap());

    // Simulate a gap row at 010 so MAX logic (not COUNT(*) + 1) is verified -> next must be 011
    sqlx::query(
        "INSERT INTO medical_letters (letter_number, visit_id, letter_type, sick_days, start_date, end_date, notes, issued_by, issued_at)
         VALUES (?1, ?2, 'SICK_LEAVE', 1, ?3, ?3, '', ?4, ?5);",
    )
    .bind(format!("SKD/{yyyy}/{mm}/010"))
    .bind(visit_id)
    .bind(&today)
    .bind(admin_id)
    .bind(now_wib())
    .execute(&pool)
    .await
    .unwrap();

    let r3 = post_form(
        &app,
        &format!("/letters/visit/{visit_id}"),
        &doctor_cookie,
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=1&start_date={today}&end_date={today}"
        ),
    )
    .await;
    assert_eq!(r3.status(), StatusCode::SEE_OTHER);
    let id3 = parse_letter_id_from_location(r3.headers().get(LOCATION).unwrap().to_str().unwrap());

    // 3. Health cert -> SKS/YYYY/MM/001
    let r4 = post_form(
        &app,
        &format!("/letters/visit/{visit_id}"),
        &doctor_cookie,
        format!("_csrf={doctor_csrf}&letter_type=HEALTH_CERT&purpose=Melamar+Pekerjaan+Rahasia"),
    )
    .await;
    assert_eq!(r4.status(), StatusCode::SEE_OTHER);
    let id4 = parse_letter_id_from_location(r4.headers().get(LOCATION).unwrap().to_str().unwrap());

    // 4. Referral -> SRJ/YYYY/MM/001
    let r5 = post_form(
        &app,
        &format!("/letters/visit/{visit_id}"),
        &doctor_cookie,
        format!(
            "_csrf={doctor_csrf}&letter_type=REFERRAL&referral_target=RSUD+Kota+Rahasia&referral_reason=Pemeriksaan+Lanjutan+Rahasia"
        ),
    )
    .await;
    assert_eq!(r5.status(), StatusCode::SEE_OTHER);
    let id5 = parse_letter_id_from_location(r5.headers().get(LOCATION).unwrap().to_str().unwrap());

    for (letter_id, expected_no) in [
        (id1, format!("SKD/{yyyy}/{mm}/001")),
        (id2, format!("SKD/{yyyy}/{mm}/002")),
        (id3, format!("SKD/{yyyy}/{mm}/011")),
        (id4, format!("SKS/{yyyy}/{mm}/001")),
        (id5, format!("SRJ/{yyyy}/{mm}/001")),
    ] {
        let actual: String =
            sqlx::query_scalar("SELECT letter_number FROM medical_letters WHERE id = ?1;")
                .bind(letter_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(actual, expected_no);
    }

    let issued = list_letters_for_visit(&pool, VisitId(visit_id))
        .await
        .expect("list letters");
    assert_eq!(issued.len(), 6);
    assert!(issued
        .iter()
        .any(|l| l.letter_number == format!("SKS/{yyyy}/{mm}/001")
            && l.type_label == "Surat Keterangan Sehat"));
    assert!(issued
        .iter()
        .any(|l| l.letter_number == format!("SRJ/{yyyy}/{mm}/001")
            && l.type_label == "Surat Rujukan"));

    // Verify audit_logs contain LETTER_CREATE with zero PHI
    let summaries: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'LETTER_CREATE' AND entity_type = 'medical_letter' ORDER BY id ASC;",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(summaries.len(), 5);
    for summary in summaries {
        for phi in [
            "Budi",
            "Santoso",
            "RM-000101",
            "3171011505900001",
            "1990-05-15",
            "Demam",
            "Penisilin",
            "Rahasia",
            "Melamar",
            "RSUD",
            "Lanjutan",
        ] {
            assert!(
                !summary.contains(phi),
                "audit summary leaked PHI '{phi}': {summary}"
            );
        }
    }
}

#[tokio::test]
async fn invalid_letter_inputs_return_400() {
    let (app, pool, admin_id) = setup().await;
    let (doctor_cookie, doctor_csrf) = login(&app, "dokter").await;
    let visit_id = seed_visit(&pool, admin_id).await;
    let uri = format!("/letters/visit/{visit_id}");

    let invalid_bodies = [
        // Missing / unknown letter_type
        format!("_csrf={doctor_csrf}&letter_type="),
        format!("_csrf={doctor_csrf}&letter_type=UNKNOWN"),
        // Invalid sick leave inputs
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=0&start_date=2026-12-22&end_date=2026-12-22"
        ),
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=-2&start_date=2026-12-22&end_date=2026-12-22"
        ),
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=31&start_date=2026-12-22&end_date=2026-12-22"
        ),
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=abc&start_date=2026-12-22&end_date=2026-12-22"
        ),
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=2&start_date=2026-13-01&end_date=2026-13-02"
        ),
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=2&start_date=2026-1-5&end_date=2026-1-6"
        ),
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=2&start_date=2026-12-25&end_date=2026-12-22"
        ),
        // Missing health cert purpose
        format!("_csrf={doctor_csrf}&letter_type=HEALTH_CERT&purpose=+++"),
        // Missing referral target or reason
        format!("_csrf={doctor_csrf}&letter_type=REFERRAL&referral_target=&referral_reason=Kontrol"),
        format!("_csrf={doctor_csrf}&letter_type=REFERRAL&referral_target=RSUD&referral_reason=++"),
    ];

    for body in invalid_bodies {
        let resp = post_form(&app, &uri, &doctor_cookie, body.clone()).await;
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "expected 400 for body: {body}"
        );
    }

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM medical_letters;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    // Issue one valid letter then test invalid ?paper= query
    let ok = post_form(
        &app,
        &uri,
        &doctor_cookie,
        format!("_csrf={doctor_csrf}&letter_type=HEALTH_CERT&purpose=Sekolah"),
    )
    .await;
    let letter_id =
        parse_letter_id_from_location(ok.headers().get(LOCATION).unwrap().to_str().unwrap());

    let bad_paper = get_page(
        &app,
        &format!("/letters/{letter_id}/print?paper=thermal80"),
        &doctor_cookie,
    )
    .await;
    assert_eq!(bad_paper.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn all_four_roles_can_print_a4_and_a5_with_clinic_header_and_doctor_sip() {
    let (app, pool, admin_id) = setup().await;
    let (admin_cookie, _) = login(&app, "admin").await;
    let (resep_cookie, _) = login(&app, "resep").await;
    let (asisten_cookie, _) = login(&app, "asisten").await;
    let (doctor_cookie, doctor_csrf) = login(&app, "dokter").await;
    let visit_id = seed_visit(&pool, admin_id).await;
    let today = today_wib();
    let tomorrow = today_wib_plus_days(1);

    let created = post_form(
        &app,
        &format!("/letters/visit/{visit_id}"),
        &doctor_cookie,
        format!(
            "_csrf={doctor_csrf}&letter_type=SICK_LEAVE&sick_days=2&start_date={today}&end_date={tomorrow}&notes=Istirahat"
        ),
    )
    .await;
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    let letter_id =
        parse_letter_id_from_location(created.headers().get(LOCATION).unwrap().to_str().unwrap());

    for (role_name, cookie) in [
        ("admin", &admin_cookie),
        ("resep", &resep_cookie),
        ("asisten", &asisten_cookie),
        ("dokter", &doctor_cookie),
    ] {
        for (query, expect_a4) in [("", true), ("?paper=a4", true), ("?paper=a5", false)] {
            let resp = get_page(&app, &format!("/letters/{letter_id}/print{query}"), cookie).await;
            assert_eq!(
                resp.status(),
                StatusCode::OK,
                "role={role_name} query={query}"
            );
            let html = read_body(resp).await;
            assert!(html.contains("Klinik Sehat Mandiri"));
            assert!(html.contains("Jl. Melati No. 10, Jakarta"));
            assert!(html.contains("08123456789"));
            assert!(html.contains("dr. Hendra Kusuma"));
            assert!(html.contains("SIP-445/2026/DKI"));
            assert!(html.contains("Budi Santoso Rahasia"));
            let expected_age =
                calculate_age_years("1990-05-15", &today).expect("valid patient age");
            assert!(html.contains(&format!("{expected_age} tahun")));
            assert!(html.contains(&apps_adm_medic::domain::format_date_short_id(&today)));
            assert!(html.contains(&apps_adm_medic::domain::format_date_short_id(&tomorrow)));
            assert!(html.contains("print-letter"));
            if expect_a4 {
                assert!(html.contains("print-a4"));
            } else {
                assert!(html.contains("print-a5"));
            }
        }
    }
}

#[tokio::test]
async fn rbac_csrf_header_and_not_found_enforced() {
    let (app, pool, admin_id) = setup().await;
    let (admin_cookie, admin_csrf) = login(&app, "admin").await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (asisten_cookie, asisten_csrf) = login(&app, "asisten").await;
    let (doctor_cookie, doctor_csrf) = login(&app, "dokter").await;
    let visit_id = seed_visit(&pool, admin_id).await;

    // Receptionist and Assistant get 403 on GET and POST /letters/visit/{id}
    for (cookie, csrf) in [
        (&resep_cookie, &resep_csrf),
        (&asisten_cookie, &asisten_csrf),
    ] {
        assert_eq!(
            get_page(&app, &format!("/letters/visit/{visit_id}"), cookie)
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            post_form(
                &app,
                &format!("/letters/visit/{visit_id}"),
                cookie,
                format!("_csrf={csrf}&letter_type=HEALTH_CERT&purpose=Kerja"),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }

    // Admin now also has full access to issue medical letters
    assert_eq!(
        get_page(&app, &format!("/letters/visit/{visit_id}"), &admin_cookie)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        post_form(
            &app,
            &format!("/letters/visit/{visit_id}"),
            &admin_cookie,
            format!("_csrf={admin_csrf}&letter_type=HEALTH_CERT&purpose=Administrasi"),
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // Missing CSRF -> 403
    assert_eq!(
        post_form(
            &app,
            &format!("/letters/visit/{visit_id}"),
            &doctor_cookie,
            "letter_type=HEALTH_CERT&purpose=Kerja".to_string(),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // Wrong CSRF -> 403
    assert_eq!(
        post_form(
            &app,
            &format!("/letters/visit/{visit_id}"),
            &doctor_cookie,
            "_csrf=salah-token&letter_type=HEALTH_CERT&purpose=Kerja".to_string(),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // Valid CSRF via X-CSRF-Token header succeeds
    let ok_header = post_form_with_csrf_header(
        &app,
        &format!("/letters/visit/{visit_id}"),
        &doctor_cookie,
        &doctor_csrf,
        "letter_type=HEALTH_CERT&purpose=Beasiswa".to_string(),
    )
    .await;
    assert_eq!(ok_header.status(), StatusCode::SEE_OTHER);

    // Missing visit and missing letter -> 404
    assert_eq!(
        get_page(&app, "/letters/visit/99999", &doctor_cookie)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post_form(
            &app,
            "/letters/visit/99999",
            &doctor_cookie,
            format!("_csrf={doctor_csrf}&letter_type=HEALTH_CERT&purpose=Kerja"),
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get_page(&app, "/letters/99999/print", &doctor_cookie)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}
