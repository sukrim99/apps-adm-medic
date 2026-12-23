use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::domain::{today_wib, Role};
use apps_adm_medic::modules::core_auth::{password, repo as auth_repo};
use apps_adm_medic::modules::patients_queue::repo as patients_repo;
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{COOKIE, SET_COOKIE};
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
    auth_repo::create_user(&pool, "dokter", "Dokter Uji", Role::Doctor, &hash, admin_id)
        .await
        .expect("create doctor");

    let (patient_id, _) = patients_repo::create_patient(
        &pool,
        patients_repo::PatientInput {
            nik: None,
            full_name: "Dewi Lestari",
            birth_date: "1992-03-15",
            gender: "P",
            phone: "0812999",
            address: "Jl. Kenanga",
            allergies: "",
            blood_type: "B",
        },
        admin_id,
    )
    .await
    .expect("create patient");

    let (visit_id, _) =
        patients_repo::create_visit(&pool, patient_id, &today_wib(), "Demam", admin_id)
            .await
            .expect("create visit");

    (app, pool, visit_id.0)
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
async fn vitals_validation_allergy_sync_audit_and_rbac() {
    let (app, pool, visit_id) = setup().await;
    let (resep_cookie, resep_csrf) = login(&app, "resep").await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;
    let (doc_cookie, doc_csrf) = login(&app, "dokter").await;

    // 1. Receptionist is forbidden from /vitals routes
    assert_eq!(
        get_status(&app, "/vitals", &resep_cookie).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        get_status(&app, &format!("/vitals/{visit_id}"), &resep_cookie).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_form(
            &app,
            &format!("/vitals/{visit_id}"),
            &resep_cookie,
            format!("_csrf={resep_csrf}&systolic_mmhg=120&diastolic_mmhg=80"),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // 2. Invalid vitals are rejected with 400 and status stays REGISTERED
    for bad_payload in [
        "temperature_c=-1",
        "spo2_pct=150",
        "systolic_mmhg=abc",
        "systolic_mmhg=80&diastolic_mmhg=100",
    ] {
        let resp = post_form(
            &app,
            &format!("/vitals/{visit_id}"),
            &asst_cookie,
            format!("_csrf={asst_csrf}&{bad_payload}"),
        )
        .await;
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "payload: {bad_payload}"
        );
    }
    let st_before: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(st_before, "REGISTERED");

    // 3. Missing CSRF rejected with 403
    let no_csrf = post_form(
        &app,
        &format!("/vitals/{visit_id}"),
        &asst_cookie,
        "systolic_mmhg=120&diastolic_mmhg=80".to_string(),
    )
    .await;
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);

    // 4. Assistant saves valid vitals + allergy -> status VITALS_DONE & patient allergies synced
    let ok = post_form(
        &app,
        &format!("/vitals/{visit_id}"),
        &asst_cookie,
        format!("_csrf={asst_csrf}&systolic_mmhg=120&diastolic_mmhg=80&heart_rate_bpm=78&temperature_c=37.5&respiratory_rate=18&weight_kg=55.5&height_cm=160&spo2_pct=98&chief_complaint=Demam+2+hari&allergies=Penisilin&notes=Tampak+lemas"),
    )
    .await;
    assert_eq!(ok.status(), StatusCode::SEE_OTHER);

    let st_after: String = sqlx::query_scalar("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(st_after, "VITALS_DONE");

    let allergies: String = sqlx::query_scalar("SELECT allergies FROM patients WHERE id = 1;")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(allergies, "Penisilin");

    // Audit log must not contain PHI (patient name or allergy text)
    let summary: String =
        sqlx::query_scalar("SELECT summary FROM audit_logs WHERE action = 'VITALS_RECORD';")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!summary.contains("Dewi"));
    assert!(!summary.contains("Penisilin"));

    // 5. Doctor can also access & update vitals
    assert_eq!(
        get_status(&app, &format!("/vitals/{visit_id}"), &doc_cookie).await,
        StatusCode::OK
    );
    let doc_update = post_form(
        &app,
        &format!("/vitals/{visit_id}"),
        &doc_cookie,
        format!("_csrf={doc_csrf}&systolic_mmhg=118&diastolic_mmhg=78&allergies=Penisilin"),
    )
    .await;
    assert_eq!(doc_update.status(), StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn vitals_accepts_optional_empty_fields_and_chief_complaint_only_and_rejects_all_empty() {
    let (app, pool, visit_id) = setup().await;
    let (asst_cookie, asst_csrf) = login(&app, "asisten").await;

    // Reject when all fields including chief_complaint and notes are empty
    let empty_resp = post_form(
        &app,
        &format!("/vitals/{visit_id}"),
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&systolic_mmhg=&diastolic_mmhg=&heart_rate_bpm=&temperature_c=&respiratory_rate=&weight_kg=&height_cm=&spo2_pct=&chief_complaint=+++&notes=+++"
        ),
    )
    .await;
    assert_eq!(empty_resp.status(), StatusCode::BAD_REQUEST);

    // Succeed with only chief_complaint filled
    let complaint_resp = post_form(
        &app,
        &format!("/vitals/{visit_id}"),
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&systolic_mmhg=&diastolic_mmhg=&heart_rate_bpm=&temperature_c=&respiratory_rate=&weight_kg=&height_cm=&spo2_pct=&chief_complaint=Pusing+sejak+pagi&notes="
        ),
    )
    .await;
    assert_eq!(complaint_resp.status(), StatusCode::SEE_OTHER);

    // Succeed with 5 optional fields empty and only BP + weight filled
    let partial_resp = post_form(
        &app,
        &format!("/vitals/{visit_id}"),
        &asst_cookie,
        format!(
            "_csrf={asst_csrf}&systolic_mmhg=120&diastolic_mmhg=80&heart_rate_bpm=&temperature_c=&respiratory_rate=&weight_kg=60.5&height_cm=&spo2_pct=&chief_complaint=&notes="
        ),
    )
    .await;
    assert_eq!(partial_resp.status(), StatusCode::SEE_OTHER);

    let (sys, dia, weight, hr): (Option<i64>, Option<i64>, Option<f64>, Option<i64>) =
        sqlx::query_as(
            "SELECT systolic_mmhg, diastolic_mmhg, weight_kg, heart_rate_bpm FROM vitals WHERE visit_id = ?1;",
        )
        .bind(visit_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sys, Some(120));
    assert_eq!(dia, Some(80));
    assert_eq!(weight, Some(60.5));
    assert_eq!(hr, None);
}
