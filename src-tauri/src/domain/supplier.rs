use serde::{Deserialize, Serialize};

use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub contact: String,
    pub avg_lead_time_days: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierInput {
    pub name: String,
    pub contact: String,
    pub avg_lead_time_days: i64,
}

impl SupplierInput {
    /// Normalizes text fields and enforces supplier business invariants.
    ///
    /// # Errors
    /// Returns `AppError::Validation` when `name` is blank or `avg_lead_time_days` is negative.
    pub fn validated(self) -> Result<Self, AppError> {
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::Validation(
                "Nama supplier tidak boleh kosong".to_owned(),
            ));
        }
        if self.avg_lead_time_days < 0 {
            return Err(AppError::Validation(
                "Rata-rata lead time supplier tidak boleh negatif".to_owned(),
            ));
        }

        Ok(Self {
            name,
            contact: self.contact.trim().to_owned(),
            avg_lead_time_days: self.avg_lead_time_days,
        })
    }
}
