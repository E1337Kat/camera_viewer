//! Shared by the handler tests: an app with one user and two cameras, and
//! helpers to send it requests in-process, with no network.
//!
//! A WebSocket cannot be opened without a real connection, so the stream
//! tests serve the app on a loopback port of this machine. Nothing leaves it.

// Each test file is built separately and uses only some of these helpers.
#![allow(dead_code)]

pub mod fake_go2rtc;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, COOKIE, ORIGIN, SET_COOKIE};
use axum::http::{Request, Response};
use futures_util::StreamExt;
use private_webcam::web::{self, AppState};
use private_webcam::{config, password};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tower::ServiceExt;

pub const PUBLIC_ORIGIN: &str = "https://cameras.example.net";
pub const USERNAME: &str = "alice";
pub const PASSWORD: &str = "correct horse battery staple";
pub const TOTP_SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
pub const SESSION_TTL_HOURS: u64 = 24;

/// A fresh app. Tests do not share one, so a login in one test cannot use up
/// a code that another test needs.
pub fn test_state() -> Arc<AppState> {
    test_state_with_go2rtc("ws://go2rtc:1984")
}

/// The same app, pointed at a go2rtc of the test's choosing.
pub fn test_state_with_go2rtc(go2rtc_url: &str) -> Arc<AppState> {
    let password_hash = password::hash(PASSWORD).expect("hashing works");
    let config_text = format!(
        r#"
public_origin = "{PUBLIC_ORIGIN}"
listen = "127.0.0.1:8080"
go2rtc_url = "{go2rtc_url}"
session_ttl_hours = {SESSION_TTL_HOURS}

[[users]]
name = "{USERNAME}"
password_hash = "{password_hash}"
totp_secret = "{TOTP_SECRET}"

[[cameras]]
id = "cam1"
label = "Front room"

[[cameras]]
id = "cam2"
label = "Back room"
"#
    );
    let config = config::parse(&config_text).expect("the test config is valid");
    Arc::new(AppState::new(config, test_ui_directory()))
}

/// A stand-in for the built UI: `backend/tests/ui`, which holds one small
/// `index.html`. The tests then need neither Elm nor `frontend/`.
pub fn test_ui_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ui")
}

pub fn unix_time_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// The code an authenticator app would show for the test user right now.
pub fn current_code() -> String {
    code_at(unix_time_now())
}

pub fn code_at(unix_time: u64) -> String {
    let secret = totp_rs::Secret::try_from_base32(TOTP_SECRET).unwrap();
    let generator = totp_rs::Builder::new().with_secret(secret).build().unwrap();
    generator.generate(unix_time).to_string()
}

/// A code that is certainly not valid now: every digit of the right one changed.
pub fn wrong_code() -> String {
    current_code()
        .chars()
        .map(|digit| if digit == '9' { '0' } else { '9' })
        .collect()
}

pub async fn send(state: &Arc<AppState>, request: Request<Body>) -> Response<Body> {
    web::router(state.clone()).oneshot(request).await.unwrap()
}

/// A login request as our own page would send it.
pub fn login_request(username: &str, password: &str, code: &str) -> Request<Body> {
    let body = format!(r#"{{"username":"{username}","password":"{password}","code":"{code}"}}"#);
    Request::post("/api/login")
        .header(ORIGIN, PUBLIC_ORIGIN)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

/// A login request as it reaches the app through Caddy, which names the
/// caller's address in `X-Forwarded-For`.
pub fn login_request_from(
    client_address: &str,
    username: &str,
    password: &str,
    code: &str,
) -> Request<Body> {
    let mut request = login_request(username, password, code);
    request
        .headers_mut()
        .insert("x-forwarded-for", client_address.parse().unwrap());
    request
}

pub fn get_with_cookie(path: &str, cookie: &str) -> Request<Body> {
    Request::get(path)
        .header(COOKIE, cookie)
        .body(Body::empty())
        .unwrap()
}

pub fn logout_request(cookie: &str) -> Request<Body> {
    Request::post("/api/logout")
        .header(ORIGIN, PUBLIC_ORIGIN)
        .header(COOKIE, cookie)
        .body(Body::empty())
        .unwrap()
}

/// Logs the test user in and returns the `name=value` part of the cookie,
/// which is what a browser sends back.
pub async fn log_in(state: &Arc<AppState>) -> String {
    let response = send(state, login_request(USERNAME, PASSWORD, &current_code())).await;
    assert_eq!(response.status(), 204, "the test login failed");
    let set_cookie = set_cookie_header(&response);
    set_cookie.split(';').next().unwrap().to_string()
}

pub fn set_cookie_header(response: &Response<Body>) -> String {
    response
        .headers()
        .get(SET_COOKIE)
        .expect("the response sets a cookie")
        .to_str()
        .unwrap()
        .to_string()
}

pub async fn body_text(response: Response<Body>) -> String {
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The browser's end of a stream in the tests.
pub type BrowserSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Serves the app on a free loopback port and returns its address.
pub async fn serve_on_loopback(state: &Arc<AppState>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = web::router(state.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    address
}

/// Opens a camera's stream as a browser would. On refusal it returns the
/// HTTP status the app answered with.
pub async fn open_stream(
    app_address: SocketAddr,
    camera_id: &str,
    cookie: Option<&str>,
    origin: Option<&str>,
) -> Result<BrowserSocket, u16> {
    let url = format!("ws://{app_address}/api/stream/{camera_id}");
    let mut request = url.into_client_request().unwrap();
    if let Some(cookie) = cookie {
        request
            .headers_mut()
            .insert(COOKIE, cookie.parse().unwrap());
    }
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert(ORIGIN, origin.parse().unwrap());
    }

    match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _handshake_answer)) => Ok(socket),
        Err(tokio_tungstenite::tungstenite::Error::Http(answer)) => Err(answer.status().as_u16()),
        Err(other_error) => panic!("the stream request failed without an answer: {other_error}"),
    }
}

/// The next message on a stream, or `None` once the stream has closed.
/// Panics if nothing happens for ten seconds.
pub async fn next_message(socket: &mut BrowserSocket) -> Option<Message> {
    let next = tokio::time::timeout(Duration::from_secs(10), socket.next())
        .await
        .expect("nothing arrived on the stream for ten seconds");
    match next {
        Some(Ok(Message::Close(_))) | Some(Err(_)) | None => None,
        Some(Ok(message)) => Some(message),
    }
}

/// Reads until the stream closes, skipping any video still on its way.
/// Panics (inside `next_message`) if the stream stays open.
pub async fn wait_for_close(socket: &mut BrowserSocket) {
    while next_message(socket).await.is_some() {}
}
