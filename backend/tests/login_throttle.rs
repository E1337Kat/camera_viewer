//! The login throttle, seen through `POST /api/login` in-process.
//! `throttle.rs` tests the counting itself, including the 15-minute window.
//!
//! The addresses are from the ranges reserved for documentation (RFC 5737).

mod common;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ORIGIN, RETRY_AFTER, SET_COOKIE};
use axum::http::{Request, StatusCode};
use common::{
    PASSWORD, PUBLIC_ORIGIN, USERNAME, body_text, current_code, login_request, login_request_from,
    send, test_state, wrong_code,
};
use private_webcam::web::AppState;
use std::sync::Arc;

const WRONG_PASSWORD: &str = "wrong password!";

/// Fails five logins from one address, each under a username of its own so
/// that only the address reaches its limit.
async fn fail_five_logins_from(state: &Arc<AppState>, client_address: &str) {
    for attempt_number in 1..=5 {
        let username = format!("nobody-{attempt_number}");
        let request = login_request_from(client_address, &username, WRONG_PASSWORD, &wrong_code());
        let response = send(state, request).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "failure {attempt_number} from {client_address}"
        );
    }
}

#[tokio::test]
async fn sixth_failure_from_one_address_gets_429() {
    let state = test_state();
    fail_five_logins_from(&state, "203.0.113.1").await;

    let sixth = login_request_from("203.0.113.1", "nobody-6", WRONG_PASSWORD, &wrong_code());
    let response = send(&state, sixth).await;

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry_after: u64 = response.headers()[RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        (1..=15 * 60).contains(&retry_after),
        "Retry-After is {retry_after}"
    );
    assert!(response.headers().get(SET_COOKIE).is_none());
    assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
    assert_eq!(body_text(response).await, "");
}

#[tokio::test]
async fn sixth_failure_for_one_username_from_six_addresses_gets_429() {
    let state = test_state();
    for last_number in 1..=5 {
        let client_address = format!("203.0.113.{last_number}");
        let request = login_request_from(&client_address, USERNAME, PASSWORD, &wrong_code());
        let response = send(&state, request).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{client_address}"
        );
    }

    let sixth = login_request_from("203.0.113.6", USERNAME, PASSWORD, &wrong_code());
    assert_eq!(
        send(&state, sixth).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );

    // Another name is still looked at from that sixth address.
    let other_name = login_request_from("203.0.113.6", "nobody", WRONG_PASSWORD, &wrong_code());
    assert_eq!(
        send(&state, other_name).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn one_address_reaching_its_limit_does_not_hold_back_another() {
    let state = test_state();
    fail_five_logins_from(&state, "203.0.113.1").await;

    let from_the_limited_address =
        login_request_from("203.0.113.1", USERNAME, PASSWORD, &current_code());
    assert_eq!(
        send(&state, from_the_limited_address).await.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "the right password and code do not get past the limit"
    );

    let from_another_address =
        login_request_from("203.0.113.2", USERNAME, PASSWORD, &current_code());
    assert_eq!(
        send(&state, from_another_address).await.status(),
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn username_that_belongs_to_nobody_is_limited_like_a_real_one() {
    let state = test_state();
    for last_number in 1..=5 {
        let client_address = format!("203.0.113.{last_number}");
        let request = login_request_from(&client_address, "mallory", WRONG_PASSWORD, &wrong_code());
        assert_eq!(
            send(&state, request).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    // A 401 here would tell a guesser that "mallory" is not a user.
    let sixth = login_request_from("203.0.113.6", "mallory", WRONG_PASSWORD, &wrong_code());
    assert_eq!(
        send(&state, sixth).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn successful_login_is_not_counted_as_a_failure() {
    let state = test_state();
    let failed_login = || login_request_from("203.0.113.1", USERNAME, PASSWORD, &wrong_code());

    for _ in 0..4 {
        let response = send(&state, failed_login()).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    let right_login = login_request_from("203.0.113.1", USERNAME, PASSWORD, &current_code());
    assert_eq!(
        send(&state, right_login).await.status(),
        StatusCode::NO_CONTENT
    );

    // Had the successful login been counted, this fifth failure would be the
    // sixth attempt and get 429.
    let fifth_failure = send(&state, failed_login()).await;
    assert_eq!(fifth_failure.status(), StatusCode::UNAUTHORIZED);
    let sixth_failure = send(&state, failed_login()).await;
    assert_eq!(sixth_failure.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn address_is_the_last_one_in_the_header_not_one_the_caller_claims() {
    let state = test_state();
    // Each request claims a new address in front of the one Caddy adds.
    for attempt_number in 1..=5 {
        let forwarded_for = format!("198.51.100.{attempt_number}, 203.0.113.1");
        let username = format!("nobody-{attempt_number}");
        let request = login_request_from(&forwarded_for, &username, WRONG_PASSWORD, &wrong_code());
        assert_eq!(
            send(&state, request).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    let sixth = login_request_from(
        "198.51.100.6, 203.0.113.1",
        "nobody-6",
        WRONG_PASSWORD,
        &wrong_code(),
    );
    assert_eq!(
        send(&state, sixth).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn requests_that_name_no_address_share_one_limit() {
    let state = test_state();
    for attempt_number in 1..=5 {
        let username = format!("nobody-{attempt_number}");
        let request = login_request(&username, WRONG_PASSWORD, &wrong_code());
        assert_eq!(
            send(&state, request).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    // No header, and a header that is not an address: neither came through
    // Caddy, and both are counted together.
    let without_header = login_request("nobody-6", WRONG_PASSWORD, &wrong_code());
    assert_eq!(
        send(&state, without_header).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    let not_an_address =
        login_request_from("not an address", "nobody-7", WRONG_PASSWORD, &wrong_code());
    assert_eq!(
        send(&state, not_an_address).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn requests_refused_before_the_login_is_read_are_not_counted() {
    let state = test_state();
    for _ in 0..6 {
        let malformed = Request::post("/api/login")
            .header(ORIGIN, PUBLIC_ORIGIN)
            .header(CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", "203.0.113.1")
            .body(Body::from(r#"{"username":"alice"}"#))
            .unwrap();
        assert_eq!(
            send(&state, malformed).await.status(),
            StatusCode::BAD_REQUEST
        );

        let mut from_another_site =
            login_request_from("203.0.113.1", USERNAME, WRONG_PASSWORD, &wrong_code());
        from_another_site
            .headers_mut()
            .insert(ORIGIN, "https://evil.example.net".parse().unwrap());
        assert_eq!(
            send(&state, from_another_site).await.status(),
            StatusCode::FORBIDDEN
        );
    }

    let right_login = login_request_from("203.0.113.1", USERNAME, PASSWORD, &current_code());
    assert_eq!(
        send(&state, right_login).await.status(),
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn login_request_larger_than_the_limit_gets_400_and_is_not_counted() {
    let state = test_state();
    // The throttle remembers the usernames of failed logins, so a request
    // must not be able to hand it a very long one.
    let long_username = "a".repeat(5000);
    for _ in 0..6 {
        let request = login_request_from("203.0.113.1", &long_username, WRONG_PASSWORD, "000000");
        let response = send(&state, request).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_text(response).await, "");
    }

    let right_login = login_request_from("203.0.113.1", USERNAME, PASSWORD, &current_code());
    assert_eq!(
        send(&state, right_login).await.status(),
        StatusCode::NO_CONTENT
    );
}
