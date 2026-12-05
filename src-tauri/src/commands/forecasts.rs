use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tauri::State;

use crate::AppState;
use crate::db::forecasts::{
    self, CategoryValuationItem, DailyOutTrendItem, DeadStockItem, ForecastSnapshot,
    WarehouseHealthSummary,
};
use crate::db::{ledger, products};
use crate::error::AppError;
use crate::forecasting::{
    DEFAULT_DEAD_STOCK_DAYS, DEFAULT_REVIEW_DAYS, ForecastParams, calculate_forecast,
    suggested_order_quantity,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RestockRecommendationDto {
    pub product_id: i64,
    pub sku: String,
    pub name: String,
    pub current_stock: i64,
    pub predicted_daily_demand: f64,
    pub safety_stock: f64,
    pub reorder_point: f64,
    pub suggested_order_qty: f64,
    pub calculated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CriticalStockChartItem {
    pub sku: String,
    pub name: String,
    pub current_stock: i64,
    pub safety_stock: f64,
    pub reorder_point: f64,
    pub suggested_order_qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DashboardChartsDto {
    pub health_summary: WarehouseHealthSummary,
    pub critical_stock: Vec<CriticalStockChartItem>,
    pub category_valuations: Vec<CategoryValuationItem>,
    pub daily_out_trend: Vec<DailyOutTrendItem>,
}

async fn fetch_restock_dtos(
    pool: &SqlitePool,
    limit: i64,
    offset: i64,
) -> Result<Vec<RestockRecommendationDto>, AppError> {
    let items = forecasts::list_restock_recommendations(pool, limit, offset).await?;
    let mut dtos = Vec::with_capacity(items.len());

    for item in items {
        let suggested_order_qty = suggested_order_quantity(
            item.predicted_daily_demand,
            DEFAULT_REVIEW_DAYS,
            item.safety_stock,
            item.current_stock,
        )?;
        dtos.push(RestockRecommendationDto {
            product_id: item.product_id,
            sku: item.sku,
            name: item.name,
            current_stock: item.current_stock,
            predicted_daily_demand: item.predicted_daily_demand,
            safety_stock: item.safety_stock,
            reorder_point: item.reorder_point,
            suggested_order_qty,
            calculated_at: item.calculated_at,
        });
    }

    Ok(dtos)
}

async fn recalculate_for_product(
    pool: &SqlitePool,
    product_id: i64,
    lead_time_days: i64,
    window_days: u32,
) -> Result<ForecastSnapshot, AppError> {
    let lead_time_u32 = u32::try_from(lead_time_days)
        .map_err(|_| AppError::Validation("Lead time produk melebihi batas valid".to_owned()))?;

    let demand = forecasts::get_daily_out_demand(pool, product_id, window_days, None).await?;
    let current_stock = ledger::get_current_stock(pool, product_id).await?;
    let result = calculate_forecast(
        &demand,
        ForecastParams::with_defaults(lead_time_u32, current_stock),
    )?;
    forecasts::save_forecast_snapshot(pool, product_id, &result).await
}

#[tauri::command]
pub async fn recalculate_product_forecast(
    state: State<'_, AppState>,
    product_id: i64,
    window_days: u32,
) -> Result<ForecastSnapshot, AppError> {
    let _owner = state.require_owner()?;
    let product = products::get_product(&state.pool, product_id).await?;
    recalculate_for_product(&state.pool, product.id, product.lead_time_days, window_days).await
}

#[tauri::command]
pub async fn recalculate_all_forecasts(
    state: State<'_, AppState>,
    window_days: u32,
) -> Result<u64, AppError> {
    let _owner = state.require_owner()?;
    forecasts::recalculate_all_forecasts_batch(&state.pool, window_days).await
}

#[tauri::command]
pub async fn list_restock_recommendations(
    state: State<'_, AppState>,
    limit: i64,
    offset: i64,
) -> Result<Vec<RestockRecommendationDto>, AppError> {
    let _owner = state.require_owner()?;
    fetch_restock_dtos(&state.pool, limit, offset).await
}

pub(crate) async fn get_dashboard_charts_inner(
    state: &AppState,
    trend_days: i64,
) -> Result<DashboardChartsDto, AppError> {
    let _owner = state.require_owner()?;
    if trend_days != 14 && trend_days != 30 {
        return Err(AppError::Validation(
            "trend_days hanya menerima 14 atau 30 hari".to_owned(),
        ));
    }

    let (health_summary, restock_rows, category_valuations, daily_out_trend) = tokio::try_join!(
        forecasts::get_warehouse_health_summary(&state.pool, DEFAULT_DEAD_STOCK_DAYS, None),
        fetch_restock_dtos(&state.pool, 8, 0),
        forecasts::list_category_valuations(&state.pool, 500),
        forecasts::get_daily_out_trend(&state.pool, trend_days, None),
    )?;

    let critical_stock = restock_rows
        .into_iter()
        .map(|row| CriticalStockChartItem {
            sku: row.sku,
            name: row.name,
            current_stock: row.current_stock,
            safety_stock: row.safety_stock,
            reorder_point: row.reorder_point,
            suggested_order_qty: row.suggested_order_qty,
        })
        .collect();

    Ok(DashboardChartsDto {
        health_summary,
        critical_stock,
        category_valuations,
        daily_out_trend,
    })
}

#[tauri::command]
pub async fn get_dashboard_charts(
    state: State<'_, AppState>,
    trend_days: i64,
) -> Result<DashboardChartsDto, AppError> {
    get_dashboard_charts_inner(&state, trend_days).await
}

#[tauri::command]
pub async fn list_dead_stock(
    state: State<'_, AppState>,
    inactive_days: Option<u32>,
    limit: i64,
    offset: i64,
) -> Result<Vec<DeadStockItem>, AppError> {
    let _owner = state.require_owner()?;
    let days = inactive_days.unwrap_or(DEFAULT_DEAD_STOCK_DAYS);
    forecasts::list_dead_stock(&state.pool, days, None, limit, offset).await
}
