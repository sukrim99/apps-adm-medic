use apps_adm_medic::config::AppConfig;
use apps_adm_medic::db::init_memory_pool;
use apps_adm_medic::web::{build_router, AppState};
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn embedded_static_assets_return_ok_and_proper_mime() {
    let pool = init_memory_pool().await.expect("init memory pool");
    let app = build_router(AppState::new(pool, AppConfig::default()));

    let cases = [
        ("/static/css/app.css", "text/css"),
        ("/static/css/print.css", "text/css"),
        ("/static/js/htmx.min.js", "application/javascript"),
    ];

    for (uri, expected_mime) in cases {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .expect("build request"),
            )
            .await
            .expect("send request");
        assert_eq!(resp.status(), StatusCode::OK, "failed URI: {uri}");
        let ct = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            ct.starts_with(expected_mime),
            "unexpected content-type for {uri}: {ct}"
        );
        let bytes = resp
            .into_body()
            .collect()
            .await
            .expect("collect body")
            .to_bytes();
        assert!(!bytes.is_empty(), "empty body for {uri}");
    }

    let missing = app
        .oneshot(
            Request::builder()
                .uri("/static/tidak-ada.css")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("send request");
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}
