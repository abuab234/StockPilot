use tauri::State;

use crate::AppState;
use crate::db::products::{self, ProductWithStock};
use crate::domain::{Product, ProductInput};
use crate::error::AppError;

pub(crate) async fn create_product_inner(
    state: &AppState,
    input: ProductInput,
) -> Result<Product, AppError> {
    let _owner = state.require_owner()?;
    products::create_product(&state.pool, input).await
}

#[tauri::command]
pub async fn create_product(
    state: State<'_, AppState>,
    input: ProductInput,
) -> Result<Product, AppError> {
    create_product_inner(&state, input).await
}

#[tauri::command]
pub async fn get_product(state: State<'_, AppState>, id: i64) -> Result<Product, AppError> {
    let _owner = state.require_owner()?;
    products::get_product(&state.pool, id).await
}

#[tauri::command]
pub async fn find_product_by_code(
    state: State<'_, AppState>,
    code: String,
) -> Result<ProductWithStock, AppError> {
    let _user = state.require_auth()?;
    products::find_product_by_code(&state.pool, &code).await
}

#[tauri::command]
pub async fn search_products(
    state: State<'_, AppState>,
    query: Option<String>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ProductWithStock>, AppError> {
    let _user = state.require_auth()?;
    products::search_products_with_stock(&state.pool, query.as_deref(), limit, offset).await
}

#[tauri::command]
pub async fn update_product(
    state: State<'_, AppState>,
    id: i64,
    input: ProductInput,
) -> Result<Product, AppError> {
    let _owner = state.require_owner()?;
    products::update_product(&state.pool, id, input).await
}

#[tauri::command]
pub async fn delete_product(state: State<'_, AppState>, id: i64) -> Result<(), AppError> {
    let _owner = state.require_owner()?;
    products::delete_product(&state.pool, id).await
}
