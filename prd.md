# Product Requirements Document (PRD): StockPilot

**Nama Produk:** StockPilot — Manajemen Stok & Prediksi Barang  
**Versi Dokumen:** 1.0 (MVP)  
**Status:** Draft  
**Target Platform:** Desktop (Windows, macOS, Linux) — *Offline-First* dengan *Cloud Sync* opsional  
**Teknologi Utama:** Rust, Tauri v2, SQLite (`sqlx`), Time-Series Forecasting (`augurs` / `statrs`)

---

## 1. Ringkasan Eksekutif & Visi Produk
**StockPilot** adalah aplikasi manajemen inventaris (*inventory management*) dan prediksi permintaan barang (*demand forecasting*) berkinerja tinggi yang dibangun menggunakan bahasa pemrograman Rust. 

Produk ini dirancang untuk mengatasi dua masalah utama UMKM ritel, grosir, dan distributor menengah:
1. **Kerugian akibat *Stockout* dan *Dead Stock*:** Pemilik usaha sering kehabisan barang laris atau menimbun barang tidak laku karena keputusan *restock* masih berdasarkan insting.
2. **Aplikasi Berat & Ketergantungan Internet:** Sistem ERP/POS berbasis web sering lambat saat mengelola ribuan SKU, boros RAM di komputer kasir spesifikasi rendah, serta lumpuh saat koneksi internet toko terputus.

**Visi:** Menghadirkan asisten manajemen gudang yang ultra-ringan, berjalan 100% stabil secara *offline*, dan mampu memberikan rekomendasi *restock* akurat secara instan tanpa biaya server AI bulanan.

---

## 2. Target Pengguna (User Personas)

| Persona | Peran | Masalah Utama | Kebutuhan Utama |
| :--- | :--- | :--- | :--- |
| **Pemilik Usaha (Owner)** | Pengambil keputusan pembelian & keuangan | Modal tertahan di *dead stock*, sulit memantau stok dari jarak jauh. | Laporan valuasi stok, peringatan *restock* otomatis, prediksi tren penjualan. |
| **Admin Gudang** | Pencatatan barang masuk, keluar, & *stock opname* | Input manual lambat, sering selisih antara stok fisik dan sistem. | Pemindaian *barcode* cepat, riwayat mutasi stok yang transparan (*audit trail*). |
| **Kasir / Staff Toko** | Transaksi harian di meja kasir | PC kasir spesifikasi rendah sering *lag*, internet toko tidak stabil. | Aplikasi ringan (RAM < 100 MB), respons instan, tetap jalan tanpa internet. |

---

## 3. Ruang Lingkup Fitur (Functional Requirements)

### 3.1. Fase 1: MVP (Core Inventory & Local Forecasting)
Fokus pada operasional toko tunggal secara *offline-first*.

1. **Manajemen Master Produk (SKU)**
   * CRUD produk: Nama, SKU, Barcode (EAN-13/Code-128), Kategori, Satuan, Harga Beli (HPP), Harga Jual, dan *Lead Time* Supplier (dalam hari).
   * Impor & ekspor data massal melalui format CSV/Excel.
2. **Buku Besar Mutasi Stok (*Immutable Stock Ledger*)**
   * Setiap perubahan stok (Barang Masuk, Penjualan, Retur, Penyesuaian/*Stock Opname*) dicatat sebagai transaksi *append-only* (tidak menimpa angka langsung) untuk mencegah kecurangan dan memudahkan audit.
   * Dukungan input cepat via *USB Barcode Scanner* dan *keyboard shortcuts*.
3. **Mesin Prediksi & Rekomendasi Restock (Core USP)**
   * Menghitung **Reorder Point (ROP)** dan **Safety Stock** secara otomatis di perangkat lokal berdasarkan histori penjualan 30–90 hari terakhir.
   * **Dashboard "Wajib Pesan Hari Ini":** Daftar produk yang stoknya mendekati atau di bawah batas ROP beserta rekomendasi jumlah pesanan (*Suggested Order Quantity*).
   * **Detektor *Dead Stock*:** Menandai barang yang tidak mengalami pergerakan penjualan selama periode tertentu (misalnya > 60 hari).
4. **Laporan & Cetak**
   * Ekspor laporan mutasi stok, valuasi aset gudang, dan *Purchase Order* (PO) ke format PDF dan CSV.

### 3.2. Fase 2: Ekspansi & Monetisasi (Multi-Cabang & Automasi)
1. **Cloud Sync & Multi-Cabang:** Sinkronisasi otomatis antar cabang saat koneksi internet tersedia menggunakan mekanisme *event-sync* / CRDT.
2. **Notifikasi Cerdas:** Pengiriman ringkasan harian stok kritis ke WhatsApp atau Telegram pemilik usaha.
3. **Integrasi Eksternal:** Konektor sinkronisasi stok dua arah dengan *marketplace* (Tokopedia, Shopee) atau sistem POS pihak ketiga.

---

## 4. Spesifikasi Algoritma Prediksi (Forecasting Engine)

Seluruh komputasi dilakukan secara lokal di Rust menggunakan *crate* statistik/time-series agar berjalan dalam hitungan milidetik:

* **Rata-rata Penjualan Harian ($\bar{d}$):** Dihitung menggunakan *Exponential Moving Average* (EMA) agar lebih responsif terhadap lonjakan tren terbaru.
* **Safety Stock ($SS$):**
  $$SS = Z \times \sigma_d \times \sqrt{L}$$
  *Di mana $Z$ adalah faktor tingkat layanan (misal $1.65$ untuk *service level* 95%), $\sigma_d$ adalah standar deviasi permintaan harian, dan $L$ adalah rata-rata waktu tunggu pengiriman supplier (lead time).*
* **Reorder Point ($ROP$):**
  $$ROP = (\bar{d} \times L) + SS$$
* **Rekomendasi Jumlah Pesanan ($Q$):**
  $$Q = (\bar{d} \times T_{review}) + SS - S_{current}$$
  *Di mana $T_{review}$ adalah target hari ketahanan stok (misal 14 hari) dan $S_{current}$ adalah stok tersedia saat ini.*

---

## 5. Arsitektur Teknis & Tech Stack

### 5.1. Komponen Sistem
* **Core Backend (Rust):** Menangani logika bisnis, validasi transaksi, koneksi database, dan *forecasting engine*.
* **Database Lokal:** `SQLite` dalam mode **WAL (Write-Ahead Logging)** agar pembacaan analitik tidak memblokir pencatatan transaksi.
* **Antarmuka (Desktop UI):** **Tauri v2** dengan *frontend* ringan (Svelte / SolidJS / React + Tailwind CSS).

### 5.2. Daftar Crate Utama (`Cargo.toml`)
* `tokio` — Async runtime untuk I/O database dan *background task*.
* `sqlx` — Query SQLite yang *compile-time checked* dan aman.
* `tauri` — Pembungkus aplikasi desktop lintas platform berukuran kecil.
* `augurs` / `statrs` — Komputasi *time-series forecasting* dan statistik.
* `serde` & `csv` — Serialisasi data dan impor/ekspor spreadsheet.
* `printpdf` — Pembuatan dokumen PO dan laporan PDF secara lokal.

### 5.3. Skema Database Inti (Ringkasan)
1. `products`: `id`, `sku`, `barcode`, `name`, `category`, `cost_price`, `sell_price`, `lead_time_days`, `created_at`
2. `suppliers`: `id`, `name`, `contact`, `avg_lead_time_days`
3. `stock_movements`: `id`, `product_id`, `movement_type` (`IN`, `OUT`, `ADJUST`), `quantity_change`, `reference_note`, `timestamp`
4. `forecast_snapshots`: `id`, `product_id`, `predicted_daily_demand`, `safety_stock`, `reorder_point`, `calculated_at`

---

## 6. Persyaratan Non-Fungsional (NFR)
* **Performa:** Waktu muat aplikasi (*cold start*) < 1,5 detik. Pencarian produk dari 50.000 SKU harus selesai dalam < 50 ms.
* **Efisiensi Sumber Daya:** Konsumsi RAM saat *idle* < 60 MB; ukuran *installer* aplikasi < 20 MB.
* **Keandalan Data:** Transaksi stok wajib menggunakan *ACID database transactions*. Fitur *auto-backup* database SQLite harian ke folder lokal atau Google Drive.
* **Keamanan:** Enkripsi database opsional (SQLCipher) dan manajemen hak akses berbasis peran (*Role-Based Access Control*: Owner, Admin Gudang, Kasir).

---

## 7. Model Bisnis & Monetisasi
1. **Starter (One-Time License — Rp 750.000 / perangkat):**
   * 100% *offline*, tanpa biaya bulanan, fitur penuh manajemen stok & prediksi lokal. Menarik bagi UMKM yang anti-langganan.
2. **Pro / Multi-Branch (Langganan SaaS — Rp 150.000 / cabang / bulan):**
   * Termasuk *Cloud Sync* real-time, akses *dashboard* pantauan dari HP Owner, *backup* otomatis ke *cloud*, dan notifikasi WhatsApp/Telegram.
3. **Enterprise / Add-ons:**
   * Integrasi *marketplace* (Shopee/Tokopedia) dan kustomisasi laporan ERP.

---

## 8. Peta Jalan Pengembangan (Roadmap MVP — 4 Minggu)
* **Minggu 1 (Fondasi & Database):** Setup proyek Tauri + Rust, desain migrasi SQLite (`sqlx`), dan implementasi *Stock Ledger* (CRUD produk & mutasi stok).
* **Minggu 2 (Forecasting Engine):** Implementasi modul perhitungan EMA, *Safety Stock*, *Reorder Point*, dan deteksi *Dead Stock* beserta *unit test*.
* **Minggu 3 (UI/UX & Barcode Workflow):** Pembangunan antarmuka kasir/gudang yang ramah *keyboard* & *barcode scanner*, serta *dashboard* rekomendasi *restock*.
* **Minggu 4 (Polish, Import/Export & Packaging):** Fitur impor CSV, cetak PO ke PDF, generator data *dummy* 1 tahun untuk demo, serta *build installer* Windows (`.msi`/`.exe`) dan Linux (`.AppImage`).

---

## 9. Metrik Keberhasilan (KPI)
* **Teknis:** 0 *crash* saat simulasi 100.000 baris transaksi mutasi stok.
* **Bisnis (Validasi Awal):** Minimal 5 toko/UMKM menggunakan versi beta selama 30 hari dengan penurunan kejadian *stockout* minimal 20%.