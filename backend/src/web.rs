//! The app's HTTP routes. `PLAN.md` §4 lists the complete surface.

use axum::Router;
use axum::routing::get;

/// Builds the router. Tests call this directly, with no network.
pub fn router() -> Router {
    Router::new().route("/healthz", get(healthz))
}

/// Liveness check for Docker and Caddy. It needs no login, so it says "ok"
/// and nothing else: no version, no uptime, nothing about users or cameras.
async fn healthz() -> &'static str {
    "ok"
}
