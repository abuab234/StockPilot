use tauri::State;

use crate::AppState;
use crate::db::suppliers;
use crate::domain::{Supplier, SupplierInput};
use crate::error::AppError;

pub(crate) async fn create_supplier_inner(
    state: &AppState,
    input: SupplierInput,
) -> Result<Supplier, AppError> {
    let _owner = state.require_owner()?;
    suppliers::create_supplier(&state.pool, input).await
}

#[tauri::command]
pub async fn create_supplier(
    state: State<'_, AppState>,
    input: SupplierInput,
) -> Result<Supplier, AppError> {
    create_supplier_inner(&state, input).await
}

#[tauri::command]
pub async fn get_supplier(state: State<'_, AppState>, id: i64) -> Result<Supplier, AppError> {
    let _owner = state.require_owner()?;
    suppliers::get_supplier(&state.pool, id).await
}

#[tauri::command]
pub async fn list_suppliers(
    state: State<'_, AppState>,
    search: Option<String>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Supplier>, AppError> {
    let _owner = state.require_owner()?;
    suppliers::list_suppliers(&state.pool, search.as_deref(), limit, offset).await
}

#[tauri::command]
pub async fn update_supplier(
    state: State<'_, AppState>,
    id: i64,
    input: SupplierInput,
) -> Result<Supplier, AppError> {
    let _owner = state.require_owner()?;
    suppliers::update_supplier(&state.pool, id, input).await
}

#[tauri::command]
pub async fn delete_supplier(state: State<'_, AppState>, id: i64) -> Result<(), AppError> {
    let _owner = state.require_owner()?;
    suppliers::delete_supplier(&state.pool, id).await
}
