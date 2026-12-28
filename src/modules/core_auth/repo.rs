use sqlx::{FromRow, SqlitePool};

use crate::domain::{now_wib, Role, UserId};
use crate::error::AppError;

#[derive(Debug, Clone, FromRow)]
pub struct ClinicSettings {
    pub clinic_name: String,
    pub doctor_name: String,
    pub doctor_sip: String,
    pub address: String,
    pub phone: String,
    pub receipt_footer: String,
    pub thermal_width_mm: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserRow {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub password_hash: String,
    pub is_active: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserSummaryRow {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub is_active: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct SessionUserRow {
    pub user_id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub csrf_token: String,
}

pub struct SetupData<'a> {
    pub clinic_name: &'a str,
    pub doctor_name: &'a str,
    pub doctor_sip: &'a str,
    pub address: &'a str,
    pub phone: &'a str,
    pub thermal_width_mm: i64,
    pub admin_username: &'a str,
    pub admin_full_name: &'a str,
    pub admin_password_hash: &'a str,
}

pub async fn count_users(pool: &SqlitePool) -> Result<i64, AppError> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users;")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

pub async fn get_clinic_settings(pool: &SqlitePool) -> Result<Option<ClinicSettings>, AppError> {
    let row = sqlx::query_as::<_, ClinicSettings>(
        "SELECT clinic_name, doctor_name, doctor_sip, address, phone, receipt_footer, thermal_width_mm, updated_at
         FROM clinic_settings WHERE id = 1;",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub struct ClinicSettingsInput<'a> {
    pub clinic_name: &'a str,
    pub doctor_name: &'a str,
    pub doctor_sip: &'a str,
    pub address: &'a str,
    pub phone: &'a str,
    pub receipt_footer: &'a str,
    pub thermal_width_mm: i64,
}

pub async fn upsert_clinic_settings(
    pool: &SqlitePool,
    input: ClinicSettingsInput<'_>,
    actor_id: UserId,
) -> Result<(), AppError> {
    let now = now_wib();
    let mut tx = pool.begin().await?;

    sqlx::query(
        "INSERT INTO clinic_settings (id, clinic_name, doctor_name, doctor_sip, address, phone, receipt_footer, thermal_width_mm, updated_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
           clinic_name = excluded.clinic_name,
           doctor_name = excluded.doctor_name,
           doctor_sip = excluded.doctor_sip,
           address = excluded.address,
           phone = excluded.phone,
           receipt_footer = excluded.receipt_footer,
           thermal_width_mm = excluded.thermal_width_mm,
           updated_at = excluded.updated_at;",
    )
    .bind(input.clinic_name)
    .bind(input.doctor_name)
    .bind(input.doctor_sip)
    .bind(input.address)
    .bind(input.phone)
    .bind(input.receipt_footer)
    .bind(input.thermal_width_mm)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'CLINIC_SETTINGS_UPDATE', 'clinic_settings', 1, 'Profil klinik diperbarui', ?2);",
    )
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn create_initial_setup(
    pool: &SqlitePool,
    data: SetupData<'_>,
) -> Result<UserId, AppError> {
    let now = now_wib();
    let mut tx = pool.begin().await?;

    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users;")
        .fetch_one(&mut *tx)
        .await?;
    if existing > 0 {
        return Err(AppError::Conflict(
            "Setup awal sudah pernah dilakukan. Silakan masuk melalui halaman Masuk.".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO clinic_settings (id, clinic_name, doctor_name, doctor_sip, address, phone, receipt_footer, thermal_width_mm, updated_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, 'Semoga lekas sembuh', ?6, ?7);",
    )
    .bind(data.clinic_name)
    .bind(data.doctor_name)
    .bind(data.doctor_sip)
    .bind(data.address)
    .bind(data.phone)
    .bind(data.thermal_width_mm)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let res = sqlx::query(
        "INSERT INTO users (username, full_name, role, password_hash, is_active, created_at, updated_at)
         VALUES (?1, ?2, 'ADMIN', ?3, 1, ?4, ?4);",
    )
    .bind(data.admin_username)
    .bind(data.admin_full_name)
    .bind(data.admin_password_hash)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let user_id = res.last_insert_rowid();

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'SETUP_INIT', 'clinic_settings', 1, 'Setup awal klinik dan akun Admin pertama dibuat', ?2);",
    )
    .bind(user_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(UserId(user_id))
}

pub async fn find_user_by_username(
    pool: &SqlitePool,
    username: &str,
) -> Result<Option<UserRow>, AppError> {
    let row = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, full_name, role, password_hash, is_active
         FROM users WHERE username = ?1;",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn list_users(pool: &SqlitePool) -> Result<Vec<UserSummaryRow>, AppError> {
    let rows = sqlx::query_as::<_, UserSummaryRow>(
        "SELECT id, username, full_name, role, is_active, created_at
         FROM users ORDER BY id ASC;",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn create_user(
    pool: &SqlitePool,
    username: &str,
    full_name: &str,
    role: Role,
    password_hash: &str,
    actor_id: UserId,
) -> Result<UserId, AppError> {
    let now = now_wib();
    let mut tx = pool.begin().await?;

    let res = sqlx::query(
        "INSERT INTO users (username, full_name, role, password_hash, is_active, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5);",
    )
    .bind(username)
    .bind(full_name)
    .bind(role.as_str())
    .bind(password_hash)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("Nama pengguna tersebut sudah digunakan. Pilih nama pengguna lain.".to_string())
        }
        other => AppError::Database(other),
    })?;

    let new_user_id = res.last_insert_rowid();
    let summary = format!("Akun staf baru dibuat dengan peran {}", role.as_str());

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'USER_CREATE', 'user', ?2, ?3, ?4);",
    )
    .bind(actor_id.0)
    .bind(new_user_id)
    .bind(summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(UserId(new_user_id))
}

pub async fn toggle_user_active(
    pool: &SqlitePool,
    target_user_id: UserId,
    actor_id: UserId,
) -> Result<bool, AppError> {
    let now = now_wib();
    let mut tx = pool.begin().await?;

    let current: Option<i64> = sqlx::query_scalar("SELECT is_active FROM users WHERE id = ?1;")
        .bind(target_user_id.0)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(is_active) = current else {
        return Err(AppError::NotFound("Akun staf tidak ditemukan.".to_string()));
    };

    let next_active = if is_active == 1 { 0 } else { 1 };
    sqlx::query("UPDATE users SET is_active = ?1, updated_at = ?2 WHERE id = ?3;")
        .bind(next_active)
        .bind(&now)
        .bind(target_user_id.0)
        .execute(&mut *tx)
        .await?;

    if next_active == 0 {
        sqlx::query("DELETE FROM sessions WHERE user_id = ?1;")
            .bind(target_user_id.0)
            .execute(&mut *tx)
            .await?;
    }

    let summary = if next_active == 1 {
        "Akun staf diaktifkan kembali"
    } else {
        "Akun staf dinonaktifkan dan sesi aktif dicabut"
    };
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'USER_TOGGLE_ACTIVE', 'user', ?2, ?3, ?4);",
    )
    .bind(actor_id.0)
    .bind(target_user_id.0)
    .bind(summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(next_active == 1)
}

pub async fn reset_user_password(
    pool: &SqlitePool,
    target_user_id: UserId,
    new_password_hash: &str,
    actor_id: UserId,
) -> Result<String, AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let target_username: Option<String> =
        sqlx::query_scalar("SELECT username FROM users WHERE id = ?1;")
            .bind(target_user_id.0)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(username) = target_username else {
        return Err(AppError::NotFound("Akun staf tidak ditemukan.".to_string()));
    };

    sqlx::query("UPDATE users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3;")
        .bind(new_password_hash)
        .bind(&now)
        .bind(target_user_id.0)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM sessions WHERE user_id = ?1;")
        .bind(target_user_id.0)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'USER_PASSWORD_RESET', 'user', ?2, 'Kata sandi staf direset dan sesi aktif dicabut', ?3);",
    )
    .bind(actor_id.0)
    .bind(target_user_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(username)
}

pub async fn reset_admin_password_cli(
    pool: &SqlitePool,
    username: Option<&str>,
    new_password_hash: &str,
) -> Result<String, AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let row: Option<(i64, String)> = match username {
        Some(raw) => {
            let normalized = raw.trim().to_ascii_lowercase();
            sqlx::query_as("SELECT id, username FROM users WHERE username = ?1 AND role = 'ADMIN';")
                .bind(&normalized)
                .fetch_optional(&mut *tx)
                .await?
        }
        None => {
            sqlx::query_as(
                "SELECT id, username FROM users WHERE role = 'ADMIN' ORDER BY id ASC LIMIT 1;",
            )
            .fetch_optional(&mut *tx)
            .await?
        }
    };
    let Some((admin_id, admin_username)) = row else {
        return Err(AppError::NotFound(
            "Akun Admin tidak ditemukan.".to_string(),
        ));
    };

    sqlx::query(
        "UPDATE users SET password_hash = ?1, is_active = 1, updated_at = ?2 WHERE id = ?3;",
    )
    .bind(new_password_hash)
    .bind(&now)
    .bind(admin_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM sessions WHERE user_id = ?1;")
        .bind(admin_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'ADMIN_PASSWORD_RESET_CLI', 'user', ?2, 'Reset kata sandi akun Admin melalui CLI lokal PC server', ?3);",
    )
    .bind(admin_id)
    .bind(admin_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(admin_username)
}

pub async fn create_session(
    pool: &SqlitePool,
    user_id: UserId,
    token_hash: &str,
    csrf_token: &str,
    expires_at: &str,
) -> Result<(), AppError> {
    let now = now_wib();
    sqlx::query(
        "INSERT INTO sessions (user_id, token_hash, csrf_token, expires_at, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5);",
    )
    .bind(user_id.0)
    .bind(token_hash)
    .bind(csrf_token)
    .bind(expires_at)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find_valid_session_by_hash(
    pool: &SqlitePool,
    token_hash: &str,
    now_iso: &str,
) -> Result<Option<SessionUserRow>, AppError> {
    let row = sqlx::query_as::<_, SessionUserRow>(
        "SELECT s.user_id, u.username, u.full_name, u.role, s.csrf_token
         FROM sessions s
         INNER JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ?1 AND s.expires_at > ?2 AND u.is_active = 1;",
    )
    .bind(token_hash)
    .bind(now_iso)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn delete_session_by_hash(pool: &SqlitePool, token_hash: &str) -> Result<(), AppError> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?1;")
        .bind(token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn delete_expired_sessions(pool: &SqlitePool) -> Result<u64, AppError> {
    let now = now_wib();
    let res = sqlx::query("DELETE FROM sessions WHERE expires_at < ?1;")
        .bind(&now)
        .execute(pool)
        .await?;
    let deleted_count = res.rows_affected();
    if deleted_count > 0 {
        tracing::info!(deleted_count, "sesi kedaluwarsa dibersihkan");
    }
    Ok(deleted_count)
}
