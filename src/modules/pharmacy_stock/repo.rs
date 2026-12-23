use chrono::NaiveDate;
use sqlx::{FromRow, SqlitePool};

use crate::domain::{now_wib, MedicineId, UserId};
use crate::error::AppError;

#[derive(Debug, Clone, FromRow)]
pub struct MedicineRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub unit: String,
    pub category: String,
    pub sell_price: i64,
    pub min_stock: i64,
    pub is_active: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct MedicineSummaryRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub unit: String,
    pub category: String,
    pub sell_price: i64,
    pub min_stock: i64,
    pub active_stock: i64,
    pub expired_stock: i64,
    pub nearest_expiry: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct BatchRow {
    pub id: i64,
    pub medicine_id: i64,
    pub batch_number: String,
    pub expiry_date: String,
    pub buy_price: i64,
    pub qty_initial: i64,
    pub qty_remaining: i64,
    pub received_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct ExpiringBatchRow {
    pub medicine_id: i64,
    pub medicine_name: String,
    pub unit: String,
    pub batch_number: String,
    pub expiry_date: String,
    pub qty_remaining: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct StockMovementRow {
    pub id: i64,
    pub batch_number: Option<String>,
    pub movement_type: String,
    pub qty_delta: i64,
    pub reference_type: String,
    pub reason: String,
    pub actor_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PharmacyAlertSummary {
    pub low_stock_count: i64,
    pub expiring_soon_count: i64,
    pub expired_stock_count: i64,
}

pub struct NewMedicineInput<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub unit: &'a str,
    pub category: &'a str,
    pub sell_price: i64,
    pub min_stock: i64,
}

pub struct UpdateMedicineInput<'a> {
    pub name: &'a str,
    pub unit: &'a str,
    pub category: &'a str,
    pub sell_price: i64,
    pub min_stock: i64,
}

pub struct StockInInput<'a> {
    pub batch_number: &'a str,
    pub expiry_date: &'a str,
    pub buy_price: i64,
    pub qty: i64,
}

pub struct StockAdjustInput<'a> {
    pub batch_id: i64,
    pub movement_type: &'a str,
    pub qty: i64,
    pub reason: &'a str,
}

pub fn format_medicine_code(seq: i64) -> String {
    format!("OB-{seq:03}")
}

pub fn validate_iso_date(raw: &str, label: &str) -> Result<(), AppError> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").map_err(|_| {
        AppError::Validation(format!("Format {label} tidak valid. Gunakan YYYY-MM-DD."))
    })?;
    Ok(())
}

pub async fn get_alert_summary(
    pool: &SqlitePool,
    today: &str,
    cutoff_60d: &str,
) -> Result<PharmacyAlertSummary, AppError> {
    let low_stock_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (
            SELECT m.id, m.min_stock,
                   COALESCE(SUM(CASE WHEN b.expiry_date >= ?1 THEN b.qty_remaining ELSE 0 END), 0) AS active_stock
            FROM medicines m
            LEFT JOIN medicine_batches b ON b.medicine_id = m.id
            WHERE m.is_active = 1
            GROUP BY m.id
            HAVING active_stock <= m.min_stock
        );",
    )
    .bind(today)
    .fetch_one(pool)
    .await?;

    let expiring_soon_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM medicine_batches
         WHERE qty_remaining > 0 AND expiry_date >= ?1 AND expiry_date <= ?2;",
    )
    .bind(today)
    .bind(cutoff_60d)
    .fetch_one(pool)
    .await?;

    let expired_stock_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM medicine_batches
         WHERE qty_remaining > 0 AND expiry_date < ?1;",
    )
    .bind(today)
    .fetch_one(pool)
    .await?;

    Ok(PharmacyAlertSummary {
        low_stock_count,
        expiring_soon_count,
        expired_stock_count,
    })
}

pub async fn list_medicines_with_stock(
    pool: &SqlitePool,
    today: &str,
) -> Result<Vec<MedicineSummaryRow>, AppError> {
    let rows = sqlx::query_as::<_, MedicineSummaryRow>(
        "SELECT m.id, m.code, m.name, m.unit, m.category, m.sell_price, m.min_stock,
                COALESCE(SUM(CASE WHEN b.expiry_date >= ?1 THEN b.qty_remaining ELSE 0 END), 0) AS active_stock,
                COALESCE(SUM(CASE WHEN b.expiry_date < ?1 THEN b.qty_remaining ELSE 0 END), 0) AS expired_stock,
                MIN(CASE WHEN b.qty_remaining > 0 AND b.expiry_date >= ?1 THEN b.expiry_date END) AS nearest_expiry
         FROM medicines m
         LEFT JOIN medicine_batches b ON b.medicine_id = m.id
         WHERE m.is_active = 1
         GROUP BY m.id
         ORDER BY m.name ASC;",
    )
    .bind(today)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_expiring_batches(
    pool: &SqlitePool,
    cutoff_60d: &str,
) -> Result<Vec<ExpiringBatchRow>, AppError> {
    let rows = sqlx::query_as::<_, ExpiringBatchRow>(
        "SELECT b.medicine_id, m.name AS medicine_name, m.unit, b.batch_number,
                b.expiry_date, b.qty_remaining
         FROM medicine_batches b
         INNER JOIN medicines m ON m.id = b.medicine_id
         WHERE b.qty_remaining > 0 AND b.expiry_date <= ?1
         ORDER BY b.expiry_date ASC, b.id ASC
         LIMIT 25;",
    )
    .bind(cutoff_60d)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_inactive_medicines(pool: &SqlitePool) -> Result<Vec<MedicineRow>, AppError> {
    let rows = sqlx::query_as::<_, MedicineRow>(
        "SELECT id, code, name, unit, category, sell_price, min_stock, is_active
         FROM medicines
         WHERE is_active = 0
         ORDER BY name ASC;",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_medicine(
    pool: &SqlitePool,
    medicine_id: MedicineId,
) -> Result<Option<MedicineRow>, AppError> {
    let row = sqlx::query_as::<_, MedicineRow>(
        "SELECT id, code, name, unit, category, sell_price, min_stock, is_active
         FROM medicines WHERE id = ?1;",
    )
    .bind(medicine_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn create_medicine(
    pool: &SqlitePool,
    input: NewMedicineInput<'_>,
    actor_id: UserId,
) -> Result<MedicineId, AppError> {
    if input.sell_price < 0 || input.min_stock < 0 {
        return Err(AppError::Validation(
            "Harga jual dan batas stok minimum tidak boleh negatif.".to_string(),
        ));
    }

    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let code = if input.code.trim().is_empty() {
        let max_id: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM medicines;")
            .fetch_one(&mut *tx)
            .await?;
        format_medicine_code(max_id + 1)
    } else {
        input.code.trim().to_ascii_uppercase()
    };

    let res = sqlx::query(
        "INSERT INTO medicines (code, name, unit, category, sell_price, min_stock, is_active, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7);",
    )
    .bind(&code)
    .bind(input.name)
    .bind(input.unit)
    .bind(input.category)
    .bind(input.sell_price)
    .bind(input.min_stock)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("Kode obat tersebut sudah digunakan.".to_string())
        }
        other => AppError::Database(other),
    })?;

    let med_id = res.last_insert_rowid();
    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'MEDICINE_CREATE', 'medicine', ?2, 'Master obat baru ditambahkan', ?3);",
    )
    .bind(actor_id.0)
    .bind(med_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(MedicineId(med_id))
}

pub async fn update_medicine(
    pool: &SqlitePool,
    medicine_id: MedicineId,
    input: UpdateMedicineInput<'_>,
    actor_id: UserId,
) -> Result<(), AppError> {
    let name = input.name.trim();
    let unit = input.unit.trim();
    if name.is_empty() || unit.is_empty() {
        return Err(AppError::Validation(
            "Nama obat dan satuan wajib diisi.".to_string(),
        ));
    }
    if input.sell_price < 0 || input.min_stock < 0 {
        return Err(AppError::Validation(
            "Harga jual dan batas stok minimum tidak boleh negatif.".to_string(),
        ));
    }
    let category = if input.category.trim().is_empty() {
        "Umum"
    } else {
        input.category.trim()
    };

    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let res = sqlx::query(
        "UPDATE medicines
         SET name = ?1, unit = ?2, category = ?3, sell_price = ?4, min_stock = ?5, updated_at = ?6
         WHERE id = ?7;",
    )
    .bind(name)
    .bind(unit)
    .bind(category)
    .bind(input.sell_price)
    .bind(input.min_stock)
    .bind(&now)
    .bind(medicine_id.0)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Data obat tidak ditemukan.".to_string()));
    }

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'MEDICINE_UPDATE', 'medicine', ?2, 'Master obat diperbarui', ?3);",
    )
    .bind(actor_id.0)
    .bind(medicine_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn set_medicine_active(
    pool: &SqlitePool,
    medicine_id: MedicineId,
    active: bool,
    actor_id: UserId,
) -> Result<(), AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let flag = if active { 1i64 } else { 0i64 };
    let res = sqlx::query("UPDATE medicines SET is_active = ?1, updated_at = ?2 WHERE id = ?3;")
        .bind(flag)
        .bind(&now)
        .bind(medicine_id.0)
        .execute(&mut *tx)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Data obat tidak ditemukan.".to_string()));
    }

    let (action, summary) = if active {
        ("MEDICINE_ACTIVATE", "Master obat diaktifkan kembali")
    } else {
        ("MEDICINE_DEACTIVATE", "Master obat dinonaktifkan")
    };

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, ?2, 'medicine', ?3, ?4, ?5);",
    )
    .bind(actor_id.0)
    .bind(action)
    .bind(medicine_id.0)
    .bind(summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn receive_stock_batch(
    pool: &SqlitePool,
    medicine_id: MedicineId,
    input: StockInInput<'_>,
    actor_id: UserId,
) -> Result<i64, AppError> {
    if input.qty <= 0 {
        return Err(AppError::Validation(
            "Jumlah stok masuk harus lebih dari 0.".to_string(),
        ));
    }
    if input.buy_price < 0 {
        return Err(AppError::Validation(
            "Harga beli tidak boleh negatif.".to_string(),
        ));
    }
    validate_iso_date(input.expiry_date, "tanggal kedaluwarsa")?;

    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let is_active: Option<i64> =
        sqlx::query_scalar("SELECT is_active FROM medicines WHERE id = ?1;")
            .bind(medicine_id.0)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(active_flag) = is_active else {
        return Err(AppError::NotFound("Data obat tidak ditemukan.".to_string()));
    };
    if active_flag != 1 {
        return Err(AppError::Conflict(
            "Obat sedang dinonaktifkan. Aktifkan kembali terlebih dahulu sebelum menambah stok."
                .to_string(),
        ));
    }

    let res = sqlx::query(
        "INSERT INTO medicine_batches (medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6);",
    )
    .bind(medicine_id.0)
    .bind(input.batch_number)
    .bind(input.expiry_date)
    .bind(input.buy_price)
    .bind(input.qty)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("Nomor batch tersebut sudah ada untuk obat ini.".to_string())
        }
        other => AppError::Database(other),
    })?;

    let batch_id = res.last_insert_rowid();
    sqlx::query(
        "INSERT INTO stock_movements (medicine_id, batch_id, movement_type, qty_delta, reference_type, reference_id, reason, created_by, created_at)
         VALUES (?1, ?2, 'STOCK_IN', ?3, 'restock', ?2, 'Stok masuk batch baru', ?4, ?5);",
    )
    .bind(medicine_id.0)
    .bind(batch_id)
    .bind(input.qty)
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'STOCK_IN', 'medicine', ?2, 'Stok masuk batch obat dicatat', ?3);",
    )
    .bind(actor_id.0)
    .bind(medicine_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(batch_id)
}

pub async fn adjust_stock(
    pool: &SqlitePool,
    medicine_id: MedicineId,
    input: StockAdjustInput<'_>,
    actor_id: UserId,
) -> Result<(), AppError> {
    if input.qty <= 0 {
        return Err(AppError::Validation(
            "Jumlah penyesuaian harus lebih dari 0.".to_string(),
        ));
    }
    if input.reason.trim().is_empty() {
        return Err(AppError::Validation(
            "Alasan penyesuaian stok wajib diisi.".to_string(),
        ));
    }
    let delta = match input.movement_type {
        "ADJUSTMENT_IN" => input.qty,
        "ADJUSTMENT_OUT" | "EXPIRED_OUT" => -input.qty,
        _ => {
            return Err(AppError::Validation(
                "Jenis penyesuaian stok tidak valid.".to_string(),
            ));
        }
    };

    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let remaining: Option<i64> = sqlx::query_scalar(
        "SELECT qty_remaining FROM medicine_batches WHERE id = ?1 AND medicine_id = ?2;",
    )
    .bind(input.batch_id)
    .bind(medicine_id.0)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(qty_remaining) = remaining else {
        return Err(AppError::NotFound(
            "Batch obat tidak ditemukan.".to_string(),
        ));
    };

    let next_qty = qty_remaining + delta;
    if next_qty < 0 {
        return Err(AppError::Conflict(format!(
            "Stok batch tidak mencukupi. Sisa saat ini: {qty_remaining}."
        )));
    }

    sqlx::query("UPDATE medicine_batches SET qty_remaining = ?1 WHERE id = ?2;")
        .bind(next_qty)
        .bind(input.batch_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO stock_movements (medicine_id, batch_id, movement_type, qty_delta, reference_type, reference_id, reason, created_by, created_at)
         VALUES (?1, ?2, ?3, ?4, 'opname', ?2, ?5, ?6, ?7);",
    )
    .bind(medicine_id.0)
    .bind(input.batch_id)
    .bind(input.movement_type)
    .bind(delta)
    .bind(input.reason.trim())
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'STOCK_ADJUST', 'medicine', ?2, 'Penyesuaian stok opname dicatat', ?3);",
    )
    .bind(actor_id.0)
    .bind(medicine_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn list_batches_for_medicine(
    pool: &SqlitePool,
    medicine_id: MedicineId,
) -> Result<Vec<BatchRow>, AppError> {
    let rows = sqlx::query_as::<_, BatchRow>(
        "SELECT id, medicine_id, batch_number, expiry_date, buy_price, qty_initial, qty_remaining, received_at
         FROM medicine_batches
         WHERE medicine_id = ?1
         ORDER BY expiry_date ASC, id ASC;",
    )
    .bind(medicine_id.0)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_movements_for_medicine(
    pool: &SqlitePool,
    medicine_id: MedicineId,
) -> Result<Vec<StockMovementRow>, AppError> {
    let rows = sqlx::query_as::<_, StockMovementRow>(
        "SELECT sm.id, b.batch_number, sm.movement_type, sm.qty_delta, sm.reference_type,
                sm.reason, u.full_name AS actor_name, sm.created_at
         FROM stock_movements sm
         LEFT JOIN medicine_batches b ON b.id = sm.batch_id
         INNER JOIN users u ON u.id = sm.created_by
         WHERE sm.medicine_id = ?1
         ORDER BY sm.id DESC
         LIMIT 50;",
    )
    .bind(medicine_id.0)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_medicine_code_and_validates_iso_date() {
        assert_eq!(format_medicine_code(1), "OB-001");
        assert_eq!(format_medicine_code(25), "OB-025");
        assert!(validate_iso_date("2027-06-30", "kedaluwarsa").is_ok());
        assert!(validate_iso_date("30-06-2027", "kedaluwarsa").is_err());
    }
}
