use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::domain::{
    now_wib, today_wib, InvoiceStatus, MedicineId, PatientId, PrescriptionStatus, UserId, VisitId,
    VisitStatus,
};
use crate::error::AppError;
use crate::modules::vitals_triage::repo::{validate_vitals_input, VitalsInput};

#[derive(Debug, Clone, FromRow)]
pub struct EmrQueueRow {
    pub visit_id: i64,
    pub queue_number: String,
    pub rm_number: String,
    pub patient_name: String,
    pub allergies: String,
    pub chief_complaint: String,
    pub status: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct EmrVisitDetailRow {
    pub visit_id: i64,
    pub queue_number: String,
    pub visit_date: String,
    pub status: String,
    pub chief_complaint: String,
    pub patient_id: i64,
    pub rm_number: String,
    pub patient_name: String,
    pub birth_date: String,
    pub gender: String,
    pub blood_type: String,
    pub allergies: String,
    pub has_vitals: i64,
    pub systolic_mmhg: Option<i64>,
    pub diastolic_mmhg: Option<i64>,
    pub heart_rate_bpm: Option<i64>,
    pub temperature_c: Option<f64>,
    pub respiratory_rate: Option<i64>,
    pub weight_kg: Option<f64>,
    pub height_cm: Option<f64>,
    pub spo2_pct: Option<i64>,
    pub vitals_notes: Option<String>,
    pub vitals_recorded_at: Option<String>,
    pub vitals_recorder_name: Option<String>,
    pub visit_doctor_name: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LatestSoapRow {
    pub revision_no: i64,
    pub subjective: String,
    pub objective: String,
    pub assessment: String,
    pub icd10_code: String,
    pub plan: String,
    pub created_at: String,
    pub doctor_name: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct TariffRow {
    pub id: i64,
    pub name: String,
    pub price: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct MedicineOptionRow {
    pub id: i64,
    pub name: String,
    pub unit: String,
    pub sell_price: i64,
    pub active_stock: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct ExistingRxItemRow {
    pub medicine_id: i64,
    pub qty: i64,
    pub dosage_instruction: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct PriorVisitRow {
    pub visit_id: i64,
    pub visit_date: String,
    pub doctor_name: Option<String>,
    pub subjective: Option<String>,
    pub objective: Option<String>,
    pub assessment: Option<String>,
    pub icd10_code: Option<String>,
    pub plan: Option<String>,
    pub systolic_mmhg: Option<i64>,
    pub diastolic_mmhg: Option<i64>,
    pub heart_rate_bpm: Option<i64>,
    pub temperature_c: Option<f64>,
    pub respiratory_rate: Option<i64>,
    pub weight_kg: Option<f64>,
    pub height_cm: Option<f64>,
    pub spo2_pct: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct HistoryRxItemRow {
    pub medicine_name: String,
    pub unit: String,
    pub qty: i64,
    pub dosage_instruction: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RxItemInput {
    pub medicine_id: MedicineId,
    pub qty: i64,
    pub dosage_instruction: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomServiceInput {
    pub name: String,
    pub price: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct ExistingServiceItemRow {
    pub item_ref_id: i64,
    pub item_name: String,
    pub unit_price: i64,
}

#[derive(Debug, Clone)]
pub struct EmrSaveInput {
    pub subjective: String,
    pub objective: String,
    pub assessment: String,
    pub icd10_code: String,
    pub plan: String,
    pub service_tariff_ids: Vec<i64>,
    pub custom_services: Vec<CustomServiceInput>,
    pub rx_items: Vec<RxItemInput>,
}

#[derive(Debug, Clone, FromRow)]
struct MedicinePriceRow {
    id: i64,
    name: String,
    sell_price: i64,
}

pub fn parse_tariff_ids(raw_ids: &[String]) -> Result<Vec<i64>, AppError> {
    let mut selected = Vec::new();
    for raw in raw_ids {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let id = trimmed
            .parse::<i64>()
            .map_err(|_| AppError::Validation("Pilihan tarif tindakan tidak valid.".to_string()))?;
        if id <= 0 {
            return Err(AppError::Validation(
                "Pilihan tarif tindakan tidak valid.".to_string(),
            ));
        }
        if !selected.contains(&id) {
            selected.push(id);
        }
    }
    Ok(selected)
}

pub fn parse_custom_service_rows(
    names: &[String],
    prices: &[String],
) -> Result<Vec<CustomServiceInput>, AppError> {
    if names.len() != prices.len() {
        return Err(AppError::Validation(
            "Data baris tindakan tidak lengkap. Silakan muat ulang halaman.".to_string(),
        ));
    }
    let mut items = Vec::new();
    for idx in 0..names.len() {
        let name = names[idx].trim();
        let price_raw = prices[idx].trim();
        if name.is_empty() && price_raw.is_empty() {
            continue;
        }
        let row_num = idx + 1;
        if name.is_empty() {
            return Err(AppError::Validation(format!(
                "Baris tindakan #{row_num}: nama tindakan atau jasa wajib diisi."
            )));
        }
        let price = if price_raw.is_empty() {
            return Err(AppError::Validation(format!(
                "Baris tindakan #{row_num}: tarif wajib diisi (isi 0 jika gratis)."
            )));
        } else {
            price_raw.parse::<i64>().map_err(|_| {
                AppError::Validation(format!(
                    "Baris tindakan #{row_num}: tarif harus berupa angka Rupiah bulat."
                ))
            })?
        };
        if price < 0 {
            return Err(AppError::Validation(format!(
                "Baris tindakan #{row_num}: tarif tidak boleh negatif."
            )));
        }
        items.push(CustomServiceInput {
            name: name.to_string(),
            price,
        });
    }
    Ok(items)
}

pub fn parse_rx_rows(
    med_ids: &[String],
    qtys: &[String],
    dosages: &[String],
) -> Result<Vec<RxItemInput>, AppError> {
    if med_ids.len() != qtys.len() || med_ids.len() != dosages.len() {
        return Err(AppError::Validation(
            "Data baris resep tidak lengkap atau tidak sejajar. Silakan muat ulang halaman."
                .to_string(),
        ));
    }
    let mut items = Vec::new();
    for idx in 0..med_ids.len() {
        let med_raw = med_ids[idx].trim();
        let qty_raw = qtys[idx].trim();
        let dosage_raw = dosages[idx].trim();

        if med_raw.is_empty() && qty_raw.is_empty() && dosage_raw.is_empty() {
            continue;
        }

        let row_num = idx + 1;
        let med_id = med_raw.parse::<i64>().map_err(|_| {
            AppError::Validation(format!(
                "Baris resep #{row_num}: pilih obat terlebih dahulu."
            ))
        })?;
        if med_id <= 0 {
            return Err(AppError::Validation(format!(
                "Baris resep #{row_num}: pilihan obat tidak valid."
            )));
        }

        let qty = qty_raw.parse::<i64>().map_err(|_| {
            AppError::Validation(format!(
                "Baris resep #{row_num}: jumlah obat harus berupa angka bulat positif."
            ))
        })?;
        if qty <= 0 {
            return Err(AppError::Validation(format!(
                "Baris resep #{row_num}: jumlah obat harus lebih dari 0."
            )));
        }

        if dosage_raw.is_empty() {
            return Err(AppError::Validation(format!(
                "Baris resep #{row_num}: aturan pakai obat wajib diisi."
            )));
        }

        items.push(RxItemInput {
            medicine_id: MedicineId(med_id),
            qty,
            dosage_instruction: dosage_raw.to_string(),
        });
    }
    Ok(items)
}

pub fn validate_emr_input(input: &EmrSaveInput) -> Result<(), AppError> {
    if input.assessment.trim().is_empty() {
        return Err(AppError::Validation(
            "Diagnosa / asesmen (A) wajib diisi.".to_string(),
        ));
    }
    for (idx, item) in input.rx_items.iter().enumerate() {
        let row_num = idx + 1;
        if item.medicine_id.0 <= 0 {
            return Err(AppError::Validation(format!(
                "Baris resep #{row_num}: pilihan obat tidak valid."
            )));
        }
        if item.qty <= 0 {
            return Err(AppError::Validation(format!(
                "Baris resep #{row_num}: jumlah obat harus lebih dari 0."
            )));
        }
        if item.dosage_instruction.trim().is_empty() {
            return Err(AppError::Validation(format!(
                "Baris resep #{row_num}: aturan pakai obat wajib diisi."
            )));
        }
    }
    Ok(())
}

pub fn format_invoice_number(date_compact: &str, seq: i64) -> String {
    format!("INV-{date_compact}-{seq:03}")
}

pub async fn list_emr_queue(
    pool: &SqlitePool,
    visit_date: &str,
) -> Result<Vec<EmrQueueRow>, AppError> {
    let rows = sqlx::query_as::<_, EmrQueueRow>(
        "SELECT v.id AS visit_id, v.queue_number, p.rm_number,
                p.full_name AS patient_name, p.allergies, v.chief_complaint, v.status
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         WHERE v.visit_date = ?1
           AND v.status IN ('VITALS_DONE', 'REGISTERED', 'EXAMINED')
         ORDER BY
            CASE v.status
                WHEN 'VITALS_DONE' THEN 1
                WHEN 'REGISTERED' THEN 2
                WHEN 'EXAMINED' THEN 3
                ELSE 4
            END,
            v.id ASC;",
    )
    .bind(visit_date)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_emr_visit_detail(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Option<EmrVisitDetailRow>, AppError> {
    let row = sqlx::query_as::<_, EmrVisitDetailRow>(
        "SELECT v.id AS visit_id, v.queue_number, v.visit_date, v.status, v.chief_complaint,
                p.id AS patient_id, p.rm_number, p.full_name AS patient_name,
                p.birth_date, p.gender, p.blood_type, p.allergies,
                CASE WHEN vt.id IS NOT NULL THEN 1 ELSE 0 END AS has_vitals,
                vt.systolic_mmhg, vt.diastolic_mmhg, vt.heart_rate_bpm, vt.temperature_c,
                vt.respiratory_rate, vt.weight_kg, vt.height_cm, vt.spo2_pct,
                vt.notes AS vitals_notes,
                vt.recorded_at AS vitals_recorded_at,
                u_vt.full_name AS vitals_recorder_name,
                u_doc.full_name AS visit_doctor_name
         FROM visits v
         INNER JOIN patients p ON p.id = v.patient_id
         LEFT JOIN vitals vt ON vt.visit_id = v.id
         LEFT JOIN users u_vt ON u_vt.id = vt.recorded_by
         LEFT JOIN users u_doc ON u_doc.id = v.doctor_id
         WHERE v.id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn get_latest_soap(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Option<LatestSoapRow>, AppError> {
    let row = sqlx::query_as::<_, LatestSoapRow>(
        "SELECT mr.revision_no, mr.subjective, mr.objective, mr.assessment, mr.icd10_code, mr.plan,
                mr.created_at, u.full_name AS doctor_name
         FROM medical_records mr
         LEFT JOIN users u ON u.id = mr.doctor_id
         WHERE mr.visit_id = ?1
         ORDER BY mr.revision_no DESC
         LIMIT 1;",
    )
    .bind(visit_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn count_soap_revisions(pool: &SqlitePool, visit_id: VisitId) -> Result<i64, AppError> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM medical_records WHERE visit_id = ?1;")
            .bind(visit_id.0)
            .fetch_one(pool)
            .await?;
    Ok(count)
}

pub async fn list_active_tariffs(pool: &SqlitePool) -> Result<Vec<TariffRow>, AppError> {
    let rows = sqlx::query_as::<_, TariffRow>(
        "SELECT id, name, price
         FROM service_tariffs
         WHERE is_active = 1
         ORDER BY id ASC;",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_existing_service_items(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Vec<ExistingServiceItemRow>, AppError> {
    let rows = sqlx::query_as::<_, ExistingServiceItemRow>(
        "SELECT ii.item_ref_id, ii.item_name, ii.unit_price
         FROM invoice_items ii
         INNER JOIN invoices i ON i.id = ii.invoice_id
         WHERE i.visit_id = ?1 AND ii.item_type = 'SERVICE'
         ORDER BY ii.id ASC;",
    )
    .bind(visit_id.0)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_medicine_options(
    pool: &SqlitePool,
    today: &str,
) -> Result<Vec<MedicineOptionRow>, AppError> {
    let rows = sqlx::query_as::<_, MedicineOptionRow>(
        "SELECT m.id, m.name, m.unit, m.sell_price,
                COALESCE(SUM(CASE WHEN b.expiry_date >= ?1 THEN b.qty_remaining ELSE 0 END), 0) AS active_stock
         FROM medicines m
         LEFT JOIN medicine_batches b ON b.medicine_id = m.id
         WHERE m.is_active = 1
         GROUP BY m.id
         ORDER BY m.name ASC, m.id ASC;",
    )
    .bind(today)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_existing_rx_items(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Vec<ExistingRxItemRow>, AppError> {
    let rows = sqlx::query_as::<_, ExistingRxItemRow>(
        "SELECT pi.medicine_id, pi.qty, pi.dosage_instruction
         FROM prescription_items pi
         INNER JOIN prescriptions pr ON pr.id = pi.prescription_id
         WHERE pr.visit_id = ?1 AND pr.status != 'CANCELLED'
         ORDER BY pi.id ASC;",
    )
    .bind(visit_id.0)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_rx_items_with_medicine(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Vec<HistoryRxItemRow>, AppError> {
    let rows = sqlx::query_as::<_, HistoryRxItemRow>(
        "SELECT m.name AS medicine_name, m.unit, pi.qty, pi.dosage_instruction
         FROM prescription_items pi
         INNER JOIN prescriptions pr ON pr.id = pi.prescription_id
         INNER JOIN medicines m ON m.id = pi.medicine_id
         WHERE pr.visit_id = ?1 AND pr.status != 'CANCELLED'
         ORDER BY pi.id ASC;",
    )
    .bind(visit_id.0)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_prescription_status(
    pool: &SqlitePool,
    visit_id: VisitId,
) -> Result<Option<String>, AppError> {
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM prescriptions WHERE visit_id = ?1 AND status != 'CANCELLED' LIMIT 1;",
    )
    .bind(visit_id.0)
    .fetch_optional(pool)
    .await?;
    Ok(status)
}

pub async fn list_prior_visits(
    pool: &SqlitePool,
    patient_id: PatientId,
    exclude_visit_id: VisitId,
) -> Result<Vec<PriorVisitRow>, AppError> {
    let rows = sqlx::query_as::<_, PriorVisitRow>(
        "SELECT v.id AS visit_id,
                v.visit_date,
                u_doc.full_name AS doctor_name,
                mr.subjective,
                mr.objective,
                mr.assessment,
                mr.icd10_code,
                mr.plan,
                vt.systolic_mmhg,
                vt.diastolic_mmhg,
                vt.heart_rate_bpm,
                vt.temperature_c,
                vt.respiratory_rate,
                vt.weight_kg,
                vt.height_cm,
                vt.spo2_pct
         FROM visits v
         LEFT JOIN medical_records mr
                ON mr.visit_id = v.id
               AND mr.revision_no = (
                   SELECT MAX(mr2.revision_no)
                   FROM medical_records mr2
                   WHERE mr2.visit_id = v.id
               )
         LEFT JOIN users u_doc ON u_doc.id = mr.doctor_id
         LEFT JOIN vitals vt ON vt.visit_id = v.id
         WHERE v.patient_id = ?1
           AND v.id != ?2
           AND v.status != 'CANCELLED'
           AND (mr.id IS NOT NULL OR vt.id IS NOT NULL)
         ORDER BY v.visit_date DESC, v.id DESC
         LIMIT 5;",
    )
    .bind(patient_id.0)
    .bind(exclude_visit_id.0)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

async fn load_tariffs_in_tx(
    tx: &mut SqliteConnection,
    tariff_ids: &[i64],
) -> Result<Vec<TariffRow>, AppError> {
    let mut resolved = Vec::with_capacity(tariff_ids.len());
    for &tariff_id in tariff_ids {
        let row = sqlx::query_as::<_, TariffRow>(
            "SELECT id, name, price
             FROM service_tariffs
             WHERE id = ?1 AND is_active = 1;",
        )
        .bind(tariff_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(tariff) = row else {
            return Err(AppError::Validation(
                "Tarif tindakan yang dipilih tidak ditemukan atau tidak aktif.".to_string(),
            ));
        };
        resolved.push(tariff);
    }
    Ok(resolved)
}

async fn load_medicines_in_tx(
    tx: &mut SqliteConnection,
    rx_items: &[RxItemInput],
) -> Result<Vec<(RxItemInput, MedicinePriceRow)>, AppError> {
    let mut resolved = Vec::with_capacity(rx_items.len());
    for item in rx_items {
        let row = sqlx::query_as::<_, MedicinePriceRow>(
            "SELECT id, name, sell_price
             FROM medicines
             WHERE id = ?1 AND is_active = 1;",
        )
        .bind(item.medicine_id.0)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(med) = row else {
            return Err(AppError::Validation(
                "Obat yang dipilih pada resep tidak ditemukan atau sudah tidak aktif.".to_string(),
            ));
        };
        resolved.push((item.clone(), med));
    }
    Ok(resolved)
}

async fn upsert_pending_prescription(
    tx: &mut SqliteConnection,
    visit_id: VisitId,
    actor_id: UserId,
    now: &str,
) -> Result<i64, AppError> {
    let existing: Option<(i64, String)> =
        sqlx::query_as("SELECT id, status FROM prescriptions WHERE visit_id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;

    match existing {
        Some((rx_id, status_raw)) => {
            let status = PrescriptionStatus::parse(&status_raw)
                .ok_or_else(|| AppError::Internal("Status resep tidak dikenali.".to_string()))?;
            match status {
                PrescriptionStatus::Pending => Ok(rx_id),
                PrescriptionStatus::Dispensed | PrescriptionStatus::Cancelled => {
                    Err(AppError::Conflict(
                        "Resep untuk kunjungan ini sudah diproses dan tidak dapat diubah."
                            .to_string(),
                    ))
                }
            }
        }
        None => {
            let result = sqlx::query(
                "INSERT INTO prescriptions (visit_id, status, created_by, created_at)
                 VALUES (?1, 'PENDING', ?2, ?3);",
            )
            .bind(visit_id.0)
            .bind(actor_id.0)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            Ok(result.last_insert_rowid())
        }
    }
}

async fn upsert_unpaid_invoice(
    tx: &mut SqliteConnection,
    visit_id: VisitId,
    today: &str,
    now: &str,
) -> Result<(i64, i64), AppError> {
    let existing: Option<(i64, String, i64)> =
        sqlx::query_as("SELECT id, status, discount_amount FROM invoices WHERE visit_id = ?1;")
            .bind(visit_id.0)
            .fetch_optional(&mut *tx)
            .await?;

    match existing {
        Some((invoice_id, status_raw, discount_amount)) => {
            let status = InvoiceStatus::parse(&status_raw)
                .ok_or_else(|| AppError::Internal("Status tagihan tidak dikenali.".to_string()))?;
            match status {
                InvoiceStatus::Unpaid => Ok((invoice_id, discount_amount)),
                InvoiceStatus::Void => Ok((invoice_id, 0)),
                InvoiceStatus::Paid => Err(AppError::Conflict(
                    "Tagihan kunjungan ini sudah lunas sehingga tidak dapat diubah.".to_string(),
                )),
            }
        }
        None => {
            let date_compact = today.replace('-', "");
            let prefix = format!("INV-{date_compact}-");
            let pattern = format!("{prefix}%");
            let existing_numbers: Vec<String> = sqlx::query_scalar(
                "SELECT invoice_number FROM invoices WHERE invoice_number LIKE ?1;",
            )
            .bind(&pattern)
            .fetch_all(&mut *tx)
            .await?;
            let next_seq = existing_numbers
                .iter()
                .filter_map(|num| num.strip_prefix(&prefix))
                .filter_map(|s| s.parse::<i64>().ok())
                .max()
                .unwrap_or(0)
                + 1;
            let invoice_number = format_invoice_number(&date_compact, next_seq);
            let result = sqlx::query(
                "INSERT INTO invoices (
                    invoice_number, visit_id, subtotal, discount_amount, total_amount,
                    paid_amount, change_amount, status, created_at
                 ) VALUES (?1, ?2, 0, 0, 0, 0, 0, 'UNPAID', ?3);",
            )
            .bind(&invoice_number)
            .bind(visit_id.0)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            Ok((result.last_insert_rowid(), 0))
        }
    }
}

pub async fn save_emr_and_rx(
    pool: &SqlitePool,
    visit_id: VisitId,
    input: &EmrSaveInput,
    actor_id: UserId,
) -> Result<i64, AppError> {
    validate_emr_input(input)?;
    let now = now_wib();
    let today = today_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let status_row: Option<(String,)> = sqlx::query_as("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id.0)
        .fetch_optional(&mut *tx)
        .await?;

    let Some((status_raw,)) = status_row else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };

    let current = VisitStatus::parse(&status_raw)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;
    match current {
        VisitStatus::Registered | VisitStatus::VitalsDone | VisitStatus::Examined => {}
        VisitStatus::Dispensed | VisitStatus::Paid | VisitStatus::Cancelled => {
            return Err(AppError::Conflict(
                "Rekam medis hanya dapat diubah sebelum obat diserahkan atau tagihan dibayar."
                    .to_string(),
            ));
        }
    }

    let tariffs = load_tariffs_in_tx(&mut tx, &input.service_tariff_ids).await?;
    let medicines = load_medicines_in_tx(&mut tx, &input.rx_items).await?;

    let next_rev: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(revision_no), 0) + 1 FROM medical_records WHERE visit_id = ?1;",
    )
    .bind(visit_id.0)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO medical_records (
            visit_id, revision_no, subjective, objective, assessment, icd10_code, plan,
            doctor_id, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9);",
    )
    .bind(visit_id.0)
    .bind(next_rev)
    .bind(input.subjective.trim())
    .bind(input.objective.trim())
    .bind(input.assessment.trim())
    .bind(input.icd10_code.trim())
    .bind(input.plan.trim())
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let next_status = if !medicines.is_empty() {
        let rx_id = upsert_pending_prescription(&mut tx, visit_id, actor_id, &now).await?;
        sqlx::query("DELETE FROM prescription_items WHERE prescription_id = ?1;")
            .bind(rx_id)
            .execute(&mut *tx)
            .await?;

        for (item, med) in &medicines {
            sqlx::query(
                "INSERT INTO prescription_items (
                    prescription_id, medicine_id, qty, dosage_instruction, unit_price_snapshot
                 ) VALUES (?1, ?2, ?3, ?4, ?5);",
            )
            .bind(rx_id)
            .bind(med.id)
            .bind(item.qty)
            .bind(item.dosage_instruction.trim())
            .bind(med.sell_price)
            .execute(&mut *tx)
            .await?;
        }
        VisitStatus::Examined
    } else {
        let existing_rx: Option<(i64, String)> =
            sqlx::query_as("SELECT id, status FROM prescriptions WHERE visit_id = ?1;")
                .bind(visit_id.0)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some((_, rx_status_raw)) = existing_rx {
            let rx_status = PrescriptionStatus::parse(&rx_status_raw)
                .ok_or_else(|| AppError::Internal("Status resep tidak dikenali.".to_string()))?;
            match rx_status {
                PrescriptionStatus::Pending => {
                    let cancel_res = sqlx::query(
                        "UPDATE prescriptions SET status = 'CANCELLED' WHERE visit_id = ?1 AND status = 'PENDING';",
                    )
                    .bind(visit_id.0)
                    .execute(&mut *tx)
                    .await?;
                    if cancel_res.rows_affected() != 1 {
                        return Err(AppError::Conflict(
                            "Status resep berubah saat diproses. Silakan muat ulang halaman."
                                .to_string(),
                        ));
                    }
                }
                PrescriptionStatus::Dispensed => {
                    return Err(AppError::Conflict(
                        "Resep untuk kunjungan ini sudah diserahkan sehingga tidak dapat dibatalkan."
                            .to_string(),
                    ));
                }
                PrescriptionStatus::Cancelled => {}
            }
        }
        VisitStatus::Dispensed
    };

    if current != next_status && !current.can_transition_to(next_status) {
        return Err(AppError::Conflict(
            "Perubahan status kunjungan tidak valid.".to_string(),
        ));
    }

    let visit_upd = sqlx::query(
        "UPDATE visits SET status = ?1, doctor_id = ?2, updated_at = ?3 WHERE id = ?4 AND status = ?5;",
    )
    .bind(next_status.as_str())
    .bind(actor_id.0)
    .bind(&now)
    .bind(visit_id.0)
    .bind(current.as_str())
    .execute(&mut *tx)
    .await?;
    if visit_upd.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Status kunjungan berubah saat disimpan. Silakan muat ulang halaman.".to_string(),
        ));
    }

    let (invoice_id, discount_amount) =
        upsert_unpaid_invoice(&mut tx, visit_id, &today, &now).await?;

    sqlx::query("DELETE FROM invoice_items WHERE invoice_id = ?1;")
        .bind(invoice_id)
        .execute(&mut *tx)
        .await?;

    let mut subtotal: i64 = 0;

    for tariff in &tariffs {
        subtotal = subtotal.checked_add(tariff.price).ok_or_else(|| {
            AppError::Validation("Total biaya melebihi batas yang didukung.".to_string())
        })?;
        sqlx::query(
            "INSERT INTO invoice_items (
                invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total
             ) VALUES (?1, 'SERVICE', ?2, ?3, 1, ?4, ?5);",
        )
        .bind(invoice_id)
        .bind(tariff.id)
        .bind(&tariff.name)
        .bind(tariff.price)
        .bind(tariff.price)
        .execute(&mut *tx)
        .await?;
    }

    for svc in &input.custom_services {
        subtotal = subtotal.checked_add(svc.price).ok_or_else(|| {
            AppError::Validation("Total biaya melebihi batas yang didukung.".to_string())
        })?;
        let trimmed_name = svc.name.trim();
        let matched_tariff_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM service_tariffs WHERE is_active = 1 AND lower(trim(name)) = lower(?1) LIMIT 1;",
        )
        .bind(trimmed_name)
        .fetch_optional(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO invoice_items (
                invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total
             ) VALUES (?1, 'SERVICE', ?2, ?3, 1, ?4, ?5);",
        )
        .bind(invoice_id)
        .bind(matched_tariff_id.unwrap_or(0))
        .bind(trimmed_name)
        .bind(svc.price)
        .bind(svc.price)
        .execute(&mut *tx)
        .await?;
    }

    for (item, med) in &medicines {
        let line_total = item.qty.checked_mul(med.sell_price).ok_or_else(|| {
            AppError::Validation("Total harga obat melebihi batas yang didukung.".to_string())
        })?;
        subtotal = subtotal.checked_add(line_total).ok_or_else(|| {
            AppError::Validation("Total biaya melebihi batas yang didukung.".to_string())
        })?;
        sqlx::query(
            "INSERT INTO invoice_items (
                invoice_id, item_type, item_ref_id, item_name, qty, unit_price, line_total
             ) VALUES (?1, 'MEDICINE', ?2, ?3, ?4, ?5, ?6);",
        )
        .bind(invoice_id)
        .bind(med.id)
        .bind(&med.name)
        .bind(item.qty)
        .bind(med.sell_price)
        .bind(line_total)
        .execute(&mut *tx)
        .await?;
    }

    let effective_discount = discount_amount.min(subtotal);
    let total_amount = subtotal - effective_discount;
    sqlx::query(
        "UPDATE invoices
         SET status = 'UNPAID', subtotal = ?1, discount_amount = ?2, total_amount = ?3
         WHERE id = ?4;",
    )
    .bind(subtotal)
    .bind(effective_discount)
    .bind(total_amount)
    .bind(invoice_id)
    .execute(&mut *tx)
    .await?;

    let (audit_action, audit_summary) = if next_rev == 1 {
        (
            "EMR_CREATE",
            "Rekam medis SOAP kunjungan disimpan".to_string(),
        )
    } else {
        (
            "EMR_REVISE",
            format!("Revisi rekam medis SOAP kunjungan ke-{next_rev} disimpan"),
        )
    };

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, ?2, 'visit', ?3, ?4, ?5);",
    )
    .bind(actor_id.0)
    .bind(audit_action)
    .bind(visit_id.0)
    .bind(&audit_summary)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(next_rev)
}

pub async fn upsert_vitals_from_emr(
    pool: &SqlitePool,
    visit_id: VisitId,
    input: &VitalsInput,
    actor_id: UserId,
) -> Result<(), AppError> {
    let now = now_wib();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let visit_row: Option<(String,)> = sqlx::query_as("SELECT status FROM visits WHERE id = ?1;")
        .bind(visit_id.0)
        .fetch_optional(&mut *tx)
        .await?;

    let Some((status_raw,)) = visit_row else {
        return Err(AppError::NotFound(
            "Data kunjungan tidak ditemukan.".to_string(),
        ));
    };

    let current = VisitStatus::parse(&status_raw)
        .ok_or_else(|| AppError::Internal("Status kunjungan tidak dikenali.".to_string()))?;

    match current {
        VisitStatus::Registered | VisitStatus::VitalsDone | VisitStatus::Examined => {}
        VisitStatus::Dispensed | VisitStatus::Paid | VisitStatus::Cancelled => {
            return Err(AppError::Conflict(
                "Tanda vital hanya dapat diperbarui sebelum obat diserahkan atau pembayaran selesai."
                    .to_string(),
            ));
        }
    }

    let has_emr_vital_metric = input.systolic_mmhg.is_some()
        || input.diastolic_mmhg.is_some()
        || input.heart_rate_bpm.is_some()
        || input.temperature_c.is_some()
        || input.respiratory_rate.is_some()
        || input.weight_kg.is_some()
        || input.height_cm.is_some()
        || input.spo2_pct.is_some()
        || !input.notes.trim().is_empty();
    if !has_emr_vital_metric {
        return Err(AppError::Validation(
            "Isi minimal satu angka tanda vital atau catatan pemeriksaan vital.".to_string(),
        ));
    }
    validate_vitals_input(input)?;

    sqlx::query(
        "INSERT INTO vitals (
            visit_id, systolic_mmhg, diastolic_mmhg, heart_rate_bpm, temperature_c,
            respiratory_rate, weight_kg, height_cm, spo2_pct, notes, recorded_by, recorded_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(visit_id) DO UPDATE SET
            systolic_mmhg = excluded.systolic_mmhg,
            diastolic_mmhg = excluded.diastolic_mmhg,
            heart_rate_bpm = excluded.heart_rate_bpm,
            temperature_c = excluded.temperature_c,
            respiratory_rate = excluded.respiratory_rate,
            weight_kg = excluded.weight_kg,
            height_cm = excluded.height_cm,
            spo2_pct = excluded.spo2_pct,
            notes = excluded.notes,
            recorded_by = excluded.recorded_by,
            recorded_at = excluded.recorded_at;",
    )
    .bind(visit_id.0)
    .bind(input.systolic_mmhg)
    .bind(input.diastolic_mmhg)
    .bind(input.heart_rate_bpm)
    .bind(input.temperature_c)
    .bind(input.respiratory_rate)
    .bind(input.weight_kg)
    .bind(input.height_cm)
    .bind(input.spo2_pct)
    .bind(input.notes.trim())
    .bind(actor_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    if current == VisitStatus::Registered && current.can_transition_to(VisitStatus::VitalsDone) {
        let upd = sqlx::query(
            "UPDATE visits SET status = 'VITALS_DONE', updated_at = ?1 WHERE id = ?2 AND status = 'REGISTERED';",
        )
        .bind(&now)
        .bind(visit_id.0)
        .execute(&mut *tx)
        .await?;
        if upd.rows_affected() != 1 {
            return Err(AppError::Conflict(
                "Status kunjungan berubah saat menyimpan tanda vital. Silakan muat ulang halaman."
                    .to_string(),
            ));
        }
    }

    sqlx::query(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, summary, created_at)
         VALUES (?1, 'VITALS_RECORD', 'visit', ?2, 'Tanda vital dicatat/diperbarui dari ruang dokter', ?3);",
    )
    .bind(actor_id.0)
    .bind(visit_id.0)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rx_rows_and_ignores_fully_empty_rows() {
        let meds = vec!["".to_string(), "1".to_string(), "".to_string()];
        let qtys = vec!["".to_string(), "10".to_string(), " ".to_string()];
        let dosages = vec![
            " ".to_string(),
            "3x1 sesudah makan".to_string(),
            "".to_string(),
        ];
        let parsed = parse_rx_rows(&meds, &qtys, &dosages).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].medicine_id, MedicineId(1));
        assert_eq!(parsed[0].qty, 10);
        assert_eq!(parsed[0].dosage_instruction, "3x1 sesudah makan");
    }

    #[test]
    fn rejects_invalid_rx_rows() {
        assert!(
            parse_rx_rows(&["1".to_string()], &["0".to_string()], &["3x1".to_string()]).is_err()
        );
        assert!(parse_rx_rows(
            &["1".to_string()],
            &["-2".to_string()],
            &["3x1".to_string()]
        )
        .is_err());
        assert!(parse_rx_rows(&["1".to_string()], &["5".to_string()], &["".to_string()]).is_err());
        assert!(
            parse_rx_rows(&["".to_string()], &["5".to_string()], &["3x1".to_string()]).is_err()
        );
        assert!(parse_rx_rows(
            &["abc".to_string()],
            &["5".to_string()],
            &["3x1".to_string()]
        )
        .is_err());
        assert!(parse_rx_rows(
            &["1".to_string(), "2".to_string()],
            &["5".to_string()],
            &["3x1".to_string(), "2x1".to_string()]
        )
        .is_err());
    }

    #[test]
    fn parses_and_deduplicates_tariff_ids() {
        let raw = vec![
            "2".to_string(),
            "".to_string(),
            "1".to_string(),
            "2".to_string(),
        ];
        assert_eq!(parse_tariff_ids(&raw).unwrap(), vec![2, 1]);
        assert!(parse_tariff_ids(&["0".to_string()]).is_err());
        assert!(parse_tariff_ids(&["xyz".to_string()]).is_err());
    }

    #[test]
    fn validates_assessment_non_empty() {
        let input = EmrSaveInput {
            subjective: "Demam".to_string(),
            objective: "".to_string(),
            assessment: "   ".to_string(),
            icd10_code: "".to_string(),
            plan: "".to_string(),
            service_tariff_ids: Vec::new(),
            custom_services: Vec::new(),
            rx_items: Vec::new(),
        };
        assert!(validate_emr_input(&input).is_err());
    }

    #[test]
    fn parses_custom_service_rows_and_rejects_invalid() {
        let names = vec![
            "".to_string(),
            "Konsultasi Dokter Umum".to_string(),
            "Kontrol Gratis".to_string(),
        ];
        let prices = vec!["".to_string(), "50000".to_string(), "0".to_string()];
        let parsed = parse_custom_service_rows(&names, &prices).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "Konsultasi Dokter Umum");
        assert_eq!(parsed[0].price, 50000);
        assert_eq!(parsed[1].name, "Kontrol Gratis");
        assert_eq!(parsed[1].price, 0);

        assert!(parse_custom_service_rows(&["Nebulizer".to_string()], &[" ".to_string()]).is_err());
        assert!(parse_custom_service_rows(&["Jasa".to_string()], &["-1000".to_string()]).is_err());
        assert!(parse_custom_service_rows(&["Jasa".to_string()], &["abc".to_string()]).is_err());
        assert!(parse_custom_service_rows(&["".to_string()], &["50000".to_string()]).is_err());
    }

    #[test]
    fn formats_invoice_number_with_padding() {
        assert_eq!(format_invoice_number("20261222", 1), "INV-20261222-001");
        assert_eq!(format_invoice_number("20261222", 42), "INV-20261222-042");
    }
}
