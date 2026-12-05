use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::AppError;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum MovementType {
    In,
    Out,
    Adjust,
    Return,
}

impl MovementType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::In => "IN",
            Self::Out => "OUT",
            Self::Adjust => "ADJUST",
            Self::Return => "RETURN",
        }
    }
}

impl fmt::Display for MovementType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MovementType {
    type Err = AppError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "IN" => Ok(Self::In),
            "OUT" => Ok(Self::Out),
            "ADJUST" => Ok(Self::Adjust),
            "RETURN" => Ok(Self::Return),
            _ => Err(AppError::Validation(format!(
                "Tipe mutasi tidak valid: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StockMovement {
    pub id: i64,
    pub product_id: i64,
    pub movement_type: MovementType,
    pub quantity_change: i64,
    pub reference_note: String,
    pub actor_name: Option<String>,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewStockMovement {
    pub product_id: i64,
    pub movement_type: MovementType,
    pub quantity_change: i64,
    pub reference_note: String,
}

impl NewStockMovement {
    /// Validates sign constraints per movement type before writing to the stock ledger.
    ///
    /// # Errors
    /// Returns `AppError::Validation` when `product_id <= 0` or `quantity_change` sign mismatches `movement_type`.
    pub fn validated(self) -> Result<Self, AppError> {
        if self.product_id <= 0 {
            return Err(AppError::Validation("ID produk tidak valid".to_owned()));
        }

        let valid_quantity = match self.movement_type {
            MovementType::In | MovementType::Return => self.quantity_change > 0,
            MovementType::Out => self.quantity_change < 0,
            MovementType::Adjust => self.quantity_change != 0,
        };
        if !valid_quantity {
            return Err(AppError::Validation(format!(
                "Jumlah mutasi ({}) tidak valid untuk tipe {}",
                self.quantity_change, self.movement_type
            )));
        }

        Ok(Self {
            product_id: self.product_id,
            movement_type: self.movement_type,
            quantity_change: self.quantity_change,
            reference_note: self.reference_note.trim().to_owned(),
        })
    }
}
