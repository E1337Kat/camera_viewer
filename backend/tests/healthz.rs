//! `/healthz`, called on the router in-process with no network.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use private_webcam::web;
use tower::ServiceExt;

#[tokio::test]
async fn healthz_answers_ok_and_nothing_else() {
    let request = Request::get("/healthz").body(Body::empty()).unwrap();
    let response = web::router().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(&body[..], b"ok");
}

#[tokio::test]
async fn unknown_path_is_not_found() {
    let request = Request::get("/api/config").body(Body::empty()).unwrap();
    let response = web::router().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
