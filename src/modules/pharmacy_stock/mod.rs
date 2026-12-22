use axum::routing::{get, post};
use axum::Router;

use crate::web::AppState;

pub mod dispense;
pub mod handlers;
pub mod repo;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/pharmacy", get(handlers::pharmacy_index))
        .route("/pharmacy/medicines", post(handlers::medicine_create))
        .route("/pharmacy/medicines/{id}", get(handlers::medicine_detail))
        .route(
            "/pharmacy/medicines/{id}/stock-in",
            post(handlers::stock_in),
        )
        .route(
            "/pharmacy/medicines/{id}/adjust",
            post(handlers::stock_adjust),
        )
        .merge(dispense::router())
}
