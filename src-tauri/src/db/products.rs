use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::db::{like_contains_pattern, validate_pagination};
use crate::domain::{Product, ProductInput};
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct ProductWithStock {
    pub id: i64,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub cost_price: i64,
    pub sell_price: i64,
    pub lead_time_days: i64,
    pub supplier_id: Option<i64>,
    pub created_at: String,
    pub current_stock: i64,
}

/// Inserts a new product SKU after validating domain invariants.
///
/// # Errors
/// Returns `AppError::Validation` on invalid fields or `AppError::Database` on constraint failure.
pub async fn create_product(pool: &SqlitePool, input: ProductInput) -> Result<Product, AppError> {
    let input = input.validated()?;

    let product = sqlx::query_as::<_, Product>(
        "INSERT INTO products (
             sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id
         )
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         RETURNING id, sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id, created_at",
    )
    .bind(input.sku)
    .bind(input.barcode)
    .bind(input.name)
    .bind(input.category)
    .bind(input.unit)
    .bind(input.cost_price)
    .bind(input.sell_price)
    .bind(input.lead_time_days)
    .bind(input.supplier_id)
    .fetch_one(pool)
    .await?;

    Ok(product)
}

/// Fetches a product by ID.
///
/// # Errors
/// Returns `AppError::NotFound` if the product does not exist.
pub async fn get_product(pool: &SqlitePool, id: i64) -> Result<Product, AppError> {
    sqlx::query_as::<_, Product>(
        "SELECT id, sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id, created_at
         FROM products
         WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Produk dengan id {id} tidak ditemukan")))
}

/// Fetches a product by exact SKU.
///
/// # Errors
/// Returns `AppError::NotFound` if no product matches `sku`.
pub async fn get_product_by_sku(pool: &SqlitePool, sku: &str) -> Result<Product, AppError> {
    let trimmed = sku.trim();
    sqlx::query_as::<_, Product>(
        "SELECT id, sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id, created_at
         FROM products
         WHERE sku = ?",
    )
    .bind(trimmed)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Produk dengan SKU '{trimmed}' tidak ditemukan")))
}

/// Fetches a product by exact barcode first, falling back to exact SKU, with current stock.
///
/// # Errors
/// Returns `AppError::Validation` if `code` is blank, or `AppError::NotFound` if unmatched.
pub async fn find_product_by_code(
    pool: &SqlitePool,
    code: &str,
) -> Result<ProductWithStock, AppError> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Kode barcode atau SKU tidak boleh kosong".to_owned(),
        ));
    }

    sqlx::query_as::<_, ProductWithStock>(
        "SELECT p.id, p.sku, p.barcode, p.name, p.category, p.unit, p.cost_price, p.sell_price,
                p.lead_time_days, p.supplier_id, p.created_at,
                COALESCE((SELECT SUM(sm.quantity_change) FROM stock_movements sm WHERE sm.product_id = p.id), 0) AS current_stock
         FROM products p
         WHERE p.barcode = ? OR p.sku = ?
         ORDER BY CASE WHEN p.barcode = ? THEN 0 ELSE 1 END, p.id ASC
         LIMIT 1",
    )
    .bind(trimmed)
    .bind(trimmed)
    .bind(trimmed)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        AppError::NotFound(format!(
            "Produk dengan barcode/SKU '{trimmed}' tidak ditemukan"
        ))
    })
}

/// Searches products with current stock balance using SQLite `LIMIT`/`OFFSET` pagination.
///
/// # Errors
/// Returns `AppError::Validation` for invalid pagination or `AppError::Database`.
pub async fn search_products_with_stock(
    pool: &SqlitePool,
    query: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ProductWithStock>, AppError> {
    let (limit, offset) = validate_pagination(limit, offset)?;
    let trimmed = query.map(str::trim).filter(|s| !s.is_empty());

    if let Some(q) = trimmed {
        let pattern = like_contains_pattern(q);
        let rows = sqlx::query_as::<_, ProductWithStock>(
            "SELECT p.id, p.sku, p.barcode, p.name, p.category, p.unit, p.cost_price, p.sell_price,
                    p.lead_time_days, p.supplier_id, p.created_at,
                    COALESCE((SELECT SUM(sm.quantity_change) FROM stock_movements sm WHERE sm.product_id = p.id), 0) AS current_stock
             FROM products p
             WHERE p.sku LIKE ? ESCAPE '\\'
                OR p.barcode LIKE ? ESCAPE '\\'
                OR p.name LIKE ? ESCAPE '\\'
             ORDER BY p.id ASC
             LIMIT ? OFFSET ?",
        )
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    } else {
        let rows = sqlx::query_as::<_, ProductWithStock>(
            "SELECT p.id, p.sku, p.barcode, p.name, p.category, p.unit, p.cost_price, p.sell_price,
                    p.lead_time_days, p.supplier_id, p.created_at,
                    COALESCE((SELECT SUM(sm.quantity_change) FROM stock_movements sm WHERE sm.product_id = p.id), 0) AS current_stock
             FROM products p
             ORDER BY p.id ASC
             LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }
}

/// Searches products across SKU, barcode, and name with SQLite `LIMIT`/`OFFSET` pagination.
///
/// # Errors
/// Returns `AppError::Validation` for invalid pagination or `AppError::Database` on query failure.
pub async fn search_products(
    pool: &SqlitePool,
    query: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Product>, AppError> {
    let (limit, offset) = validate_pagination(limit, offset)?;
    let trimmed = query.map(str::trim).filter(|s| !s.is_empty());

    if let Some(q) = trimmed {
        let pattern = like_contains_pattern(q);
        let rows = sqlx::query_as::<_, Product>(
            "SELECT id, sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id, created_at
             FROM products
             WHERE sku LIKE ? ESCAPE '\\'
                OR barcode LIKE ? ESCAPE '\\'
                OR name LIKE ? ESCAPE '\\'
             ORDER BY id ASC
             LIMIT ? OFFSET ?",
        )
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    } else {
        let rows = sqlx::query_as::<_, Product>(
            "SELECT id, sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id, created_at
             FROM products
             ORDER BY id ASC
             LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }
}

/// Updates product metadata by ID.
///
/// # Errors
/// Returns `AppError::NotFound` if the product does not exist, or `AppError::Validation`/`AppError::Database`.
pub async fn update_product(
    pool: &SqlitePool,
    id: i64,
    input: ProductInput,
) -> Result<Product, AppError> {
    let input = input.validated()?;

    sqlx::query_as::<_, Product>(
        "UPDATE products
         SET sku = ?, barcode = ?, name = ?, category = ?, unit = ?,
             cost_price = ?, sell_price = ?, lead_time_days = ?, supplier_id = ?
         WHERE id = ?
         RETURNING id, sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days, supplier_id, created_at",
    )
    .bind(input.sku)
    .bind(input.barcode)
    .bind(input.name)
    .bind(input.category)
    .bind(input.unit)
    .bind(input.cost_price)
    .bind(input.sell_price)
    .bind(input.lead_time_days)
    .bind(input.supplier_id)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Produk dengan id {id} tidak ditemukan")))
}

/// Deletes a product by ID. Fails with database foreign-key error if stock movements exist.
///
/// # Errors
/// Returns `AppError::NotFound` if no row was deleted, or `AppError::Database` on FK restriction.
pub async fn delete_product(pool: &SqlitePool, id: i64) -> Result<(), AppError> {
    let result = sqlx::query("DELETE FROM products WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Produk dengan id {id} tidak ditemukan"
        )));
    }
    Ok(())
}
