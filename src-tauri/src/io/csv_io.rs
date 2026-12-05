use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::domain::ProductInput;
use crate::error::AppError;
use crate::io::fetch_valuation_rows;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CsvRowError {
    pub row: usize,
    pub sku: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CsvImportSummary {
    pub total_rows: usize,
    pub imported_count: usize,
    pub failed_count: usize,
    pub errors: Vec<CsvRowError>,
}

#[derive(Debug, Deserialize)]
struct CsvProductRow {
    sku: String,
    #[serde(default)]
    barcode: Option<String>,
    name: String,
    #[serde(default)]
    category: String,
    #[serde(default = "default_unit")]
    unit: String,
    cost_price: i64,
    sell_price: i64,
    #[serde(default)]
    lead_time_days: i64,
}

fn default_unit() -> String {
    "pcs".to_owned()
}

fn normalize_csv_content(csv_content: &str) -> String {
    csv_content
        .strip_prefix('\u{feff}')
        .unwrap_or(csv_content)
        .replace("\r\n", "\n")
}

fn compute_sha256_hex(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Parses and imports products from CSV text inside an ACID transaction using per-row savepoints
/// so invalid or duplicate rows are reported cleanly without aborting valid rows.
/// Automatically rejects re-importing a file with matching `(lower(file_name), content_hash)`.
///
/// Expected header columns: `sku,barcode,name,category,unit,cost_price,sell_price,lead_time_days`.
///
/// # Errors
/// Returns `AppError::Validation`, `AppError::DuplicateCsvImport`, `AppError::Csv`, or `AppError::Database`.
pub async fn import_products_csv(
    pool: &SqlitePool,
    file_name: &str,
    csv_content: &str,
) -> Result<CsvImportSummary, AppError> {
    let clean_file_name = file_name.trim();
    if clean_file_name.is_empty() {
        return Err(AppError::Validation(
            "Nama file CSV tidak boleh kosong".to_owned(),
        ));
    }

    let normalized = normalize_csv_content(csv_content);
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("File CSV kosong".to_owned()));
    }

    let content_hash = compute_sha256_hex(&normalized);

    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(trimmed.as_bytes());

    let raw_headers = reader.headers()?.clone();
    let normalized_headers: Vec<String> = raw_headers
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let headers = csv::StringRecord::from(normalized_headers);
    reader.set_headers(headers.clone());

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let existing_imported_at: Option<String> = sqlx::query_scalar(
        "SELECT imported_at
         FROM csv_import_logs
         WHERE lower(file_name) = lower(?) AND content_hash = ?
         LIMIT 1",
    )
    .bind(clean_file_name)
    .bind(&content_hash)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(imported_at) = existing_imported_at {
        return Err(AppError::DuplicateCsvImport(format!(
            "Impor ditolak otomatis: file '{clean_file_name}' dengan isi yang sama sudah pernah diimpor pada {imported_at}."
        )));
    }

    let mut total_rows = 0_usize;
    let mut imported_count = 0_usize;
    let mut errors = Vec::new();

    for (idx, record_result) in reader.records().enumerate() {
        total_rows += 1;
        let row_num = idx + 2;

        let record = match record_result {
            Ok(rec) => rec,
            Err(err) => {
                errors.push(CsvRowError {
                    row: row_num,
                    sku: String::new(),
                    error: format!("Format CSV tidak valid: {err}"),
                });
                continue;
            }
        };

        let raw_sku = record.get(0).unwrap_or("").trim().to_owned();
        let parsed: CsvProductRow = match record.deserialize(Some(&headers)) {
            Ok(row) => row,
            Err(err) => {
                errors.push(CsvRowError {
                    row: row_num,
                    sku: raw_sku,
                    error: format!("Kolom tidak sesuai: {err}"),
                });
                continue;
            }
        };

        let input = match (ProductInput {
            sku: parsed.sku,
            barcode: parsed.barcode,
            name: parsed.name,
            category: parsed.category,
            unit: if parsed.unit.trim().is_empty() {
                "pcs".to_owned()
            } else {
                parsed.unit
            },
            cost_price: parsed.cost_price,
            sell_price: parsed.sell_price,
            lead_time_days: parsed.lead_time_days,
            supplier_id: None,
        })
        .validated()
        {
            Ok(valid) => valid,
            Err(err) => {
                errors.push(CsvRowError {
                    row: row_num,
                    sku: raw_sku,
                    error: err.to_string(),
                });
                continue;
            }
        };

        sqlx::query("SAVEPOINT sp_import_row")
            .execute(&mut *tx)
            .await?;

        let insert_res = sqlx::query(
            "INSERT INTO products (
                 sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id
             )
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, NULL)",
        )
        .bind(&input.sku)
        .bind(&input.barcode)
        .bind(&input.name)
        .bind(&input.category)
        .bind(&input.unit)
        .bind(input.cost_price)
        .bind(input.sell_price)
        .bind(input.lead_time_days)
        .execute(&mut *tx)
        .await;

        match insert_res {
            Ok(_) => {
                sqlx::query("RELEASE SAVEPOINT sp_import_row")
                    .execute(&mut *tx)
                    .await?;
                imported_count += 1;
            }
            Err(err) => {
                sqlx::query("ROLLBACK TO SAVEPOINT sp_import_row")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("RELEASE SAVEPOINT sp_import_row")
                    .execute(&mut *tx)
                    .await?;
                errors.push(CsvRowError {
                    row: row_num,
                    sku: input.sku,
                    error: format!("Gagal simpan (kemungkinan SKU duplikat): {err}"),
                });
            }
        }
    }

    let failed_count = errors.len();
    if imported_count > 0 {
        let imported_i64 = i64::try_from(imported_count)
            .map_err(|_| AppError::Internal("Overflow jumlah baris impor CSV".to_owned()))?;
        let failed_i64 = i64::try_from(failed_count)
            .map_err(|_| AppError::Internal("Overflow jumlah baris gagal CSV".to_owned()))?;

        sqlx::query(
            "INSERT INTO csv_import_logs (file_name, content_hash, imported_rows, failed_rows)
             VALUES (?, ?, ?, ?)",
        )
        .bind(clean_file_name)
        .bind(&content_hash)
        .bind(imported_i64)
        .bind(failed_i64)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(CsvImportSummary {
        total_rows,
        imported_count,
        failed_count,
        errors,
    })
}

/// Exports product catalog and inventory valuation (`current_stock * cost_price`) to CSV.
///
/// # Errors
/// Returns `AppError::Database`, `AppError::Csv`, or `AppError::Io`.
pub async fn export_inventory_valuation_csv(
    pool: &SqlitePool,
    out_path: &Path,
) -> Result<PathBuf, AppError> {
    let rows = fetch_valuation_rows(pool).await?;
    let mut writer = csv::Writer::from_path(out_path)?;
    writer.write_record([
        "sku",
        "barcode",
        "name",
        "category",
        "unit",
        "current_stock",
        "cost_price",
        "sell_price",
        "asset_value",
    ])?;

    for row in rows {
        writer.write_record([
            row.sku,
            row.barcode.unwrap_or_default(),
            row.name,
            row.category,
            row.unit,
            row.current_stock.to_string(),
            row.cost_price.to_string(),
            row.sell_price.to_string(),
            row.asset_value.to_string(),
        ])?;
    }
    writer.flush()?;
    Ok(out_path.to_path_buf())
}

#[derive(sqlx::FromRow)]
struct MovementExportRow {
    id: i64,
    timestamp: String,
    sku: String,
    product_name: String,
    movement_type: String,
    quantity_change: i64,
    reference_note: String,
}

/// Exports the full immutable stock movement ledger joined with product SKUs to CSV.
///
/// # Errors
/// Returns `AppError::Database`, `AppError::Csv`, or `AppError::Io`.
pub async fn export_stock_movements_csv(
    pool: &SqlitePool,
    out_path: &Path,
) -> Result<PathBuf, AppError> {
    let rows = sqlx::query_as::<_, MovementExportRow>(
        "SELECT sm.id, sm.timestamp, p.sku, p.name AS product_name,
                sm.movement_type, sm.quantity_change, sm.reference_note
         FROM stock_movements sm
         INNER JOIN products p ON p.id = sm.product_id
         ORDER BY sm.timestamp DESC, sm.id DESC",
    )
    .fetch_all(pool)
    .await?;

    let mut writer = csv::Writer::from_path(out_path)?;
    writer.write_record([
        "id",
        "timestamp",
        "sku",
        "product_name",
        "movement_type",
        "quantity_change",
        "reference_note",
    ])?;

    for row in rows {
        writer.write_record([
            row.id.to_string(),
            row.timestamp,
            row.sku,
            row.product_name,
            row.movement_type,
            row.quantity_change.to_string(),
            row.reference_note,
        ])?;
    }
    writer.flush()?;
    Ok(out_path.to_path_buf())
}
