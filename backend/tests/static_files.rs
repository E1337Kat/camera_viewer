//! The UI files and the security headers, called on the router in-process
//! with no network. The UI directory here is `backend/tests/ui`.

mod common;

use axum::body::Body;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, ORIGIN, REFERRER_POLICY,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{Request, Response, StatusCode};
use common::{body_text, send, test_state};

/// The policy for the test app, whose `public_origin` is
/// `https://cameras.example.net`.
const EXPECTED_CONTENT_SECURITY_POLICY: &str = "default-src 'self'; \
     connect-src 'self' wss://cameras.example.net; \
     media-src 'self' blob:; \
     frame-ancestors 'none'";

fn get(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).unwrap()
}

fn header<'response>(response: &'response Response<Body>, name: &str) -> &'response str {
    response
        .headers()
        .get(name)
        .unwrap_or_else(|| panic!("the response has no {name} header"))
        .to_str()
        .unwrap()
}

fn assert_security_headers(response: &Response<Body>) {
    assert_eq!(
        header(response, CONTENT_SECURITY_POLICY.as_str()),
        EXPECTED_CONTENT_SECURITY_POLICY
    );
    assert_eq!(header(response, X_CONTENT_TYPE_OPTIONS.as_str()), "nosniff");
    assert_eq!(header(response, REFERRER_POLICY.as_str()), "no-referrer");
}

#[tokio::test]
async fn index_page_is_served_without_a_login_and_with_security_headers() {
    let response = send(&test_state(), get("/")).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, CONTENT_TYPE.as_str()), "text/html");
    assert_security_headers(&response);
    // Only `/api/` answers are marked `no-store`; the page itself may be cached.
    assert!(response.headers().get(CACHE_CONTROL).is_none());
    assert!(
        body_text(response)
            .await
            .contains("Placeholder page for the backend tests.")
    );
}

#[tokio::test]
async fn index_page_is_also_served_under_its_file_name() {
    let response = send(&test_state(), get("/index.html")).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_security_headers(&response);
}

#[tokio::test]
async fn api_answer_carries_the_security_headers() {
    let response = send(&test_state(), get("/api/session")).await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_security_headers(&response);
    assert_eq!(header(&response, CACHE_CONTROL.as_str()), "no-store");
}

/// A POST from another site is refused by a layer of ours, before any route
/// runs. The headers must be on that answer too.
#[tokio::test]
async fn refused_post_carries_the_security_headers() {
    let request = Request::post("/api/login")
        .header(ORIGIN, "https://evil.example")
        .body(Body::empty())
        .unwrap();
    let response = send(&test_state(), request).await;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_security_headers(&response);
}

#[tokio::test]
async fn file_that_does_not_exist_is_not_found() {
    let response = send(&test_state(), get("/no-such-file.js")).await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_security_headers(&response);
}

/// `backend/tests/common/mod.rs` exists, one folder above the UI directory.
/// Neither a plain `..` nor a percent-encoded one may reach it.
#[tokio::test]
async fn path_cannot_climb_out_of_the_ui_directory() {
    let paths_that_climb = [
        "/../common/mod.rs",
        "/%2e%2e/common/mod.rs",
        "/..%2fcommon/mod.rs",
        "/x/../../common/mod.rs",
    ];

    for path in paths_that_climb {
        let response = send(&test_state(), get(path)).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn ui_files_cannot_be_written_to() {
    let request = Request::post("/index.html")
        .header(ORIGIN, common::PUBLIC_ORIGIN)
        .body(Body::empty())
        .unwrap();
    let response = send(&test_state(), request).await;

    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}
