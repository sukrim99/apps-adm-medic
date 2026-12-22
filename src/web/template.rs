use askama::Template;
use axum::response::{Html, IntoResponse, Response};

use crate::error::AppError;

pub struct HtmlTemplate<T>(pub T);

impl<T: Template> IntoResponse for HtmlTemplate<T> {
    fn into_response(self) -> Response {
        match self.0.render() {
            Ok(html) => Html(html).into_response(),
            Err(err) => {
                AppError::Internal(format!("Gagal merender template HTML: {err}")).into_response()
            }
        }
    }
}
