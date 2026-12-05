use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sqlx::SqlitePool;

use crate::db::forecasts::{
    get_daily_out_demand, get_daily_out_trend, get_last_out_timestamp,
    get_latest_forecast_snapshot, get_warehouse_health_summary, list_category_valuations,
    list_dead_stock, list_restock_recommendations, recalculate_all_forecasts_batch,
    save_forecast_snapshot,
};
use crate::db::init_pool;
use crate::db::ledger::{
    get_current_stock, list_recent_stock_movements, list_stock_movements, record_stock_movement,
    record_stock_movement_in_tx,
};
use crate::db::products::{
    create_product, delete_product, find_product_by_code, get_product, get_product_by_sku,
    search_products, search_products_with_stock, update_product,
};
use crate::db::seeder::seed_demo_data;
use crate::db::suppliers::{create_supplier, delete_supplier, get_supplier, list_suppliers};
use crate::domain::{MovementType, NewStockMovement, ProductInput, SupplierInput};
use crate::error::AppError;
use crate::forecasting::{ForecastParams, calculate_forecast};
use crate::io::{csv_io, pdf_io};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDb {
    path: PathBuf,
    pool: SqlitePool,
}

impl TempDb {
    async fn new(label: &str) -> Result<Self, AppError> {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("stockpilot_test_{label}_{pid}_{id}.db"));
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{}", path.display(), suffix));
        }

        let url = format!("sqlite://{}", path.display());
        let pool = init_pool(&url).await?;
        Ok(Self { path, pool })
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{}", self.path.display(), suffix));
        }
    }
}

fn sample_product(sku: &str, barcode: Option<&str>, name: &str) -> ProductInput {
    ProductInput {
        sku: sku.to_owned(),
        barcode: barcode.map(str::to_owned),
        name: name.to_owned(),
        category: "Sembako".to_owned(),
        unit: "pcs".to_owned(),
        cost_price: 10_000,
        sell_price: 12_500,
        lead_time_days: 3,
        supplier_id: None,
    }
}

#[tokio::test]
async fn pragmas_wal_and_foreign_keys_are_enabled_on_file_db() -> Result<(), AppError> {
    let db = TempDb::new("pragmas").await?;

    let (journal_mode,): (String,) = sqlx::query_as("PRAGMA journal_mode;")
        .fetch_one(&db.pool)
        .await?;
    assert_eq!(journal_mode.to_lowercase(), "wal");

    let (foreign_keys,): (i64,) = sqlx::query_as("PRAGMA foreign_keys;")
        .fetch_one(&db.pool)
        .await?;
    assert_eq!(foreign_keys, 1);

    // Invalid supplier_id must be rejected by foreign key enforcement.
    let err = create_product(
        &db.pool,
        ProductInput {
            supplier_id: Some(9999),
            ..sample_product("SKU-FK", None, "Produk FK")
        },
    )
    .await;
    assert!(matches!(err, Err(AppError::Database(_))));

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn product_and_supplier_crud_and_paginated_search() -> Result<(), AppError> {
    let db = TempDb::new("crud").await?;

    let supplier = create_supplier(
        &db.pool,
        SupplierInput {
            name: "PT Sumber Makmur".to_owned(),
            contact: "08123456789".to_owned(),
            avg_lead_time_days: 4,
        },
    )
    .await?;
    assert_eq!(
        get_supplier(&db.pool, supplier.id).await?.name,
        "PT Sumber Makmur"
    );
    assert_eq!(
        list_suppliers(&db.pool, Some("Makmur"), 10, 0).await?.len(),
        1
    );

    let p1 = create_product(
        &db.pool,
        ProductInput {
            supplier_id: Some(supplier.id),
            ..sample_product("SKU-001", Some("8990001"), "Beras Premium 5kg")
        },
    )
    .await?;
    let _p2 = create_product(
        &db.pool,
        sample_product("SKU-002", Some("8990002"), "Minyak Goreng 2L"),
    )
    .await?;
    let _p3 = create_product(&db.pool, sample_product("SKU-003", None, "Gula Pasir 1kg")).await?;

    assert_eq!(get_product(&db.pool, p1.id).await?.sku, "SKU-001");
    assert_eq!(get_product_by_sku(&db.pool, "SKU-001").await?.id, p1.id);

    let updated = update_product(
        &db.pool,
        p1.id,
        ProductInput {
            sell_price: 13_500,
            ..sample_product("SKU-001", Some("8990001"), "Beras Super 5kg")
        },
    )
    .await?;
    assert_eq!(updated.name, "Beras Super 5kg");
    assert_eq!(updated.sell_price, 13_500);

    // Search by barcode and paginated SKU listing.
    let by_barcode = search_products(&db.pool, Some("8990002"), 10, 0).await?;
    assert_eq!(by_barcode.len(), 1);
    assert_eq!(by_barcode[0].sku, "SKU-002");

    let page1 = search_products(&db.pool, Some("SKU-"), 2, 0).await?;
    let page2 = search_products(&db.pool, Some("SKU-"), 2, 2).await?;
    assert_eq!(page1.len(), 2);
    assert_eq!(page2.len(), 1);
    assert_eq!(page2[0].sku, "SKU-003");

    delete_product(&db.pool, page2[0].id).await?;
    assert!(matches!(
        get_product(&db.pool, page2[0].id).await,
        Err(AppError::NotFound(_))
    ));

    delete_supplier(&db.pool, supplier.id).await?;
    assert!(matches!(
        get_supplier(&db.pool, supplier.id).await,
        Err(AppError::NotFound(_))
    ));

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn immutable_ledger_tracks_in_out_adjust_return_accurately() -> Result<(), AppError> {
    let db = TempDb::new("ledger").await?;
    let product = create_product(
        &db.pool,
        sample_product("SKU-LEDGER", Some("8991234"), "Kopi Bubuk 250g"),
    )
    .await?;

    assert_eq!(get_current_stock(&db.pool, product.id).await?, 0);

    record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: product.id,
            movement_type: MovementType::In,
            quantity_change: 50,
            reference_note: "PO-001".to_owned(),
        },
    )
    .await?;

    record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: product.id,
            movement_type: MovementType::Out,
            quantity_change: -18,
            reference_note: "INV-101".to_owned(),
        },
    )
    .await?;

    record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: product.id,
            movement_type: MovementType::Return,
            quantity_change: 3,
            reference_note: "RET-01".to_owned(),
        },
    )
    .await?;

    record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: product.id,
            movement_type: MovementType::Adjust,
            quantity_change: -5,
            reference_note: "Opname rusak".to_owned(),
        },
    )
    .await?;

    // 50 - 18 + 3 - 5 = 30
    assert_eq!(get_current_stock(&db.pool, product.id).await?, 30);

    let history = list_stock_movements(&db.pool, product.id, 10, 0).await?;
    assert_eq!(history.len(), 4);
    assert_eq!(history[0].movement_type, MovementType::Adjust);
    assert_eq!(history[3].movement_type, MovementType::In);

    // Ledger integrity: product with movements cannot be deleted.
    let del_err = delete_product(&db.pool, product.id).await;
    assert!(matches!(del_err, Err(AppError::Database(_))));

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn transaction_rollbacks_leave_no_partial_state() -> Result<(), AppError> {
    let db = TempDb::new("rollback").await?;
    let product = create_product(&db.pool, sample_product("SKU-RB", None, "Teh Celup Box")).await?;

    // Initial stock = 10
    record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: product.id,
            movement_type: MovementType::In,
            quantity_change: 10,
            reference_note: "Initial".to_owned(),
        },
    )
    .await?;

    // Single invalid OUT (-15 > 10) must fail without changing balance.
    let insufficient = record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: product.id,
            movement_type: MovementType::Out,
            quantity_change: -15,
            reference_note: "Oversell".to_owned(),
        },
    )
    .await;
    assert!(matches!(insufficient, Err(AppError::Validation(_))));
    assert_eq!(get_current_stock(&db.pool, product.id).await?, 10);

    // Invalid product_id must fail cleanly.
    let missing_product = record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: 99_999,
            movement_type: MovementType::In,
            quantity_change: 5,
            reference_note: "Ghost".to_owned(),
        },
    )
    .await;
    assert!(matches!(missing_product, Err(AppError::NotFound(_))));

    // Multi-step transaction: step 1 succeeds, step 2 fails -> explicit rollback discards step 1.
    let mut tx = db.pool.begin().await?;
    record_stock_movement_in_tx(
        &mut tx,
        NewStockMovement {
            product_id: product.id,
            movement_type: MovementType::In,
            quantity_change: 25,
            reference_note: "Partial step 1".to_owned(),
        },
    )
    .await?;

    let step2 = record_stock_movement_in_tx(
        &mut tx,
        NewStockMovement {
            product_id: 99_999,
            movement_type: MovementType::Out,
            quantity_change: -1,
            reference_note: "Broken step 2".to_owned(),
        },
    )
    .await;
    assert!(matches!(step2, Err(AppError::NotFound(_))));
    tx.rollback().await?;

    assert_eq!(get_current_stock(&db.pool, product.id).await?, 10);
    assert_eq!(
        list_stock_movements(&db.pool, product.id, 10, 0)
            .await?
            .len(),
        1
    );

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn forecast_snapshots_demand_series_and_dead_stock_queries() -> Result<(), AppError> {
    let db = TempDb::new("forecasts").await?;

    let fast_item = create_product(&db.pool, sample_product("SKU-FAST", None, "Gula 1kg")).await?;
    let dead_item =
        create_product(&db.pool, sample_product("SKU-DEAD", None, "Lilin Hias")).await?;
    let empty_item =
        create_product(&db.pool, sample_product("SKU-EMPTY", None, "Korek Gas")).await?;

    // Seed historical IN and dated OUT movements to test 30-day window & dead stock.
    sqlx::query(
        "INSERT INTO stock_movements (product_id, movement_type, quantity_change, reference_note, timestamp)
         VALUES
           (?, 'IN', 100, 'Init fast', '2026-11-01T08:00:00Z'),
           (?, 'OUT', -4, 'Sale 1', '2026-12-03T10:00:00Z'),
           (?, 'OUT', -6, 'Sale 2', '2026-12-03T14:00:00Z'),
           (?, 'OUT', -85, 'Sale 3', '2026-12-05T09:00:00Z'),
           (?, 'IN', 20, 'Init dead', '2026-08-01T08:00:00Z'),
           (?, 'OUT', -5, 'Old sale', '2026-09-01T08:00:00Z')",
    )
    .bind(fast_item.id)
    .bind(fast_item.id)
    .bind(fast_item.id)
    .bind(fast_item.id)
    .bind(dead_item.id)
    .bind(dead_item.id)
    .execute(&db.pool)
    .await?;

    let demand = get_daily_out_demand(&db.pool, fast_item.id, 30, Some("2026-12-05")).await?;
    assert_eq!(demand.len(), 30);
    // 2026-12-03 is index 27 (4 + 6 = 10), 2026-12-04 is index 28 (0), 2026-12-05 is index 29 (85).
    assert_eq!(demand[27], 10.0);
    assert_eq!(demand[28], 0.0);
    assert_eq!(demand[29], 85.0);

    assert_eq!(
        get_last_out_timestamp(&db.pool, fast_item.id).await?,
        Some("2026-12-05T09:00:00Z".to_owned())
    );
    assert_eq!(get_last_out_timestamp(&db.pool, empty_item.id).await?, None);

    let fast_stock = get_current_stock(&db.pool, fast_item.id).await?;
    assert_eq!(fast_stock, 5);
    let fast_forecast = calculate_forecast(&demand, ForecastParams::with_defaults(3, fast_stock))?;
    assert!(fast_forecast.needs_restock);

    let saved = save_forecast_snapshot(&db.pool, fast_item.id, &fast_forecast).await?;
    let latest = get_latest_forecast_snapshot(&db.pool, fast_item.id).await?;
    assert_eq!(latest, Some(saved));

    // Save a snapshot with high stock (not needing restock) for dead_item.
    let dead_forecast = calculate_forecast(&[], ForecastParams::with_defaults(3, 15))?;
    save_forecast_snapshot(&db.pool, dead_item.id, &dead_forecast).await?;

    let restock_list = list_restock_recommendations(&db.pool, 10, 0).await?;
    assert_eq!(restock_list.len(), 1);
    assert_eq!(restock_list[0].product_id, fast_item.id);
    assert_eq!(restock_list[0].current_stock, 5);

    // Dead stock as of 2026-12-05 (> 60 days since 2026-09-01, stock = 15 > 0).
    let dead_list = list_dead_stock(&db.pool, 60, Some("2026-12-05T00:00:00Z"), 10, 0).await?;
    assert_eq!(dead_list.len(), 1);
    assert_eq!(dead_list[0].product_id, dead_item.id);
    assert!(dead_list[0].days_inactive > 60);

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn find_product_by_code_and_recent_movements_work_for_scanner() -> Result<(), AppError> {
    let db = TempDb::new("scanner").await?;
    let item = create_product(
        &db.pool,
        sample_product("SKU-SCAN", Some("899555001"), "Air Mineral 600ml"),
    )
    .await?;

    record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: item.id,
            movement_type: MovementType::In,
            quantity_change: 24,
            reference_note: "Masuk Dus".to_owned(),
        },
    )
    .await?;

    let by_barcode = find_product_by_code(&db.pool, "899555001").await?;
    assert_eq!(by_barcode.id, item.id);
    assert_eq!(by_barcode.current_stock, 24);

    let by_sku = find_product_by_code(&db.pool, "SKU-SCAN").await?;
    assert_eq!(by_sku.id, item.id);

    let listed = search_products_with_stock(&db.pool, Some("Mineral"), 10, 0).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].current_stock, 24);

    let recent = list_recent_stock_movements(&db.pool, 10, 0).await?;
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].sku, "SKU-SCAN");
    assert_eq!(recent[0].product_name, "Air Mineral 600ml");

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn batch_forecast_recalculation_updates_all_products_accurately() -> Result<(), AppError> {
    let db = TempDb::new("batch_forecast").await?;
    let p1 = create_product(&db.pool, sample_product("BATCH-1", None, "Produk A")).await?;
    let p2 = create_product(&db.pool, sample_product("BATCH-2", None, "Produk B")).await?;

    sqlx::query(
        "INSERT INTO stock_movements (product_id, movement_type, quantity_change, reference_note, timestamp)
         VALUES
           (?, 'IN', 100, 'Init A', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-20 days')),
           (?, 'OUT', -30, 'Sale A1', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-2 days')),
           (?, 'OUT', -65, 'Sale A2', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 days')),
           (?, 'IN', 50, 'Init B', strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-10 days'))",
    )
    .bind(p1.id)
    .bind(p1.id)
    .bind(p1.id)
    .bind(p2.id)
    .execute(&db.pool)
    .await?;

    let updated = recalculate_all_forecasts_batch(&db.pool, 30).await?;
    assert_eq!(updated, 2);

    let s1 = get_latest_forecast_snapshot(&db.pool, p1.id).await?;
    let s2 = get_latest_forecast_snapshot(&db.pool, p2.id).await?;
    assert!(s1.is_some());
    assert!(s2.is_some());

    let rec = list_restock_recommendations(&db.pool, 10, 0).await?;
    assert_eq!(rec.len(), 1);
    assert_eq!(rec[0].product_id, p1.id);

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn csv_import_validates_rows_and_exports_valuation_and_movements() -> Result<(), AppError> {
    let db = TempDb::new("csv_io").await?;

    let csv_payload = "\
sku,barcode,name,category,unit,cost_price,sell_price,lead_time_days
CSV-001,8997001,Sabun Mandi,Kebersihan,pcs,3500,5000,2
,8997002,Produk Tanpa SKU,Umum,pcs,1000,2000,1
CSV-002,,Sampo 170ml,Kebersihan,botol,-500,15000,3
CSV-001,8997003,Duplikat SKU,Umum,pcs,1000,2000,1
CSV-003,8997004,Pasta Gigi 120g,Kebersihan,tube,8000,11000,3";

    let summary = csv_io::import_products_csv(&db.pool, "produk_test.csv", csv_payload).await?;
    assert_eq!(summary.total_rows, 5);
    assert_eq!(summary.imported_count, 2);
    assert_eq!(summary.failed_count, 3);
    assert_eq!(summary.errors.len(), 3);
    assert_eq!(summary.errors[0].row, 3);
    assert_eq!(summary.errors[1].row, 4);
    assert_eq!(summary.errors[2].row, 5);

    let imported = get_product_by_sku(&db.pool, "CSV-001").await?;
    record_stock_movement(
        &db.pool,
        NewStockMovement {
            product_id: imported.id,
            movement_type: MovementType::In,
            quantity_change: 10,
            reference_note: "Stok Awal CSV".to_owned(),
        },
    )
    .await?;

    let val_path = std::env::temp_dir().join(format!("stockpilot_val_{}.csv", std::process::id()));
    let mov_path = std::env::temp_dir().join(format!("stockpilot_mov_{}.csv", std::process::id()));

    csv_io::export_inventory_valuation_csv(&db.pool, &val_path).await?;
    csv_io::export_stock_movements_csv(&db.pool, &mov_path).await?;

    let val_text = fs::read_to_string(&val_path)?;
    let mov_text = fs::read_to_string(&mov_path)?;
    let _ = fs::remove_file(&val_path);
    let _ = fs::remove_file(&mov_path);

    assert!(val_text.contains(
        "sku,barcode,name,category,unit,current_stock,cost_price,sell_price,asset_value"
    ));
    assert!(val_text.contains("CSV-001,8997001,Sabun Mandi,Kebersihan,pcs,10,3500,5000,35000"));
    assert!(
        mov_text
            .contains("id,timestamp,sku,product_name,movement_type,quantity_change,reference_note")
    );
    assert!(mov_text.contains("CSV-001,Sabun Mandi,IN,10,Stok Awal CSV"));

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn demo_seeder_and_pdf_exports_produce_valid_reports() -> Result<(), AppError> {
    let db = TempDb::new("seed_pdf").await?;

    let first = seed_demo_data(&db.pool).await?;
    assert!(!first.already_seeded);
    assert_eq!(first.suppliers_added, 4);
    assert_eq!(first.products_added, 25);
    assert!(first.movements_added > 1_000);
    assert_eq!(first.forecasts_updated, 25);

    // Second run must be idempotent.
    let second = seed_demo_data(&db.pool).await?;
    assert!(second.already_seeded);
    assert_eq!(second.products_added, 0);

    let restock = list_restock_recommendations(&db.pool, 50, 0).await?;
    assert!(!restock.is_empty());

    let dead = list_dead_stock(&db.pool, 60, None, 50, 0).await?;
    assert_eq!(dead.len(), 6);

    let po_path = std::env::temp_dir().join(format!("stockpilot_po_{}.pdf", std::process::id()));
    let val_path = std::env::temp_dir().join(format!("stockpilot_val_{}.pdf", std::process::id()));

    pdf_io::export_purchase_order_pdf(&db.pool, &po_path).await?;
    pdf_io::export_valuation_pdf(&db.pool, &val_path).await?;

    let po_bytes = fs::read(&po_path)?;
    let val_bytes = fs::read(&val_path)?;
    let _ = fs::remove_file(&po_path);
    let _ = fs::remove_file(&val_path);

    assert!(po_bytes.starts_with(b"%PDF"));
    assert!(po_bytes.len() > 500);
    assert!(val_bytes.starts_with(b"%PDF"));
    assert!(val_bytes.len() > 500);

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn dashboard_chart_aggregations_handle_empty_categories_top_8_and_zero_days()
-> Result<(), AppError> {
    let db = TempDb::new("charts").await?;

    // Empty DB must return empty lists for critical & categories, 0 health summary, and 14 zeroed days for trend.
    let empty_health = get_warehouse_health_summary(&db.pool, 60, Some("2026-12-05")).await?;
    assert_eq!(empty_health.total_active_skus, 0);
    assert_eq!(empty_health.total_valuation_idr, 0);
    assert_eq!(empty_health.total_units, 0);
    assert!(
        list_restock_recommendations(&db.pool, 8, 0)
            .await?
            .is_empty()
    );
    assert!(list_category_valuations(&db.pool, 8).await?.is_empty());
    let empty_trend = get_daily_out_trend(&db.pool, 14, Some("2026-12-05")).await?;
    assert_eq!(empty_trend.len(), 14);
    assert!(empty_trend.iter().all(|d| d.total_out == 0));

    // Invalid trend window must return Validation error.
    assert!(matches!(
        get_daily_out_trend(&db.pool, 7, None).await,
        Err(AppError::Validation(_))
    ));

    // Create 10 categories (1 blank -> "Tanpa Kategori") to test Top 8 limit & ordering.
    for i in 0..10_i64 {
        let cat = if i == 0 {
            "   ".to_owned()
        } else {
            format!("Kategori-{i:02}")
        };
        let p = create_product(
            &db.pool,
            ProductInput {
                sku: format!("CHART-SKU-{i:02}"),
                barcode: None,
                name: format!("Item Chart {i}"),
                category: cat,
                unit: "pcs".to_owned(),
                cost_price: 1_000 * (i + 1),
                sell_price: 2_000 * (i + 1),
                lead_time_days: 3,
                supplier_id: None,
            },
        )
        .await?;

        record_stock_movement(
            &db.pool,
            NewStockMovement {
                product_id: p.id,
                movement_type: MovementType::In,
                quantity_change: 50,
                reference_note: "Init".to_owned(),
            },
        )
        .await?;
    }

    // Add dated OUT movements on 2026-12-03 (-7) and 2026-12-05 (-12) across products.
    sqlx::query(
        "INSERT INTO stock_movements (product_id, movement_type, quantity_change, reference_note, timestamp)
         VALUES
           (1, 'OUT', -7, 'Out 1', '2026-12-03T10:00:00Z'),
           (2, 'OUT', -12, 'Out 2', '2026-12-05T11:00:00Z')",
    )
    .execute(&db.pool)
    .await?;

    let cats = list_category_valuations(&db.pool, 8).await?;
    assert_eq!(cats.len(), 8);
    // Highest cost_price is Kategori-09 (10_000 * 50 = 500_000).
    assert_eq!(cats[0].category, "Kategori-09");
    assert_eq!(cats[0].total_units, 50);
    assert_eq!(cats[0].total_value, 500_000);
    // Lowest two (Tanpa Kategori and Kategori-01) must be excluded by LIMIT 8.
    assert!(!cats.iter().any(|c| c.category == "Tanpa Kategori"));

    // Verify blank category actually aggregates as "Tanpa Kategori" when within limit.
    let all_cats = list_category_valuations(&db.pool, 20).await?;
    assert!(
        all_cats
            .iter()
            .any(|c| c.category == "Tanpa Kategori" && c.total_units == 43)
    );

    let trend_30 = get_daily_out_trend(&db.pool, 30, Some("2026-12-05")).await?;
    assert_eq!(trend_30.len(), 30);
    assert_eq!(trend_30[27].date, "2026-12-03");
    assert_eq!(trend_30[27].total_out, 7);
    assert_eq!(trend_30[28].date, "2026-12-04");
    assert_eq!(trend_30[28].total_out, 0);
    assert_eq!(trend_30[29].date, "2026-12-05");
    assert_eq!(trend_30[29].total_out, 12);

    // Warehouse health summary must partition all 10 SKUs cleanly and compute total valuation.
    let health = get_warehouse_health_summary(&db.pool, 60, Some("2026-12-05")).await?;
    assert_eq!(health.total_active_skus, 10);
    assert_eq!(
        health.healthy_count + health.critical_restock_count + health.dead_stock_count,
        health.total_active_skus
    );
    assert_eq!(health.total_units, 500 - 19);
    assert!(health.total_valuation_idr > 0);

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn csv_import_rejects_duplicate_file_and_content_automatically() -> Result<(), AppError> {
    let db = TempDb::new("csv_dup").await?;

    let csv_v1 = "\
sku,barcode,name,category,unit,cost_price,sell_price,lead_time_days
DUP-001,8998001,Teh Kotak,Minuman,pcs,3000,4500,2
DUP-002,8998002,Susu Coklat,Minuman,pcs,5000,7000,2";

    // 1. First import succeeds and records a log entry.
    let first = csv_io::import_products_csv(&db.pool, "katalog_april.csv", csv_v1).await?;
    assert_eq!(first.imported_count, 2);
    assert_eq!(first.failed_count, 0);

    let log_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM csv_import_logs")
        .fetch_one(&db.pool)
        .await?;
    assert_eq!(log_count, 1);

    // 2. Re-importing same file (different case) + same content (with BOM & CRLF) must be rejected.
    let csv_v1_crlf_bom = format!("\u{feff}{}", csv_v1.replace('\n', "\r\n"));
    let dup_err =
        csv_io::import_products_csv(&db.pool, "KATALOG_APRIL.CSV", &csv_v1_crlf_bom).await;
    match dup_err {
        Err(ref err @ AppError::DuplicateCsvImport(ref msg)) => {
            assert_eq!(err.code(), "DUPLICATE_CSV_IMPORT");
            assert!(msg.contains("KATALOG_APRIL.CSV"));
            assert!(msg.contains("sudah pernah diimpor pada"));
        }
        other => panic!("Expected DuplicateCsvImport error, got: {other:?}"),
    }

    let product_count_after_dup: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products")
        .fetch_one(&db.pool)
        .await?;
    assert_eq!(product_count_after_dup, 2);

    // 3. Same filename with modified/added SKU content must be allowed.
    let csv_v2 = "\
sku,barcode,name,category,unit,cost_price,sell_price,lead_time_days
DUP-003,8998003,Kopi Latte,Minuman,pcs,6000,8500,3";
    let second = csv_io::import_products_csv(&db.pool, "katalog_april.csv", csv_v2).await?;
    assert_eq!(second.imported_count, 1);

    let product_count_after_v2: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products")
        .fetch_one(&db.pool)
        .await?;
    assert_eq!(product_count_after_v2, 3);

    // 4. Total failure import (imported_count == 0) must not be logged, allowing retry.
    let invalid_csv = "\
sku,barcode,name,category,unit,cost_price,sell_price,lead_time_days
,8998999,Invalid Blank SKU,Minuman,pcs,1000,2000,1";
    let failed_first =
        csv_io::import_products_csv(&db.pool, "gagal_semua.csv", invalid_csv).await?;
    assert_eq!(failed_first.imported_count, 0);
    assert_eq!(failed_first.failed_count, 1);

    let failed_retry =
        csv_io::import_products_csv(&db.pool, "gagal_semua.csv", invalid_csv).await?;
    assert_eq!(failed_retry.imported_count, 0);
    assert_eq!(failed_retry.failed_count, 1);

    db.pool.close().await;
    Ok(())
}

#[tokio::test]
async fn auth_pin_setup_login_lockout_rbac_and_actor_audit_work() -> Result<(), AppError> {
    use crate::AppState;
    use crate::auth::{UserRole, ensure_default_owner_db};
    use crate::commands::auth::{
        create_user_inner, get_auth_status_inner, list_users_inner, login_with_pin_inner,
        logout_inner, reset_user_pin_inner, toggle_user_active_inner, update_own_account_inner,
    };
    use crate::commands::forecasts::get_dashboard_charts_inner;
    use crate::commands::io::{import_products_csv_inner, seed_demo_data_inner};
    use crate::commands::ledger::{list_recent_stock_movements_inner, record_stock_movement_inner};
    use crate::commands::products::create_product_inner;
    use crate::commands::suppliers::create_supplier_inner;

    let db = TempDb::new("auth_rbac").await?;
    let state = AppState::new(db.pool.clone());

    // 1. init_pool auto-seeds default Owner ("Owner", PIN "123456") idempotently; unauth calls remain blocked.
    ensure_default_owner_db(&db.pool).await?;
    let status_before = get_auth_status_inner(&state).await?;
    assert!(status_before.has_owner);
    assert!(status_before.current_user.is_none());
    assert_eq!(status_before.active_users.len(), 1);
    let seeded_owner = &status_before.active_users[0];
    assert_eq!(seeded_owner.name, "Owner");
    assert_eq!(seeded_owner.role, UserRole::Owner);

    assert!(matches!(
        create_product_inner(&state, sample_product("UNAUTH-1", None, "Blocked")).await,
        Err(ref err @ AppError::Unauthorized(_)) if err.code() == "UNAUTHORIZED"
    ));
    assert!(matches!(
        create_user_inner(&state, "Unauth User", UserRole::Owner, "1111").await,
        Err(ref err @ AppError::Unauthorized(_)) if err.code() == "UNAUTHORIZED"
    ));
    assert!(matches!(
        update_own_account_inner(&state, "Unauth Owner", Some("1111")).await,
        Err(ref err @ AppError::Unauthorized(_)) if err.code() == "UNAUTHORIZED"
    ));

    // 2. Default Owner logs in with "123456", then updates own display name & PIN.
    let initial_session = login_with_pin_inner(&state, seeded_owner.id, "123456").await?;
    assert_eq!(initial_session.role, UserRole::Owner);
    assert_eq!(initial_session.name, "Owner");

    // Invalid PIN formats rejected when updating own account.
    assert!(matches!(
        update_own_account_inner(&state, "Budi Owner", Some("12a4")).await,
        Err(AppError::Validation(_))
    ));
    assert!(matches!(
        update_own_account_inner(&state, "Budi Owner", Some("123")).await,
        Err(AppError::Validation(_))
    ));

    let owner = update_own_account_inner(&state, "Budi Owner", Some("654321")).await?;
    assert_eq!(owner.id, seeded_owner.id);
    assert_eq!(owner.name, "Budi Owner");
    assert_eq!(state.current_session()?, Some(owner.clone()));

    logout_inner(&state)?;
    assert!(matches!(
        login_with_pin_inner(&state, owner.id, "123456").await,
        Err(AppError::Unauthorized(_))
    ));
    let relogged = login_with_pin_inner(&state, owner.id, "654321").await?;
    assert_eq!(relogged.name, "Budi Owner");

    // 3. Owner creates a Cashier account and a test product; verify no secrets in serialized user JSON.
    let cashier = create_user_inner(&state, "Siti Kasir", UserRole::Cashier, "4321").await?;
    assert_eq!(cashier.role, UserRole::Cashier);
    let users_json = serde_json::to_string(&list_users_inner(&state).await?)?;
    assert!(!users_json.contains("pin_hash"));
    assert!(!users_json.contains("pin_salt"));

    let prod = create_product_inner(
        &state,
        sample_product("AUTH-SKU-1", Some("8999001"), "Gula 1kg"),
    )
    .await?;

    // Owner cannot disable self or the last active Owner.
    assert!(matches!(
        toggle_user_active_inner(&state, owner.id, false).await,
        Err(AppError::Forbidden(_))
    ));

    // 4. Logout & test rate-limiting: 5 wrong PIN attempts trigger 30s lockout.
    logout_inner(&state)?;
    for attempt in 1..=5 {
        let err = login_with_pin_inner(&state, cashier.id, "9999").await;
        match err {
            Err(AppError::Unauthorized(msg)) => {
                if attempt == 5 {
                    assert!(msg.contains("30 detik"));
                }
            }
            other => panic!("Expected Unauthorized on attempt {attempt}, got: {other:?}"),
        }
    }

    // Even the correct PIN must now be rejected while locked out.
    let locked_err = login_with_pin_inner(&state, cashier.id, "4321").await;
    assert!(matches!(
        locked_err,
        Err(AppError::Unauthorized(ref msg)) if msg.contains("terkunci sementara")
    ));

    // Owner logs in, resets Cashier PIN (note: rate limiter is per-user), and tests another fresh cashier for RBAC.
    let owner_login = login_with_pin_inner(&state, owner.id, "654321").await?;
    assert_eq!(owner_login.id, owner.id);
    reset_user_pin_inner(&state, cashier.id, "5678").await?;

    let cashier2 = create_user_inner(&state, "Andi Kasir", UserRole::Cashier, "2468").await?;
    // Owner records initial IN stock (actor_name = "Budi Owner").
    let owner_in = record_stock_movement_inner(
        &state,
        NewStockMovement {
            product_id: prod.id,
            movement_type: MovementType::In,
            quantity_change: 20,
            reference_note: "Stok Awal".to_owned(),
        },
    )
    .await?;
    assert_eq!(owner_in.actor_name.as_deref(), Some("Budi Owner"));

    // 5. Switch session to Cashier and verify RBAC restrictions + actor_name recording.
    let cashier_session = login_with_pin_inner(&state, cashier2.id, "2468").await?;
    assert_eq!(cashier_session.role, UserRole::Cashier);

    // Cashier is forbidden on Owner-only features.
    assert!(matches!(
        update_own_account_inner(&state, "Andi Hack", Some("9999")).await,
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        create_product_inner(&state, sample_product("CASH-BLOCK", None, "Blocked")).await,
        Err(ref err @ AppError::Forbidden(_)) if err.code() == "FORBIDDEN"
    ));
    assert!(matches!(
        create_supplier_inner(
            &state,
            SupplierInput {
                name: "Blocked Sup".to_owned(),
                contact: "".to_owned(),
                avg_lead_time_days: 1,
            }
        )
        .await,
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        get_dashboard_charts_inner(&state, 14).await,
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        import_products_csv_inner(
            &state,
            "blocked.csv",
            "sku,name,cost_price,sell_price\nA,B,1,2"
        )
        .await,
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        seed_demo_data_inner(&state).await,
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        create_user_inner(&state, "Rogue", UserRole::Owner, "1111").await,
        Err(AppError::Forbidden(_))
    ));

    // Cashier is forbidden from performing ADJUST movements.
    assert!(matches!(
        record_stock_movement_inner(
            &state,
            NewStockMovement {
                product_id: prod.id,
                movement_type: MovementType::Adjust,
                quantity_change: -1,
                reference_note: "Opname kasir".to_owned(),
            }
        )
        .await,
        Err(AppError::Forbidden(ref msg)) if msg == "Penyesuaian stok (ADJUST) hanya boleh dilakukan oleh Owner."
    ));

    // Cashier CAN perform OUT movement, and actor_name is stored + returned in history.
    let cashier_out = record_stock_movement_inner(
        &state,
        NewStockMovement {
            product_id: prod.id,
            movement_type: MovementType::Out,
            quantity_change: -3,
            reference_note: "Penjualan Kasir".to_owned(),
        },
    )
    .await?;
    assert_eq!(cashier_out.actor_name.as_deref(), Some("Andi Kasir"));

    let recent = list_recent_stock_movements_inner(&state, 10, 0).await?;
    assert_eq!(recent[0].actor_name.as_deref(), Some("Andi Kasir"));
    assert_eq!(recent[1].actor_name.as_deref(), Some("Budi Owner"));

    // Owner can deactivate Cashier, and deactivated Cashier cannot log in.
    login_with_pin_inner(&state, owner.id, "654321").await?;
    let disabled = toggle_user_active_inner(&state, cashier2.id, false).await?;
    assert!(!disabled.is_active);
    logout_inner(&state)?;
    assert!(matches!(
        login_with_pin_inner(&state, cashier2.id, "2468").await,
        Err(AppError::Forbidden(_))
    ));

    // Last active owner protection: create a 2nd owner, deactivate it (ok), then try deactivating the remaining owner (forbidden).
    login_with_pin_inner(&state, owner.id, "654321").await?;
    let owner2 = create_user_inner(&state, "Owner Cadangan", UserRole::Owner, "7788").await?;
    let owner2_disabled = toggle_user_active_inner(&state, owner2.id, false).await?;
    assert!(!owner2_disabled.is_active);
    assert!(matches!(
        toggle_user_active_inner(&state, owner.id, false).await,
        Err(AppError::Forbidden(_))
    ));

    db.pool.close().await;
    Ok(())
}
