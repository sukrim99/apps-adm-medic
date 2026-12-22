use axum::http::HeaderMap;

use crate::error::AppError;
use crate::web::auth::AuthUser;

pub fn verify_csrf(
    user: &AuthUser,
    headers: &HeaderMap,
    form_token: Option<&str>,
) -> Result<(), AppError> {
    let header_token = headers
        .get("X-CSRF-Token")
        .and_then(|v| v.to_str().ok())
        .map(str::trim);
    let candidate = form_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(header_token);

    let Some(provided) = candidate else {
        return Err(AppError::CsrfInvalid);
    };

    if constant_time_eq(provided.as_bytes(), user.csrf_token.as_bytes()) {
        Ok(())
    } else {
        Err(AppError::CsrfInvalid)
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
