pub mod auth;
pub mod commands;
pub mod db;
pub mod domain;
pub mod error;
pub mod forecasting;
pub mod io;

use std::sync::RwLock;

use sqlx::SqlitePool;
use tauri::Manager;

use crate::auth::{LoginRateLimiter, SessionUser, UserRole};
use crate::error::AppError;

pub struct AppState {
    pub pool: SqlitePool,
    pub session: RwLock<Option<SessionUser>>,
    pub rate_limiter: LoginRateLimiter,
}

impl AppState {
    #[must_use]
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            session: RwLock::new(None),
            rate_limiter: LoginRateLimiter::new(),
        }
    }

    /// Reads the currently authenticated user session without holding the lock across awaits.
    ///
    /// # Errors
    /// Returns `AppError::Internal` if the session lock is poisoned.
    pub fn current_session(&self) -> Result<Option<SessionUser>, AppError> {
        let guard = self
            .session
            .read()
            .map_err(|_| AppError::Internal("Session lock poisoned".to_owned()))?;
        Ok(guard.clone())
    }

    /// Replaces the active session user.
    ///
    /// # Errors
    /// Returns `AppError::Internal` if the session lock is poisoned.
    pub fn set_session(&self, user: Option<SessionUser>) -> Result<(), AppError> {
        let mut guard = self
            .session
            .write()
            .map_err(|_| AppError::Internal("Session lock poisoned".to_owned()))?;
        *guard = user;
        Ok(())
    }

    /// Ensures any active authenticated session exists.
    ///
    /// # Errors
    /// Returns `AppError::Unauthorized` when no user is logged in.
    pub fn require_auth(&self) -> Result<SessionUser, AppError> {
        self.current_session()?.ok_or_else(|| {
            AppError::Unauthorized(
                "Silakan login dengan profil dan PIN terlebih dahulu.".to_owned(),
            )
        })
    }

    /// Ensures the active session belongs to an `Owner`.
    ///
    /// # Errors
    /// Returns `AppError::Unauthorized` if not logged in, or `AppError::Forbidden` if not `Owner`.
    pub fn require_owner(&self) -> Result<SessionUser, AppError> {
        let user = self.require_auth()?;
        if user.role != UserRole::Owner {
            return Err(AppError::Forbidden(
                "Akses ditolak: fitur ini hanya dapat diakses oleh Owner.".to_owned(),
            ));
        }
        Ok(user)
    }
}

/// Initializes SQLite WAL pool in app data directory and runs the Tauri desktop application.
///
/// # Errors
/// Returns `AppError::Tauri` if the Tauri runtime fails to start.
pub fn run() -> Result<(), AppError> {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;

            let db_path = data_dir.join("stockpilot.db");
            let db_url = format!("sqlite://{}", db_path.to_string_lossy());
            let pool = tauri::async_runtime::block_on(db::init_pool(&db_url))?;

            app.manage(AppState::new(pool));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health_check,
            commands::auth::get_auth_status,
            commands::auth::login_with_pin,
            commands::auth::logout,
            commands::auth::list_users,
            commands::auth::create_user,
            commands::auth::reset_user_pin,
            commands::auth::update_own_account,
            commands::auth::toggle_user_active,
            commands::suppliers::create_supplier,
            commands::suppliers::get_supplier,
            commands::suppliers::list_suppliers,
            commands::suppliers::update_supplier,
            commands::suppliers::delete_supplier,
            commands::products::create_product,
            commands::products::get_product,
            commands::products::find_product_by_code,
            commands::products::search_products,
            commands::products::update_product,
            commands::products::delete_product,
            commands::ledger::record_stock_movement,
            commands::ledger::get_current_stock,
            commands::ledger::list_stock_movements,
            commands::ledger::list_recent_stock_movements,
            commands::forecasts::recalculate_product_forecast,
            commands::forecasts::recalculate_all_forecasts,
            commands::forecasts::list_restock_recommendations,
            commands::forecasts::list_dead_stock,
            commands::forecasts::get_dashboard_charts,
            commands::io::import_products_csv,
            commands::io::export_inventory_valuation_csv,
            commands::io::export_stock_movements_csv,
            commands::io::export_purchase_order_pdf,
            commands::io::export_valuation_pdf,
            commands::io::seed_demo_data,
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
