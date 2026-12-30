//! The stream proxy, between a test browser and a stand-in for go2rtc.
//! Both ends are on loopback ports of this machine.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_go2rtc::{
    FIRST_VIDEO_BYTES, FakeGo2rtc, HANG_UP_REQUEST, MSE_ANSWER, SECOND_VIDEO_BYTES, VANISH_REQUEST,
};
use common::{
    BrowserSocket, PUBLIC_ORIGIN, SESSION_TTL_HOURS, USERNAME, log_in, logout_request,
    next_message, open_stream, send, serve_on_loopback, test_state_with_go2rtc, unix_time_now,
    wait_for_close,
};
use futures_util::SinkExt;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const MSE_REQUEST: &str = r#"{"type":"mse","value":"avc1.640029"}"#;

/// Checks `condition` every few milliseconds for up to ten seconds.
async fn wait_until(what: &str, condition: impl Fn() -> bool) {
    for _ in 0..1000 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("gave up waiting until {what}");
}

/// A running app with a logged-in user, in front of a stand-in go2rtc.
struct Setup {
    go2rtc: FakeGo2rtc,
    state: Arc<private_webcam::web::AppState>,
    app_address: std::net::SocketAddr,
    cookie: String,
}

async fn set_up() -> Setup {
    let go2rtc = FakeGo2rtc::start().await;
    let state = test_state_with_go2rtc(&go2rtc.url);
    let app_address = serve_on_loopback(&state).await;
    let cookie = log_in(&state).await;
    Setup {
        go2rtc,
        state,
        app_address,
        cookie,
    }
}

async fn open_as_logged_in_user(setup: &Setup, camera_id: &str) -> BrowserSocket {
    open_stream(
        setup.app_address,
        camera_id,
        Some(&setup.cookie),
        Some(PUBLIC_ORIGIN),
    )
    .await
    .expect("the stream opens")
}

#[tokio::test]
async fn stream_without_a_session_gets_401() {
    let setup = set_up().await;
    let not_sessions = [None, Some("__Host-session=not-a-token")];

    for cookie in not_sessions {
        let refusal = open_stream(setup.app_address, "cam1", cookie, Some(PUBLIC_ORIGIN)).await;
        assert_eq!(refusal.err(), Some(401), "{cookie:?}");
    }
    assert!(setup.go2rtc.requested_urls().is_empty());
}

#[tokio::test]
async fn stream_of_an_unknown_camera_gets_404() {
    let setup = set_up().await;
    let unknown_ids = [
        "cam3",
        "CAM1",
        // `cam1?src=cam2` and `cam1&src=cam2`, percent-encoded to reach the handler.
        "cam1%3Fsrc%3Dcam2",
        "cam1%26src%3Dcam2",
        // `../config`
        "..%2Fconfig",
    ];

    for camera_id in unknown_ids {
        let refusal = open_stream(
            setup.app_address,
            camera_id,
            Some(&setup.cookie),
            Some(PUBLIC_ORIGIN),
        )
        .await;
        assert_eq!(refusal.err(), Some(404), "{camera_id}");
    }
    assert!(setup.go2rtc.requested_urls().is_empty());
}

#[tokio::test]
async fn stream_from_another_origin_gets_403() {
    let setup = set_up().await;
    let other_origins = [
        Some("https://evil.example.net"),
        Some("http://cameras.example.net"),
        None,
    ];

    for origin in other_origins {
        let refusal = open_stream(setup.app_address, "cam1", Some(&setup.cookie), origin).await;
        assert_eq!(refusal.err(), Some(403), "{origin:?}");
    }
    assert!(setup.go2rtc.requested_urls().is_empty());
}

#[tokio::test]
async fn frames_from_go2rtc_reach_the_browser_unchanged() {
    let setup = set_up().await;
    let mut browser = open_as_logged_in_user(&setup, "cam1").await;

    browser.send(Message::text(MSE_REQUEST)).await.unwrap();

    assert_eq!(
        next_message(&mut browser).await,
        Some(Message::text(MSE_ANSWER))
    );
    assert_eq!(
        next_message(&mut browser).await,
        Some(Message::binary(FIRST_VIDEO_BYTES))
    );
    assert_eq!(
        next_message(&mut browser).await,
        Some(Message::binary(SECOND_VIDEO_BYTES))
    );
}

#[tokio::test]
async fn app_asks_go2rtc_for_the_configured_camera_and_sends_no_browser_headers() {
    let setup = set_up().await;

    let _first = open_as_logged_in_user(&setup, "cam1").await;
    let _second = open_as_logged_in_user(&setup, "cam2").await;

    assert_eq!(
        setup.go2rtc.requested_urls(),
        ["/api/ws?src=cam1", "/api/ws?src=cam2"]
    );
    // go2rtc refuses a request whose `Origin` differs from its own address,
    // and the session cookie is none of its business.
    let headers_passed_on = setup
        .go2rtc
        .seen
        .lock()
        .unwrap()
        .browser_headers_passed_on
        .clone();
    assert!(headers_passed_on.is_empty(), "{headers_passed_on:?}");
}

#[tokio::test]
async fn only_playback_requests_from_the_browser_reach_go2rtc() {
    let setup = set_up().await;
    let mut browser = open_as_logged_in_user(&setup, "cam1").await;

    let must_not_pass = [
        Message::text(r#"{"type":"webrtc/offer","value":"v=0..."}"#),
        Message::text(r#"{"type":"webrtc/candidate","value":"candidate:1"}"#),
        Message::text(r#"{"type":"mp4","value":"avc1.640029"}"#),
        Message::text(r#"{"type":"MSE","value":"avc1.640029"}"#),
        Message::text(r#"{"value":"avc1.640029"}"#),
        Message::text(r#"{"type":"mse","value":{"src":"exec:id"}}"#),
        Message::text("not json at all"),
        Message::binary(&b"\x00\x01\x02"[..]),
    ];
    for message in must_not_pass {
        browser.send(message).await.unwrap();
    }
    // A playback request with extra fields: only the two known ones go on.
    let request_with_extras =
        r#"{"src":"exec:id","type":"mse","value":"avc1.640029","other":[1,2]}"#;
    browser
        .send(Message::text(request_with_extras))
        .await
        .unwrap();

    // The answer shows the last message has been handled, so every earlier
    // one has been too.
    assert_eq!(
        next_message(&mut browser).await,
        Some(Message::text(MSE_ANSWER))
    );
    assert_eq!(setup.go2rtc.text_messages(), [MSE_REQUEST]);
    assert_eq!(setup.go2rtc.seen.lock().unwrap().other_messages, 0);
}

#[tokio::test]
async fn logout_closes_the_open_stream() {
    let setup = set_up().await;
    let mut browser = open_as_logged_in_user(&setup, "cam1").await;
    browser.send(Message::text(MSE_REQUEST)).await.unwrap();
    assert!(next_message(&mut browser).await.is_some());

    let logout = send(&setup.state, logout_request(&setup.cookie)).await;
    assert_eq!(logout.status(), 204);

    wait_for_close(&mut browser).await;
    wait_until("go2rtc sees its connection close", || {
        setup.go2rtc.closed_connections() == 1
    })
    .await;
}

#[tokio::test]
async fn stream_closes_when_its_session_expires() {
    let go2rtc = FakeGo2rtc::start().await;
    let state = test_state_with_go2rtc(&go2rtc.url);
    let app_address = serve_on_loopback(&state).await;

    // A session with three seconds left.
    let session_ttl_seconds = SESSION_TTL_HOURS * 60 * 60;
    let token = state
        .sessions
        .start(USERNAME, unix_time_now() + 3 - session_ttl_seconds);
    let cookie = format!("__Host-session={token}");

    let mut browser = open_stream(app_address, "cam1", Some(&cookie), Some(PUBLIC_ORIGIN))
        .await
        .expect("the stream opens while the session is live");
    browser.send(Message::text(MSE_REQUEST)).await.unwrap();
    assert!(next_message(&mut browser).await.is_some());

    wait_for_close(&mut browser).await;
    wait_until("go2rtc sees its connection close", || {
        go2rtc.closed_connections() == 1
    })
    .await;
}

#[tokio::test]
async fn stream_closes_when_go2rtc_hangs_up() {
    let setup = set_up().await;
    let mut browser = open_as_logged_in_user(&setup, "cam1").await;

    browser.send(Message::text(HANG_UP_REQUEST)).await.unwrap();

    wait_for_close(&mut browser).await;
}

#[tokio::test]
async fn stream_closes_when_go2rtc_vanishes_without_a_goodbye() {
    let setup = set_up().await;
    let mut browser = open_as_logged_in_user(&setup, "cam1").await;

    browser.send(Message::text(VANISH_REQUEST)).await.unwrap();

    wait_for_close(&mut browser).await;
}

#[tokio::test]
async fn go2rtc_connection_closes_when_the_browser_leaves() {
    let setup = set_up().await;
    let mut browser = open_as_logged_in_user(&setup, "cam1").await;
    browser.send(Message::text(MSE_REQUEST)).await.unwrap();
    assert!(next_message(&mut browser).await.is_some());

    browser.close(None).await.unwrap();

    wait_until("go2rtc sees its connection close", || {
        setup.go2rtc.closed_connections() == 1
    })
    .await;
}

#[tokio::test]
async fn go2rtc_connection_closes_when_the_browser_vanishes_without_a_goodbye() {
    let setup = set_up().await;
    let browser = open_as_logged_in_user(&setup, "cam1").await;

    drop(browser);

    wait_until("go2rtc sees its connection close", || {
        setup.go2rtc.closed_connections() == 1
    })
    .await;
}

#[tokio::test]
async fn stream_gets_502_when_go2rtc_is_down() {
    // A port that nothing listens on: bind one, note it, and let it go.
    let unused_port = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let state = test_state_with_go2rtc(&format!("ws://127.0.0.1:{unused_port}"));
    let app_address = serve_on_loopback(&state).await;
    let cookie = log_in(&state).await;

    let refusal = open_stream(app_address, "cam1", Some(&cookie), Some(PUBLIC_ORIGIN)).await;
    assert_eq!(refusal.err(), Some(502));
}

#[tokio::test]
async fn oversized_browser_message_ends_the_stream_and_never_reaches_go2rtc() {
    let setup = set_up().await;
    let mut browser = open_as_logged_in_user(&setup, "cam1").await;

    let huge_value = "a".repeat(100_000);
    let huge_request = format!(r#"{{"type":"mse","value":"{huge_value}"}}"#);
    browser.send(Message::text(huge_request)).await.unwrap();

    wait_for_close(&mut browser).await;
    assert!(setup.go2rtc.text_messages().is_empty());
}
