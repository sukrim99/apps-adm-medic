use axum::routing::get;
use axum::Router;

use crate::web::AppState;

pub mod handlers;
pub mod repo;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/vitals", get(handlers::vitals_index))
        .route(
            "/vitals/{visit_id}",
            get(handlers::vitals_form_page).post(handlers::vitals_submit),
        )
}
