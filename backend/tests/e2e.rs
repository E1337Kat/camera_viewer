//! End to end against the real go2rtc: log in, open `cam1`, receive video.
//!
//! Ignored by default because it needs the go2rtc container. Run it with
//!   E2E_GO2RTC_URL=ws://<go2rtc address>:1984 cargo test --test e2e -- --ignored
//! `CLAUDE.md` says how to find the address.

mod common;

use common::{
    PUBLIC_ORIGIN, log_in, next_message, open_stream, serve_on_loopback, test_state_with_go2rtc,
};
use futures_util::SinkExt;
use tokio_tungstenite::tungstenite::Message;

/// The codec list a browser sends, shortened to the H.264 profiles.
const MSE_REQUEST: &str = r#"{"type":"mse","value":"avc1.640029,avc1.64002A,avc1.640033"}"#;

const VIDEO_MESSAGES_TO_WAIT_FOR: usize = 5;

#[tokio::test]
#[ignore = "needs the real go2rtc; set E2E_GO2RTC_URL"]
async fn logged_in_user_receives_video_from_the_real_go2rtc() {
    let go2rtc_url = std::env::var("E2E_GO2RTC_URL")
        .expect("set E2E_GO2RTC_URL, for example ws://172.18.0.2:1984");
    let state = test_state_with_go2rtc(&go2rtc_url);
    let app_address = serve_on_loopback(&state).await;
    let cookie = log_in(&state).await;

    let mut browser = open_stream(app_address, "cam1", Some(&cookie), Some(PUBLIC_ORIGIN))
        .await
        .expect("the stream opens");
    browser.send(Message::text(MSE_REQUEST)).await.unwrap();

    let Some(Message::Text(answer)) = next_message(&mut browser).await else {
        panic!("the first message is not go2rtc's text answer");
    };
    assert!(
        answer.starts_with(r#"{"type":"mse","value":"video/mp4; codecs="#),
        "{answer}"
    );

    for message_number in 1..=VIDEO_MESSAGES_TO_WAIT_FOR {
        let Some(Message::Binary(video_bytes)) = next_message(&mut browser).await else {
            panic!("message {message_number} after the answer is not video");
        };
        if message_number == 1 {
            // An MP4 file starts with a box of type `ftyp`.
            assert_eq!(&video_bytes[4..8], b"ftyp");
        }
    }
}
