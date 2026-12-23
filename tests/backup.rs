use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::{init_memory_pool, init_pool};
use apps_adm_medic::modules::reports_backup::backup::{
    is_valid_backup_filename, prune_old_backups, run_backup_now,
};
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tower::ServiceExt;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn make_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "apps-adm-medic-backup-it-{label}-{}-{nanos}-{seq}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn extract_cookie_pair(set_cookie_val: &str) -> String {
    set_cookie_val
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn extract_csrf_from_html(html: &str) -> String {
    let needle = "name=\"_csrf\" value=\"";
    let start = html.find(needle).expect("csrf hidden input in html") + needle.len();
    let rest = &html[start..];
    let end = rest.find('"').expect("closing quote for csrf value");
    rest[..end].to_string()
}

async fn send_form(
    app: &axum::Router,
    uri: &str,
    cookie: Option<&str>,
    body: &str,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(c) = cookie {
        builder = builder.header(COOKIE, c);
    }
    app.clone()
        .oneshot(builder.body(Body::from(body.to_string())).expect("req"))
        .await
        .expect("send form")
}

async fn send_get(app: &axum::Router, uri: &str, cookie: Option<&str>) -> axum::response::Response {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(c) = cookie {
        builder = builder.header(COOKIE, c);
    }
    app.clone()
        .oneshot(builder.body(Body::empty()).expect("req"))
        .await
        .expect("send get")
}

async fn read_html(resp: axum::response::Response) -> String {
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    String::from_utf8(bytes.to_vec()).expect("utf8 html")
}

async fn login_as(app: &axum::Router, username: &str, password: &str) -> (String, String) {
    let body = format!("username={username}&password={password}");
    let resp = send_form(app, "/login", None, &body).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let set_cookie = resp
        .headers()
        .get(SET_COOKIE)
        .expect("set-cookie header")
        .to_str()
        .expect("cookie utf8");
    let cookie = extract_cookie_pair(set_cookie);
    let dash = send_get(app, "/", Some(&cookie)).await;
    assert_eq!(dash.status(), StatusCode::OK);
    let csrf = extract_csrf_from_html(&read_html(dash).await);
    (cookie, csrf)
}

#[tokio::test]
async fn run_backup_now_creates_readable_sqlite_with_clinic_data() {
    let dir = make_temp_dir("run-now");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");

    let pool = init_pool(&db_path).await.expect("init file pool");
    sqlx::query(
        "INSERT INTO clinic_settings (id, clinic_name, doctor_name, updated_at)
         VALUES (1, 'Klinik Uji Backup', 'dr. Uji', '2026-12-22T09:00:00+07:00');",
    )
    .execute(&pool)
    .await
    .expect("seed clinic_settings");

    let filename = run_backup_now(&pool, &backup_dir, None)
        .await
        .expect("run_backup_now");
    assert!(is_valid_backup_filename(&filename));

    let backup_path = backup_dir.join(&filename);
    assert!(backup_path.exists());

    let verify_opts = SqliteConnectOptions::new()
        .filename(&backup_path)
        .read_only(true);
    let verify_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(verify_opts)
        .await
        .expect("open backup sqlite");
    let name: String = sqlx::query_scalar("SELECT clinic_name FROM clinic_settings WHERE id = 1;")
        .fetch_one(&verify_pool)
        .await
        .expect("read clinic_name from backup");
    assert_eq!(name, "Klinik Uji Backup");

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'DB_BACKUP' AND entity_type = 'backup';",
    )
    .fetch_one(&pool)
    .await
    .expect("query audit_logs");
    assert_eq!(audit_count, 1);

    verify_pool.close().await;
    pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prune_old_backups_deletes_five_oldest_and_keeps_thirty_newest() {
    let dir = make_temp_dir("prune-35");

    for day in 1..=31 {
        std::fs::write(dir.join(format!("clinic-202601{day:02}.db")), b"data").expect("write");
    }
    for day in 1..=4 {
        std::fs::write(dir.join(format!("clinic-202602{day:02}.db")), b"data").expect("write");
    }

    let deleted = prune_old_backups(&dir, 30).expect("prune");
    assert_eq!(deleted, 5);

    for day in 1..=5 {
        assert!(!dir.join(format!("clinic-202601{day:02}.db")).exists());
    }
    for day in 6..=31 {
        assert!(dir.join(format!("clinic-202601{day:02}.db")).exists());
    }
    for day in 1..=4 {
        assert!(dir.join(format!("clinic-202602{day:02}.db")).exists());
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn backup_routes_enforce_rbac_csrf_and_reject_path_traversal() {
    let backup_dir = make_temp_dir("http-rbac");
    let pool = init_memory_pool().await.expect("init memory pool");
    let cfg = AppConfig {
        backup_dir: backup_dir.clone(),
        ..AppConfig::default()
    };
    let app = build_router(AppState::new(pool.clone(), cfg));

    let setup_body = "clinic_name=Klinik+Backup&doctor_name=dr.+Budi&doctor_sip=SIP-001&address=Jl.+Mawar&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Utama&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    let setup_resp = send_form(&app, "/setup", None, setup_body).await;
    assert_eq!(setup_resp.status(), StatusCode::SEE_OTHER);

    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    for (full_name, uname, role) in [
        ("Siti Resepsionis", "resepsionis", "RECEPTIONIST"),
        ("Ani Asisten", "asisten", "ASSISTANT"),
        ("dr. Budi", "dokter", "DOCTOR"),
    ] {
        let body = format!(
            "_csrf={admin_csrf}&full_name={}&username={uname}&role={role}&password=Password123",
            full_name.replace(' ', "+")
        );
        let resp = send_form(&app, "/admin/users", Some(&admin_cookie), &body).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    let (resep_cookie, resep_csrf) = login_as(&app, "resepsionis", "Password123").await;
    let (asst_cookie, asst_csrf) = login_as(&app, "asisten", "Password123").await;
    let (doc_cookie, doc_csrf) = login_as(&app, "dokter", "Password123").await;

    for (cookie, csrf) in [(&resep_cookie, &resep_csrf), (&asst_cookie, &asst_csrf)] {
        assert_eq!(
            send_get(&app, "/admin/backup", Some(cookie)).await.status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send_form(
                &app,
                "/admin/backup/now",
                Some(cookie),
                &format!("_csrf={csrf}")
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send_get(
                &app,
                "/admin/backup/download/clinic-20261222.db",
                Some(cookie)
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }

    // Admin and Doctor can open backup page and trigger backup
    assert_eq!(
        send_get(&app, "/admin/backup", Some(&doc_cookie))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send_form(
            &app,
            "/admin/backup/now",
            Some(&doc_cookie),
            &format!("_csrf={doc_csrf}")
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    // Admin can open backup page
    assert_eq!(
        send_get(&app, "/admin/backup", Some(&admin_cookie))
            .await
            .status(),
        StatusCode::OK
    );

    // Missing or invalid CSRF is rejected with 403
    assert_eq!(
        send_form(&app, "/admin/backup/now", Some(&admin_cookie), "")
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send_form(
            &app,
            "/admin/backup/now",
            Some(&admin_cookie),
            "_csrf=salah"
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // Path traversal & invalid filenames are rejected (400 or 404)
    for bad_uri in [
        "/admin/backup/download/../clinic.db",
        "/admin/backup/download/..%2Fclinic.db",
        "/admin/backup/download/..%5Cclinic.db",
        "/admin/backup/download/bad.db",
        "/admin/backup/download/clinic-2026122.db",
        "/admin/backup/download/clinic-2026122a.db",
    ] {
        let status = send_get(&app, bad_uri, Some(&admin_cookie)).await.status();
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::NOT_FOUND,
            "expected 400 or 404 for {bad_uri}, got {status}"
        );
    }

    // Admin triggers backup with valid CSRF
    let trigger = send_form(
        &app,
        "/admin/backup/now",
        Some(&admin_cookie),
        &format!("_csrf={admin_csrf}"),
    )
    .await;
    assert_eq!(trigger.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        trigger.headers().get(LOCATION).expect("location header"),
        "/admin/backup?msg=created"
    );

    // Download the generated backup file
    let filename = std::fs::read_dir(&backup_dir)
        .expect("read backup_dir")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .find(|n| is_valid_backup_filename(n))
        .expect("generated backup filename");

    let dl = send_get(
        &app,
        &format!("/admin/backup/download/{filename}"),
        Some(&admin_cookie),
    )
    .await;
    assert_eq!(dl.status(), StatusCode::OK);
    assert_eq!(
        dl.headers().get(CONTENT_TYPE).expect("content-type"),
        "application/octet-stream"
    );
    assert_eq!(
        dl.headers()
            .get(CONTENT_DISPOSITION)
            .expect("content-disposition"),
        &format!("attachment; filename=\"{filename}\"")
    );
    let bytes = dl.into_body().collect().await.expect("body").to_bytes();
    assert!(bytes.starts_with(b"SQLite format 3\0"));

    pool.close().await;
    let _ = std::fs::remove_dir_all(&backup_dir);
}
