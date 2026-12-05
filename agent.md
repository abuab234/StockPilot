# AGENT.md — Panduan Pengembangan StockPilot

Dokumen ini adalah panduan wajib bagi *AI Coding Agent* dan kontributor saat menulis, mengubah, atau meninjau kode pada proyek **StockPilot** (Manajemen Stok & Prediksi Barang berbasis Rust).

---

## 1. Konteks & Tujuan Proyek
**StockPilot** adalah aplikasi desktop *offline-first* untuk manajemen inventaris dan prediksi *restock* barang bagi UMKM/gudang.
* **Prioritas Utama:** Kecepatan respons, efisiensi RAM (< 60 MB saat *idle*), keandalan data transaksi (ACID), dan akurasi perhitungan prediksi lokal tanpa ketergantungan internet.
* **Referensi Utama:** Selalu rujuk `PRD.md` sebelum menambah fitur atau mengubah skema database.

---

## 2. Tech Stack & Arsitektur
* **Core Backend:** Rust (Edition 2021/2024), `tokio` (async runtime).
* **Desktop Framework:** Tauri v2 (IPC berbasis *command* yang terketik kuat / *strongly-typed*).
* **Database:** SQLite dengan mode **WAL (Write-Ahead Logging)** menggunakan `sqlx` (*compile-time checked queries*).
* **Forecasting Engine:** `statrs` / `augurs` untuk komputasi statistik & *time-series* lokal.
* **Frontend:** Svelte / React + TypeScript + Tailwind CSS (ringan, tanpa *state management* berat yang tidak perlu).
* **Export/IO:** `csv`, `serde`, `printpdf`.

---

## 3. Struktur Direktori Standar
Pertahankan pemisahan tanggung jawab (*separation of concerns*) berikut:

```text
stockpilot/
├── PRD.md
├── agent.md
├── src/                        # Frontend (UI/UX, TypeScript, Tailwind)
│   ├── components/
│   ├── pages/
│   └── lib/tauri.ts            # Wrapper invoke() ke Tauri commands
└── src-tauri/                  # Backend Rust
    ├── Cargo.toml
    ├── migrations/             # File migrasi SQLite (sqlx)
    └── src/
        ├── main.rs
        ├── lib.rs              # Registrasi Tauri commands & state
        ├── db/                 # Koneksi SQLite, pool, dan repository queries
        ├── domain/             # Struct model & validasi bisnis
        ├── forecasting/        # Pure functions: EMA, Safety Stock, ROP, Dead Stock
        ├── commands/           # Handler Tauri IPC (tipis, delegasi ke service/db)
        └── error.rs            # Custom error enum (thiserror + Serialize)
```

---

## 4. Aturan Wajib (Hard Rules)

### A. Prinsip Buku Besar Stok (*Immutable Stock Ledger*)
* **DILARANG** menimpa kolom jumlah stok secara langsung (*direct update*) tanpa catatan mutasi.
* Setiap perubahan stok (`IN`, `OUT`, `ADJUST`, `RETURN`) **WAJIB** dicatat sebagai baris baru di tabel `stock_movements` di dalam transaksi database ACID (`sqlx::Transaction`).
* Jika menggunakan kolom *cached stock* untuk kecepatan baca, pembaruannya harus terjadi di dalam transaksi SQL yang sama dengan `INSERT INTO stock_movements`.

### B. Standar Kode Rust
* **DILARANG** menggunakan `.unwrap()` atau `.expect()` di kode produksi (`src-tauri/src/`). Gunakan propagasi error (`?`) dengan tipe `AppError` berbasis `thiserror` yang mengimplementasikan `serde::Serialize` agar bisa dikirim bersih ke *frontend* Tauri.
* Pisahkan logika bisnis murni (terutama di modul `forecasting/`) dari layer database dan Tauri agar mudah diuji dengan *unit test*.
* Pastikan semua query SQL menggunakan *parameterized queries* (`sqlx::query!` atau `sqlx::query_as!`) untuk mencegah SQL Injection.
* Aktifkan `PRAGMA journal_mode = WAL;` dan `PRAGMA foreign_keys = ON;` saat inisialisasi koneksi SQLite.

### C. Forecasting Engine
* Semua rumus prediksi (*Exponential Moving Average*, *Safety Stock*, *Reorder Point*, *Suggested Order Quantity*, dan *Dead Stock Detector*) harus ditulis sebagai **pure functions** yang menerima *slice* data histori dan mengembalikan hasil kalkulasi.
* Tangani *edge cases* dengan aman: produk baru tanpa histori penjualan, *lead time* = 0, standar deviasi = 0, atau pembagian dengan nol (*division by zero*).

### D. UI/UX & Workflow Kasir/Gudang
* Antarmuka harus **Keyboard-First** dan ramah **USB Barcode Scanner** (scanner bekerja seperti input keyboard cepat diakhiri `Enter`).
* Hindari *re-render* berlebihan pada tabel berisi ribuan SKU; gunakan paginasi di level SQLite (`LIMIT` / `OFFSET` atau *keyset pagination*) atau *virtual scrolling*.

---

## 5. Perintah Verifikasi & Testing
Sebelum menyatakan tugas selesai, *agent* **wajib** memastikan semua pemeriksaan berikut lulus tanpa error:

```bash
# 1. Format kode Rust
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check

# 2. Linting ketat (Clippy)
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# 3. Jalankan semua unit test (terutama modul forecasting & ledger)
cargo test --manifest-path src-tauri/Cargo.toml

# 4. Cek tipe TypeScript pada frontend (jika ada perubahan UI)
npm run check # atau npx tsc --noEmit
```

---

## 6. Panduan Migrasi Database
* Setiap perubahan skema tabel wajib dibuat melalui file migrasi baru di `src-tauri/migrations/` dengan format penamaan `YYYYMMDDHHMMSS_deskripsi_singkat.sql`.
* Jangan pernah mengedit file migrasi yang sudah dijalankan di lingkungan produksi/beta.

---

## 7. Checklist Sebelum Commit / PR
1. Apakah transaksi mutasi stok sudah dibungkus dalam `sqlx::Transaction`?
2. Apakah ada `.unwrap()` yang tertinggal di luar modul `#[cfg(test)]`?
3. Apakah fungsi prediksi baru sudah memiliki *unit test* untuk kasus normal dan *edge cases*?
4. Apakah perubahan tetap menjaga target performa (pencarian SKU < 50 ms, konsumsi RAM rendah)?