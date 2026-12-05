use tauri::{AppHandle, State};

use crate::AppState;
use crate::db::seeder::{self, DemoSeedSummary};
use crate::error::AppError;
use crate::io::{csv_io, pdf_io, resolve_export_path};

pub(crate) async fn import_products_csv_inner(
    state: &AppState,
    file_name: &str,
    csv_content: &str,
) -> Result<csv_io::CsvImportSummary, AppError> {
    let _owner = state.require_owner()?;
    csv_io::import_products_csv(&state.pool, file_name, csv_content).await
}

pub(crate) async fn seed_demo_data_inner(state: &AppState) -> Result<DemoSeedSummary, AppError> {
    let _owner = state.require_owner()?;
    seeder::seed_demo_data(&state.pool).await
}

#[tauri::command]
pub async fn import_products_csv(
    state: State<'_, AppState>,
    file_name: String,
    csv_content: String,
) -> Result<csv_io::CsvImportSummary, AppError> {
    import_products_csv_inner(&state, &file_name, &csv_content).await
}

#[tauri::command]
pub async fn export_inventory_valuation_csv(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let _owner = state.require_owner()?;
    let out_path = resolve_export_path(&app, "stockpilot_valuasi_aset", "csv")?;
    let written = csv_io::export_inventory_valuation_csv(&state.pool, &out_path).await?;
    Ok(written.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn export_stock_movements_csv(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let _owner = state.require_owner()?;
    let out_path = resolve_export_path(&app, "stockpilot_mutasi_stok", "csv")?;
    let written = csv_io::export_stock_movements_csv(&state.pool, &out_path).await?;
    Ok(written.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn export_purchase_order_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let _owner = state.require_owner()?;
    let out_path = resolve_export_path(&app, "stockpilot_purchase_order", "pdf")?;
    let written = pdf_io::export_purchase_order_pdf(&state.pool, &out_path).await?;
    Ok(written.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn export_valuation_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let _owner = state.require_owner()?;
    let out_path = resolve_export_path(&app, "stockpilot_laporan_valuasi", "pdf")?;
    let written = pdf_io::export_valuation_pdf(&state.pool, &out_path).await?;
    Ok(written.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn seed_demo_data(state: State<'_, AppState>) -> Result<DemoSeedSummary, AppError> {
    seed_demo_data_inner(&state).await
}
