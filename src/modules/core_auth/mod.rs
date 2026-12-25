use axum::routing::{get, post};
use axum::Router;

use crate::web::AppState;

pub mod audit;
pub mod handlers;
pub mod password;
pub mod rate_limit;
pub mod repo;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/setup",
            get(handlers::setup_page).post(handlers::setup_submit),
        )
        .route(
            "/login",
            get(handlers::login_page).post(handlers::login_submit),
        )
        .route("/logout", post(handlers::logout_submit))
        .route(
            "/admin/users",
            get(handlers::users_page).post(handlers::users_create),
        )
        .route("/admin/users/{id}/toggle", post(handlers::users_toggle))
        .route(
            "/admin/users/{id}/reset-password",
            post(handlers::users_reset_password),
        )
        .route(
            "/admin/settings",
            get(handlers::settings_page).post(handlers::settings_update),
        )
}
