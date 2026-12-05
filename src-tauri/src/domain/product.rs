use serde::{Deserialize, Serialize};

use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct Product {
    pub id: i64,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub cost_price: i64,
    pub sell_price: i64,
    pub lead_time_days: i64,
    pub supplier_id: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductInput {
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub cost_price: i64,
    pub sell_price: i64,
    pub lead_time_days: i64,
    pub supplier_id: Option<i64>,
}

impl ProductInput {
    /// Normalizes text fields and enforces product pricing, identity, and lead-time invariants.
    ///
    /// # Errors
    /// Returns `AppError::Validation` when required fields are blank or numeric fields are negative.
    pub fn validated(self) -> Result<Self, AppError> {
        let sku = self.sku.trim().to_owned();
        if sku.is_empty() {
            return Err(AppError::Validation("SKU tidak boleh kosong".to_owned()));
        }

        let name = self.name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::Validation(
                "Nama produk tidak boleh kosong".to_owned(),
            ));
        }

        let unit = self.unit.trim().to_owned();
        if unit.is_empty() {
            return Err(AppError::Validation(
                "Satuan produk tidak boleh kosong".to_owned(),
            ));
        }

        if self.cost_price < 0 || self.sell_price < 0 {
            return Err(AppError::Validation(
                "Harga beli dan harga jual tidak boleh negatif".to_owned(),
            ));
        }
        if self.lead_time_days < 0 {
            return Err(AppError::Validation(
                "Lead time produk tidak boleh negatif".to_owned(),
            ));
        }

        let barcode = self
            .barcode
            .map(|b| b.trim().to_owned())
            .filter(|b| !b.is_empty());

        Ok(Self {
            sku,
            barcode,
            name,
            category: self.category.trim().to_owned(),
            unit,
            cost_price: self.cost_price,
            sell_price: self.sell_price,
            lead_time_days: self.lead_time_days,
            supplier_id: self.supplier_id,
        })
    }
}
