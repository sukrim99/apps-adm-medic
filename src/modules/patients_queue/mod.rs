use axum::routing::{get, post};
use axum::Router;

use crate::web::AppState;

pub mod handlers;
pub mod repo;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/patients",
            get(handlers::patients_index).post(handlers::patient_create),
        )
        .route("/patients/search", get(handlers::patients_search))
        .route("/patients/new", get(handlers::patient_new_page))
        .route("/patients/{id}", get(handlers::patient_detail))
        .route("/patients/{id}/edit", post(handlers::patient_edit))
        .route("/patients/{id}/merge", post(handlers::patient_merge))
        .route("/visits", post(handlers::visit_register))
        .route("/visits/{id}/cancel", post(handlers::visit_cancel))
        .route("/visits/{id}/delete", post(handlers::visit_delete))
}
