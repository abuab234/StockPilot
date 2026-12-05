CREATE TABLE IF NOT EXISTS csv_import_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file_name TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    imported_rows INTEGER NOT NULL CHECK (imported_rows > 0),
    failed_rows INTEGER NOT NULL CHECK (failed_rows >= 0),
    imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_csv_import_logs_file_hash
    ON csv_import_logs (lower(file_name), content_hash);
