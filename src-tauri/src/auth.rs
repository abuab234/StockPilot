use std::collections::HashMap;
use std::fmt;
use std::fmt::Write as _;
use std::str::FromStr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqlitePool};

use crate::error::AppError;

const PIN_HASH_ITERATIONS: u32 = 100_000;
const SALT_LEN_BYTES: usize = 16;
const MAX_FAILED_ATTEMPTS: u32 = 5;
const LOCKOUT_DURATION: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UserRole {
    Owner,
    Cashier,
}

impl UserRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Cashier => "cashier",
        }
    }
}

impl fmt::Display for UserRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UserRole {
    type Err = AppError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "owner" => Ok(Self::Owner),
            "cashier" => Ok(Self::Cashier),
            _ => Err(AppError::Validation(format!(
                "Role pengguna tidak valid: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionUser {
    pub id: i64,
    pub name: String,
    pub role: UserRole,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicUser {
    pub id: i64,
    pub name: String,
    pub role: UserRole,
}

impl<'r> FromRow<'r, SqliteRow> for PublicUser {
    fn from_row(row: &'r SqliteRow) -> Result<Self, sqlx::Error> {
        let raw_role: String = row.try_get("role")?;
        let role =
            UserRole::from_str(&raw_role).map_err(|err| sqlx::Error::Decode(Box::new(err)))?;
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            role,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserRecord {
    pub id: i64,
    pub name: String,
    pub role: UserRole,
    pub is_active: bool,
    pub created_at: String,
}

impl<'r> FromRow<'r, SqliteRow> for UserRecord {
    fn from_row(row: &'r SqliteRow) -> Result<Self, sqlx::Error> {
        let raw_role: String = row.try_get("role")?;
        let role =
            UserRole::from_str(&raw_role).map_err(|err| sqlx::Error::Decode(Box::new(err)))?;
        let active_int: i64 = row.try_get("is_active")?;
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            role,
            is_active: active_int != 0,
            created_at: row.try_get("created_at")?,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthStatus {
    pub has_owner: bool,
    pub current_user: Option<SessionUser>,
    pub active_users: Vec<PublicUser>,
}

#[derive(Debug, Clone, Copy)]
struct AttemptState {
    failures: u32,
    locked_until: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct LoginRateLimiter {
    attempts: Mutex<HashMap<i64, AttemptState>>,
}

impl LoginRateLimiter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn check_locked(&self, user_id: i64, now: Instant) -> Result<(), AppError> {
        let mut map = self
            .attempts
            .lock()
            .map_err(|_| AppError::Internal("Rate limiter lock poisoned".to_owned()))?;

        if let Some(state) = map.get(&user_id).copied()
            && let Some(until) = state.locked_until
        {
            if now < until {
                let secs = until.saturating_duration_since(now).as_secs().max(1);
                return Err(AppError::Unauthorized(format!(
                    "Akun terkunci sementara setelah 5x PIN salah. Coba lagi dalam {secs} detik."
                )));
            }
            map.remove(&user_id);
        }
        Ok(())
    }

    fn record_failure(&self, user_id: i64, now: Instant) -> Result<Option<u64>, AppError> {
        let mut map = self
            .attempts
            .lock()
            .map_err(|_| AppError::Internal("Rate limiter lock poisoned".to_owned()))?;

        let entry = map.entry(user_id).or_insert(AttemptState {
            failures: 0,
            locked_until: None,
        });
        entry.failures = entry.failures.saturating_add(1);
        if entry.failures >= MAX_FAILED_ATTEMPTS {
            entry.locked_until = Some(now + LOCKOUT_DURATION);
            return Ok(Some(LOCKOUT_DURATION.as_secs()));
        }
        Ok(None)
    }

    fn clear(&self, user_id: i64) -> Result<(), AppError> {
        let mut map = self
            .attempts
            .lock()
            .map_err(|_| AppError::Internal("Rate limiter lock poisoned".to_owned()))?;
        map.remove(&user_id);
        Ok(())
    }
}

/// Validates that a PIN is strictly 4 to 6 ASCII digits (`0-9`).
///
/// # Errors
/// Returns `AppError::Validation` if the PIN length or character set is invalid.
pub fn validate_pin(pin: &str) -> Result<(), AppError> {
    if !(4..=6).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AppError::Validation(
            "PIN harus terdiri dari 4 sampai 6 digit angka (0-9).".to_owned(),
        ));
    }
    Ok(())
}

fn validate_user_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Nama pengguna tidak boleh kosong.".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn generate_salt_hex() -> Result<String, AppError> {
    let mut salt = [0_u8; SALT_LEN_BYTES];
    getrandom::fill(&mut salt).map_err(|err| {
        AppError::Internal(format!("Gagal membuat random salt dari OS entropy: {err}"))
    })?;
    Ok(encode_hex(&salt))
}

fn hash_pin_with_salt(pin: &str, salt_hex: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt_hex.as_bytes());
    hasher.update(b":");
    hasher.update(pin.as_bytes());
    let mut digest: [u8; 32] = hasher.finalize().into();

    for _ in 1..PIN_HASH_ITERATIONS {
        digest = Sha256::digest(digest).into();
    }
    encode_hex(&digest)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn verify_pin_constant_time(pin: &str, salt_hex: &str, expected_hash_hex: &str) -> bool {
    let candidate = hash_pin_with_salt(pin, salt_hex);
    constant_time_eq(candidate.as_bytes(), expected_hash_hex.as_bytes())
}

/// Returns whether an owner exists, the current session user, and all active profiles without secrets.
///
/// # Errors
/// Returns `AppError::Database` on SQLite query failure.
pub async fn get_auth_status_db(
    pool: &SqlitePool,
    current_user: Option<SessionUser>,
) -> Result<AuthStatus, AppError> {
    let owner_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'owner' AND is_active = 1")
            .fetch_one(pool)
            .await?;

    let active_users = sqlx::query_as::<_, PublicUser>(
        "SELECT id, name, role
         FROM users
         WHERE is_active = 1
         ORDER BY CASE WHEN role = 'owner' THEN 0 ELSE 1 END, id ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(AuthStatus {
        has_owner: owner_count > 0,
        current_user,
        active_users,
    })
}

/// Ensures at least one Owner account exists on startup (idempotent default `"Owner"` with PIN `"123456"`).
///
/// # Errors
/// Returns `AppError::Internal` or `AppError::Database` if entropy generation or query execution fails.
pub async fn ensure_default_owner_db(pool: &SqlitePool) -> Result<(), AppError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing_owners: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'owner'")
            .fetch_one(&mut *tx)
            .await?;

    if existing_owners > 0 {
        tx.commit().await?;
        return Ok(());
    }

    let salt_hex = generate_salt_hex()?;
    let pin_hash = hash_pin_with_salt("123456", &salt_hex);

    sqlx::query(
        "INSERT INTO users (name, role, pin_hash, pin_salt, is_active)
         VALUES ('Owner', 'owner', ?, ?, 1)",
    )
    .bind(&pin_hash)
    .bind(&salt_hex)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

/// Updates the logged-in Owner's display name and optionally replaces their PIN.
///
/// # Errors
/// Returns `AppError::Validation`, `AppError::NotFound`, `AppError::Internal`, or `AppError::Database`.
pub async fn update_own_account_db(
    pool: &SqlitePool,
    owner_id: i64,
    name: &str,
    new_pin: Option<&str>,
) -> Result<SessionUser, AppError> {
    let clean_name = validate_user_name(name)?;
    let updated_row = if let Some(pin) = new_pin {
        validate_pin(pin)?;
        let salt_hex = generate_salt_hex()?;
        let pin_hash = hash_pin_with_salt(pin, &salt_hex);
        sqlx::query_as::<_, PublicUser>(
            "UPDATE users
             SET name = ?, pin_hash = ?, pin_salt = ?
             WHERE id = ?
             RETURNING id, name, role",
        )
        .bind(&clean_name)
        .bind(&pin_hash)
        .bind(&salt_hex)
        .bind(owner_id)
        .fetch_optional(pool)
        .await?
    } else {
        sqlx::query_as::<_, PublicUser>(
            "UPDATE users
             SET name = ?
             WHERE id = ?
             RETURNING id, name, role",
        )
        .bind(&clean_name)
        .bind(owner_id)
        .fetch_optional(pool)
        .await?
    };

    let user = updated_row.ok_or_else(|| {
        AppError::NotFound(format!("Pengguna dengan id {owner_id} tidak ditemukan"))
    })?;

    Ok(SessionUser {
        id: user.id,
        name: user.name,
        role: user.role,
    })
}

#[derive(sqlx::FromRow)]
struct AuthCredentialRow {
    id: i64,
    name: String,
    role: String,
    pin_hash: String,
    pin_salt: String,
    is_active: i64,
}

/// Verifies a user's PIN with constant-time comparison and per-user rate-limiting.
///
/// # Errors
/// Returns `AppError::Unauthorized`, `AppError::Forbidden`, `AppError::Validation`, or `AppError::Database`.
pub async fn authenticate_user_db(
    pool: &SqlitePool,
    rate_limiter: &LoginRateLimiter,
    user_id: i64,
    pin: &str,
) -> Result<SessionUser, AppError> {
    validate_pin(pin)?;
    let now = Instant::now();
    rate_limiter.check_locked(user_id, now)?;

    let row = sqlx::query_as::<_, AuthCredentialRow>(
        "SELECT id, name, role, pin_hash, pin_salt, is_active
         FROM users
         WHERE id = ?",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::Unauthorized("Profil pengguna tidak ditemukan.".to_owned()))?;

    if row.is_active == 0 {
        return Err(AppError::Forbidden(
            "Akun pengguna sedang dinonaktifkan.".to_owned(),
        ));
    }

    let role = UserRole::from_str(&row.role)?;

    if !verify_pin_constant_time(pin, &row.pin_salt, &row.pin_hash) {
        if let Some(secs) = rate_limiter.record_failure(user_id, now)? {
            return Err(AppError::Unauthorized(format!(
                "PIN salah 5x berturut-turut. Akun dikunci selama {secs} detik."
            )));
        }
        return Err(AppError::Unauthorized("PIN salah.".to_owned()));
    }

    rate_limiter.clear(user_id)?;

    Ok(SessionUser {
        id: row.id,
        name: row.name,
        role,
    })
}

/// Lists all users (active and inactive) without exposing PIN hashes or salts.
///
/// # Errors
/// Returns `AppError::Database` on query failure.
pub async fn list_users_db(pool: &SqlitePool) -> Result<Vec<UserRecord>, AppError> {
    let users = sqlx::query_as::<_, UserRecord>(
        "SELECT id, name, role, is_active, created_at
         FROM users
         ORDER BY CASE WHEN role = 'owner' THEN 0 ELSE 1 END, id ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(users)
}

/// Creates a new Owner or Cashier user with a salted stretched-SHA-256 PIN hash.
///
/// # Errors
/// Returns `AppError::Validation` or `AppError::Database`.
pub async fn create_user_db(
    pool: &SqlitePool,
    name: &str,
    role: UserRole,
    pin: &str,
) -> Result<UserRecord, AppError> {
    let clean_name = validate_user_name(name)?;
    validate_pin(pin)?;
    let salt_hex = generate_salt_hex()?;
    let pin_hash = hash_pin_with_salt(pin, &salt_hex);

    let user = sqlx::query_as::<_, UserRecord>(
        "INSERT INTO users (name, role, pin_hash, pin_salt, is_active)
         VALUES (?, ?, ?, ?, 1)
         RETURNING id, name, role, is_active, created_at",
    )
    .bind(clean_name)
    .bind(role.as_str())
    .bind(pin_hash)
    .bind(salt_hex)
    .fetch_one(pool)
    .await?;

    Ok(user)
}

/// Resets an existing user's PIN using a fresh random salt.
///
/// # Errors
/// Returns `AppError::Validation`, `AppError::NotFound`, or `AppError::Database`.
pub async fn reset_user_pin_db(
    pool: &SqlitePool,
    user_id: i64,
    new_pin: &str,
) -> Result<(), AppError> {
    validate_pin(new_pin)?;
    let salt_hex = generate_salt_hex()?;
    let pin_hash = hash_pin_with_salt(new_pin, &salt_hex);

    let result = sqlx::query("UPDATE users SET pin_hash = ?, pin_salt = ? WHERE id = ?")
        .bind(pin_hash)
        .bind(salt_hex)
        .bind(user_id)
        .execute(pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Pengguna dengan id {user_id} tidak ditemukan"
        )));
    }
    Ok(())
}

/// Activates or deactivates a user while protecting against self-lockout or removing the last active Owner.
///
/// # Errors
/// Returns `AppError::Forbidden`, `AppError::NotFound`, or `AppError::Database`.
pub async fn toggle_user_active_db(
    pool: &SqlitePool,
    actor_user_id: i64,
    target_user_id: i64,
    is_active: bool,
) -> Result<UserRecord, AppError> {
    if !is_active && actor_user_id == target_user_id {
        return Err(AppError::Forbidden(
            "Tidak dapat menonaktifkan akun yang sedang login.".to_owned(),
        ));
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let target = sqlx::query_as::<_, UserRecord>(
        "SELECT id, name, role, is_active, created_at FROM users WHERE id = ?",
    )
    .bind(target_user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        AppError::NotFound(format!(
            "Pengguna dengan id {target_user_id} tidak ditemukan"
        ))
    })?;

    if !is_active && target.role == UserRole::Owner && target.is_active {
        let active_owners: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'owner' AND is_active = 1")
                .fetch_one(&mut *tx)
                .await?;
        if active_owners <= 1 {
            return Err(AppError::Forbidden(
                "Tidak dapat menonaktifkan akun Owner aktif terakhir.".to_owned(),
            ));
        }
    }

    let active_flag = i64::from(is_active);
    let updated = sqlx::query_as::<_, UserRecord>(
        "UPDATE users
         SET is_active = ?
         WHERE id = ?
         RETURNING id, name, role, is_active, created_at",
    )
    .bind(active_flag)
    .bind(target_user_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(updated)
}
