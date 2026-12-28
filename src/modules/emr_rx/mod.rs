use axum::routing::{get, post};
use axum::Router;

use crate::web::AppState;

pub mod handlers;
pub mod repo;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/emr", get(handlers::emr_index))
        .route("/emr/rx-row", get(handlers::emr_rx_row))
        .route("/emr/history/{visit_id}", get(handlers::emr_history_detail))
        .route("/emr/{visit_id}/vitals", post(handlers::emr_vitals_submit))
        .route(
            "/emr/{visit_id}",
            get(handlers::emr_detail_page).post(handlers::emr_submit),
        )
}
