use tauri::State;

use crate::AppState;
use crate::auth::UserRole;
use crate::db::ledger::{self, StockMovementItem};
use crate::domain::{MovementType, NewStockMovement, StockMovement};
use crate::error::AppError;

pub(crate) async fn record_stock_movement_inner(
    state: &AppState,
    input: NewStockMovement,
) -> Result<StockMovement, AppError> {
    let user = state.require_auth()?;
    if user.role == UserRole::Cashier && input.movement_type == MovementType::Adjust {
        return Err(AppError::Forbidden(
            "Penyesuaian stok (ADJUST) hanya boleh dilakukan oleh Owner.".to_owned(),
        ));
    }
    ledger::record_stock_movement_with_actor(&state.pool, input, Some(&user.name)).await
}

pub(crate) async fn list_recent_stock_movements_inner(
    state: &AppState,
    limit: i64,
    offset: i64,
) -> Result<Vec<StockMovementItem>, AppError> {
    let _user = state.require_auth()?;
    ledger::list_recent_stock_movements(&state.pool, limit, offset).await
}

#[tauri::command]
pub async fn record_stock_movement(
    state: State<'_, AppState>,
    input: NewStockMovement,
) -> Result<StockMovement, AppError> {
    record_stock_movement_inner(&state, input).await
}

#[tauri::command]
pub async fn get_current_stock(
    state: State<'_, AppState>,
    product_id: i64,
) -> Result<i64, AppError> {
    let _user = state.require_auth()?;
    ledger::get_current_stock(&state.pool, product_id).await
}

#[tauri::command]
pub async fn list_stock_movements(
    state: State<'_, AppState>,
    product_id: i64,
    limit: i64,
    offset: i64,
) -> Result<Vec<StockMovement>, AppError> {
    let _user = state.require_auth()?;
    ledger::list_stock_movements(&state.pool, product_id, limit, offset).await
}

#[tauri::command]
pub async fn list_recent_stock_movements(
    state: State<'_, AppState>,
    limit: i64,
    offset: i64,
) -> Result<Vec<StockMovementItem>, AppError> {
    list_recent_stock_movements_inner(&state, limit, offset).await
}
