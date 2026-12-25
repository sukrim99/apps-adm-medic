use std::sync::OnceLock;

use axum::Router;
use sqlx::SqlitePool;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

use crate::config::AppConfig;
use crate::domain::{today_display_id, Role};
use crate::error::AppError;
use crate::modules::{
    billing_print, core_auth, emr_rx, patients_queue, pharmacy_stock, reports_backup, vitals_triage,
};

pub mod auth;
pub mod csrf;
pub mod dashboard;
pub mod static_files;
pub mod template;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: AppConfig,
    pub login_limiter: core_auth::rate_limit::LoginRateLimiter,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: AppConfig) -> Self {
        Self {
            pool,
            config,
            login_limiter: core_auth::rate_limit::LoginRateLimiter::default(),
        }
    }
}

#[derive(Clone)]
pub struct FlashMessage {
    pub kind: &'static str,
    pub text: String,
}

static LAN_DISPLAY: OnceLock<String> = OnceLock::new();

pub fn set_lan_address(addr: String) {
    let _ = LAN_DISPLAY.set(addr);
}

pub fn lan_address_display() -> String {
    LAN_DISPLAY
        .get()
        .cloned()
        .unwrap_or_else(|| "127.0.0.1:8080".to_string())
}

#[derive(Clone)]
pub struct ShellContext {
    pub clinic_name: String,
    pub today_display: String,
    pub user_name: String,
    pub role: Role,
    pub role_label: &'static str,
    pub csrf_token: String,
    pub active_nav: &'static str,
    pub lan_address: String,
}

impl ShellContext {
    pub fn from_user(clinic_name: String, user: &auth::AuthUser, active_nav: &'static str) -> Self {
        Self {
            clinic_name,
            today_display: today_display_id(),
            user_name: user.full_name.clone(),
            role: user.role,
            role_label: user.role.display_id(),
            csrf_token: user.csrf_token.clone(),
            active_nav,
            lan_address: lan_address_display(),
        }
    }
}

pub async fn load_clinic_name(pool: &SqlitePool) -> Result<String, AppError> {
    Ok(core_auth::repo::get_clinic_settings(pool)
        .await?
        .map(|s| s.clinic_name)
        .unwrap_or_else(|| "Klinik Praktik Mandiri".to_string()))
}

fn decode_form_component(input: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        match input[i] {
            b'+' => {
                bytes.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < input.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(input[i + 1]), hex_val(input[i + 2])) {
                    bytes.push((hi << 4) | lo);
                    i += 3;
                } else {
                    bytes.push(input[i]);
                    i += 1;
                }
            }
            b => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn parse_form_pairs(raw: &[u8]) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for chunk in raw.split(|b| *b == b'&') {
        if chunk.is_empty() {
            continue;
        }
        let (k, v) = match chunk.iter().position(|b| *b == b'=') {
            Some(pos) => (&chunk[..pos], &chunk[pos + 1..]),
            None => (chunk, &[][..]),
        };
        pairs.push((decode_form_component(k), decode_form_component(v)));
    }
    pairs
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route(
            "/static/{*path}",
            axum::routing::get(static_files::serve_static),
        )
        .merge(dashboard::router())
        .merge(core_auth::router())
        .merge(patients_queue::router())
        .merge(pharmacy_stock::router())
        .merge(vitals_triage::router())
        .merge(emr_rx::router())
        .merge(billing_print::router())
        .merge(reports_backup::router())
        .layer(RequestBodyLimitLayer::new(1024 * 1024))
        .merge(reports_backup::upload_router())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repeated_urlencoded_form_fields() {
        let raw = b"a=hello+world&b=1%2B2&med=1&med=2&empty=";
        let pairs = parse_form_pairs(raw);
        assert_eq!(
            pairs,
            vec![
                ("a".to_string(), "hello world".to_string()),
                ("b".to_string(), "1+2".to_string()),
                ("med".to_string(), "1".to_string()),
                ("med".to_string(), "2".to_string()),
                ("empty".to_string(), "".to_string()),
            ]
        );
    }
}
