//! Login sessions, kept in memory.
//!
//! A session is a random token that the browser holds in a cookie. Restarting
//! the app forgets every session, so everyone logs in again; that is accepted
//! in exchange for having no database.
//!
//! Times are in seconds since 1970 and are passed in by the caller, so tests
//! can choose them.

use std::collections::HashMap;
use std::sync::Mutex;

use sha2::{Digest, Sha256};

/// 32 random bytes: far too many to guess, whatever the number of sessions.
const TOKEN_BYTES: usize = 32;

const SECONDS_PER_HOUR: u64 = 60 * 60;

/// What the app knows a session by: the SHA-256 of its token, never the
/// token. A token is as good as a password for as long as its session lasts,
/// so the app keeps none: anything that reads the store or a long-lived task
/// (a debugger, a memory dump, a stray log line) finds nothing a browser
/// could send.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SessionKey([u8; 32]);

impl SessionKey {
    /// The key for the token a browser sent in its cookie.
    pub fn of(token: &str) -> Self {
        Self(Sha256::digest(token.as_bytes()).into())
    }
}

struct Session {
    username: String,
    /// Fixed when the session starts. Using the session does not extend it.
    expires_at: u64,
}

pub struct SessionStore {
    session_ttl_seconds: u64,
    sessions_by_key: Mutex<HashMap<SessionKey, Session>>,
}

impl SessionStore {
    pub fn new(session_ttl_hours: u64) -> Self {
        Self {
            session_ttl_seconds: session_ttl_hours * SECONDS_PER_HOUR,
            sessions_by_key: Mutex::new(HashMap::new()),
        }
    }

    /// How long a session lasts, for the cookie's `Max-Age`.
    pub fn session_ttl_seconds(&self) -> u64 {
        self.session_ttl_seconds
    }

    /// Starts a session for a user who has just logged in, and returns the
    /// token to put in their cookie. The token is not kept and cannot be
    /// asked for again.
    pub fn start(&self, username: &str, unix_time: u64) -> String {
        let token = new_token();
        let session = Session {
            username: username.to_string(),
            expires_at: unix_time + self.session_ttl_seconds,
        };

        let mut sessions = self.lock_sessions();
        // Expired sessions are dropped here so the map cannot grow for ever.
        sessions.retain(|_, session| session.expires_at > unix_time);
        sessions.insert(SessionKey::of(&token), session);
        token
    }

    /// The user a session belongs to, or `None` if the session is unknown,
    /// has been ended, or has expired.
    pub fn username_for(&self, key: &SessionKey, unix_time: u64) -> Option<String> {
        let sessions = self.lock_sessions();
        let session = sessions.get(key)?;
        if session.expires_at <= unix_time {
            return None;
        }
        Some(session.username.clone())
    }

    /// Ends a session at logout. An unknown key is ignored.
    pub fn end(&self, key: &SessionKey) {
        self.lock_sessions().remove(key);
    }

    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, HashMap<SessionKey, Session>> {
        self.sessions_by_key
            .lock()
            .expect("no code panics while holding the session lock")
    }
}

/// Random bytes from the operating system's generator, written as 64
/// hexadecimal characters so that they are safe in a cookie.
fn new_token() -> String {
    let mut token_bytes = [0u8; TOKEN_BYTES];
    rand::fill(&mut token_bytes[..]);
    token_bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
