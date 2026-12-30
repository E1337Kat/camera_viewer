//! A stand-in for go2rtc on a loopback port: it notes what the app asks it
//! and sends it, and answers a playback request the way the real one does.

use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};

/// What the stand-in answers to a playback request, as the real go2rtc does:
/// one text message naming the codecs, then video as binary messages.
pub const MSE_ANSWER: &str = r#"{"type":"mse","value":"video/mp4; codecs=\"avc1.640029\""}"#;
pub const FIRST_VIDEO_BYTES: &[u8] = b"\x00\x00\x00\x18ftyp-first-part-of-the-video";
pub const SECOND_VIDEO_BYTES: &[u8] = &[0, 1, 2, 3, 254, 255];

/// A playback request that makes the stand-in hang up instead of answering.
pub const HANG_UP_REQUEST: &str = r#"{"type":"mse","value":"hang-up"}"#;
/// A playback request that makes the stand-in drop the connection with no
/// closing message, as a go2rtc that is killed or restarted would.
pub const VANISH_REQUEST: &str = r#"{"type":"mse","value":"vanish"}"#;

/// Everything the stand-in go2rtc saw, for the tests to inspect.
#[derive(Default)]
pub struct Seen {
    /// Path and query of each connection, in order.
    pub requested_urls: Vec<String>,
    /// Names of the `Origin` and `Cookie` headers that arrived, if any did.
    pub browser_headers_passed_on: Vec<String>,
    pub text_messages: Vec<String>,
    pub other_messages: usize,
    pub closed_connections: usize,
}

pub struct FakeGo2rtc {
    pub url: String,
    pub seen: Arc<Mutex<Seen>>,
}

impl FakeGo2rtc {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Seen::default()));
        tokio::spawn(accept_connections(listener, seen.clone()));
        Self { url, seen }
    }

    pub fn requested_urls(&self) -> Vec<String> {
        self.seen.lock().unwrap().requested_urls.clone()
    }

    pub fn text_messages(&self) -> Vec<String> {
        self.seen.lock().unwrap().text_messages.clone()
    }

    pub fn closed_connections(&self) -> usize {
        self.seen.lock().unwrap().closed_connections
    }
}

async fn accept_connections(listener: TcpListener, seen: Arc<Mutex<Seen>>) {
    loop {
        let (connection, _) = listener.accept().await.unwrap();
        tokio::spawn(play_go2rtc(connection, seen.clone()));
    }
}

async fn play_go2rtc(connection: TcpStream, seen: Arc<Mutex<Seen>>) {
    let seen_by_handshake = seen.clone();
    let note_the_request = move |request: &Request, answer: Response| {
        let mut seen = seen_by_handshake.lock().unwrap();
        seen.requested_urls.push(request.uri().to_string());
        for header_name in ["origin", "cookie"] {
            if request.headers().contains_key(header_name) {
                seen.browser_headers_passed_on.push(header_name.to_string());
            }
        }
        Ok::<Response, ErrorResponse>(answer)
    };
    let mut socket = tokio_tungstenite::accept_hdr_async(connection, note_the_request)
        .await
        .unwrap();

    while let Some(Ok(message)) = socket.next().await {
        match message {
            Message::Text(text) => {
                seen.lock().unwrap().text_messages.push(text.to_string());
                if text.as_str() == HANG_UP_REQUEST {
                    break;
                }
                if text.as_str() == VANISH_REQUEST {
                    return;
                }
                socket.send(Message::text(MSE_ANSWER)).await.unwrap();
                socket
                    .send(Message::binary(FIRST_VIDEO_BYTES))
                    .await
                    .unwrap();
                socket
                    .send(Message::binary(SECOND_VIDEO_BYTES))
                    .await
                    .unwrap();
            }
            Message::Close(_) => break,
            _ => seen.lock().unwrap().other_messages += 1,
        }
    }
    let _ = socket.close(None).await;
    seen.lock().unwrap().closed_connections += 1;
}
