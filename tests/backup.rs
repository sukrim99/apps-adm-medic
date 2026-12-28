use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::{apply_pending_restore, init_memory_pool, init_pool};
use apps_adm_medic::domain::{now_wib_plus_hours, today_wib, UserId};
use apps_adm_medic::error::AppError;
use apps_adm_medic::modules::core_auth::repo::create_session;
use apps_adm_medic::modules::reports_backup::backup::{
    cancel_pending_restore, is_valid_backup_filename, mirror_backup_to_secondary,
    prune_old_backups, run_backup_now, spawn_daily_maintenance_task, stage_backup_restore,
    validate_upload_size, MAX_UPLOAD_BYTES,
};
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tower::ServiceExt;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

async fn remove_file_retry(path: &Path) {
    for attempt in 0..25 {
        match std::fs::remove_file(path) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e)
                if attempt < 24
                    && (e.kind() == std::io::ErrorKind::PermissionDenied
                        || e.raw_os_error() == Some(32)) =>
            {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            Err(e) => panic!("gagal menghapus file {}: {e}", path.display()),
        }
    }
}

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

#[tokio::test]
async fn backup_restore_stage_validate_cancel_apply_and_rbac() {
    let dir = make_temp_dir("restore-flow");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");

    let pool = init_pool(&db_path).await.expect("init file pool");
    let cfg = AppConfig {
        database_path: db_path.clone(),
        backup_dir: backup_dir.clone(),
        ..AppConfig::default()
    };
    let app = build_router(AppState::new(pool.clone(), cfg));

    let setup_body = "clinic_name=Klinik+Awal&doctor_name=dr.+Awal&doctor_sip=SIP-001&address=Jl.+Awal&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Utama&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );
    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin';")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Create Receptionist & Assistant to check RBAC
    for (uname, role) in [("resep", "RECEPTIONIST"), ("asisten", "ASSISTANT")] {
        let body = format!(
            "_csrf={admin_csrf}&full_name={uname}&username={uname}&role={role}&password=Password123"
        );
        assert_eq!(
            send_form(&app, "/admin/users", Some(&admin_cookie), &body)
                .await
                .status(),
            StatusCode::OK
        );
    }
    let (resep_cookie, resep_csrf) = login_as(&app, "resep", "Password123").await;
    let (asst_cookie, asst_csrf) = login_as(&app, "asisten", "Password123").await;

    // 1. Corrupt / non-SQLite backup and incomplete schema backup are rejected
    std::fs::create_dir_all(&backup_dir).unwrap();
    let corrupt_name = "clinic-20260101.db";
    std::fs::write(backup_dir.join(corrupt_name), b"bukan file sqlite").unwrap();
    let corrupt_err =
        stage_backup_restore(&pool, &backup_dir, &db_path, corrupt_name, UserId(admin_id)).await;
    assert!(corrupt_err.is_err());
    remove_file_retry(&backup_dir.join(corrupt_name)).await;

    // Missing one of the 18 required tables -> rejected
    let incomplete_name = "clinic-20260102.db";
    let incomplete_path = backup_dir.join(incomplete_name);
    let incomplete_pool = init_pool(&incomplete_path).await.expect("init incomplete");
    sqlx::query("DROP TABLE medical_letters;")
        .execute(&incomplete_pool)
        .await
        .unwrap();
    incomplete_pool.close().await;
    let incomplete_err = stage_backup_restore(
        &pool,
        &backup_dir,
        &db_path,
        incomplete_name,
        UserId(admin_id),
    )
    .await;
    assert!(incomplete_err.is_err());
    remove_file_retry(&incomplete_path).await;

    // 2. Create a valid backup while clinic_name = 'Klinik Awal'
    let valid_backup_name = run_backup_now(&pool, &backup_dir, Some(UserId(admin_id)))
        .await
        .expect("create valid backup");

    // Mutate live DB to 'Klinik Diubah'
    sqlx::query("UPDATE clinic_settings SET clinic_name = 'Klinik Diubah' WHERE id = 1;")
        .execute(&pool)
        .await
        .unwrap();

    // 3. RBAC: Receptionist & Assistant get 403 on restore stage and cancel
    for (cookie, csrf) in [(&resep_cookie, &resep_csrf), (&asst_cookie, &asst_csrf)] {
        assert_eq!(
            send_form(
                &app,
                &format!("/admin/backup/restore/{valid_backup_name}"),
                Some(cookie),
                &format!("_csrf={csrf}"),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send_form(
                &app,
                "/admin/backup/restore/cancel",
                Some(cookie),
                &format!("_csrf={csrf}"),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }

    // 4. Stage valid restore via HTTP -> redirects to restore_staged & creates pre-restore snapshot
    let stage_resp = send_form(
        &app,
        &format!("/admin/backup/restore/{valid_backup_name}"),
        Some(&admin_cookie),
        &format!("_csrf={admin_csrf}"),
    )
    .await;
    assert_eq!(stage_resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        stage_resp.headers().get(LOCATION).unwrap(),
        "/admin/backup?msg=restore_staged"
    );

    let pending_path = PathBuf::from(format!("{}.restore_pending", db_path.display()));
    let meta_path = PathBuf::from(format!("{}.restore_pending.meta", db_path.display()));
    assert!(pending_path.exists());
    assert!(meta_path.exists());

    let has_pre_restore = std::fs::read_dir(&backup_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .any(|n| n.starts_with("pre-restore-") && n.ends_with(".db"));
    assert!(has_pre_restore, "expected pre-restore-*.db safety snapshot");

    // 5. Cancel pending restore via helper removes files & logs audit
    cancel_pending_restore(&pool, &db_path, UserId(admin_id))
        .await
        .expect("cancel pending restore");
    assert!(!pending_path.exists());
    assert!(!meta_path.exists());

    // 6. Stage again, verify unique pre-restore snapshot, close pool, apply_pending_restore restores 'Klinik Awal'
    stage_backup_restore(
        &pool,
        &backup_dir,
        &db_path,
        &valid_backup_name,
        UserId(admin_id),
    )
    .await
    .expect("re-stage valid restore");
    assert!(pending_path.exists());

    let pre_restore_count = std::fs::read_dir(&backup_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("pre-restore-") && n.ends_with(".db"))
        .count();
    assert!(
        pre_restore_count >= 2,
        "expected distinct pre-restore snapshots with nonce, got {pre_restore_count}"
    );

    drop(app);
    pool.close().await;

    // Wait for sqlx's SQLite worker thread to finish unlinking live WAL/SHM sidecars
    // after close() before seeding synthetic sidecars; otherwise the closing worker
    // can delete our newly written `-wal`/`-shm` before `apply_pending_restore` runs.
    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    let shm_path = PathBuf::from(format!("{}-shm", db_path.display()));
    let bak_wal_path = PathBuf::from(format!("{}.before_restore.bak-wal", db_path.display()));
    let bak_shm_path = PathBuf::from(format!("{}.before_restore.bak-shm", db_path.display()));
    for _ in 0..40 {
        if !wal_path.exists() && !shm_path.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }

    // Seed synthetic WAL/SHM sidecars to verify pre-restore sidecar backup.
    // Keep retry loop in case Windows OS file handles are still releasing briefly.
    for attempt in 0..20 {
        match (
            std::fs::write(&wal_path, b"wal-test"),
            std::fs::write(&shm_path, b"shm-test"),
        ) {
            (Ok(()), Ok(())) => break,
            (Err(_), _) | (_, Err(_)) if attempt < 19 => {
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            (Err(e), _) | (_, Err(e)) => panic!("gagal menulis sidecar WAL/SHM untuk test: {e}"),
        }
    }
    assert!(
        wal_path.exists() && shm_path.exists(),
        "synthetic WAL/SHM sidecars must exist before apply_pending_restore"
    );

    let applied = apply_pending_restore(&db_path).expect("apply pending restore");
    assert!(applied);
    assert!(!pending_path.exists());
    assert!(!meta_path.exists());
    assert!(!wal_path.exists());
    assert!(!shm_path.exists());
    assert!(PathBuf::from(format!("{}.before_restore.bak", db_path.display())).exists());
    assert!(bak_wal_path.exists());
    assert!(bak_shm_path.exists());

    let restored_pool = init_pool(&db_path).await.expect("reopen restored db");
    let restored_name: String =
        sqlx::query_scalar("SELECT clinic_name FROM clinic_settings WHERE id = 1;")
            .fetch_one(&restored_pool)
            .await
            .unwrap();
    assert_eq!(restored_name, "Klinik Awal");

    restored_pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

fn build_multipart_body(
    boundary: &str,
    csrf: Option<&str>,
    file_part: Option<(&str, &[u8])>,
) -> Vec<u8> {
    let mut body = Vec::new();
    if let Some(token) = csrf {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"_csrf\"\r\n\r\n{token}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some((filename, bytes)) = file_part {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"backup_file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

fn build_multipart_file_before_csrf(
    boundary: &str,
    file_part: (&str, &[u8]),
    csrf_after: Option<&str>,
) -> Vec<u8> {
    let mut body = Vec::new();
    let (filename, bytes) = file_part;
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"backup_file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    if let Some(token) = csrf_after {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"_csrf\"\r\n\r\n{token}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

async fn send_multipart(
    app: &axum::Router,
    uri: &str,
    cookie: Option<&str>,
    csrf_header: Option<&str>,
    boundary: &str,
    body: Vec<u8>,
) -> axum::response::Response {
    let mut builder = Request::builder().method("POST").uri(uri).header(
        header::CONTENT_TYPE,
        format!("multipart/form-data; boundary={boundary}"),
    );
    if let Some(c) = cookie {
        builder = builder.header(COOKIE, c);
    }
    if let Some(t) = csrf_header {
        builder = builder.header("X-CSRF-Token", t);
    }
    app.clone()
        .oneshot(builder.body(Body::from(body)).expect("multipart req"))
        .await
        .expect("send multipart")
}

fn count_upload_temp_files(backup_dir: &std::path::Path) -> usize {
    std::fs::read_dir(backup_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with(".upload.tmp."))
        .count()
}

#[tokio::test]
async fn backup_upload_valid_db_stages_restore_for_admin_and_doctor_and_cleans_temp() {
    let dir = make_temp_dir("upload-valid");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");

    let pool = init_pool(&db_path).await.expect("init file pool");
    let cfg = AppConfig {
        database_path: db_path.clone(),
        backup_dir: backup_dir.clone(),
        ..AppConfig::default()
    };
    let app = build_router(AppState::new(pool.clone(), cfg));

    let setup_body = "clinic_name=Klinik+Flashdisk&doctor_name=dr.+Unggah&doctor_sip=SIP-UP-1&address=Jl.+Unggah&phone=081299&thermal_width_mm=80&admin_full_name=Admin+Utama&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );
    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    let create_doc = format!(
        "_csrf={admin_csrf}&full_name=Dokter+Unggah&username=dokter&role=DOCTOR&password=Password123"
    );
    assert_eq!(
        send_form(&app, "/admin/users", Some(&admin_cookie), &create_doc)
            .await
            .status(),
        StatusCode::OK
    );
    let (doc_cookie, doc_csrf) = login_as(&app, "dokter", "Password123").await;

    // Create a valid snapshot backup (> 1 MB via padded audit row to also verify upload route limit > 1 MB)
    let big_pad = "x".repeat(1_200_000);
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, summary, created_at)
         VALUES (1, 'TEST_PAD', 'backup', ?1, '2026-12-25T10:00:00+07:00');",
    )
    .bind(&big_pad)
    .execute(&pool)
    .await
    .unwrap();
    let generated_name = run_backup_now(&pool, &backup_dir, None)
        .await
        .expect("create valid backup file");
    let valid_db_bytes = std::fs::read(backup_dir.join(&generated_name)).expect("read backup");
    assert!(
        valid_db_bytes.len() > 1_024 * 1024,
        "test fixture should exceed global 1 MB body limit"
    );

    // Backup page displays Indonesian date/time format with WIB (C4)
    let page_resp = send_get(&app, "/admin/backup", Some(&admin_cookie)).await;
    assert_eq!(page_resp.status(), StatusCode::OK);
    let page_html = read_html(page_resp).await;
    assert!(page_html.contains(" WIB"));
    assert!(
        [
            " Jan ", " Feb ", " Mar ", " Apr ", " Mei ", " Jun ", " Jul ", " Agu ", " Sep ",
            " Okt ", " Nov ", " Des "
        ]
        .iter()
        .any(|m| page_html.contains(m)),
        "expected Indonesian short month name in /admin/backup modified_display"
    );

    // Mutate live DB so restore outcome is observable
    sqlx::query("UPDATE clinic_settings SET clinic_name = 'Klinik Baru' WHERE id = 1;")
        .execute(&pool)
        .await
        .unwrap();

    // 1. Admin uploads valid .db with path-prefixed filename (must strip path & sanitize)
    let boundary = "----MedicUploadValidAdmin";
    let body = build_multipart_body(
        boundary,
        Some(&admin_csrf),
        Some((
            "C:\\flashdisk\\..\\backup klinik (2026).DB",
            &valid_db_bytes,
        )),
    );
    let resp = send_multipart(
        &app,
        "/admin/backup/upload",
        Some(&admin_cookie),
        None,
        boundary,
        body,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers().get(LOCATION).expect("location"),
        "/admin/backup?msg=restore_uploaded"
    );
    assert_eq!(count_upload_temp_files(&backup_dir), 0);

    let pending_path = PathBuf::from(format!("{}.restore_pending", db_path.display()));
    let meta_path = PathBuf::from(format!("{}.restore_pending.meta", db_path.display()));
    assert!(pending_path.exists());
    assert!(meta_path.exists());
    let meta_label = std::fs::read_to_string(&meta_path).expect("read meta");
    assert!(!meta_label.contains('\\'));
    assert!(!meta_label.contains('/'));
    assert!(!meta_label.contains(".."));

    let has_pre_restore = std::fs::read_dir(&backup_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .any(|n| n.starts_with("pre-restore-") && n.ends_with(".db"));
    assert!(has_pre_restore);

    let audit_summaries: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM audit_logs WHERE action = 'DB_RESTORE_UPLOAD_STAGE' AND entity_type = 'backup';",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audit_summaries.len(), 1);
    assert!(!audit_summaries[0].contains("flashdisk"));

    // Flash message on /admin/backup?msg=restore_uploaded
    let flash_resp = send_get(
        &app,
        "/admin/backup?msg=restore_uploaded",
        Some(&admin_cookie),
    )
    .await;
    assert_eq!(flash_resp.status(), StatusCode::OK);
    let flash_html = read_html(flash_resp).await;
    assert!(flash_html.contains("File cadangan unggahan lolos pemeriksaan"));

    // 2. Doctor can also upload using X-CSRF-Token header
    let doc_boundary = "----MedicUploadValidDoctor";
    let doc_body = build_multipart_body(
        doc_boundary,
        None,
        Some(("salinan-dokter.db", &valid_db_bytes)),
    );
    let doc_resp = send_multipart(
        &app,
        "/admin/backup/upload",
        Some(&doc_cookie),
        Some(&doc_csrf),
        doc_boundary,
        doc_body,
    )
    .await;
    assert_eq!(doc_resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        doc_resp.headers().get(LOCATION).expect("location"),
        "/admin/backup?msg=restore_uploaded"
    );
    assert_eq!(count_upload_temp_files(&backup_dir), 0);

    // Apply pending restore and verify data restored back to 'Klinik Flashdisk'
    drop(app);
    pool.close().await;
    assert!(apply_pending_restore(&db_path).expect("apply pending restore"));
    let restored_pool = init_pool(&db_path).await.expect("reopen restored db");
    let restored_name: String =
        sqlx::query_scalar("SELECT clinic_name FROM clinic_settings WHERE id = 1;")
            .fetch_one(&restored_pool)
            .await
            .unwrap();
    assert_eq!(restored_name, "Klinik Flashdisk");

    restored_pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn backup_upload_rejects_bad_extension_non_sqlite_corrupt_and_incomplete_schema() {
    let dir = make_temp_dir("upload-invalid");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");

    let pool = init_pool(&db_path).await.expect("init file pool");
    let cfg = AppConfig {
        database_path: db_path.clone(),
        backup_dir: backup_dir.clone(),
        ..AppConfig::default()
    };
    let app = build_router(AppState::new(pool.clone(), cfg));

    let setup_body = "clinic_name=Klinik+Validasi&doctor_name=dr.+Val&doctor_sip=SIP-V&address=Jl.+V&phone=0812&thermal_width_mm=80&admin_full_name=Admin+V&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );
    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;

    // Build an incomplete SQLite DB (missing medical_letters)
    let incomplete_path = dir.join("incomplete.db");
    let inc_pool = init_pool(&incomplete_path).await.expect("init incomplete");
    sqlx::query("DROP TABLE medical_letters;")
        .execute(&inc_pool)
        .await
        .unwrap();
    inc_pool.close().await;
    let incomplete_bytes = std::fs::read(&incomplete_path).expect("read incomplete db");

    // Valid SQLite magic header followed by corrupted bytes
    let mut corrupt_sqlite = b"SQLite format 3\0".to_vec();
    corrupt_sqlite.extend_from_slice(&[0xFF; 4096]);

    let pending_path = PathBuf::from(format!("{}.restore_pending", db_path.display()));
    let boundary = "----MedicUploadInvalid";

    type UploadFilePart<'a> = (&'a str, &'a [u8]);
    let cases: [(&str, Option<UploadFilePart<'_>>); 5] = [
        ("missing file part", None),
        (
            "non-.db extension",
            Some(("backup.txt", b"SQLite format 3\0extra bytes here")),
        ),
        (
            "wrong magic header",
            Some(("palsu.db", b"ini bukan file database sqlite sama sekali")),
        ),
        (
            "corrupt sqlite payload",
            Some(("rusak.db", &corrupt_sqlite)),
        ),
        (
            "incomplete schema sqlite",
            Some(("tidak-lengkap.db", &incomplete_bytes)),
        ),
    ];

    for (label, file_part) in cases {
        let body = build_multipart_body(boundary, Some(&admin_csrf), file_part);
        let resp = send_multipart(
            &app,
            "/admin/backup/upload",
            Some(&admin_cookie),
            None,
            boundary,
            body,
        )
        .await;
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "case '{label}' must return 400"
        );
        assert!(
            !pending_path.exists(),
            "case '{label}' must not create .restore_pending"
        );
        assert_eq!(
            count_upload_temp_files(&backup_dir),
            0,
            "case '{label}' must leave 0 .upload.tmp.* files"
        );
    }

    pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn backup_upload_enforces_rbac_and_csrf_without_leaving_temp_files() {
    let dir = make_temp_dir("upload-rbac");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");

    let pool = init_pool(&db_path).await.expect("init file pool");
    let cfg = AppConfig {
        database_path: db_path.clone(),
        backup_dir: backup_dir.clone(),
        ..AppConfig::default()
    };
    let app = build_router(AppState::new(pool.clone(), cfg));

    let setup_body = "clinic_name=Klinik+RBAC&doctor_name=dr.+R&doctor_sip=SIP-R&address=Jl.+R&phone=0812&thermal_width_mm=80&admin_full_name=Admin+R&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );
    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;
    for (uname, role) in [("resep", "RECEPTIONIST"), ("asisten", "ASSISTANT")] {
        let body = format!(
            "_csrf={admin_csrf}&full_name={uname}&username={uname}&role={role}&password=Password123"
        );
        assert_eq!(
            send_form(&app, "/admin/users", Some(&admin_cookie), &body)
                .await
                .status(),
            StatusCode::OK
        );
    }
    let (resep_cookie, resep_csrf) = login_as(&app, "resep", "Password123").await;
    let (asst_cookie, asst_csrf) = login_as(&app, "asisten", "Password123").await;

    let valid_name = run_backup_now(&pool, &backup_dir, None)
        .await
        .expect("create valid backup");
    let valid_bytes = std::fs::read(backup_dir.join(&valid_name)).expect("read valid backup");

    let boundary = "----MedicUploadRbac";
    let pending_path = PathBuf::from(format!("{}.restore_pending", db_path.display()));

    // Assistant & Receptionist -> 403 Forbidden
    for (cookie, csrf) in [(&resep_cookie, &resep_csrf), (&asst_cookie, &asst_csrf)] {
        let body = build_multipart_body(boundary, Some(csrf), Some(("valid.db", &valid_bytes)));
        let resp = send_multipart(
            &app,
            "/admin/backup/upload",
            Some(cookie),
            None,
            boundary,
            body,
        )
        .await;
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        assert!(!pending_path.exists());
        assert_eq!(count_upload_temp_files(&backup_dir), 0);
    }

    // Admin with missing, empty, or invalid CSRF -> 403 Forbidden and no leftover temp files
    for bad_csrf in [None, Some(""), Some("token-salah")] {
        for (filename, payload) in [
            ("valid.db", valid_bytes.as_slice()),
            ("catatan.txt", b"bukan file db".as_slice()),
        ] {
            let body = build_multipart_body(boundary, bad_csrf, Some((filename, payload)));
            let resp = send_multipart(
                &app,
                "/admin/backup/upload",
                Some(&admin_cookie),
                None,
                boundary,
                body,
            )
            .await;
            assert_eq!(
                resp.status(),
                StatusCode::FORBIDDEN,
                "csrf={bad_csrf:?}, file={filename} must return 403"
            );
            assert!(!pending_path.exists());
            assert_eq!(count_upload_temp_files(&backup_dir), 0);
        }
    }

    // backup_file sent BEFORE missing or invalid _csrf (even .txt) must fail CSRF with 403 pre-stream
    for csrf_after in [None, Some("token-salah")] {
        for (filename, payload) in [
            ("catatan.txt", b"bukan file db".as_slice()),
            ("valid.db", valid_bytes.as_slice()),
        ] {
            let body = build_multipart_file_before_csrf(boundary, (filename, payload), csrf_after);
            let resp = send_multipart(
                &app,
                "/admin/backup/upload",
                Some(&admin_cookie),
                None,
                boundary,
                body,
            )
            .await;
            assert_eq!(
                resp.status(),
                StatusCode::FORBIDDEN,
                "file-before-csrf csrf_after={csrf_after:?}, file={filename} must return 403"
            );
            assert!(!pending_path.exists());
            assert_eq!(count_upload_temp_files(&backup_dir), 0);
        }
    }

    // Global 1 MB body limit remains strictly enforced on non-upload routes like /admin/backup/now
    let oversized_form = format!("_csrf={admin_csrf}&pad={}", "a".repeat(1_150_000));
    let oversized_resp = send_form(
        &app,
        "/admin/backup/now",
        Some(&admin_cookie),
        &oversized_form,
    )
    .await;
    assert_eq!(oversized_resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn backup_mirrors_to_secondary_dir_with_identical_bytes_and_enforces_retention() {
    let dir = make_temp_dir("secondary-mirror");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");
    let secondary_dir = dir.join("flashdisk_backups");
    std::fs::create_dir_all(&secondary_dir).expect("create secondary dir");

    // Seed 32 older backup files + 1 unrelated note in secondary_dir so mirroring today's
    // backup brings valid count to 33 and retention (30) prunes the 3 oldest.
    for day in 1..=31 {
        std::fs::write(
            secondary_dir.join(format!("clinic-202601{day:02}.db")),
            b"old",
        )
        .expect("seed old secondary backup");
    }
    std::fs::write(secondary_dir.join("clinic-20260201.db"), b"old")
        .expect("seed old secondary backup feb");
    std::fs::write(secondary_dir.join("catatan.txt"), b"keep")
        .expect("seed unrelated secondary file");

    let pool = init_pool(&db_path).await.expect("init file pool");
    let cfg = AppConfig {
        database_path: db_path.clone(),
        backup_dir: backup_dir.clone(),
        secondary_backup_dir: Some(secondary_dir.clone()),
        ..AppConfig::default()
    };
    let app = build_router(AppState::new(pool.clone(), cfg));

    let setup_body = "clinic_name=Klinik+Mirror&doctor_name=dr.+Mirror&doctor_sip=SIP-M1&address=Jl.+Mirror&phone=081234&thermal_width_mm=80&admin_full_name=Admin+Mirror&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );
    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;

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

    let today_name = format!("clinic-{}.db", today_wib().replace('-', ""));
    let primary_path = backup_dir.join(&today_name);
    let mirrored_path = secondary_dir.join(&today_name);
    assert!(primary_path.exists(), "primary backup must exist");
    assert!(mirrored_path.exists(), "mirrored backup must exist");

    let primary_bytes = std::fs::read(&primary_path).expect("read primary backup");
    let mirrored_bytes = std::fs::read(&mirrored_path).expect("read mirrored backup");
    assert_eq!(
        primary_bytes, mirrored_bytes,
        "secondary mirror bytes must be identical to primary backup"
    );

    // Retention check: 3 oldest pruned, 30 newest retained, unrelated file preserved, 0 .tmp files.
    for day in 1..=3 {
        assert!(
            !secondary_dir
                .join(format!("clinic-202601{day:02}.db"))
                .exists(),
            "oldest secondary backup clinic-202601{day:02}.db should be pruned"
        );
    }
    assert!(secondary_dir.join("clinic-20260104.db").exists());
    assert!(secondary_dir.join("catatan.txt").exists());

    let valid_secondary_count = std::fs::read_dir(&secondary_dir)
        .expect("read secondary_dir")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_valid_backup_filename(n))
        .count();
    assert_eq!(valid_secondary_count, 30);

    let leftover_tmp = std::fs::read_dir(&secondary_dir)
        .expect("read secondary_dir")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".tmp"))
        .count();
    assert_eq!(leftover_tmp, 0);

    // Re-mirroring over an existing secondary file atomically replaces it.
    let overwritten = mirror_backup_to_secondary(&primary_path, &secondary_dir, 30)
        .await
        .expect("re-mirror overwrite");
    assert_eq!(overwritten, mirrored_path);
    assert_eq!(
        std::fs::read(&overwritten).expect("read re-mirrored"),
        primary_bytes
    );

    pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn backup_succeeds_non_fatally_when_secondary_dir_is_unavailable() {
    let dir = make_temp_dir("secondary-unavailable");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");

    // A regular file as parent guarantees create_dir_all fails deterministically on all OSes.
    let blocking_file = dir.join("drive-not-mounted-blocker");
    std::fs::write(&blocking_file, b"not a directory").expect("create blocking file");
    let unavailable_secondary = blocking_file.join("clinic-mirror");

    let pool = init_pool(&db_path).await.expect("init file pool");
    let cfg = AppConfig {
        database_path: db_path.clone(),
        backup_dir: backup_dir.clone(),
        secondary_backup_dir: Some(unavailable_secondary.clone()),
        ..AppConfig::default()
    };
    let app = build_router(AppState::new(pool.clone(), cfg));

    let setup_body = "clinic_name=Klinik+NonFatal&doctor_name=dr.+NF&doctor_sip=SIP-NF&address=Jl.+NF&phone=081234&thermal_width_mm=80&admin_full_name=Admin+NF&admin_username=admin&admin_password=Rahasia123&admin_password_confirm=Rahasia123";
    assert_eq!(
        send_form(&app, "/setup", None, setup_body).await.status(),
        StatusCode::SEE_OTHER
    );
    let (admin_cookie, admin_csrf) = login_as(&app, "admin", "Rahasia123").await;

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
        "/admin/backup?msg=created_mirror_warn"
    );

    let warn_page = send_get(
        &app,
        "/admin/backup?msg=created_mirror_warn",
        Some(&admin_cookie),
    )
    .await;
    assert_eq!(warn_page.status(), StatusCode::OK);
    let warn_html = read_html(warn_page).await;
    assert!(
        warn_html.contains("alert-warning"),
        "backup page must render warning alert when mirror fails"
    );
    assert!(
        warn_html.contains("Cadangan lokal berhasil disimpan, tetapi salinan ke folder cadangan sekunder gagal. Periksa apakah flashdisk/drive terpasang."),
        "backup page must show mirror failure warning text"
    );

    let today_name = format!("clinic-{}.db", today_wib().replace('-', ""));
    let primary_path = backup_dir.join(&today_name);
    assert!(
        primary_path.exists(),
        "primary local backup must still succeed when secondary mirror is unavailable"
    );
    let primary_bytes = std::fs::read(&primary_path).expect("read primary backup");
    assert!(primary_bytes.starts_with(b"SQLite format 3\0"));

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'DB_BACKUP' AND entity_type = 'backup';",
    )
    .fetch_one(&pool)
    .await
    .expect("query audit_logs");
    assert_eq!(audit_count, 1);

    // Direct helper call confirms secondary failure surfaces as Err before non-fatal handling.
    let direct_err = mirror_backup_to_secondary(&primary_path, &unavailable_secondary, 30).await;
    assert!(
        direct_err.is_err(),
        "mirror_backup_to_secondary must return Err for unavailable secondary_dir"
    );

    pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backup_upload_limit_is_250_mb_and_error_mentions_250_mb() {
    assert_eq!(MAX_UPLOAD_BYTES, 250 * 1024 * 1024);
    assert!(validate_upload_size(MAX_UPLOAD_BYTES).is_ok());

    let err = validate_upload_size(MAX_UPLOAD_BYTES + 1)
        .expect_err("payload over 250 MB must be rejected");
    match err {
        AppError::Validation(msg) => {
            assert!(
                msg.contains("250 MB"),
                "expected error message to mention 250 MB, got: {msg}"
            );
            assert!(
                !msg.contains(" 50 MB"),
                "error message must not contain stale 50 MB limit: {msg}"
            );
        }
        other => panic!("expected AppError::Validation, got: {other:?}"),
    }
}

#[tokio::test]
async fn daily_maintenance_task_cleans_expired_sessions_and_mirrors_daily_backup() {
    let dir = make_temp_dir("daily-maintenance");
    let db_path = dir.join("clinic.db");
    let backup_dir = dir.join("backups");
    let secondary_dir = dir.join("secondary");

    let pool = init_pool(&db_path).await.expect("init file pool");
    sqlx::query(
        "INSERT INTO users (username, full_name, role, password_hash, is_active, created_at, updated_at)
         VALUES ('admin', 'Admin Uji', 'ADMIN', 'hash-unused', 1, '2026-12-22T09:00:00+07:00', '2026-12-22T09:00:00+07:00');",
    )
    .execute(&pool)
    .await
    .expect("seed user");
    let user_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin';")
        .fetch_one(&pool)
        .await
        .expect("query user id");

    create_session(
        &pool,
        UserId(user_id),
        "expired-hash-maint",
        "csrf-exp",
        &now_wib_plus_hours(-3),
    )
    .await
    .expect("seed expired session");
    create_session(
        &pool,
        UserId(user_id),
        "active-hash-maint",
        "csrf-act",
        &now_wib_plus_hours(6),
    )
    .await
    .expect("seed active session");

    spawn_daily_maintenance_task(
        pool.clone(),
        backup_dir.clone(),
        Some(secondary_dir.clone()),
    );

    let today_name = format!("clinic-{}.db", today_wib().replace('-', ""));
    let primary_path = backup_dir.join(&today_name);
    let secondary_path = secondary_dir.join(&today_name);

    let mut done = false;
    for _ in 0..80 {
        let remaining_sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions;")
            .fetch_one(&pool)
            .await
            .expect("count sessions");
        if remaining_sessions == 1 && primary_path.exists() && secondary_path.exists() {
            done = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(
        done,
        "daily maintenance task should clean expired session and mirror daily backup on startup"
    );

    let active_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE token_hash = 'active-hash-maint';")
            .fetch_one(&pool)
            .await
            .expect("check active session");
    assert_eq!(active_exists, 1);
    assert_eq!(
        std::fs::read(&primary_path).expect("read primary"),
        std::fs::read(&secondary_path).expect("read secondary")
    );

    pool.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}
