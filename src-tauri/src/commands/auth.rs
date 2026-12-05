use tauri::State;

use crate::AppState;
use crate::auth::{self, AuthStatus, SessionUser, UserRecord, UserRole};
use crate::error::AppError;

pub(crate) async fn get_auth_status_inner(state: &AppState) -> Result<AuthStatus, AppError> {
    let current_user = state.current_session()?;
    auth::get_auth_status_db(&state.pool, current_user).await
}

pub(crate) async fn update_own_account_inner(
    state: &AppState,
    name: &str,
    new_pin: Option<&str>,
) -> Result<SessionUser, AppError> {
    let owner = state.require_owner()?;
    let updated = auth::update_own_account_db(&state.pool, owner.id, name, new_pin).await?;
    state.set_session(Some(updated.clone()))?;
    Ok(updated)
}

pub(crate) async fn login_with_pin_inner(
    state: &AppState,
    user_id: i64,
    pin: &str,
) -> Result<SessionUser, AppError> {
    let session_user =
        auth::authenticate_user_db(&state.pool, &state.rate_limiter, user_id, pin).await?;
    state.set_session(Some(session_user.clone()))?;
    Ok(session_user)
}

pub(crate) fn logout_inner(state: &AppState) -> Result<(), AppError> {
    state.set_session(None)
}

pub(crate) async fn list_users_inner(state: &AppState) -> Result<Vec<UserRecord>, AppError> {
    let _owner = state.require_owner()?;
    auth::list_users_db(&state.pool).await
}

pub(crate) async fn create_user_inner(
    state: &AppState,
    name: &str,
    role: UserRole,
    pin: &str,
) -> Result<UserRecord, AppError> {
    let _owner = state.require_owner()?;
    auth::create_user_db(&state.pool, name, role, pin).await
}

pub(crate) async fn reset_user_pin_inner(
    state: &AppState,
    user_id: i64,
    new_pin: &str,
) -> Result<(), AppError> {
    let _owner = state.require_owner()?;
    auth::reset_user_pin_db(&state.pool, user_id, new_pin).await
}

pub(crate) async fn toggle_user_active_inner(
    state: &AppState,
    user_id: i64,
    is_active: bool,
) -> Result<UserRecord, AppError> {
    let owner = state.require_owner()?;
    auth::toggle_user_active_db(&state.pool, owner.id, user_id, is_active).await
}

#[tauri::command]
pub async fn get_auth_status(state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    get_auth_status_inner(&state).await
}

#[tauri::command]
pub async fn update_own_account(
    state: State<'_, AppState>,
    name: String,
    new_pin: Option<String>,
) -> Result<SessionUser, AppError> {
    update_own_account_inner(&state, &name, new_pin.as_deref()).await
}

#[tauri::command]
pub async fn login_with_pin(
    state: State<'_, AppState>,
    user_id: i64,
    pin: String,
) -> Result<SessionUser, AppError> {
    login_with_pin_inner(&state, user_id, &pin).await
}

#[tauri::command]
pub async fn logout(state: State<'_, AppState>) -> Result<(), AppError> {
    logout_inner(&state)
}

#[tauri::command]
pub async fn list_users(state: State<'_, AppState>) -> Result<Vec<UserRecord>, AppError> {
    list_users_inner(&state).await
}

#[tauri::command]
pub async fn create_user(
    state: State<'_, AppState>,
    name: String,
    role: UserRole,
    pin: String,
) -> Result<UserRecord, AppError> {
    create_user_inner(&state, &name, role, &pin).await
}

#[tauri::command]
pub async fn reset_user_pin(
    state: State<'_, AppState>,
    user_id: i64,
    new_pin: String,
) -> Result<(), AppError> {
    reset_user_pin_inner(&state, user_id, &new_pin).await
}

#[tauri::command]
pub async fn toggle_user_active(
    state: State<'_, AppState>,
    user_id: i64,
    is_active: bool,
) -> Result<UserRecord, AppError> {
    toggle_user_active_inner(&state, user_id, is_active).await
}
