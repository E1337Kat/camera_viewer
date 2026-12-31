//! Limits how often a login can be tried, so that a password or a six-digit
//! code cannot be found by trying many.
//!
//! Failed logins are counted in two ways, per client address and per
//! username, and too many of either refuses the next attempt before the
//! password is looked at. The counts are kept in memory; a restart forgets
//! them, like the sessions.
//!
//! Times are in seconds since 1970 and are passed in by the caller, so tests
//! can choose them.

use std::collections::HashMap;
use std::hash::Hash;
use std::net::IpAddr;
use std::sync::Mutex;

/// How many logins may fail within the window. The next one is refused.
const FAILURES_ALLOWED: usize = 5;

/// A failure counts for this long.
const WINDOW_SECONDS: u64 = 15 * 60;

/// The answer to an attempt that is refused without being looked at.
#[derive(Debug, PartialEq, Eq)]
pub struct TooManyFailures {
    /// How long until an attempt would be looked at again, for the
    /// `Retry-After` header.
    pub retry_after_seconds: u64,
}

#[derive(Default)]
pub struct LoginThrottle {
    failed_logins: Mutex<FailedLogins>,
}

#[derive(Default)]
struct FailedLogins {
    /// Stops one computer from trying many usernames and passwords. The key
    /// is `None` for a request that named no address; see `begin_attempt`.
    by_client_address: RecentFailures<Option<IpAddr>>,
    /// Caps guessing of one user's password and six-digit code even when the
    /// guesses come from many addresses, which the limit per address cannot.
    ///
    /// The price: someone who knows a username can keep failing on purpose
    /// and so block new logins for that user. Sessions that are already open
    /// keep working, and the block ends 15 minutes after they stop. That is
    /// accepted, because the other choice is to let a network of computers
    /// guess the code without limit.
    ///
    /// Names that belong to no user are counted as well. Otherwise a 429
    /// would show that a username exists.
    by_username: RecentFailures<String>,
}

impl LoginThrottle {
    /// Call this before looking at the password or the code. `Ok` means the
    /// attempt may go ahead; `Err` means it must be refused unexamined.
    ///
    /// An attempt that goes ahead is counted as a failure at once, and
    /// `attempt_succeeded` takes that back if the login turns out right.
    /// Counting only after the password check would let any number of
    /// requests sent at the same moment all be checked, because none of them
    /// would have failed yet when the others were let through.
    ///
    /// A refused attempt is not counted: it tested no password.
    ///
    /// `client_address` is `None` when the request named no address. All
    /// such requests share one count, so leaving the address out does not
    /// earn a fresh allowance.
    pub fn begin_attempt(
        &self,
        client_address: Option<IpAddr>,
        username: &str,
        unix_time: u64,
    ) -> Result<(), TooManyFailures> {
        let username = username.to_string();
        let mut failed_logins = self.lock_failed_logins();
        failed_logins.by_client_address.forget_old(unix_time);
        failed_logins.by_username.forget_old(unix_time);

        let address_wait = failed_logins
            .by_client_address
            .seconds_until_allowed(&client_address, unix_time);
        let username_wait = failed_logins
            .by_username
            .seconds_until_allowed(&username, unix_time);
        // When both limits are reached, the longer wait is the true one.
        // `None` (no wait) is smaller than any `Some`.
        if let Some(retry_after_seconds) = address_wait.max(username_wait) {
            return Err(TooManyFailures {
                retry_after_seconds,
            });
        }

        failed_logins
            .by_client_address
            .count(client_address, unix_time);
        failed_logins.by_username.count(username, unix_time);
        Ok(())
    }

    /// Takes back the failure that `begin_attempt` counted for a login that
    /// turned out right. Pass the same three values.
    ///
    /// Earlier failures stay counted. A user who logs in does not wipe the
    /// slate for whoever else is guessing at their name or from their address.
    pub fn attempt_succeeded(
        &self,
        client_address: Option<IpAddr>,
        username: &str,
        unix_time: u64,
    ) {
        let mut failed_logins = self.lock_failed_logins();
        failed_logins
            .by_client_address
            .take_back(&client_address, unix_time);
        failed_logins
            .by_username
            .take_back(&username.to_string(), unix_time);
    }

    fn lock_failed_logins(&self) -> std::sync::MutexGuard<'_, FailedLogins> {
        self.failed_logins
            .lock()
            .expect("no code panics while holding the failed logins lock")
    }
}

/// When logins failed lately, for each key: a client address or a username.
///
/// A key never holds more than `FAILURES_ALLOWED` times, because once it
/// holds that many its attempts are refused and no longer counted.
#[derive(Default)]
struct RecentFailures<Key> {
    failure_times_by_key: HashMap<Key, Vec<u64>>,
}

impl<Key: Hash + Eq> RecentFailures<Key> {
    /// Drops the failures that have left the window, and the keys that have
    /// none left, so the map cannot grow for ever. The other methods rely on
    /// this having been called with the current time.
    fn forget_old(&mut self, unix_time: u64) {
        self.failure_times_by_key.retain(|_, failure_times| {
            failure_times.retain(|failure_time| failure_time + WINDOW_SECONDS > unix_time);
            !failure_times.is_empty()
        });
    }

    /// `None` if this key may try now. Otherwise the seconds until its oldest
    /// failure leaves the window, which is when it may try again.
    fn seconds_until_allowed(&self, key: &Key, unix_time: u64) -> Option<u64> {
        let failure_times = self.failure_times_by_key.get(key)?;
        if failure_times.len() < FAILURES_ALLOWED {
            return None;
        }
        let oldest_failure_time = failure_times.iter().min()?;
        Some(oldest_failure_time + WINDOW_SECONDS - unix_time)
    }

    fn count(&mut self, key: Key, unix_time: u64) {
        self.failure_times_by_key
            .entry(key)
            .or_default()
            .push(unix_time);
    }

    /// Removes one failure counted at `unix_time`, if it is still there.
    fn take_back(&mut self, key: &Key, unix_time: u64) {
        let Some(failure_times) = self.failure_times_by_key.get_mut(key) else {
            return;
        };
        let counted_at = failure_times
            .iter()
            .position(|failure_time| *failure_time == unix_time);
        if let Some(index) = counted_at {
            failure_times.remove(index);
        }
    }
}
