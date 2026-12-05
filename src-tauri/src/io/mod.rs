pub mod csv_io;
pub mod pdf_io;

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use crate::error::AppError;
use crate::forecasting::{DEFAULT_REVIEW_DAYS, suggested_order_quantity};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ValuationRow {
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub current_stock: i64,
    pub cost_price: i64,
    pub sell_price: i64,
    pub asset_value: i64,
}

#[derive(Debug, Clone)]
pub struct PurchaseOrderRow {
    pub sku: String,
    pub name: String,
    pub current_stock: i64,
    pub reorder_point: f64,
    pub suggested_order_qty: i64,
    pub cost_price: i64,
    pub estimated_cost: i64,
}

pub(crate) fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Resolves the output path inside the user's Downloads folder, falling back to `app_data_dir/exports`.
///
/// # Errors
/// Returns `AppError::Tauri` or `AppError::Io` if directory resolution or creation fails.
pub fn resolve_export_path(app: &AppHandle, prefix: &str, ext: &str) -> Result<PathBuf, AppError> {
    let dir = match app.path().download_dir() {
        Ok(path) => path,
        Err(_) => app.path().app_data_dir()?.join("exports"),
    };
    std::fs::create_dir_all(&dir)?;

    let filename = format!("{prefix}_{}.{ext}", unix_timestamp_secs());
    Ok(dir.join(filename))
}

/// Fetches current stock and HPP-based inventory valuation for every product.
///
/// # Errors
/// Returns `AppError::Database` on SQLite query failure.
pub async fn fetch_valuation_rows(pool: &SqlitePool) -> Result<Vec<ValuationRow>, AppError> {
    let rows = sqlx::query_as::<_, ValuationRow>(
        "SELECT
             p.sku,
             p.barcode,
             p.name,
             p.category,
             p.unit,
             COALESCE(SUM(sm.quantity_change), 0) AS current_stock,
             p.cost_price,
             p.sell_price,
             COALESCE(SUM(sm.quantity_change), 0) * p.cost_price AS asset_value
         FROM products p
         LEFT JOIN stock_movements sm ON sm.product_id = p.id
         GROUP BY p.id
         ORDER BY asset_value DESC, p.id ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

#[derive(sqlx::FromRow)]
struct PoSourceRow {
    sku: String,
    name: String,
    cost_price: i64,
    current_stock: i64,
    predicted_daily_demand: f64,
    safety_stock: f64,
    reorder_point: f64,
}

/// Fetches all products currently at or below their latest Reorder Point along with estimated PO cost.
///
/// # Errors
/// Returns `AppError::Database` or `AppError::Validation` on query or calculation failure.
pub async fn fetch_purchase_order_rows(
    pool: &SqlitePool,
) -> Result<Vec<PurchaseOrderRow>, AppError> {
    let source_rows = sqlx::query_as::<_, PoSourceRow>(
        "WITH latest_snapshots AS (
             SELECT fs.*
             FROM forecast_snapshots fs
             WHERE fs.id = (
                 SELECT fs2.id
                 FROM forecast_snapshots fs2
                 WHERE fs2.product_id = fs.product_id
                 ORDER BY fs2.calculated_at DESC, fs2.id DESC
                 LIMIT 1
             )
         ),
         product_balances AS (
             SELECT
                 p.id AS product_id,
                 p.sku,
                 p.name,
                 p.cost_price,
                 COALESCE(SUM(sm.quantity_change), 0) AS current_stock
             FROM products p
             LEFT JOIN stock_movements sm ON sm.product_id = p.id
             GROUP BY p.id
         )
         SELECT
             pb.sku,
             pb.name,
             pb.cost_price,
             pb.current_stock,
             ls.predicted_daily_demand,
             ls.safety_stock,
             ls.reorder_point
         FROM product_balances pb
         INNER JOIN latest_snapshots ls ON ls.product_id = pb.product_id
         WHERE pb.current_stock <= ls.reorder_point
         ORDER BY (ls.reorder_point - pb.current_stock) DESC, pb.product_id ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut po_rows = Vec::with_capacity(source_rows.len());
    for row in source_rows {
        let raw_qty = suggested_order_quantity(
            row.predicted_daily_demand,
            DEFAULT_REVIEW_DAYS,
            row.safety_stock,
            row.current_stock,
        )?;
        #[allow(clippy::cast_possible_truncation)]
        let suggested_order_qty = raw_qty.ceil().max(0.0) as i64;
        let estimated_cost = suggested_order_qty.saturating_mul(row.cost_price);

        po_rows.push(PurchaseOrderRow {
            sku: row.sku,
            name: row.name,
            current_stock: row.current_stock,
            reorder_point: row.reorder_point,
            suggested_order_qty,
            cost_price: row.cost_price,
            estimated_cost,
        });
    }

    Ok(po_rows)
}
