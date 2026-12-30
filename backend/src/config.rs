//! Loads and validates `app.toml`.
//!
//! The file holds password hashes and TOTP secrets, so this module never puts
//! a value from the file into an error message. Errors name the field (and the
//! line, for TOML mistakes) and stop there.

use std::collections::HashSet;
use std::fmt;
use std::net::SocketAddr;
use std::path::Path;

use serde::Deserialize;

use crate::{password, totp};

/// One week. Used when `session_ttl_hours` is left out of the file.
const DEFAULT_SESSION_TTL_HOURS: u64 = 168;

/// The checked configuration that the rest of the app works from.
#[derive(Debug)]
pub struct Config {
    /// The exact origin users type into the browser, for example `https://cameras.example.net`.
    pub public_origin: String,
    /// Address the app listens on. Only Caddy connects to it.
    pub listen: SocketAddr,
    /// Where go2rtc is reached on the private Compose network, for example `ws://go2rtc:1984`.
    pub go2rtc_url: String,
    pub session_ttl_hours: u64,
    pub users: Vec<User>,
    pub cameras: Vec<Camera>,
}

pub struct User {
    pub name: String,
    pub password_hash: String,
    pub totp_secret: String,
}

/// Written by hand rather than derived, so that a stray `{:?}` in a log line
/// or a test failure can never print a password hash or a TOTP secret.
impl fmt::Debug for User {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("User")
            .field("name", &self.name)
            .field("password_hash", &"<hidden>")
            .field("totp_secret", &"<hidden>")
            .finish()
    }
}

#[derive(Debug)]
pub struct Camera {
    /// Must match a stream name in `go2rtc.yaml`.
    pub id: String,
    /// The name shown on the camera's button in the UI.
    pub label: String,
}

/// The file as written, before any checking. Every field is optional here so
/// that a missing one is reported by `validate` with a message we control.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    public_origin: Option<String>,
    listen: Option<String>,
    go2rtc_url: Option<String>,
    session_ttl_hours: Option<u64>,
    #[serde(default)]
    users: Vec<RawUser>,
    #[serde(default)]
    cameras: Vec<RawCamera>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawUser {
    name: Option<String>,
    password_hash: Option<String>,
    totp_secret: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCamera {
    id: Option<String>,
    label: Option<String>,
}

/// Reads and checks the config file. The error is a message for the operator.
pub fn load(path: &Path) -> Result<Config, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("cannot read it: {error}"))?;
    parse(&text)
}

/// Checks config text. Separate from `load` so tests need no file.
pub fn parse(text: &str) -> Result<Config, String> {
    let raw: RawConfig = toml::from_str(text).map_err(|error| describe_toml_error(text, &error))?;
    validate(raw)
}

/// Says where a TOML mistake is without quoting the file.
///
/// The toml crate's own message prints the offending line and, for a value of
/// the wrong type, the value itself. Either could be a password hash or a TOTP
/// secret, so only the position is reported.
fn describe_toml_error(text: &str, error: &toml::de::Error) -> String {
    let Some(span) = error.span() else {
        return "the file is not valid TOML".to_string();
    };
    let (line, column) = line_and_column(text, span.start);
    format!(
        "problem at line {line}, column {column}: \
         check the TOML syntax, the spelling of the key, and the type of its value"
    )
}

/// Converts a byte position in `text` to a line and column, both counted from 1.
fn line_and_column(text: &str, byte_offset: usize) -> (usize, usize) {
    let text_before = text.get(..byte_offset).unwrap_or(text);
    let line = text_before.matches('\n').count() + 1;
    let line_start = text_before.rfind('\n').map_or(0, |newline| newline + 1);
    let column = text_before[line_start..].chars().count() + 1;
    (line, column)
}

fn validate(raw: RawConfig) -> Result<Config, String> {
    // Session cookies are always `Secure`, so the site only works over HTTPS.
    let public_origin = required(raw.public_origin, "public_origin")?;
    check_scheme_and_host(&public_origin, "https://", "public_origin")?;

    let listen = required(raw.listen, "listen")?
        .parse::<SocketAddr>()
        .map_err(|_| "`listen` must be an address and port, such as 0.0.0.0:8080".to_string())?;

    let go2rtc_url = required(raw.go2rtc_url, "go2rtc_url")?;
    check_scheme_and_host(&go2rtc_url, "ws://", "go2rtc_url")?;

    let session_ttl_hours = raw.session_ttl_hours.unwrap_or(DEFAULT_SESSION_TTL_HOURS);
    if session_ttl_hours == 0 {
        return Err("`session_ttl_hours` must be at least 1".to_string());
    }

    Ok(Config {
        public_origin,
        listen,
        go2rtc_url,
        session_ttl_hours,
        users: validate_users(raw.users)?,
        cameras: validate_cameras(raw.cameras)?,
    })
}

/// Returns the value of a setting that must be present and not blank.
fn required(value: Option<String>, field: &str) -> Result<String, String> {
    match value {
        Some(text) if !text.trim().is_empty() => Ok(text),
        _ => Err(format!("`{field}` is missing or empty")),
    }
}

/// Checks that `value` is the scheme followed by a host and optional port,
/// with nothing after it.
///
/// `public_origin` is compared with the browser's `Origin` header, and the app
/// appends its own path to `go2rtc_url`. A trailing slash or a path would
/// quietly break either one, so it is refused here instead.
///
/// `public_origin` is also written into the `Content-Security-Policy` header
/// (`web.rs`), where a space or a `;` would start a new rule. So this allows
/// only the characters a host name, an IP address and a port are made of,
/// rather than refusing a list of known separators.
fn check_scheme_and_host(value: &str, scheme: &str, field: &str) -> Result<(), String> {
    let Some(host_and_port) = value.strip_prefix(scheme) else {
        return Err(format!("`{field}` must start with {scheme}"));
    };
    let is_allowed = |character: char| {
        character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | ':' | '[' | ']')
    };
    if host_and_port.is_empty() || !host_and_port.chars().all(is_allowed) {
        return Err(format!(
            "`{field}` must be {scheme} followed by a host and an optional port \
             and nothing else: no path, no trailing slash, no spaces"
        ));
    }
    Ok(())
}

fn validate_users(raw_users: Vec<RawUser>) -> Result<Vec<User>, String> {
    if raw_users.is_empty() {
        return Err("`users` is missing: add at least one [[users]] block".to_string());
    }

    let mut users = Vec::new();
    let mut names_seen = HashSet::new();
    for (index, raw_user) in raw_users.into_iter().enumerate() {
        let block = format!("[[users]] block {}", index + 1);
        let user = validate_user(raw_user).map_err(|problem| format!("{block}: {problem}"))?;
        if !names_seen.insert(user.name.clone()) {
            return Err(format!(
                "{block}: `name` is already used by an earlier block"
            ));
        }
        users.push(user);
    }
    Ok(users)
}

fn validate_user(raw_user: RawUser) -> Result<User, String> {
    let name = required(raw_user.name, "name")?;

    // Passwords are stored only as argon2id hashes. Anything else here is a
    // plain password, a placeholder, or a weaker hash, and none may be used.
    let password_hash = required(raw_user.password_hash, "password_hash")?;
    if !password::is_argon2id_hash(&password_hash) {
        return Err(
            "`password_hash` must be an argon2id hash made by the add-user command".to_string(),
        );
    }

    // The second factor is not optional: a user with no TOTP secret would be
    // a user who can log in with a password alone.
    let totp_secret = required(raw_user.totp_secret, "totp_secret")?;
    if !totp::is_usable_secret(&totp_secret) {
        return Err("`totp_secret` must be a secret made by the add-user command".to_string());
    }

    Ok(User {
        name,
        password_hash,
        totp_secret,
    })
}

fn validate_cameras(raw_cameras: Vec<RawCamera>) -> Result<Vec<Camera>, String> {
    if raw_cameras.is_empty() {
        return Err("`cameras` is missing: add at least one [[cameras]] block".to_string());
    }

    let mut cameras = Vec::new();
    let mut ids_seen = HashSet::new();
    for (index, raw_camera) in raw_cameras.into_iter().enumerate() {
        let block = format!("[[cameras]] block {}", index + 1);
        let camera =
            validate_camera(raw_camera).map_err(|problem| format!("{block}: {problem}"))?;
        if !ids_seen.insert(camera.id.clone()) {
            return Err(format!("{block}: `id` is already used by an earlier block"));
        }
        cameras.push(camera);
    }
    Ok(cameras)
}

fn validate_camera(raw_camera: RawCamera) -> Result<Camera, String> {
    let id = required(raw_camera.id, "id")?;

    // The id becomes part of the go2rtc URL that the app builds. Allowing only
    // these characters means it can never carry a path, a query or a second
    // source into that URL, whatever ends up in the config file.
    let is_allowed = |character: char| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '_' | '-')
    };
    if !id.chars().all(is_allowed) {
        return Err("`id` may contain only lowercase letters, digits, `_` and `-`".to_string());
    }

    let label = required(raw_camera.label, "label")?;
    Ok(Camera { id, label })
}
