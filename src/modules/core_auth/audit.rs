use sqlx::SqlitePool;

use crate::domain::{now_wib, UserId};
use crate::error::AppError;

pub async fn record_audit(
    pool: &SqlitePool,
    user_id: Option<UserId>,
    action: &str,
    entity_type: &str,
    entity_id: Option<i64>,
    summary: &str,
) -> Result<(), AppError> {
    let now = now_wib();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6);",
    )
    .bind(user_id.map(|id| id.0))
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(summary)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}
