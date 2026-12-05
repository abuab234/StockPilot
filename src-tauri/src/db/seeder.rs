use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::db::forecasts::recalculate_all_forecasts_batch;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DemoSeedSummary {
    pub already_seeded: bool,
    pub suppliers_added: u64,
    pub products_added: u64,
    pub movements_added: u64,
    pub forecasts_updated: u64,
}

#[derive(Clone, Copy)]
enum DemoProfile {
    Healthy,
    CriticalRestock,
    DeadStock,
}

struct DemoProductSpec {
    sku: &'static str,
    barcode: &'static str,
    name: &'static str,
    category: &'static str,
    unit: &'static str,
    cost_price: i64,
    sell_price: i64,
    lead_time_days: i64,
    supplier_idx: usize,
    profile: DemoProfile,
}

const DEMO_SUPPLIERS: [(&str, &str, i64); 4] = [
    ("PT Berkah Sembako", "0811-2233-4401", 3),
    ("CV Sumber Minuman", "0812-3344-5502", 4),
    ("UD Karya Rumah Tangga", "0813-4455-6603", 5),
    ("PT Sinar Pangan Nusantara", "0815-6677-8804", 2),
];

const DEMO_PRODUCTS: [DemoProductSpec; 25] = [
    // 10 SKUs with healthy stock above ROP
    DemoProductSpec {
        sku: "DEMO-SKU-01",
        barcode: "8991000001011",
        name: "Beras Ramos 5kg",
        category: "Sembako",
        unit: "sak",
        cost_price: 62_000,
        sell_price: 72_000,
        lead_time_days: 3,
        supplier_idx: 0,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-02",
        barcode: "8991000001028",
        name: "Minyak Goreng 2L",
        category: "Sembako",
        unit: "pouch",
        cost_price: 31_000,
        sell_price: 36_000,
        lead_time_days: 3,
        supplier_idx: 0,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-03",
        barcode: "8991000001035",
        name: "Gula Pasir Putih 1kg",
        category: "Sembako",
        unit: "pack",
        cost_price: 15_500,
        sell_price: 18_000,
        lead_time_days: 2,
        supplier_idx: 3,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-04",
        barcode: "8991000001042",
        name: "Tepung Terigu Serbaguna 1kg",
        category: "Bahan Kue",
        unit: "pack",
        cost_price: 11_000,
        sell_price: 13_500,
        lead_time_days: 4,
        supplier_idx: 3,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-05",
        barcode: "8991000001059",
        name: "Air Mineral 600ml (Dus 24)",
        category: "Minuman",
        unit: "dus",
        cost_price: 42_000,
        sell_price: 52_000,
        lead_time_days: 2,
        supplier_idx: 1,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-06",
        barcode: "8991000001066",
        name: "Teh Celup Melati Box 25",
        category: "Minuman",
        unit: "box",
        cost_price: 6_500,
        sell_price: 8_500,
        lead_time_days: 3,
        supplier_idx: 1,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-07",
        barcode: "8991000001073",
        name: "Kopi Tubruk Hitam 165g",
        category: "Minuman",
        unit: "pack",
        cost_price: 12_000,
        sell_price: 15_000,
        lead_time_days: 3,
        supplier_idx: 1,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-08",
        barcode: "8991000001080",
        name: "Sabun Cuci Piring 750ml",
        category: "Rumah Tangga",
        unit: "pouch",
        cost_price: 13_000,
        sell_price: 16_500,
        lead_time_days: 4,
        supplier_idx: 2,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-09",
        barcode: "8991000001097",
        name: "Deterjen Bubuk 800g",
        category: "Rumah Tangga",
        unit: "pack",
        cost_price: 17_000,
        sell_price: 21_500,
        lead_time_days: 4,
        supplier_idx: 2,
        profile: DemoProfile::Healthy,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-10",
        barcode: "8991000001103",
        name: "Kecap Manis Botol 520ml",
        category: "Bumbu",
        unit: "pouch",
        cost_price: 18_500,
        sell_price: 23_000,
        lead_time_days: 3,
        supplier_idx: 3,
        profile: DemoProfile::Healthy,
    },
    // 9 SKUs in critical stock (current_stock <= ROP)
    DemoProductSpec {
        sku: "DEMO-SKU-11",
        barcode: "8991000001110",
        name: "Mie Instan Goreng (Dus 40)",
        category: "Makanan",
        unit: "dus",
        cost_price: 108_000,
        sell_price: 122_000,
        lead_time_days: 4,
        supplier_idx: 3,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-12",
        barcode: "8991000001127",
        name: "Susu UHT Full Cream 1L",
        category: "Minuman",
        unit: "pcs",
        cost_price: 16_500,
        sell_price: 20_500,
        lead_time_days: 3,
        supplier_idx: 1,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-13",
        barcode: "8991000001134",
        name: "Telur Ayam Negeri (Tray 30)",
        category: "Sembako",
        unit: "tray",
        cost_price: 49_000,
        sell_price: 56_000,
        lead_time_days: 2,
        supplier_idx: 0,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-14",
        barcode: "8991000001141",
        name: "Sarden Kaleng Tomat 425g",
        category: "Makanan",
        unit: "kaleng",
        cost_price: 19_000,
        sell_price: 24_000,
        lead_time_days: 5,
        supplier_idx: 3,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-15",
        barcode: "8991000001158",
        name: "Tisu Wajah 250 Sheets",
        category: "Rumah Tangga",
        unit: "pack",
        cost_price: 9_500,
        sell_price: 13_000,
        lead_time_days: 4,
        supplier_idx: 2,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-16",
        barcode: "8991000001165",
        name: "Saus Sambal Extra Pedas 335ml",
        category: "Bumbu",
        unit: "botol",
        cost_price: 11_500,
        sell_price: 15_000,
        lead_time_days: 3,
        supplier_idx: 3,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-17",
        barcode: "8991000001172",
        name: "Margarin Serbaguna 200g",
        category: "Bahan Kue",
        unit: "sachet",
        cost_price: 7_200,
        sell_price: 9_500,
        lead_time_days: 4,
        supplier_idx: 0,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-18",
        barcode: "8991000001189",
        name: "Kopi Susu Sachet (Renceng 10)",
        category: "Minuman",
        unit: "renceng",
        cost_price: 12_500,
        sell_price: 16_000,
        lead_time_days: 3,
        supplier_idx: 1,
        profile: DemoProfile::CriticalRestock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-19",
        barcode: "8991000001196",
        name: "Garam Meja Beryodium 500g",
        category: "Bumbu",
        unit: "pack",
        cost_price: 3_500,
        sell_price: 5_000,
        lead_time_days: 5,
        supplier_idx: 0,
        profile: DemoProfile::CriticalRestock,
    },
    // 6 SKUs as dead stock (positive stock, no OUT for > 60 days)
    DemoProductSpec {
        sku: "DEMO-SKU-20",
        barcode: "8991000001202",
        name: "Lilin Aroma Terapi Vanila",
        category: "Rumah Tangga",
        unit: "pcs",
        cost_price: 24_000,
        sell_price: 35_000,
        lead_time_days: 7,
        supplier_idx: 2,
        profile: DemoProfile::DeadStock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-21",
        barcode: "8991000001219",
        name: "Bumbu Rendang Instan Premium",
        category: "Bumbu",
        unit: "pack",
        cost_price: 8_500,
        sell_price: 12_500,
        lead_time_days: 5,
        supplier_idx: 3,
        profile: DemoProfile::DeadStock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-22",
        barcode: "8991000001226",
        name: "Sikat Lantai Gagang Panjang",
        category: "Rumah Tangga",
        unit: "pcs",
        cost_price: 22_000,
        sell_price: 32_000,
        lead_time_days: 6,
        supplier_idx: 2,
        profile: DemoProfile::DeadStock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-23",
        barcode: "8991000001233",
        name: "Sirup Melon Botol Kaca 460ml",
        category: "Minuman",
        unit: "botol",
        cost_price: 18_000,
        sell_price: 25_000,
        lead_time_days: 4,
        supplier_idx: 1,
        profile: DemoProfile::DeadStock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-24",
        barcode: "8991000001240",
        name: "Cetakan Kue Kering Stainless",
        category: "Bahan Kue",
        unit: "set",
        cost_price: 28_000,
        sell_price: 42_000,
        lead_time_days: 7,
        supplier_idx: 2,
        profile: DemoProfile::DeadStock,
    },
    DemoProductSpec {
        sku: "DEMO-SKU-25",
        barcode: "8991000001257",
        name: "Cuka Apel Organik 300ml",
        category: "Bumbu",
        unit: "botol",
        cost_price: 34_000,
        sell_price: 48_000,
        lead_time_days: 6,
        supplier_idx: 3,
        profile: DemoProfile::DeadStock,
    },
];

struct SeedMovementRow {
    product_id: i64,
    movement_type: &'static str,
    quantity_change: i64,
    reference_note: String,
    days_ago: i64,
}

fn build_year_movements(
    product_id: i64,
    sku_idx: usize,
    profile: DemoProfile,
) -> Vec<SeedMovementRow> {
    let mut rows = Vec::new();
    let idx_i64 = i64::try_from(sku_idx).unwrap_or(0);

    match profile {
        DemoProfile::Healthy => {
            // 12 monthly restocks + steady OUT every 3 days across 365 days; ends with ~140 surplus.
            let mut total_out = 0_i64;
            for days_ago in (1..=360).rev().step_by(3) {
                let qty = 3 + ((days_ago + idx_i64) % 4);
                total_out += qty;
                rows.push(SeedMovementRow {
                    product_id,
                    movement_type: "OUT",
                    quantity_change: -qty,
                    reference_note: "Penjualan harian".to_owned(),
                    days_ago,
                });
            }
            let target_in = total_out + 140 + (idx_i64 * 5);
            let chunks = 12_i64;
            let base_chunk = target_in / chunks;
            let remainder = target_in % chunks;
            for m in 0..chunks {
                let qty = if m == 0 {
                    base_chunk + remainder
                } else {
                    base_chunk
                };
                rows.push(SeedMovementRow {
                    product_id,
                    movement_type: "IN",
                    quantity_change: qty,
                    reference_note: format!("PO Bulanan #{}", 12 - m),
                    days_ago: 365 - (m * 30),
                });
            }
        }
        DemoProfile::CriticalRestock => {
            // Strong daily demand across 365 days, leaving only 2..6 units remaining (well below ROP).
            let mut total_out = 0_i64;
            for days_ago in (1..=360).rev().step_by(2) {
                let qty = 4 + ((days_ago + idx_i64) % 5);
                total_out += qty;
                rows.push(SeedMovementRow {
                    product_id,
                    movement_type: "OUT",
                    quantity_change: -qty,
                    reference_note: "Penjualan cepat".to_owned(),
                    days_ago,
                });
            }
            let ending_stock = 2 + (idx_i64 % 5);
            let target_in = total_out + ending_stock;
            let chunks = 12_i64;
            let base_chunk = target_in / chunks;
            let remainder = target_in % chunks;
            for m in 0..chunks {
                let qty = if m == 0 {
                    base_chunk + remainder
                } else {
                    base_chunk
                };
                rows.push(SeedMovementRow {
                    product_id,
                    movement_type: "IN",
                    quantity_change: qty,
                    reference_note: format!("PO Reguler #{}", 12 - m),
                    days_ago: 365 - (m * 30),
                });
            }
        }
        DemoProfile::DeadStock => {
            // Stocked 240 days ago, sold briefly 180..95 days ago, zero OUT in the last 90+ days.
            rows.push(SeedMovementRow {
                product_id,
                movement_type: "IN",
                quantity_change: 40 + idx_i64,
                reference_note: "PO Awal Musiman".to_owned(),
                days_ago: 240,
            });
            rows.push(SeedMovementRow {
                product_id,
                movement_type: "OUT",
                quantity_change: -4,
                reference_note: "Penjualan lama".to_owned(),
                days_ago: 170,
            });
            rows.push(SeedMovementRow {
                product_id,
                movement_type: "OUT",
                quantity_change: -3,
                reference_note: "Penjualan terakhir".to_owned(),
                days_ago: 95 + (idx_i64 % 30),
            });
        }
    }

    rows
}

/// Seeds 4 suppliers, 25 SKUs, and 1 year of realistic stock movements in one batch transaction,
/// then triggers batch forecast recalculation. Idempotent if `DEMO-` SKUs already exist.
///
/// # Errors
/// Returns `AppError::Database` or `AppError::Validation` on insert or forecast calculation failure.
pub async fn seed_demo_data(pool: &SqlitePool) -> Result<DemoSeedSummary, AppError> {
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products WHERE sku LIKE 'DEMO-%'")
        .fetch_one(pool)
        .await?;

    if existing > 0 {
        return Ok(DemoSeedSummary {
            already_seeded: true,
            suppliers_added: 0,
            products_added: 0,
            movements_added: 0,
            forecasts_updated: 0,
        });
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let mut supplier_ids = Vec::with_capacity(DEMO_SUPPLIERS.len());
    for (name, contact, lead_time) in DEMO_SUPPLIERS {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO suppliers (name, contact, avg_lead_time_days)
             VALUES (?, ?, ?)
             RETURNING id",
        )
        .bind(name)
        .bind(contact)
        .bind(lead_time)
        .fetch_one(&mut *tx)
        .await?;
        supplier_ids.push(id);
    }

    let mut all_movements = Vec::new();
    let mut products_added = 0_u64;

    for (idx, spec) in DEMO_PRODUCTS.iter().enumerate() {
        let supplier_id = supplier_ids[spec.supplier_idx];
        let product_id: i64 = sqlx::query_scalar(
            "INSERT INTO products (
                 sku, barcode, name, category, unit, cost_price, sell_price,
                 lead_time_days, supplier_id, created_at
             )
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-365 days'))
             RETURNING id",
        )
        .bind(spec.sku)
        .bind(spec.barcode)
        .bind(spec.name)
        .bind(spec.category)
        .bind(spec.unit)
        .bind(spec.cost_price)
        .bind(spec.sell_price)
        .bind(spec.lead_time_days)
        .bind(supplier_id)
        .fetch_one(&mut *tx)
        .await?;

        products_added += 1;
        all_movements.extend(build_year_movements(product_id, idx, spec.profile));
    }

    let movements_added = u64::try_from(all_movements.len())
        .map_err(|_| AppError::Internal("Overflow jumlah mutasi demo".to_owned()))?;

    // 150 rows * 5 bindings = 750 SQLite parameters, staying safely below SQLite's 999 limit.
    for chunk in all_movements.chunks(150) {
        let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
            "INSERT INTO stock_movements (product_id, movement_type, quantity_change, reference_note, timestamp) ",
        );
        qb.push_values(chunk, |mut b, row| {
            let offset_expr = format!("-{} days", row.days_ago);
            b.push_bind(row.product_id)
                .push_bind(row.movement_type)
                .push_bind(row.quantity_change)
                .push_bind(&row.reference_note)
                .push("strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ")
                .push_bind_unseparated(offset_expr)
                .push_unseparated(")");
        });
        qb.build().execute(&mut *tx).await?;
    }

    tx.commit().await?;

    let forecasts_updated = recalculate_all_forecasts_batch(pool, 60).await?;

    Ok(DemoSeedSummary {
        already_seeded: false,
        suppliers_added: u64::try_from(supplier_ids.len()).unwrap_or(0),
        products_added,
        movements_added,
        forecasts_updated,
    })
}
