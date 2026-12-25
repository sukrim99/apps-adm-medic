use axum::Router;

use crate::web::AppState;

pub mod backup;
pub mod export;
pub mod reports;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(reports::router())
        .merge(export::router())
        .merge(backup::router())
}

pub fn upload_router() -> Router<AppState> {
    backup::upload_router()
}
