//! The app's HTTP routes and the rules that apply to all of them.
//! `PLAN.md` §4 lists the complete surface.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::{CACHE_CONTROL, ORIGIN};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};

use crate::auth;
use crate::config::Config;
use crate::session::SessionStore;
use crate::stream;

/// Everything the request handlers share. It lives as long as the process.
pub struct AppState {
    pub config: Config,
    pub sessions: SessionStore,
    /// For each user, the time step of the one-time code they last logged in
    /// with. `auth::login` uses it to refuse a code that was already used.
    /// A restart forgets it, so a code seen in the 90 seconds before a
    /// restart could be used once more; that is accepted.
    pub(crate) last_totp_step_by_username: Mutex<HashMap<String, u64>>,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        let sessions = SessionStore::new(config.session_ttl_hours);
        Self {
            config,
            sessions,
            last_totp_step_by_username: Mutex::new(HashMap::new()),
        }
    }
}

/// Builds the router. Tests call this directly, with no network.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/login", post(auth::login))
        .route("/api/logout", post(auth::logout))
        .route("/api/session", get(auth::session))
        .route("/api/stream/{id}", get(stream::stream))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            refuse_posts_from_other_sites,
        ))
        .layer(middleware::from_fn(forbid_caching_of_api_answers))
        .with_state(state)
}

/// The current time in seconds since 1970.
pub(crate) fn unix_time_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the system clock is set later than 1970")
        .as_secs()
}

/// Liveness check for Docker and Caddy. It needs no login, so it says "ok"
/// and nothing else: no version, no uptime, nothing about users or cameras.
async fn healthz() -> &'static str {
    "ok"
}

/// Refuses a POST unless it was sent by our own page.
///
/// A browser adds an `Origin` header to every POST, naming the site whose
/// page sent it, and a page cannot fake it. Requiring ours stops another
/// website from logging a visitor in or out behind their back. The cookie's
/// `SameSite=Strict` already keeps the session cookie out of such requests;
/// this check also covers the login request, which carries no cookie yet.
async fn refuse_posts_from_other_sites(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    if request.method() == Method::POST && !comes_from_our_page(request.headers(), &state.config) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

/// Answers whether a request's `Origin` header names our own site. A request
/// with no `Origin` header does not count.
pub(crate) fn comes_from_our_page(headers: &HeaderMap, config: &Config) -> bool {
    let Some(origin) = headers.get(ORIGIN) else {
        return false;
    };
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    // Browsers write the scheme and host in lower case; the config may not.
    origin.eq_ignore_ascii_case(&config.public_origin)
}

/// Marks every answer under `/api/` as not to be stored. They say who is
/// logged in and carry the session cookie, and must not be served again from
/// a browser's or a proxy's cache after logout.
async fn forbid_caching_of_api_answers(request: Request, next: Next) -> Response {
    let is_api_request = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    if is_api_request {
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}
