use argon2::password_hash::rand_core::{OsRng, RngCore};
use axum::extract::FromRequestParts;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue};
use sha2::{Digest, Sha256};

use crate::domain::{hex_encode, now_wib, Role, UserId};
use crate::error::AppError;
use crate::modules::core_auth::repo;
use crate::web::AppState;

pub const SESSION_COOKIE_NAME: &str = "medic_session";

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: UserId,
    pub username: String,
    pub full_name: String,
    pub role: Role,
    pub csrf_token: String,
    pub token_hash: String,
}

pub struct OptionalAuthUser(pub Option<AuthUser>);

pub fn generate_random_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    hex_encode(&bytes)
}

pub fn hash_token(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    hex_encode(&hasher.finalize())
}

pub fn extract_session_token(headers: &HeaderMap) -> Option<String> {
    for header_value in headers.get_all(COOKIE) {
        let Ok(cookie_str) = header_value.to_str() else {
            continue;
        };
        for pair in cookie_str.split(';') {
            let trimmed = pair.trim();
            if let Some(val) = trimmed.strip_prefix(&format!("{SESSION_COOKIE_NAME}=")) {
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

pub fn build_session_cookie(
    raw_token: &str,
    max_age_seconds: i64,
) -> Result<HeaderValue, AppError> {
    let value = format!(
        "{SESSION_COOKIE_NAME}={raw_token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age_seconds}"
    );
    HeaderValue::from_str(&value)
        .map_err(|_| AppError::Internal("Gagal menyusun cookie sesi.".to_string()))
}

pub fn build_browser_session_cookie(raw_token: &str) -> Result<HeaderValue, AppError> {
    let value = format!("{SESSION_COOKIE_NAME}={raw_token}; HttpOnly; SameSite=Lax; Path=/");
    HeaderValue::from_str(&value)
        .map_err(|_| AppError::Internal("Gagal menyusun cookie sesi.".to_string()))
}

pub fn clear_session_cookie() -> HeaderValue {
    HeaderValue::from_static("medic_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
}

pub fn append_set_cookie(headers: &mut HeaderMap, cookie: HeaderValue) {
    headers.append(SET_COOKIE, cookie);
}

pub fn require_role(user: &AuthUser, allowed: &[Role]) -> Result<(), AppError> {
    if allowed.contains(&user.role) {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "Peran akun Anda tidak memiliki izin untuk membuka atau mengubah bagian ini."
                .to_string(),
        ))
    }
}

async fn resolve_auth_user(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Option<AuthUser>, AppError> {
    let Some(raw_token) = extract_session_token(headers) else {
        return Ok(None);
    };
    let token_hash = hash_token(&raw_token);
    let now = now_wib();
    let Some(row) = repo::find_valid_session_by_hash(&state.pool, &token_hash, &now).await? else {
        return Ok(None);
    };
    let Some(role) = Role::parse(&row.role) else {
        return Ok(None);
    };
    Ok(Some(AuthUser {
        user_id: UserId(row.user_id),
        username: row.username,
        full_name: row.full_name,
        role,
        csrf_token: row.csrf_token,
        token_hash,
    }))
}

impl FromRequestParts<AppState> for OptionalAuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = resolve_auth_user(&parts.headers, state).await?;
        Ok(OptionalAuthUser(user))
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match resolve_auth_user(&parts.headers, state).await? {
            Some(user) => Ok(user),
            None => Err(AppError::Unauthorized),
        }
    }
}
