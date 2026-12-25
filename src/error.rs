use askama::Template;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Validasi gagal: {0}")]
    Validation(String),
    #[error("Belum masuk ke sistem")]
    Unauthorized,
    #[error("Akses ditolak: {0}")]
    Forbidden(String),
    #[error("Data tidak ditemukan: {0}")]
    NotFound(String),
    #[error("Konflik data: {0}")]
    Conflict(String),
    #[error("Terlalu banyak percobaan: {0}")]
    TooManyRequests(String),
    #[error("Token keamanan sesi tidak valid")]
    CsrfInvalid,
    #[error("Kesalahan database: {0}")]
    Database(#[from] sqlx::Error),
    #[error("Kesalahan internal: {0}")]
    Internal(String),
}

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorTemplate {
    status_code: u16,
    title: String,
    message: String,
    back_href: &'static str,
    back_label: &'static str,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, title, message, back_href, back_label) = match self {
            AppError::Validation(msg) => (
                StatusCode::BAD_REQUEST,
                "Data Belum Sesuai",
                msg,
                "/",
                "Kembali ke Beranda",
            ),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "Silakan Masuk Dulu",
                "Sesi Anda sudah berakhir atau belum masuk. Silakan masuk kembali.".to_string(),
                "/login",
                "Halaman Masuk",
            ),
            AppError::Forbidden(msg) => (
                StatusCode::FORBIDDEN,
                "Akses Ditolak",
                msg,
                "/",
                "Kembali ke Beranda",
            ),
            AppError::NotFound(msg) => (
                StatusCode::NOT_FOUND,
                "Halaman Tidak Ditemukan",
                msg,
                "/",
                "Kembali ke Beranda",
            ),
            AppError::Conflict(msg) => (
                StatusCode::CONFLICT,
                "Tidak Dapat Diproses",
                msg,
                "/",
                "Kembali ke Beranda",
            ),
            AppError::TooManyRequests(msg) => (
                StatusCode::TOO_MANY_REQUESTS,
                "Terlalu Banyak Percobaan",
                msg,
                "/login",
                "Halaman Masuk",
            ),
            AppError::CsrfInvalid => (
                StatusCode::FORBIDDEN,
                "Permintaan Tidak Valid",
                "Token keamanan formulir tidak cocok atau kedaluwarsa. Muat ulang halaman lalu coba lagi.".to_string(),
                "/",
                "Kembali ke Beranda",
            ),
            AppError::Database(err) => {
                let db_code = match &err {
                    sqlx::Error::Database(db) => db.code().map(|c| c.to_string()),
                    _ => None,
                };
                let error_category = match &err {
                    sqlx::Error::RowNotFound => "row_not_found",
                    sqlx::Error::PoolTimedOut => "pool_timed_out",
                    sqlx::Error::PoolClosed => "pool_closed",
                    sqlx::Error::Database(_) => "database",
                    sqlx::Error::Io(_) => "io",
                    sqlx::Error::Protocol(_) => "protocol",
                    sqlx::Error::Decode(_) => "decode",
                    _ => "other",
                };
                tracing::error!(
                    error_category,
                    db_code = db_code.as_deref().unwrap_or("none"),
                    "database error occurred"
                );
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Gangguan Penyimpanan Data",
                    "Terjadi kendala saat mengakses data klinik. Silakan coba beberapa saat lagi.".to_string(),
                    "/",
                    "Kembali ke Beranda",
                )
            }
            AppError::Internal(err) => {
                tracing::error!(detail = %err, "internal server error occurred");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Terjadi Kendala Sistem",
                    "Permintaan belum dapat diselesaikan. Silakan coba lagi atau hubungi Admin.".to_string(),
                    "/",
                    "Kembali ke Beranda",
                )
            }
        };

        let tpl = ErrorTemplate {
            status_code: status.as_u16(),
            title: title.to_string(),
            message,
            back_href,
            back_label,
        };

        match tpl.render() {
            Ok(html) => (status, Html(html)).into_response(),
            Err(_) => (
                status,
                format!(
                    "<h1>{}</h1><p>Terjadi kendala saat menampilkan halaman.</p>",
                    status.as_u16()
                ),
            )
                .into_response(),
        }
    }
}
