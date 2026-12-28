use axum::routing::{get, post};
use axum::Router;

use crate::web::AppState;

pub mod handlers;
pub mod letters;
pub mod repo;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/billing", get(handlers::billing_index))
        .route(
            "/billing/tariffs",
            get(handlers::tariffs_index).post(handlers::tariff_create),
        )
        .route(
            "/billing/invoices/{invoice_id}/detail",
            get(handlers::billing_invoice_detail),
        )
        .route("/billing/{visit_id}", get(handlers::billing_detail))
        .route("/billing/{visit_id}/pay", post(handlers::billing_pay))
        .route("/billing/{visit_id}/void", post(handlers::billing_void))
        .route(
            "/billing/{visit_id}/receipt",
            get(handlers::billing_receipt),
        )
        .merge(letters::router())
}
