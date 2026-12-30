//! Login, session and logout, called on the router in-process.

mod common;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ORIGIN, SET_COOKIE};
use axum::http::{Request, StatusCode};
use common::{
    PASSWORD, PUBLIC_ORIGIN, SESSION_TTL_HOURS, USERNAME, body_text, current_code, get_with_cookie,
    log_in, login_request, logout_request, send, set_cookie_header, test_state, unix_time_now,
    wrong_code,
};

const SESSION_TTL_SECONDS: u64 = SESSION_TTL_HOURS * 60 * 60;

#[tokio::test]
async fn login_then_session_then_logout_then_401() {
    let state = test_state();
    let cookie = log_in(&state).await;

    let session = send(&state, get_with_cookie("/api/session", &cookie)).await;
    assert_eq!(session.status(), StatusCode::OK);
    assert_eq!(
        body_text(session).await,
        r#"{"username":"alice","cameras":[{"id":"cam1","label":"Front room"},{"id":"cam2","label":"Back room"}]}"#
    );

    let logout = send(&state, logout_request(&cookie)).await;
    assert_eq!(logout.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        set_cookie_header(&logout),
        "__Host-session=; Max-Age=0; Path=/; Secure; HttpOnly; SameSite=Strict"
    );

    let session_after_logout = send(&state, get_with_cookie("/api/session", &cookie)).await;
    assert_eq!(session_after_logout.status(), StatusCode::UNAUTHORIZED);
    let second_logout = send(&state, logout_request(&cookie)).await;
    assert_eq!(second_logout.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn every_kind_of_failed_login_gets_the_same_401() {
    let state = test_state();
    let failed_logins = [
        (
            "right password, wrong code",
            USERNAME,
            PASSWORD,
            wrong_code(),
        ),
        (
            "right code, wrong password",
            USERNAME,
            "wrong password!",
            current_code(),
        ),
        ("both wrong", USERNAME, "wrong password!", wrong_code()),
        ("unknown user", "mallory", PASSWORD, current_code()),
        ("empty code", USERNAME, PASSWORD, String::new()),
    ];

    let mut answers = Vec::new();
    for (what, username, password, code) in failed_logins {
        let response = send(&state, login_request(username, password, &code)).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{what}");
        assert!(response.headers().get(SET_COOKIE).is_none(), "{what}");

        // Everything a client can see, apart from the date.
        let headers = format!("{:?}", response.headers());
        answers.push((headers, body_text(response).await));
    }

    for answer in &answers {
        assert_eq!(answer, &answers[0]);
    }
    assert_eq!(answers[0].1, "", "the 401 has no body");
}

#[tokio::test]
async fn session_cookie_has_exactly_the_required_attributes() {
    let state = test_state();
    let response = send(&state, login_request(USERNAME, PASSWORD, &current_code())).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let set_cookie = set_cookie_header(&response);
    let (name_and_token, attributes) = set_cookie.split_once("; ").unwrap();
    let (name, token) = name_and_token.split_once('=').unwrap();

    assert_eq!(name, "__Host-session");
    assert_eq!(token.len(), 64);
    assert!(token.chars().all(|character| character.is_ascii_hexdigit()));
    assert_eq!(
        attributes,
        format!("Max-Age={SESSION_TTL_SECONDS}; Path=/; Secure; HttpOnly; SameSite=Strict")
    );
    assert_eq!(body_text(response).await, "");
}

#[tokio::test]
async fn expired_session_gets_401() {
    let state = test_state();
    let now = unix_time_now();

    // Sessions started in the past, straight in the store: one whose hours
    // ran out a minute ago and one with a minute left.
    let expired_token = state
        .sessions
        .start(USERNAME, now - SESSION_TTL_SECONDS - 60);
    let live_token = state
        .sessions
        .start(USERNAME, now - SESSION_TTL_SECONDS + 60);

    let expired_cookie = format!("__Host-session={expired_token}");
    let expired = send(&state, get_with_cookie("/api/session", &expired_cookie)).await;
    assert_eq!(expired.status(), StatusCode::UNAUTHORIZED);

    let live_cookie = format!("__Host-session={live_token}");
    let live = send(&state, get_with_cookie("/api/session", &live_cookie)).await;
    assert_eq!(live.status(), StatusCode::OK);
}

#[tokio::test]
async fn login_from_another_origin_is_refused_even_with_the_right_credentials() {
    let state = test_state();
    let other_origins = [
        Some("https://evil.example.net"),
        // Same host, but not HTTPS.
        Some("http://cameras.example.net"),
        // Same host, another port.
        Some("https://cameras.example.net:8443"),
        Some("https://cameras.example.net.evil.example"),
        Some("null"),
        None,
    ];

    for origin in other_origins {
        let mut request = login_request(USERNAME, PASSWORD, &current_code());
        request.headers_mut().remove(ORIGIN);
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert(ORIGIN, origin.parse().unwrap());
        }

        let response = send(&state, request).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin:?}");
        assert!(response.headers().get(SET_COOKIE).is_none(), "{origin:?}");
    }

    // The refused requests did not use up the code.
    log_in(&state).await;
}

#[tokio::test]
async fn logout_from_another_origin_is_refused_and_the_session_lives_on() {
    let state = test_state();
    let cookie = log_in(&state).await;

    let mut request = logout_request(&cookie);
    request
        .headers_mut()
        .insert(ORIGIN, "https://evil.example.net".parse().unwrap());
    let response = send(&state, request).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let session = send(&state, get_with_cookie("/api/session", &cookie)).await;
    assert_eq!(session.status(), StatusCode::OK);
}

#[tokio::test]
async fn origin_is_compared_without_regard_to_letter_case() {
    let state = test_state();
    let mut request = login_request(USERNAME, PASSWORD, &current_code());
    request
        .headers_mut()
        .insert(ORIGIN, "HTTPS://Cameras.Example.NET".parse().unwrap());

    assert_eq!(send(&state, request).await.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn requests_without_a_live_session_get_401() {
    let state = test_state();
    let cookie = log_in(&state).await;
    let (_, token) = cookie.split_once('=').unwrap();

    let no_cookie = Request::get("/api/session").body(Body::empty()).unwrap();
    assert_eq!(
        send(&state, no_cookie).await.status(),
        StatusCode::UNAUTHORIZED
    );

    let not_sessions = [
        "__Host-session=".to_string(),
        "__Host-session=not-a-token".to_string(),
        // The right token under another cookie name.
        format!("session={token}"),
        format!("__Host-session={}", token.to_uppercase()),
    ];
    for cookie in not_sessions {
        let response = send(&state, get_with_cookie("/api/session", &cookie)).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{cookie}");
        assert_eq!(body_text(response).await, "");

        let logout = send(&state, logout_request(&cookie)).await;
        assert_eq!(logout.status(), StatusCode::UNAUTHORIZED, "{cookie}");
    }
}

#[tokio::test]
async fn session_cookie_is_found_among_other_cookies() {
    let state = test_state();
    let cookie = log_in(&state).await;
    let with_others = format!("theme=dark; {cookie}; other=1");

    let response = send(&state, get_with_cookie("/api/session", &with_others)).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn code_that_logged_someone_in_cannot_be_used_again() {
    let state = test_state();
    let code = current_code();

    let first = send(&state, login_request(USERNAME, PASSWORD, &code)).await;
    assert_eq!(first.status(), StatusCode::NO_CONTENT);

    let replay = send(&state, login_request(USERNAME, PASSWORD, &code)).await;
    assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn code_sent_with_a_wrong_password_is_not_used_up() {
    let state = test_state();
    let code = current_code();

    let typo = send(
        &state,
        login_request(USERNAME, "correct horse battery stapel", &code),
    )
    .await;
    assert_eq!(typo.status(), StatusCode::UNAUTHORIZED);

    let retry = send(&state, login_request(USERNAME, PASSWORD, &code)).await;
    assert_eq!(retry.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn two_logins_at_once_with_one_code_let_only_one_in() {
    let state = test_state();
    let code = current_code();

    let (first, second) = tokio::join!(
        send(&state, login_request(USERNAME, PASSWORD, &code)),
        send(&state, login_request(USERNAME, PASSWORD, &code)),
    );

    let mut statuses = [first.status(), second.status()];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::NO_CONTENT, StatusCode::UNAUTHORIZED]);
}

#[tokio::test]
async fn malformed_login_gets_400_without_echoing_the_request() {
    let state = test_state();
    let malformed_bodies = [
        r#"{"username":"alice","password":"hunter2-hunter2""#,
        r#"{"username":"alice","password":"hunter2-hunter2"}"#,
        r#"{"username":"alice","password":"hunter2-hunter2","code":123456}"#,
        "",
    ];

    for body in malformed_bodies {
        let request = Request::post("/api/login")
            .header(ORIGIN, PUBLIC_ORIGIN)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap();
        let response = send(&state, request).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body_text(response).await, "", "{body}");
    }
}

#[tokio::test]
async fn api_answers_are_never_to_be_cached() {
    let state = test_state();
    let cookie = log_in(&state).await;

    let api_requests = [
        (
            "session, logged in",
            get_with_cookie("/api/session", &cookie),
        ),
        ("session, no cookie", get_with_cookie("/api/session", "")),
        (
            "failed login",
            login_request(USERNAME, PASSWORD, &wrong_code()),
        ),
        ("unknown path", get_with_cookie("/api/nothing-here", "")),
        ("logout", logout_request(&cookie)),
    ];
    for (what, request) in api_requests {
        let response = send(&state, request).await;
        let cache_control = response.headers().get(CACHE_CONTROL);
        assert_eq!(cache_control.unwrap(), "no-store", "{what}");
    }

    let fresh_login = send(
        &test_state(),
        login_request(USERNAME, PASSWORD, &current_code()),
    )
    .await;
    assert_eq!(
        fresh_login.headers().get(CACHE_CONTROL).unwrap(),
        "no-store"
    );

    let healthz = send(&state, get_with_cookie("/healthz", "")).await;
    assert!(healthz.headers().get(CACHE_CONTROL).is_none());
}

#[tokio::test]
async fn login_route_takes_only_post() {
    let state = test_state();
    let response = send(&state, get_with_cookie("/api/login", "")).await;

    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}
