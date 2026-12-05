use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::db::ledger::ensure_product_exists;
use crate::db::validate_pagination;
use crate::error::AppError;
use crate::forecasting::{ForecastParams, ForecastResult, calculate_forecast};

const MAX_DEMAND_WINDOW_DAYS: u32 = 365;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqlx::FromRow)]
pub struct ForecastSnapshot {
    pub id: i64,
    pub product_id: i64,
    pub predicted_daily_demand: f64,
    pub safety_stock: f64,
    pub reorder_point: f64,
    pub calculated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqlx::FromRow)]
pub struct RestockRecommendation {
    pub product_id: i64,
    pub sku: String,
    pub name: String,
    pub current_stock: i64,
    pub predicted_daily_demand: f64,
    pub safety_stock: f64,
    pub reorder_point: f64,
    pub calculated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct DeadStockItem {
    pub product_id: i64,
    pub sku: String,
    pub name: String,
    pub current_stock: i64,
    pub last_out_at: Option<String>,
    pub days_inactive: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct CategoryValuationItem {
    pub category: String,
    pub total_units: i64,
    pub total_value: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct DailyOutTrendItem {
    pub date: String,
    pub total_out: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct WarehouseHealthSummary {
    pub total_active_skus: i64,
    pub critical_restock_count: i64,
    pub dead_stock_count: i64,
    pub healthy_count: i64,
    pub total_valuation_idr: i64,
    pub total_units: i64,
}

async fn validate_as_of_iso(pool: &SqlitePool, as_of_iso: Option<&str>) -> Result<(), AppError> {
    if let Some(ts) = as_of_iso {
        let parsed: Option<f64> = sqlx::query_scalar("SELECT julianday(?)")
            .bind(ts)
            .fetch_one(pool)
            .await?;
        if parsed.is_none() {
            return Err(AppError::Validation(format!(
                "Format tanggal as_of tidak valid: {ts}"
            )));
        }
    }
    Ok(())
}

/// Returns chronological daily outbound (`OUT`) demand quantities (oldest to newest)
/// over `window_days`, filling days without sales as `0.0`.
///
/// # Errors
/// Returns `AppError::Validation`, `AppError::NotFound`, or `AppError::Database`.
pub async fn get_daily_out_demand(
    pool: &SqlitePool,
    product_id: i64,
    window_days: u32,
    as_of_iso: Option<&str>,
) -> Result<Vec<f64>, AppError> {
    if window_days == 0 || window_days > MAX_DEMAND_WINDOW_DAYS {
        return Err(AppError::Validation(format!(
            "Rentang hari permintaan harus di antara 1 dan {MAX_DEMAND_WINDOW_DAYS}"
        )));
    }
    validate_as_of_iso(pool, as_of_iso).await?;

    let mut conn = pool.acquire().await?;
    ensure_product_exists(&mut conn, product_id).await?;

    let window_i64 = i64::from(window_days);
    let series: Vec<f64> = sqlx::query_scalar(
        "WITH RECURSIVE days(day, idx) AS (
             SELECT date(COALESCE(?, 'now'), printf('-%d days', ? - 1)), 0
             UNION ALL
             SELECT date(day, '+1 day'), idx + 1
             FROM days
             WHERE idx + 1 < ?
         )
         SELECT CAST(COALESCE(SUM(ABS(sm.quantity_change)), 0) AS REAL) AS qty
         FROM days
         LEFT JOIN stock_movements sm
           ON sm.product_id = ?
          AND sm.movement_type = 'OUT'
          AND date(sm.timestamp) = days.day
         GROUP BY days.day, days.idx
         ORDER BY days.idx ASC",
    )
    .bind(as_of_iso)
    .bind(window_i64)
    .bind(window_i64)
    .bind(product_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(series)
}

/// Returns the timestamp of the most recent `OUT` movement for `product_id`, if any.
///
/// # Errors
/// Returns `AppError::NotFound` if the product does not exist, or `AppError::Database`.
pub async fn get_last_out_timestamp(
    pool: &SqlitePool,
    product_id: i64,
) -> Result<Option<String>, AppError> {
    let mut conn = pool.acquire().await?;
    ensure_product_exists(&mut conn, product_id).await?;

    let ts: Option<String> = sqlx::query_scalar(
        "SELECT MAX(timestamp)
         FROM stock_movements
         WHERE product_id = ? AND movement_type = 'OUT'",
    )
    .bind(product_id)
    .fetch_one(&mut *conn)
    .await?;

    Ok(ts)
}

/// Persists a calculated forecast snapshot for a product.
///
/// # Errors
/// Returns `AppError::Validation`, `AppError::NotFound`, or `AppError::Database`.
pub async fn save_forecast_snapshot(
    pool: &SqlitePool,
    product_id: i64,
    result: &ForecastResult,
) -> Result<ForecastSnapshot, AppError> {
    for (val, label) in [
        (result.predicted_daily_demand, "predicted_daily_demand"),
        (result.safety_stock, "safety_stock"),
        (result.reorder_point, "reorder_point"),
    ] {
        if !val.is_finite() || val < 0.0 {
            return Err(AppError::Validation(format!(
                "Nilai snapshot {label} tidak valid: {val}"
            )));
        }
    }

    let mut conn = pool.acquire().await?;
    ensure_product_exists(&mut conn, product_id).await?;

    let snapshot = sqlx::query_as::<_, ForecastSnapshot>(
        "INSERT INTO forecast_snapshots (
             product_id, predicted_daily_demand, safety_stock, reorder_point
         )
         VALUES (?, ?, ?, ?)
         RETURNING id, product_id, predicted_daily_demand, safety_stock, reorder_point, calculated_at",
    )
    .bind(product_id)
    .bind(result.predicted_daily_demand)
    .bind(result.safety_stock)
    .bind(result.reorder_point)
    .fetch_one(&mut *conn)
    .await?;

    Ok(snapshot)
}

/// Fetches the most recent forecast snapshot for `product_id`, if one exists.
///
/// # Errors
/// Returns `AppError::NotFound` if the product does not exist, or `AppError::Database`.
pub async fn get_latest_forecast_snapshot(
    pool: &SqlitePool,
    product_id: i64,
) -> Result<Option<ForecastSnapshot>, AppError> {
    let mut conn = pool.acquire().await?;
    ensure_product_exists(&mut conn, product_id).await?;

    let snapshot = sqlx::query_as::<_, ForecastSnapshot>(
        "SELECT id, product_id, predicted_daily_demand, safety_stock, reorder_point, calculated_at
         FROM forecast_snapshots
         WHERE product_id = ?
         ORDER BY calculated_at DESC, id DESC
         LIMIT 1",
    )
    .bind(product_id)
    .fetch_optional(&mut *conn)
    .await?;

    Ok(snapshot)
}

/// Lists products whose current stock is at or below their latest Reorder Point ("Wajib Pesan Hari Ini").
///
/// # Errors
/// Returns `AppError::Validation` for invalid pagination or `AppError::Database`.
pub async fn list_restock_recommendations(
    pool: &SqlitePool,
    limit: i64,
    offset: i64,
) -> Result<Vec<RestockRecommendation>, AppError> {
    let (limit, offset) = validate_pagination(limit, offset)?;

    let rows = sqlx::query_as::<_, RestockRecommendation>(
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
                 COALESCE(SUM(sm.quantity_change), 0) AS current_stock
             FROM products p
             LEFT JOIN stock_movements sm ON sm.product_id = p.id
             GROUP BY p.id
         )
         SELECT
             pb.product_id,
             pb.sku,
             pb.name,
             pb.current_stock,
             ls.predicted_daily_demand,
             ls.safety_stock,
             ls.reorder_point,
             ls.calculated_at
         FROM product_balances pb
         INNER JOIN latest_snapshots ls ON ls.product_id = pb.product_id
         WHERE pb.current_stock <= ls.reorder_point
         ORDER BY (ls.reorder_point - pb.current_stock) DESC, pb.product_id ASC
         LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

/// Lists products with positive stock that have had no `OUT` movement for more than `inactive_days`.
///
/// # Errors
/// Returns `AppError::Validation` for invalid pagination/date or `AppError::Database`.
pub async fn list_dead_stock(
    pool: &SqlitePool,
    inactive_days: u32,
    as_of_iso: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<DeadStockItem>, AppError> {
    let (limit, offset) = validate_pagination(limit, offset)?;
    validate_as_of_iso(pool, as_of_iso).await?;

    let threshold = f64::from(inactive_days);
    let rows = sqlx::query_as::<_, DeadStockItem>(
        "WITH product_activity AS (
             SELECT
                 p.id AS product_id,
                 p.sku,
                 p.name,
                 COALESCE(SUM(sm.quantity_change), 0) AS current_stock,
                 MAX(CASE WHEN sm.movement_type = 'OUT' THEN sm.timestamp END) AS last_out_at,
                 (julianday(COALESCE(?, 'now')) - julianday(COALESCE(
                     MAX(CASE WHEN sm.movement_type = 'OUT' THEN sm.timestamp END),
                     p.created_at
                 ))) AS exact_days_inactive
             FROM products p
             LEFT JOIN stock_movements sm ON sm.product_id = p.id
             GROUP BY p.id
         )
         SELECT
             product_id,
             sku,
             name,
             current_stock,
             last_out_at,
             CAST(exact_days_inactive AS INTEGER) AS days_inactive
         FROM product_activity
         WHERE current_stock > 0
           AND exact_days_inactive > ?
         ORDER BY exact_days_inactive DESC, product_id ASC
         LIMIT ? OFFSET ?",
    )
    .bind(as_of_iso)
    .bind(threshold)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

/// Recalculates and persists forecast snapshots for all products in one `BEGIN IMMEDIATE`
/// transaction using aggregated SQLite reads and batched `INSERT` statements.
///
/// # Errors
/// Returns `AppError::Validation` or `AppError::Database`.
pub async fn recalculate_all_forecasts_batch(
    pool: &SqlitePool,
    window_days: u32,
) -> Result<u64, AppError> {
    if window_days == 0 || window_days > MAX_DEMAND_WINDOW_DAYS {
        return Err(AppError::Validation(format!(
            "Rentang hari permintaan harus di antara 1 dan {MAX_DEMAND_WINDOW_DAYS}"
        )));
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let products: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT p.id, p.lead_time_days, COALESCE(SUM(sm.quantity_change), 0) AS current_stock
         FROM products p
         LEFT JOIN stock_movements sm ON sm.product_id = p.id
         GROUP BY p.id
         ORDER BY p.id ASC",
    )
    .fetch_all(&mut *tx)
    .await?;

    if products.is_empty() {
        tx.commit().await?;
        return Ok(0);
    }

    let window_i64 = i64::from(window_days);
    let daily_buckets: Vec<(i64, i64, f64)> = sqlx::query_as(
        "SELECT
             sm.product_id,
             CAST(julianday(date(sm.timestamp)) - julianday(date('now', printf('-%d days', ? - 1))) AS INTEGER) AS day_idx,
             CAST(SUM(ABS(sm.quantity_change)) AS REAL) AS qty
         FROM stock_movements sm
         WHERE sm.movement_type = 'OUT'
           AND date(sm.timestamp) >= date('now', printf('-%d days', ? - 1))
           AND date(sm.timestamp) <= date('now')
         GROUP BY sm.product_id, day_idx",
    )
    .bind(window_i64)
    .bind(window_i64)
    .fetch_all(&mut *tx)
    .await?;

    let window_len = usize::try_from(window_days).map_err(|_| {
        AppError::Validation("Rentang hari terlalu besar untuk platform ini".to_owned())
    })?;
    let mut demand_by_product: HashMap<i64, Vec<f64>> = HashMap::new();
    for (product_id, day_idx, qty) in daily_buckets {
        if let Ok(idx) = usize::try_from(day_idx)
            && idx < window_len
        {
            let series = demand_by_product
                .entry(product_id)
                .or_insert_with(|| vec![0.0; window_len]);
            series[idx] = qty;
        }
    }

    let mut snapshots = Vec::with_capacity(products.len());
    for (product_id, lead_time_days, current_stock) in products {
        let lead_time_u32 = u32::try_from(lead_time_days).map_err(|_| {
            AppError::Validation("Lead time produk melebihi batas valid".to_owned())
        })?;
        let series = demand_by_product
            .get(&product_id)
            .map_or(&[][..], Vec::as_slice);
        let result = calculate_forecast(
            series,
            ForecastParams::with_defaults(lead_time_u32, current_stock),
        )?;
        snapshots.push((
            product_id,
            result.predicted_daily_demand,
            result.safety_stock,
            result.reorder_point,
        ));
    }

    let total_updated = u64::try_from(snapshots.len())
        .map_err(|_| AppError::Internal("Overflow jumlah produk".to_owned()))?;

    // SQLite default max variables is 999/32766; 200 rows * 4 params = 800 binds stays safely under 999.
    for chunk in snapshots.chunks(200) {
        let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
            "INSERT INTO forecast_snapshots (product_id, predicted_daily_demand, safety_stock, reorder_point) ",
        );
        qb.push_values(
            chunk,
            |mut b, &(product_id, predicted_daily_demand, safety_stock, reorder_point)| {
                b.push_bind(product_id)
                    .push_bind(predicted_daily_demand)
                    .push_bind(safety_stock)
                    .push_bind(reorder_point);
            },
        );
        qb.build().execute(&mut *tx).await?;
    }

    tx.commit().await?;
    Ok(total_updated)
}

/// Aggregates total units and HPP asset valuation grouped by product category (Top 8 by value).
/// Blank or null categories are grouped as `"Tanpa Kategori"`.
///
/// # Errors
/// Returns `AppError::Database` on SQLite query failure.
pub async fn list_category_valuations(
    pool: &SqlitePool,
    limit: i64,
) -> Result<Vec<CategoryValuationItem>, AppError> {
    let (limit, _) = validate_pagination(limit, 0)?;

    let rows = sqlx::query_as::<_, CategoryValuationItem>(
        "SELECT
             COALESCE(NULLIF(TRIM(p.category), ''), 'Tanpa Kategori') AS category,
             CAST(COALESCE(SUM(COALESCE(pb.current_stock, 0)), 0) AS INTEGER) AS total_units,
             CAST(COALESCE(SUM(COALESCE(pb.current_stock, 0) * p.cost_price), 0) AS INTEGER) AS total_value
         FROM products p
         LEFT JOIN (
             SELECT product_id, COALESCE(SUM(quantity_change), 0) AS current_stock
             FROM stock_movements
             GROUP BY product_id
         ) pb ON pb.product_id = p.id
         GROUP BY COALESCE(NULLIF(TRIM(p.category), ''), 'Tanpa Kategori')
         ORDER BY total_value DESC, category ASC
         LIMIT ?",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

/// Computes continuous daily outbound (`OUT`) quantities across all products for the last `days` days.
/// Days without outbound movements are filled with `0`.
///
/// # Errors
/// Returns `AppError::Validation` if `days` is not 14 or 30 (or invalid `as_of_iso`), or `AppError::Database`.
pub async fn get_daily_out_trend(
    pool: &SqlitePool,
    days: i64,
    as_of_iso: Option<&str>,
) -> Result<Vec<DailyOutTrendItem>, AppError> {
    if days != 14 && days != 30 {
        return Err(AppError::Validation(
            "Rentang tren barang keluar hanya mendukung 14 atau 30 hari".to_owned(),
        ));
    }
    validate_as_of_iso(pool, as_of_iso).await?;

    let rows = sqlx::query_as::<_, DailyOutTrendItem>(
        "WITH RECURSIVE dates(day, idx) AS (
             SELECT date(COALESCE(?, 'now'), printf('-%d days', ? - 1)), 0
             UNION ALL
             SELECT date(day, '+1 day'), idx + 1
             FROM dates
             WHERE idx + 1 < ?
         )
         SELECT
             dates.day AS date,
             CAST(COALESCE(SUM(ABS(sm.quantity_change)), 0) AS INTEGER) AS total_out
         FROM dates
         LEFT JOIN stock_movements sm
           ON sm.movement_type = 'OUT'
          AND date(sm.timestamp) = dates.day
         GROUP BY dates.day, dates.idx
         ORDER BY dates.idx ASC",
    )
    .bind(as_of_iso)
    .bind(days)
    .bind(days)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

/// Computes warehouse-wide SKU health counts (mutually exclusive partition) and total asset valuation.
///
/// # Errors
/// Returns `AppError::Validation` for invalid `as_of_iso` or `AppError::Database`.
pub async fn get_warehouse_health_summary(
    pool: &SqlitePool,
    dead_threshold_days: u32,
    as_of_iso: Option<&str>,
) -> Result<WarehouseHealthSummary, AppError> {
    validate_as_of_iso(pool, as_of_iso).await?;
    let threshold = f64::from(dead_threshold_days);

    let summary = sqlx::query_as::<_, WarehouseHealthSummary>(
        "WITH latest_snapshots AS (
             SELECT fs.product_id, fs.reorder_point
             FROM forecast_snapshots fs
             WHERE fs.id = (
                 SELECT fs2.id
                 FROM forecast_snapshots fs2
                 WHERE fs2.product_id = fs.product_id
                 ORDER BY fs2.calculated_at DESC, fs2.id DESC
                 LIMIT 1
             )
         ),
         product_stats AS (
             SELECT
                 p.id,
                 p.cost_price,
                 COALESCE(SUM(sm.quantity_change), 0) AS current_stock,
                 ls.reorder_point,
                 (julianday(COALESCE(?, 'now')) - julianday(COALESCE(
                     MAX(CASE WHEN sm.movement_type = 'OUT' THEN sm.timestamp END),
                     p.created_at
                 ))) AS exact_days_inactive
             FROM products p
             LEFT JOIN stock_movements sm ON sm.product_id = p.id
             LEFT JOIN latest_snapshots ls ON ls.product_id = p.id
             GROUP BY p.id
         )
         SELECT
             COUNT(*) AS total_active_skus,
             COALESCE(SUM(CASE WHEN reorder_point IS NOT NULL AND current_stock <= reorder_point THEN 1 ELSE 0 END), 0) AS critical_restock_count,
             COALESCE(SUM(CASE WHEN (reorder_point IS NULL OR current_stock > reorder_point) AND current_stock > 0 AND exact_days_inactive > ? THEN 1 ELSE 0 END), 0) AS dead_stock_count,
             COALESCE(SUM(CASE WHEN NOT (reorder_point IS NOT NULL AND current_stock <= reorder_point) AND NOT (current_stock > 0 AND exact_days_inactive > ?) THEN 1 ELSE 0 END), 0) AS healthy_count,
             CAST(COALESCE(SUM(current_stock * cost_price), 0) AS INTEGER) AS total_valuation_idr,
             CAST(COALESCE(SUM(current_stock), 0) AS INTEGER) AS total_units
         FROM product_stats",
    )
    .bind(as_of_iso)
    .bind(threshold)
    .bind(threshold)
    .fetch_one(pool)
    .await?;

    Ok(summary)
}
