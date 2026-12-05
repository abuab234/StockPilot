use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection, SqlitePool};

use crate::db::validate_pagination;
use crate::domain::{MovementType, NewStockMovement, StockMovement};
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StockMovementItem {
    pub id: i64,
    pub product_id: i64,
    pub sku: String,
    pub product_name: String,
    pub movement_type: MovementType,
    pub quantity_change: i64,
    pub reference_note: String,
    pub actor_name: Option<String>,
    pub timestamp: String,
}

impl<'r> FromRow<'r, SqliteRow> for StockMovementItem {
    fn from_row(row: &'r SqliteRow) -> Result<Self, sqlx::Error> {
        let raw_type: String = row.try_get("movement_type")?;
        let movement_type =
            MovementType::from_str(&raw_type).map_err(|err| sqlx::Error::Decode(Box::new(err)))?;

        Ok(Self {
            id: row.try_get("id")?,
            product_id: row.try_get("product_id")?,
            sku: row.try_get("sku")?,
            product_name: row.try_get("product_name")?,
            movement_type,
            quantity_change: row.try_get("quantity_change")?,
            reference_note: row.try_get("reference_note")?,
            actor_name: row.try_get("actor_name")?,
            timestamp: row.try_get("timestamp")?,
        })
    }
}

impl<'r> FromRow<'r, SqliteRow> for StockMovement {
    fn from_row(row: &'r SqliteRow) -> Result<Self, sqlx::Error> {
        let raw_type: String = row.try_get("movement_type")?;
        let movement_type =
            MovementType::from_str(&raw_type).map_err(|err| sqlx::Error::Decode(Box::new(err)))?;

        Ok(Self {
            id: row.try_get("id")?,
            product_id: row.try_get("product_id")?,
            movement_type,
            quantity_change: row.try_get("quantity_change")?,
            reference_note: row.try_get("reference_note")?,
            actor_name: row.try_get("actor_name")?,
            timestamp: row.try_get("timestamp")?,
        })
    }
}

pub(crate) async fn ensure_product_exists(
    conn: &mut SqliteConnection,
    product_id: i64,
) -> Result<(), AppError> {
    let exists: Option<(i64,)> = sqlx::query_as("SELECT id FROM products WHERE id = ?")
        .bind(product_id)
        .fetch_optional(conn)
        .await?;

    if exists.is_none() {
        return Err(AppError::NotFound(format!(
            "Produk dengan id {product_id} tidak ditemukan"
        )));
    }
    Ok(())
}

/// Appends an immutable stock movement inside an existing SQLite transaction with optional actor name.
///
/// # Errors
/// Returns `AppError::NotFound`, `AppError::Validation` (invalid sign or insufficient stock),
/// or `AppError::Database`.
pub async fn record_stock_movement_in_tx_with_actor(
    conn: &mut SqliteConnection,
    input: NewStockMovement,
    actor_name: Option<&str>,
) -> Result<StockMovement, AppError> {
    let input = input.validated()?;
    ensure_product_exists(&mut *conn, input.product_id).await?;

    let (current_stock,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(quantity_change), 0)
         FROM stock_movements
         WHERE product_id = ?",
    )
    .bind(input.product_id)
    .fetch_one(&mut *conn)
    .await?;

    let next_stock = current_stock
        .checked_add(input.quantity_change)
        .ok_or_else(|| AppError::Validation("Overflow jumlah stok".to_owned()))?;
    if next_stock < 0 {
        return Err(AppError::Validation(format!(
            "Stok tidak mencukupi: tersedia {current_stock}, perubahan {}",
            input.quantity_change
        )));
    }

    let clean_actor = actor_name.map(str::trim).filter(|s| !s.is_empty());

    let movement = sqlx::query_as::<_, StockMovement>(
        "INSERT INTO stock_movements (product_id, movement_type, quantity_change, reference_note, actor_name)
         VALUES (?, ?, ?, ?, ?)
         RETURNING id, product_id, movement_type, quantity_change, reference_note, actor_name, timestamp",
    )
    .bind(input.product_id)
    .bind(input.movement_type.as_str())
    .bind(input.quantity_change)
    .bind(input.reference_note)
    .bind(clean_actor)
    .fetch_one(&mut *conn)
    .await?;

    Ok(movement)
}

/// Appends an immutable stock movement inside an existing SQLite transaction,
/// ensuring stock never drops below zero.
///
/// # Errors
/// Returns `AppError::NotFound`, `AppError::Validation` (invalid sign or insufficient stock),
/// or `AppError::Database`.
pub async fn record_stock_movement_in_tx(
    conn: &mut SqliteConnection,
    input: NewStockMovement,
) -> Result<StockMovement, AppError> {
    record_stock_movement_in_tx_with_actor(conn, input, None).await
}

/// Records an append-only stock movement in an ACID transaction with an authenticated actor name.
///
/// # Errors
/// Returns `AppError` if validation fails, product is missing, or stock would become negative.
pub async fn record_stock_movement_with_actor(
    pool: &SqlitePool,
    input: NewStockMovement,
    actor_name: Option<&str>,
) -> Result<StockMovement, AppError> {
    // Acquire write lock up front so concurrent writers serialize cleanly instead of hitting SQLITE_BUSY on upgrade.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let movement = record_stock_movement_in_tx_with_actor(&mut tx, input, actor_name).await?;
    tx.commit().await?;
    Ok(movement)
}

/// Records an append-only stock movement in an ACID transaction.
///
/// # Errors
/// Returns `AppError` if validation fails, product is missing, or stock would become negative.
pub async fn record_stock_movement(
    pool: &SqlitePool,
    input: NewStockMovement,
) -> Result<StockMovement, AppError> {
    record_stock_movement_with_actor(pool, input, None).await
}

/// Computes current stock balance by summing immutable ledger entries for `product_id`.
///
/// # Errors
/// Returns `AppError::NotFound` if the product does not exist, or `AppError::Database`.
pub async fn get_current_stock(pool: &SqlitePool, product_id: i64) -> Result<i64, AppError> {
    let mut conn = pool.acquire().await?;
    ensure_product_exists(&mut conn, product_id).await?;

    let (stock,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(quantity_change), 0)
         FROM stock_movements
         WHERE product_id = ?",
    )
    .bind(product_id)
    .fetch_one(&mut *conn)
    .await?;

    Ok(stock)
}

/// Lists ledger history for a product ordered from newest to oldest with pagination.
///
/// # Errors
/// Returns `AppError::Validation` for invalid pagination or `AppError::Database`.
pub async fn list_stock_movements(
    pool: &SqlitePool,
    product_id: i64,
    limit: i64,
    offset: i64,
) -> Result<Vec<StockMovement>, AppError> {
    let (limit, offset) = validate_pagination(limit, offset)?;

    let rows = sqlx::query_as::<_, StockMovement>(
        "SELECT id, product_id, movement_type, quantity_change, reference_note, actor_name, timestamp
         FROM stock_movements
         WHERE product_id = ?
         ORDER BY timestamp DESC, id DESC
         LIMIT ? OFFSET ?",
    )
    .bind(product_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

/// Lists most recent stock movements across all products with SKU and name context.
///
/// # Errors
/// Returns `AppError::Validation` for invalid pagination or `AppError::Database`.
pub async fn list_recent_stock_movements(
    pool: &SqlitePool,
    limit: i64,
    offset: i64,
) -> Result<Vec<StockMovementItem>, AppError> {
    let (limit, offset) = validate_pagination(limit, offset)?;

    let rows = sqlx::query_as::<_, StockMovementItem>(
        "SELECT sm.id, sm.product_id, p.sku, p.name AS product_name,
                sm.movement_type, sm.quantity_change, sm.reference_note, sm.actor_name, sm.timestamp
         FROM stock_movements sm
         INNER JOIN products p ON p.id = sm.product_id
         ORDER BY sm.timestamp DESC, sm.id DESC
         LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}
