use sqlx::SqlitePool;

use crate::db::{like_contains_pattern, validate_pagination};
use crate::domain::{Supplier, SupplierInput};
use crate::error::AppError;

/// Creates a new supplier after validating input invariants.
///
/// # Errors
/// Returns `AppError::Validation` or `AppError::Database` on invalid data or insert failure.
pub async fn create_supplier(
    pool: &SqlitePool,
    input: SupplierInput,
) -> Result<Supplier, AppError> {
    let input = input.validated()?;

    let supplier = sqlx::query_as::<_, Supplier>(
        "INSERT INTO suppliers (name, contact, avg_lead_time_days)
         VALUES (?, ?, ?)
         RETURNING id, name, contact, avg_lead_time_days, created_at",
    )
    .bind(input.name)
    .bind(input.contact)
    .bind(input.avg_lead_time_days)
    .fetch_one(pool)
    .await?;

    Ok(supplier)
}

/// Fetches a single supplier by primary key.
///
/// # Errors
/// Returns `AppError::NotFound` if no supplier exists with `id`.
pub async fn get_supplier(pool: &SqlitePool, id: i64) -> Result<Supplier, AppError> {
    sqlx::query_as::<_, Supplier>(
        "SELECT id, name, contact, avg_lead_time_days, created_at
         FROM suppliers
         WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Supplier dengan id {id} tidak ditemukan")))
}

/// Lists suppliers with optional name/contact filter and pagination.
///
/// # Errors
/// Returns `AppError::Validation` for invalid pagination or `AppError::Database` on query error.
pub async fn list_suppliers(
    pool: &SqlitePool,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Supplier>, AppError> {
    let (limit, offset) = validate_pagination(limit, offset)?;
    let trimmed = search.map(str::trim).filter(|s| !s.is_empty());

    if let Some(q) = trimmed {
        let pattern = like_contains_pattern(q);
        let rows = sqlx::query_as::<_, Supplier>(
            "SELECT id, name, contact, avg_lead_time_days, created_at
             FROM suppliers
             WHERE name LIKE ? ESCAPE '\\' OR contact LIKE ? ESCAPE '\\'
             ORDER BY id ASC
             LIMIT ? OFFSET ?",
        )
        .bind(&pattern)
        .bind(&pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    } else {
        let rows = sqlx::query_as::<_, Supplier>(
            "SELECT id, name, contact, avg_lead_time_days, created_at
             FROM suppliers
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

/// Updates an existing supplier by ID.
///
/// # Errors
/// Returns `AppError::NotFound` if the supplier does not exist, or `AppError::Validation`/`AppError::Database`.
pub async fn update_supplier(
    pool: &SqlitePool,
    id: i64,
    input: SupplierInput,
) -> Result<Supplier, AppError> {
    let input = input.validated()?;

    sqlx::query_as::<_, Supplier>(
        "UPDATE suppliers
         SET name = ?, contact = ?, avg_lead_time_days = ?
         WHERE id = ?
         RETURNING id, name, contact, avg_lead_time_days, created_at",
    )
    .bind(input.name)
    .bind(input.contact)
    .bind(input.avg_lead_time_days)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Supplier dengan id {id} tidak ditemukan")))
}

/// Deletes a supplier by ID.
///
/// # Errors
/// Returns `AppError::NotFound` if no row was deleted.
pub async fn delete_supplier(pool: &SqlitePool, id: i64) -> Result<(), AppError> {
    let result = sqlx::query("DELETE FROM suppliers WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Supplier dengan id {id} tidak ditemukan"
        )));
    }
    Ok(())
}
