//! `/healthz`, called on the router in-process with no network.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{body_text, send, test_state};

#[tokio::test]
async fn healthz_answers_ok_and_nothing_else() {
    let request = Request::get("/healthz").body(Body::empty()).unwrap();
    let response = send(&test_state(), request).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "ok");
}

#[tokio::test]
async fn unknown_path_is_not_found() {
    let request = Request::get("/api/config").body(Body::empty()).unwrap();
    let response = send(&test_state(), request).await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
