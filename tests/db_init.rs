use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use apps_adm_medic::db::{init_memory_pool, init_pool};

fn temp_db_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!("apps_adm_medic_{label}_{nanos}.db"))
}

#[tokio::test]
async fn file_pool_enables_wal_fk_and_busy_timeout() {
    let path = temp_db_path("pragmas");
    let pool = init_pool(&path).await.expect("init file pool");

    let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode;")
        .fetch_one(&pool)
        .await
        .expect("query journal_mode");
    assert_eq!(journal_mode.to_lowercase(), "wal");

    let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys;")
        .fetch_one(&pool)
        .await
        .expect("query foreign_keys");
    assert_eq!(foreign_keys, 1);

    let busy_timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout;")
        .fetch_one(&pool)
        .await
        .expect("query busy_timeout");
    assert_eq!(busy_timeout, 5000);

    pool.close().await;
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("db-wal"));
    let _ = std::fs::remove_file(path.with_extension("db-shm"));
}

#[tokio::test]
async fn memory_pool_creates_all_tables_indexes_and_enforces_fk() {
    let pool = init_memory_pool().await.expect("init memory pool");

    let expected_tables = [
        "clinic_settings",
        "users",
        "sessions",
        "audit_logs",
        "patients",
        "visits",
        "vitals",
        "medical_records",
        "medicines",
        "medicine_batches",
        "prescriptions",
        "prescription_items",
        "stock_movements",
        "service_tariffs",
        "invoices",
        "invoice_items",
        "medical_letters",
    ];
    for table in expected_tables {
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1;",
        )
        .bind(table)
        .fetch_one(&pool)
        .await
        .expect("query table");
        assert_eq!(exists, 1, "missing table: {table}");
    }

    let expected_indexes = [
        "idx_patients_name",
        "idx_patients_phone",
        "idx_visits_date_status",
        "idx_visits_patient",
        "idx_batches_fefo",
        "idx_invoices_paid_at",
        "idx_audit_created_at",
    ];
    for index in expected_indexes {
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1;",
        )
        .bind(index)
        .fetch_one(&pool)
        .await
        .expect("query index");
        assert_eq!(exists, 1, "missing index: {index}");
    }

    let fts_exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'patients_fts';",
    )
    .fetch_one(&pool)
    .await
    .expect("query patients_fts");
    assert_eq!(fts_exists, 1, "missing virtual table: patients_fts");

    for trigger in ["patients_fts_ai", "patients_fts_ad", "patients_fts_au"] {
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name = ?1;",
        )
        .bind(trigger)
        .fetch_one(&pool)
        .await
        .expect("query trigger");
        assert_eq!(exists, 1, "missing trigger: {trigger}");
    }

    sqlx::query("INSERT INTO patients_fts(patients_fts) VALUES('integrity-check');")
        .execute(&pool)
        .await
        .expect("patients_fts integrity-check must succeed");

    let fk_res = sqlx::query(
        "INSERT INTO visits (visit_date, queue_number, patient_id, status, created_by, created_at, updated_at)
         VALUES ('2026-12-22', 'A-001', 99999, 'REGISTERED', 99999, '2026-12-22T09:00:00+07:00', '2026-12-22T09:00:00+07:00');",
    )
    .execute(&pool)
    .await;
    assert!(
        fk_res.is_err(),
        "foreign key constraint must reject invalid patient_id/created_by"
    );
}
