use serde::{Deserialize, Serialize};
use statrs::statistics::Statistics;

use crate::error::AppError;

pub const DEFAULT_EMA_ALPHA: f64 = 0.2;
pub const DEFAULT_SERVICE_LEVEL_Z: f64 = 1.65;
pub const DEFAULT_REVIEW_DAYS: u32 = 14;
pub const DEFAULT_DEAD_STOCK_DAYS: u32 = 60;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ForecastParams {
    pub lead_time_days: u32,
    pub current_stock: i64,
    pub alpha: f64,
    pub z_score: f64,
    pub review_period_days: u32,
}

impl ForecastParams {
    #[must_use]
    pub const fn with_defaults(lead_time_days: u32, current_stock: i64) -> Self {
        Self {
            lead_time_days,
            current_stock,
            alpha: DEFAULT_EMA_ALPHA,
            z_score: DEFAULT_SERVICE_LEVEL_Z,
            review_period_days: DEFAULT_REVIEW_DAYS,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct ForecastResult {
    pub predicted_daily_demand: f64,
    pub demand_std_dev: f64,
    pub safety_stock: f64,
    pub reorder_point: f64,
    pub suggested_order_qty: f64,
    pub needs_restock: bool,
}

fn validate_non_negative_finite(value: f64, label: &str) -> Result<f64, AppError> {
    if !value.is_finite() || value < 0.0 {
        return Err(AppError::Validation(format!(
            "{label} harus berupa angka finite >= 0"
        )));
    }
    Ok(value)
}

fn validate_demand_series(daily_demand: &[f64]) -> Result<(), AppError> {
    for (idx, &val) in daily_demand.iter().enumerate() {
        if !val.is_finite() || val < 0.0 {
            return Err(AppError::Validation(format!(
                "Data permintaan indeks {idx} tidak valid: {val}"
            )));
        }
    }
    Ok(())
}

/// Computes Exponential Moving Average (EMA) over chronological daily demand (oldest to newest).
///
/// # Errors
/// Returns `AppError::Validation` if `alpha` is outside `(0, 1]` or any demand entry is negative/non-finite.
pub fn exponential_moving_average(daily_demand: &[f64], alpha: f64) -> Result<f64, AppError> {
    if !alpha.is_finite() || alpha <= 0.0 || alpha > 1.0 {
        return Err(AppError::Validation(
            "Parameter alpha EMA harus berada di rentang (0, 1]".to_owned(),
        ));
    }
    validate_demand_series(daily_demand)?;

    let Some((&first, rest)) = daily_demand.split_first() else {
        return Ok(0.0);
    };

    let ema = rest
        .iter()
        .fold(first, |acc, &demand| alpha * demand + (1.0 - alpha) * acc);
    Ok(ema)
}

/// Computes sample standard deviation of daily demand using `statrs`,
/// safely returning `0.0` when fewer than 2 observations exist.
///
/// # Errors
/// Returns `AppError::Validation` if any demand value is negative or non-finite.
pub fn demand_std_dev(daily_demand: &[f64]) -> Result<f64, AppError> {
    validate_demand_series(daily_demand)?;
    if daily_demand.len() < 2 {
        return Ok(0.0);
    }

    let sd = daily_demand.std_dev();
    if sd.is_finite() { Ok(sd) } else { Ok(0.0) }
}

/// Computes Safety Stock: `SS = Z * sigma_d * sqrt(L)`.
///
/// # Errors
/// Returns `AppError::Validation` if `std_dev_daily` or `z_score` is negative or non-finite.
pub fn safety_stock(
    std_dev_daily: f64,
    lead_time_days: u32,
    z_score: f64,
) -> Result<f64, AppError> {
    let sd = validate_non_negative_finite(std_dev_daily, "Standar deviasi")?;
    let z = validate_non_negative_finite(z_score, "Z-score")?;

    if lead_time_days == 0 || sd == 0.0 || z == 0.0 {
        return Ok(0.0);
    }

    let ss = z * sd * f64::from(lead_time_days).sqrt();
    if ss.is_finite() { Ok(ss) } else { Ok(0.0) }
}

/// Computes Reorder Point: `ROP = (d_bar * L) + SS`.
///
/// # Errors
/// Returns `AppError::Validation` if `avg_daily_demand` or `safety_stock_qty` is negative or non-finite.
pub fn reorder_point(
    avg_daily_demand: f64,
    lead_time_days: u32,
    safety_stock_qty: f64,
) -> Result<f64, AppError> {
    let d_bar = validate_non_negative_finite(avg_daily_demand, "Rata-rata permintaan harian")?;
    let ss = validate_non_negative_finite(safety_stock_qty, "Safety stock")?;

    Ok((d_bar * f64::from(lead_time_days)) + ss)
}

/// Computes Suggested Order Quantity: `Q = max(0, (d_bar * T_review) + SS - S_current)`.
///
/// # Errors
/// Returns `AppError::Validation` if `avg_daily_demand` or `safety_stock_qty` is negative or non-finite.
pub fn suggested_order_quantity(
    avg_daily_demand: f64,
    review_period_days: u32,
    safety_stock_qty: f64,
    current_stock: i64,
) -> Result<f64, AppError> {
    let d_bar = validate_non_negative_finite(avg_daily_demand, "Rata-rata permintaan harian")?;
    let ss = validate_non_negative_finite(safety_stock_qty, "Safety stock")?;

    #[allow(clippy::cast_precision_loss)]
    let stock_f64 = current_stock as f64;
    let raw = (d_bar * f64::from(review_period_days)) + ss - stock_f64;
    Ok(raw.max(0.0))
}

/// Runs the complete local forecast pipeline from a daily demand series and inventory parameters.
///
/// # Errors
/// Returns `AppError::Validation` if any parameter or demand series entry is invalid.
pub fn calculate_forecast(
    daily_demand: &[f64],
    params: ForecastParams,
) -> Result<ForecastResult, AppError> {
    let predicted_daily_demand = exponential_moving_average(daily_demand, params.alpha)?;
    let sd = demand_std_dev(daily_demand)?;
    let ss = safety_stock(sd, params.lead_time_days, params.z_score)?;
    let rop = reorder_point(predicted_daily_demand, params.lead_time_days, ss)?;
    let suggested_order_qty = suggested_order_quantity(
        predicted_daily_demand,
        params.review_period_days,
        ss,
        params.current_stock,
    )?;

    #[allow(clippy::cast_precision_loss)]
    let stock_f64 = params.current_stock as f64;

    Ok(ForecastResult {
        predicted_daily_demand,
        demand_std_dev: sd,
        safety_stock: ss,
        reorder_point: rop,
        suggested_order_qty,
        needs_restock: stock_f64 <= rop,
    })
}

/// Flags an item as dead stock when stock remains positive and inactivity exceeds `threshold_days`.
#[must_use]
pub const fn is_dead_stock(
    current_stock: i64,
    days_without_out: Option<u32>,
    threshold_days: u32,
) -> bool {
    if current_stock <= 0 {
        return false;
    }
    match days_without_out {
        Some(days) => days > threshold_days,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_forecast_matches_expected_formulas() -> Result<(), AppError> {
        let demand = [10.0, 12.0, 8.0, 14.0, 16.0];
        let params = ForecastParams {
            lead_time_days: 4,
            current_stock: 20,
            alpha: 0.2,
            z_score: DEFAULT_SERVICE_LEVEL_Z,
            review_period_days: 14,
        };

        let result = calculate_forecast(&demand, params)?;
        let expected_ema = exponential_moving_average(&demand, 0.2)?;
        let expected_sd = demand.std_dev();
        let expected_ss = 1.65 * expected_sd * 2.0;
        let expected_rop = expected_ema * 4.0 + expected_ss;
        let expected_q = (expected_ema * 14.0 + expected_ss - 20.0).max(0.0);

        assert!((result.predicted_daily_demand - expected_ema).abs() < 1e-9);
        assert!((result.demand_std_dev - expected_sd).abs() < 1e-9);
        assert!((result.safety_stock - expected_ss).abs() < 1e-9);
        assert!((result.reorder_point - expected_rop).abs() < 1e-9);
        assert!((result.suggested_order_qty - expected_q).abs() < 1e-9);
        assert!(result.needs_restock);
        Ok(())
    }

    #[test]
    fn empty_history_returns_zero_without_nan() -> Result<(), AppError> {
        let result = calculate_forecast(&[], ForecastParams::with_defaults(5, 0))?;
        assert_eq!(result.predicted_daily_demand, 0.0);
        assert_eq!(result.demand_std_dev, 0.0);
        assert_eq!(result.safety_stock, 0.0);
        assert_eq!(result.reorder_point, 0.0);
        assert_eq!(result.suggested_order_qty, 0.0);
        assert!(result.needs_restock);
        Ok(())
    }

    #[test]
    fn single_observation_has_zero_std_dev_and_safety_stock() -> Result<(), AppError> {
        let result = calculate_forecast(&[7.5], ForecastParams::with_defaults(4, 10))?;
        assert_eq!(result.predicted_daily_demand, 7.5);
        assert_eq!(result.demand_std_dev, 0.0);
        assert_eq!(result.safety_stock, 0.0);
        assert!((result.reorder_point - 30.0).abs() < 1e-9);
        assert!((result.suggested_order_qty - 95.0).abs() < 1e-9);
        assert!(result.needs_restock);
        Ok(())
    }

    #[test]
    fn zero_lead_time_and_zero_variance_edge_cases() -> Result<(), AppError> {
        let constant = [5.0, 5.0, 5.0, 5.0];
        let zero_sd = calculate_forecast(&constant, ForecastParams::with_defaults(3, 100))?;
        assert_eq!(zero_sd.demand_std_dev, 0.0);
        assert_eq!(zero_sd.safety_stock, 0.0);
        assert_eq!(zero_sd.reorder_point, 15.0);
        // Stock (100) exceeds target (5 * 14 = 70), so Q is clamped to 0.
        assert_eq!(zero_sd.suggested_order_qty, 0.0);
        assert!(!zero_sd.needs_restock);

        let zero_lt = calculate_forecast(&[2.0, 8.0], ForecastParams::with_defaults(0, 1))?;
        assert_eq!(zero_lt.safety_stock, 0.0);
        assert_eq!(zero_lt.reorder_point, 0.0);
        assert!(!zero_lt.needs_restock);
        Ok(())
    }

    #[test]
    fn invalid_parameters_and_inputs_return_validation_error() {
        assert!(matches!(
            exponential_moving_average(&[1.0], 0.0),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            exponential_moving_average(&[1.0], 1.1),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            exponential_moving_average(&[1.0], f64::NAN),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            exponential_moving_average(&[-1.0], 0.2),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            demand_std_dev(&[f64::INFINITY, 1.0]),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            safety_stock(-0.5, 3, 1.65),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            safety_stock(1.0, 3, -1.0),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            reorder_point(f64::NAN, 2, 0.0),
            Err(AppError::Validation(_))
        ));
    }

    #[test]
    fn dead_stock_detector_handles_thresholds_and_zero_stock() {
        assert!(!is_dead_stock(0, Some(120), DEFAULT_DEAD_STOCK_DAYS));
        assert!(!is_dead_stock(15, Some(60), DEFAULT_DEAD_STOCK_DAYS));
        assert!(is_dead_stock(15, Some(61), DEFAULT_DEAD_STOCK_DAYS));
        assert!(!is_dead_stock(15, None, DEFAULT_DEAD_STOCK_DAYS));
    }
}
