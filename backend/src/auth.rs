//! Logging in and out, and the check that a request belongs to a logged-in
//! user.
//!
//! Nothing here logs a password, a one-time code or a session token. A
//! failed login does not log the username either: people type passwords into
//! the username box by mistake.
//!
//! `throttle.rs` limits how often a login can fail.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequestParts, State};
use axum::http::header::{COOKIE, RETRY_AFTER, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use crate::config::User;
use crate::session::SessionKey;
use crate::web::{AppState, client_address, unix_time_now};
use crate::{password, totp};

/// The `__Host-` prefix makes the browser accept the cookie only if it is
/// `Secure`, has `Path=/` and names no domain, so no other site on a
/// neighbouring hostname can plant or overwrite it.
const SESSION_COOKIE_NAME: &str = "__Host-session";

/// A valid secret that belongs to no user. A login for an unknown username
/// checks its code against this, so that it does the same work as a login
/// for a real user. It is not a secret; an unknown user is refused whatever
/// the check finds.
const DUMMY_TOTP_SECRET: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

/// The body of `POST /api/login`. It has no `Debug` output on purpose: it
/// holds the password and the code.
#[derive(Deserialize)]
pub(crate) struct LoginRequest {
    username: String,
    password: String,
    code: String,
}

/// `POST /api/login`: 204 with a session cookie, or 401, or 429 after too
/// many failed logins.
///
/// Both factors are checked on every attempt, whatever the first one finds,
/// and every failure gets the same empty 401. The answer and the time it
/// takes then say nothing about which part was wrong, or whether the
/// username exists.
///
/// The 429 is decided before either factor is looked at, and is the same for
/// a name that belongs to no user, so it says nothing about them either.
pub(crate) async fn login(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: Result<Json<LoginRequest>, JsonRejection>,
) -> Response {
    // The rejection is dropped unread: its text can quote the request body.
    let Ok(Json(request)) = request else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let unix_time = unix_time_now();
    let client_address = client_address(&headers);

    // From here on the attempt counts as a failed login, until it succeeds.
    let admitted = state
        .login_throttle
        .begin_attempt(client_address, &request.username, unix_time);
    if let Err(too_many_failures) = admitted {
        tracing::info!("login refused unexamined: too many failed logins");
        return too_many_failed_logins(too_many_failures.retry_after_seconds);
    }

    let user = find_user(&state, &request.username);

    let stored_hash = user.map(|user| user.password_hash.clone());
    let password_matches = password::verify(request.password, stored_hash).await;
    let code_matches = check_code(&state, user, &request.code, password_matches, unix_time);

    let user = match user {
        Some(user) if password_matches && code_matches => user,
        _ => {
            tracing::info!("login refused");
            return StatusCode::UNAUTHORIZED.into_response();
        }
    };

    state
        .login_throttle
        .attempt_succeeded(client_address, &user.name, unix_time);
    let token = state.sessions.start(&user.name, unix_time);
    tracing::info!(user = %user.name, "login");
    let cookie = session_cookie(&token, state.sessions.session_ttl_seconds());
    (StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]).into_response()
}

/// The answer to a login that the throttle refused: an empty 429 that says
/// when it is worth trying again.
fn too_many_failed_logins(retry_after_seconds: u64) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(RETRY_AFTER, retry_after_seconds.to_string())],
    )
        .into_response()
}

/// `POST /api/logout`: ends the session and tells the browser to drop the cookie.
pub(crate) async fn logout(State(state): State<Arc<AppState>>, user: LoggedInUser) -> Response {
    state.sessions.end(&user.session_key);
    tracing::info!(user = %user.username, "logout");
    (
        StatusCode::NO_CONTENT,
        [(SET_COOKIE, expired_session_cookie())],
    )
        .into_response()
}

#[derive(Serialize)]
pub(crate) struct SessionAnswer {
    username: String,
    cameras: Vec<CameraAnswer>,
}

#[derive(Serialize)]
struct CameraAnswer {
    id: String,
    label: String,
}

/// `GET /api/session`: who is logged in and which cameras they can watch.
/// The UI calls this when it loads, to choose between the login screen and
/// the viewer.
pub(crate) async fn session(
    State(state): State<Arc<AppState>>,
    user: LoggedInUser,
) -> Json<SessionAnswer> {
    let cameras = state
        .config
        .cameras
        .iter()
        .map(|camera| CameraAnswer {
            id: camera.id.clone(),
            label: camera.label.clone(),
        })
        .collect();
    Json(SessionAnswer {
        username: user.username,
        cameras,
    })
}

/// Proof that a request carries the cookie of a live session. A handler that
/// takes this as an argument cannot run without one: axum answers 401 first.
pub struct LoggedInUser {
    pub username: String,
    /// For ending the session, or asking later whether it is still live.
    pub session_key: SessionKey,
}

impl FromRequestParts<Arc<AppState>> for LoggedInUser {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = session_token(&parts.headers).ok_or(StatusCode::UNAUTHORIZED)?;
        let session_key = SessionKey::of(token);
        let username = state
            .sessions
            .username_for(&session_key, unix_time_now())
            .ok_or(StatusCode::UNAUTHORIZED)?;
        Ok(LoggedInUser {
            username,
            session_key,
        })
    }
}

fn find_user<'a>(state: &'a AppState, username: &str) -> Option<&'a User> {
    state.config.users.iter().find(|user| user.name == username)
}

/// Checks the one-time code. If the password was right as well, the code's
/// time step is remembered, and from then on this code and any older one are
/// refused for this user.
///
/// Checking and remembering happen under one lock, so two requests that
/// arrive together with the same code cannot both get in.
///
/// A right code sent with a wrong password is not used up. Someone who
/// mistypes their password can then try again with the code still on their
/// phone, and an attacker gains nothing: the code opens nothing by itself.
fn check_code(
    state: &AppState,
    user: Option<&User>,
    code: &str,
    password_matches: bool,
    unix_time: u64,
) -> bool {
    let mut last_steps = state
        .last_totp_step_by_username
        .lock()
        .expect("no code panics while holding the TOTP step lock");

    let Some(user) = user else {
        totp::verify(DUMMY_TOTP_SECRET, code, unix_time, None);
        return false;
    };

    let last_step = last_steps.get(&user.name).copied();
    let Some(matched_step) = totp::verify(&user.totp_secret, code, unix_time, last_step) else {
        return false;
    };
    if password_matches {
        last_steps.insert(user.name.clone(), matched_step);
    }
    true
}

/// The session cookie. Each attribute is a security decision, and none of
/// them can be configured:
/// - `Secure`: sent over HTTPS only, never in clear text.
/// - `HttpOnly`: page scripts cannot read it, so a script injected into the
///   page cannot steal the session.
/// - `SameSite=Strict`: not sent with requests that another site starts.
/// - `Path=/`: required by the `__Host-` prefix.
///
/// `Max-Age` makes the browser drop the cookie when the session ends.
fn session_cookie(token: &str, session_ttl_seconds: u64) -> String {
    format!(
        "{SESSION_COOKIE_NAME}={token}; Max-Age={session_ttl_seconds}; \
         Path=/; Secure; HttpOnly; SameSite=Strict"
    )
}

/// Replaces the session cookie with an empty one that expires at once.
fn expired_session_cookie() -> String {
    format!("{SESSION_COOKIE_NAME}=; Max-Age=0; Path=/; Secure; HttpOnly; SameSite=Strict")
}

/// Finds our cookie among those the browser sent: `name=value; name=value`.
fn session_token(headers: &HeaderMap) -> Option<&str> {
    for cookie_header in headers.get_all(COOKIE) {
        let Ok(cookie_text) = cookie_header.to_str() else {
            continue;
        };
        for name_and_value in cookie_text.split(';') {
            let Some((name, value)) = name_and_value.trim().split_once('=') else {
                continue;
            };
            if name == SESSION_COOKIE_NAME {
                return Some(value);
            }
        }
    }
    None
}
