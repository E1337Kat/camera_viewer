//! The video stream: a WebSocket from the browser, relayed to go2rtc.
//!
//! go2rtc's API can run commands on the server, so the browser never talks
//! to it directly and never chooses what the app says to it:
//! - the upstream address is built here from a camera id found in the config,
//!   never from anything the browser sent;
//! - of the messages a browser sends, only a request to start MSE playback
//!   is passed on, and it is rebuilt first.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message as BrowserMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as UpstreamMessage;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::auth::LoggedInUser;
use crate::config::{Camera, Config};
use crate::session::SessionKey;
use crate::web::{AppState, comes_from_our_page, unix_time_now};

type UpstreamSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// How often an open stream asks whether its session is still live. A stream
/// therefore stops within this long of a logout or of the session expiring.
const SESSION_CHECK_INTERVAL: Duration = Duration::from_secs(2);

/// A browser only ever sends one short message. Anything larger is refused
/// before it is read into memory.
const LARGEST_BROWSER_MESSAGE_BYTES: usize = 4096;

/// `GET /api/stream/{id}`: opens the stream of one configured camera.
///
/// Refused with 401 without a live session, 403 unless our own page opened
/// it, and 404 for an id that is not in the config. The `Origin` check
/// matters here because browsers let any website open a WebSocket to any
/// other site.
pub(crate) async fn stream(
    State(state): State<Arc<AppState>>,
    user: LoggedInUser,
    Path(requested_id): Path<String>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !comes_from_our_page(&headers, &state.config) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(camera) = find_camera(&state.config, &requested_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };

    // go2rtc is connected first, so that a browser is told at once when the
    // relay is down instead of getting a stream that never starts.
    let upstream = match tokio_tungstenite::connect_async(upstream_url(&state.config, camera)).await
    {
        Ok((upstream, _handshake_answer)) => upstream,
        Err(error) => {
            tracing::warn!(camera = %camera.id, %error, "cannot reach go2rtc");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };

    tracing::info!(user = %user.username, camera = %camera.id, "stream opened");
    let camera_id = camera.id.clone();
    upgrade
        .max_message_size(LARGEST_BROWSER_MESSAGE_BYTES)
        .on_upgrade(move |browser| async move {
            relay(browser, upstream, &state, &user.session_key).await;
            tracing::info!(user = %user.username, camera = %camera_id, "stream closed");
        })
}

fn find_camera<'a>(config: &'a Config, requested_id: &str) -> Option<&'a Camera> {
    config
        .cameras
        .iter()
        .find(|camera| camera.id == requested_id)
}

/// The address of the camera's stream on go2rtc. The id comes from the
/// config, where it is limited to letters, digits, `_` and `-`, so it cannot
/// add a path or a second parameter.
fn upstream_url(config: &Config, camera: &Camera) -> String {
    format!("{}/api/ws?src={}", config.go2rtc_url, camera.id)
}

/// What the relay loop wakes up for.
enum Event {
    /// A message from go2rtc, or `None` if that connection closed or failed.
    FromUpstream(Option<UpstreamMessage>),
    /// A message from the browser, or `None` if that connection closed or failed.
    FromBrowser(Option<BrowserMessage>),
    SessionCheckDue,
}

/// Passes messages between the browser and go2rtc until either side closes
/// or the session ends, then closes both.
async fn relay(
    mut browser: WebSocket,
    mut upstream: UpstreamSocket,
    state: &AppState,
    session_key: &SessionKey,
) {
    let mut session_check = tokio::time::interval(SESSION_CHECK_INTERVAL);

    loop {
        let event = tokio::select! {
            message = upstream.next() => Event::FromUpstream(message.and_then(Result::ok)),
            message = browser.recv() => Event::FromBrowser(message.and_then(Result::ok)),
            _ = session_check.tick() => Event::SessionCheckDue,
        };

        let keep_going = match event {
            Event::FromUpstream(Some(message)) => pass_to_browser(&mut browser, message).await,
            Event::FromBrowser(Some(message)) => pass_to_upstream(&mut upstream, message).await,
            Event::FromUpstream(None) | Event::FromBrowser(None) => false,
            Event::SessionCheckDue => session_is_live(state, session_key),
        };
        if !keep_going {
            break;
        }
    }

    // Either side may already be gone, so a failure to close is not an error.
    let _ = browser.send(BrowserMessage::Close(None)).await;
    let _ = upstream.close(None).await;
}

fn session_is_live(state: &AppState, session_key: &SessionKey) -> bool {
    state
        .sessions
        .username_for(session_key, unix_time_now())
        .is_some()
}

/// Passes video and go2rtc's answers on unchanged. Returns `false` when the
/// stream should stop.
async fn pass_to_browser(browser: &mut WebSocket, message: UpstreamMessage) -> bool {
    match message {
        UpstreamMessage::Text(text) => browser
            .send(BrowserMessage::text(text.as_str()))
            .await
            .is_ok(),
        UpstreamMessage::Binary(bytes) => browser.send(BrowserMessage::Binary(bytes)).await.is_ok(),
        UpstreamMessage::Close(_) => false,
        // Pings and pongs are answered by the WebSocket library on the
        // connection they arrive on; they are not relayed.
        UpstreamMessage::Ping(_) | UpstreamMessage::Pong(_) | UpstreamMessage::Frame(_) => true,
    }
}

/// Passes on a request to start MSE playback and silently drops everything
/// else. Returns `false` when the stream should stop.
async fn pass_to_upstream(upstream: &mut UpstreamSocket, message: BrowserMessage) -> bool {
    match message {
        BrowserMessage::Text(text) => match mse_request_for_upstream(text.as_str()) {
            Some(request) => upstream.send(UpstreamMessage::text(request)).await.is_ok(),
            None => true,
        },
        BrowserMessage::Close(_) => false,
        BrowserMessage::Binary(_) | BrowserMessage::Ping(_) | BrowserMessage::Pong(_) => true,
    }
}

/// The only message a browser may send to go2rtc: "start MSE playback, these
/// are the codecs I can play".
#[derive(Deserialize, Serialize)]
struct PlayerRequest {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    value: String,
}

/// Returns the message to send to go2rtc for a browser's text message, or
/// `None` if the message must not be passed on.
///
/// go2rtc's WebSocket takes other message types too (WebRTC offers among
/// them), which this app has no use for. The message is rebuilt from its two
/// known fields instead of being copied, so nothing else can ride along.
fn mse_request_for_upstream(browser_text: &str) -> Option<String> {
    let request: PlayerRequest = serde_json::from_str(browser_text).ok()?;
    if request.kind != "mse" {
        return None;
    }
    serde_json::to_string(&request).ok()
}
