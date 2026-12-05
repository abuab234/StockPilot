pub mod product;
pub mod stock_movement;
pub mod supplier;

pub use product::{Product, ProductInput};
pub use stock_movement::{MovementType, NewStockMovement, StockMovement};
pub use supplier::{Supplier, SupplierInput};
