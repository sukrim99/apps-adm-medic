use axum::routing::{get, post};
use axum::Router;

use crate::web::AppState;

pub mod dispense;
pub mod handlers;
pub mod repo;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/pharmacy", get(handlers::pharmacy_index))
        .route("/pharmacy/stock-in", post(handlers::quick_stock_in))
        .route("/pharmacy/medicines", post(handlers::medicine_create))
        .route("/pharmacy/medicines/{id}", get(handlers::medicine_detail))
        .route(
            "/pharmacy/medicines/{id}/edit",
            post(handlers::medicine_update),
        )
        .route(
            "/pharmacy/medicines/{id}/deactivate",
            post(handlers::medicine_deactivate),
        )
        .route(
            "/pharmacy/medicines/{id}/activate",
            post(handlers::medicine_activate),
        )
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
