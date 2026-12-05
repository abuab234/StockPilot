pub mod auth;
pub mod forecasts;
pub mod io;
pub mod ledger;
pub mod products;
pub mod suppliers;

use crate::error::AppError;

/// Minimal readiness probe for IPC health checks.
#[tauri::command]
pub fn health_check() -> Result<String, AppError> {
    Ok("ok".to_owned())
}
