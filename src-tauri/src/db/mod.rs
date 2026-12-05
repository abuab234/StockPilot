pub mod forecasts;
pub mod ledger;
pub mod products;
pub mod seeder;
pub mod suppliers;

#[cfg(test)]
mod tests;

use std::str::FromStr;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

use crate::error::AppError;

const MAX_PAGE_LIMIT: i64 = 500;

/// Opens a SQLite connection pool configured for WAL mode and enforced foreign keys,
/// then applies pending SQLx migrations.
///
/// # Errors
/// Returns `AppError::Database` or `AppError::Migrate` if connection setup or migration fails.
pub async fn init_pool(database_url: &str) -> Result<SqlitePool, AppError> {
    let options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    crate::auth::ensure_default_owner_db(&pool).await?;

    Ok(pool)
}

pub(crate) fn validate_pagination(limit: i64, offset: i64) -> Result<(i64, i64), AppError> {
    if limit <= 0 || limit > MAX_PAGE_LIMIT {
        return Err(AppError::Validation(format!(
            "Limit paginasi harus di antara 1 dan {MAX_PAGE_LIMIT}"
        )));
    }
    if offset < 0 {
        return Err(AppError::Validation(
            "Offset paginasi tidak boleh negatif".to_owned(),
        ));
    }
    Ok((limit, offset))
}

pub(crate) fn like_contains_pattern(query: &str) -> String {
    let mut escaped = String::with_capacity(query.len() + 2);
    escaped.push('%');
    for ch in query.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped.push('%');
    escaped
}
