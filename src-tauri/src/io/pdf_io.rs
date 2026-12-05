use std::path::{Path, PathBuf};

use printpdf::{
    BuiltinFont, Color, Line, LinePoint, Mm, Op, PdfDocument, PdfFontHandle, PdfPage,
    PdfSaveOptions, Point, Pt, Rgb, TextItem,
};
use sqlx::SqlitePool;

use crate::error::AppError;
use crate::io::{PurchaseOrderRow, ValuationRow, fetch_purchase_order_rows, fetch_valuation_rows};

const PAGE_WIDTH_MM: f32 = 210.0;
const PAGE_HEIGHT_MM: f32 = 297.0;
const MARGIN_LEFT_MM: f32 = 14.0;
const MARGIN_RIGHT_MM: f32 = 196.0;
const TOP_Y_MM: f32 = 280.0;
const BOTTOM_Y_MM: f32 = 20.0;
const LINE_STEP_MM: f32 = 6.0;

fn sanitize_ascii(input: &str) -> String {
    input
        .chars()
        .map(|ch| {
            if ch.is_ascii() && !ch.is_control() {
                ch
            } else {
                '?'
            }
        })
        .collect()
}

fn truncate_text(input: &str, max_chars: usize) -> String {
    let clean = sanitize_ascii(input);
    if clean.chars().count() <= max_chars {
        return clean;
    }
    let truncated: String = clean.chars().take(max_chars.saturating_sub(3)).collect();
    format!("{truncated}...")
}

fn format_idr(amount: i64) -> String {
    let negative = amount < 0;
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 4);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    if negative {
        format!("-Rp {formatted}")
    } else {
        format!("Rp {formatted}")
    }
}

struct PdfWriter {
    pages: Vec<PdfPage>,
    ops: Vec<Op>,
    cursor_y: f32,
}

impl PdfWriter {
    fn new() -> Self {
        Self {
            pages: Vec::new(),
            ops: Vec::new(),
            cursor_y: TOP_Y_MM,
        }
    }

    fn text(&mut self, x_mm: f32, font: BuiltinFont, size_pt: f32, value: &str) {
        self.ops.extend([
            Op::SetFillColor {
                col: Color::Rgb(Rgb::new(0.06, 0.09, 0.16, None)),
            },
            Op::StartTextSection,
            Op::SetTextCursor {
                pos: Point::new(Mm(x_mm), Mm(self.cursor_y)),
            },
            Op::SetFont {
                font: PdfFontHandle::Builtin(font),
                size: Pt(size_pt),
            },
            Op::ShowText {
                items: vec![TextItem::Text(sanitize_ascii(value))],
            },
            Op::EndTextSection,
        ]);
    }

    fn rule(&mut self) {
        self.ops.push(Op::DrawLine {
            line: Line {
                points: vec![
                    LinePoint {
                        p: Point::new(Mm(MARGIN_LEFT_MM), Mm(self.cursor_y - 1.5)),
                        bezier: false,
                    },
                    LinePoint {
                        p: Point::new(Mm(MARGIN_RIGHT_MM), Mm(self.cursor_y - 1.5)),
                        bezier: false,
                    },
                ],
                is_closed: false,
            },
        });
    }

    fn newline(&mut self, step: f32) {
        self.cursor_y -= step;
    }

    fn ensure_space(&mut self, table_header: &str) {
        if self.cursor_y < BOTTOM_Y_MM {
            let finished = std::mem::take(&mut self.ops);
            self.pages.push(PdfPage::new(
                Mm(PAGE_WIDTH_MM),
                Mm(PAGE_HEIGHT_MM),
                finished,
            ));
            self.cursor_y = TOP_Y_MM;
            self.text(MARGIN_LEFT_MM, BuiltinFont::CourierBold, 8.5, table_header);
            self.rule();
            self.newline(LINE_STEP_MM);
        }
    }

    fn finish(mut self, title: &str) -> Vec<u8> {
        if !self.ops.is_empty() || self.pages.is_empty() {
            let last_ops = std::mem::take(&mut self.ops);
            self.pages.push(PdfPage::new(
                Mm(PAGE_WIDTH_MM),
                Mm(PAGE_HEIGHT_MM),
                last_ops,
            ));
        }

        let mut doc = PdfDocument::new(title);
        let mut warnings = Vec::new();
        doc.with_pages(self.pages)
            .save(&PdfSaveOptions::default(), &mut warnings)
    }
}

/// Builds a printable A4 Purchase Order (PO) PDF document in memory.
#[must_use]
pub fn build_po_pdf_bytes(items: &[PurchaseOrderRow], generated_label: &str) -> Vec<u8> {
    let mut pdf = PdfWriter::new();
    pdf.text(
        MARGIN_LEFT_MM,
        BuiltinFont::HelveticaBold,
        15.0,
        "PURCHASE ORDER (DRAFT) - StockPilot",
    );
    pdf.newline(7.0);
    pdf.text(
        MARGIN_LEFT_MM,
        BuiltinFont::Helvetica,
        9.5,
        &format!("Dokumen rekomendasi pemesanan ulang (Wajib Pesan) | {generated_label}"),
    );
    pdf.newline(8.0);

    let header = format!(
        "{:<14} {:<24} {:>6} {:>7} {:>8} {:>12} {:>14}",
        "SKU", "Nama Produk", "Stok", "ROP", "Order Q", "HPP", "Est. Biaya"
    );
    pdf.text(MARGIN_LEFT_MM, BuiltinFont::CourierBold, 8.5, &header);
    pdf.rule();
    pdf.newline(LINE_STEP_MM);

    if items.is_empty() {
        pdf.text(
            MARGIN_LEFT_MM,
            BuiltinFont::Helvetica,
            10.0,
            "Tidak ada produk di bawah Reorder Point saat ini.",
        );
        pdf.newline(LINE_STEP_MM);
    } else {
        let mut total_cost = 0_i64;
        let mut total_units = 0_i64;
        for item in items {
            pdf.ensure_space(&header);
            total_cost = total_cost.saturating_add(item.estimated_cost);
            total_units = total_units.saturating_add(item.suggested_order_qty);

            let line = format!(
                "{:<14} {:<24} {:>6} {:>7.1} {:>8} {:>12} {:>14}",
                truncate_text(&item.sku, 14),
                truncate_text(&item.name, 24),
                item.current_stock,
                item.reorder_point,
                item.suggested_order_qty,
                format_idr(item.cost_price),
                format_idr(item.estimated_cost),
            );
            pdf.text(MARGIN_LEFT_MM, BuiltinFont::Courier, 8.0, &line);
            pdf.newline(5.5);
        }

        pdf.rule();
        pdf.newline(7.0);
        pdf.text(
            MARGIN_LEFT_MM,
            BuiltinFont::HelveticaBold,
            10.5,
            &format!(
                "Total Item: {} SKU | Total Qty Order: {} unit | Total Estimasi PO: {}",
                items.len(),
                total_units,
                format_idr(total_cost)
            ),
        );
    }

    pdf.finish("StockPilot Purchase Order")
}

/// Builds a printable A4 Warehouse Asset Valuation PDF report in memory.
#[must_use]
pub fn build_valuation_pdf_bytes(items: &[ValuationRow], generated_label: &str) -> Vec<u8> {
    let mut pdf = PdfWriter::new();
    pdf.text(
        MARGIN_LEFT_MM,
        BuiltinFont::HelveticaBold,
        15.0,
        "LAPORAN VALUASI ASET GUDANG - StockPilot",
    );
    pdf.newline(7.0);
    pdf.text(
        MARGIN_LEFT_MM,
        BuiltinFont::Helvetica,
        9.5,
        &format!("Ringkasan nilai persediaan berdasarkan HPP | {generated_label}"),
    );
    pdf.newline(7.0);

    let total_skus = items.len();
    let total_units: i64 = items.iter().map(|r| r.current_stock).sum();
    let total_value: i64 = items
        .iter()
        .fold(0_i64, |acc, r| acc.saturating_add(r.asset_value));

    pdf.text(
        MARGIN_LEFT_MM,
        BuiltinFont::HelveticaBold,
        10.0,
        &format!(
            "Total SKU: {total_skus} | Total Unit: {total_units} | Total Nilai Aset (HPP): {}",
            format_idr(total_value)
        ),
    );
    pdf.newline(8.0);

    let header = format!(
        "{:<14} {:<26} {:<8} {:>8} {:>13} {:>15}",
        "SKU", "Nama Produk", "Satuan", "Stok", "HPP", "Nilai Aset"
    );
    pdf.text(MARGIN_LEFT_MM, BuiltinFont::CourierBold, 8.5, &header);
    pdf.rule();
    pdf.newline(LINE_STEP_MM);

    if items.is_empty() {
        pdf.text(
            MARGIN_LEFT_MM,
            BuiltinFont::Helvetica,
            10.0,
            "Belum ada produk terdaftar di gudang.",
        );
    } else {
        for row in items {
            pdf.ensure_space(&header);
            let line = format!(
                "{:<14} {:<26} {:<8} {:>8} {:>13} {:>15}",
                truncate_text(&row.sku, 14),
                truncate_text(&row.name, 26),
                truncate_text(&row.unit, 8),
                row.current_stock,
                format_idr(row.cost_price),
                format_idr(row.asset_value),
            );
            pdf.text(MARGIN_LEFT_MM, BuiltinFont::Courier, 8.0, &line);
            pdf.newline(5.5);
        }
    }

    pdf.finish("StockPilot Laporan Valuasi Aset")
}

/// Generates and writes the Purchase Order (PO) PDF to `out_path`.
///
/// # Errors
/// Returns `AppError::Database`, `AppError::Validation`, or `AppError::Io`.
pub async fn export_purchase_order_pdf(
    pool: &SqlitePool,
    out_path: &Path,
) -> Result<PathBuf, AppError> {
    let rows = fetch_purchase_order_rows(pool).await?;
    let bytes = build_po_pdf_bytes(&rows, "Dibuat otomatis oleh StockPilot");
    std::fs::write(out_path, bytes)?;
    Ok(out_path.to_path_buf())
}

/// Generates and writes the Warehouse Asset Valuation PDF to `out_path`.
///
/// # Errors
/// Returns `AppError::Database` or `AppError::Io`.
pub async fn export_valuation_pdf(pool: &SqlitePool, out_path: &Path) -> Result<PathBuf, AppError> {
    let rows = fetch_valuation_rows(pool).await?;
    let bytes = build_valuation_pdf_bytes(&rows, "Dibuat otomatis oleh StockPilot");
    std::fs::write(out_path, bytes)?;
    Ok(out_path.to_path_buf())
}
