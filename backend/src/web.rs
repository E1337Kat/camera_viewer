//! The app's HTTP routes and the rules that apply to all of them.
//! `PLAN.md` §4 lists the complete surface.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, ORIGIN, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tower_http::services::ServeDir;

use crate::auth;
use crate::config::Config;
use crate::session::SessionStore;
use crate::stream;
use crate::throttle::LoginThrottle;

/// The largest login request that is read. A real one is a name, a password
/// and a code, far smaller than this. Without the limit a request could carry
/// a username of two megabytes, and the login throttle keeps the usernames of
/// failed logins in memory for 15 minutes.
const LOGIN_BODY_LIMIT_BYTES: usize = 4096;

/// Everything the request handlers share. It lives as long as the process.
pub struct AppState {
    pub config: Config,
    /// The folder that holds the built UI (`frontend/build.sh` makes it).
    /// Everything in it is public: it is served to visitors who are not
    /// logged in.
    pub ui_directory: PathBuf,
    pub sessions: SessionStore,
    /// For each user, the time step of the one-time code they last logged in
    /// with. `auth::login` uses it to refuse a code that was already used.
    /// A restart forgets it, so a code seen in the 90 seconds before a
    /// restart could be used once more; that is accepted.
    pub(crate) last_totp_step_by_username: Mutex<HashMap<String, u64>>,
    /// Counts failed logins and refuses further ones after too many.
    pub(crate) login_throttle: LoginThrottle,
    /// The `Content-Security-Policy` header sent with every answer. It
    /// depends only on the config, so it is built once.
    content_security_policy: HeaderValue,
}

impl AppState {
    pub fn new(config: Config, ui_directory: PathBuf) -> Self {
        let sessions = SessionStore::new(config.session_ttl_hours);
        let content_security_policy = content_security_policy(&config.public_origin);
        Self {
            config,
            ui_directory,
            sessions,
            last_totp_step_by_username: Mutex::new(HashMap::new()),
            login_throttle: LoginThrottle::default(),
            content_security_policy,
        }
    }
}

/// Builds the router. Tests call this directly, with no network.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route(
            "/api/login",
            post(auth::login).layer(DefaultBodyLimit::max(LOGIN_BODY_LIMIT_BYTES)),
        )
        .route("/api/logout", post(auth::logout))
        .route("/api/session", get(auth::session))
        .route("/api/stream/{id}", get(stream::stream))
        // Any other path is looked up as a file in the UI directory, and `/`
        // gives its `index.html`. This needs no login: the UI holds no
        // secrets, and it is where the login form lives. `ServeDir` answers
        // 404 for a path with `..` in it, so a request cannot climb out of
        // the directory.
        .fallback_service(ServeDir::new(&state.ui_directory))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            refuse_posts_from_other_sites,
        ))
        .layer(middleware::from_fn(forbid_caching_of_api_answers))
        // Added last, so it is outermost and also covers the answers that the
        // layers above give themselves, such as a refused POST.
        .layer(middleware::from_fn_with_state(
            state.clone(),
            add_security_headers,
        ))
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

/// The address a request came from, for the login throttle.
///
/// The app sees every connection arrive from Caddy, so the caller's address
/// has to come from the `X-Forwarded-For` header. Caddy writes the address it
/// accepted the connection from into that header and throws away whatever
/// the caller put there (`PLAN.md` §3). The app publishes no port, so from
/// outside the server only Caddy can reach it, and the header is Caddy's
/// word and not the caller's.
///
/// Should the header ever list several addresses, the last one is the one
/// Caddy added; those before it would be a caller's claim.
///
/// `None` means the header is missing or is not an address: the request did
/// not come through Caddy. The throttle counts all such requests together.
pub(crate) fn client_address(headers: &HeaderMap) -> Option<IpAddr> {
    let forwarded_for = headers.get_all("x-forwarded-for").iter().next_back()?;
    let address_added_by_caddy = forwarded_for.to_str().ok()?.rsplit(',').next()?;
    address_added_by_caddy.trim().parse().ok()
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

/// Adds the headers that limit what a browser will do with our answers.
/// They go on every answer, not only on pages, so that no route is forgotten.
async fn add_security_headers(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_SECURITY_POLICY,
        state.content_security_policy.clone(),
    );
    // Use the `Content-Type` we send and never guess one from the content. A
    // browser that guesses could run a file as script that we sent as text.
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // Tell no other site which of our addresses a visitor came from.
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

/// Builds the `Content-Security-Policy` header: the list of places our page
/// may load things from. If a flaw ever let an attacker put markup into the
/// page, this is what stops it from running their script or sending the
/// video elsewhere.
///
/// - `default-src 'self'`: script, styles and images come only from files on
///   this site. Inline script is not allowed, which is why the page starts
///   Elm from `main.js`.
/// - `connect-src`: requests and WebSockets go only to this site. Browsers
///   that follow the older version of the standard do not count a `wss://`
///   address as `'self'`, so the WebSocket form of our origin is named too.
/// - `media-src blob:`: the player hands the video to the `<video>` element
///   through a `blob:` address (Media Source Extensions).
/// - `frame-ancestors 'none'`: no other site may show ours inside a frame,
///   where it could trick a visitor into clicking.
fn content_security_policy(public_origin: &str) -> HeaderValue {
    let websocket_origin = public_origin.replacen("https://", "wss://", 1);
    let policy = format!(
        "default-src 'self'; \
         connect-src 'self' {websocket_origin}; \
         media-src 'self' blob:; \
         frame-ancestors 'none'"
    );
    HeaderValue::from_str(&policy)
        .expect("config.rs allows only host name characters in public_origin")
}
