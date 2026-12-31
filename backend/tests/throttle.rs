//! The count of failed logins: the two limits, the window, and what is and
//! is not counted. `login_throttle.rs` tests the same through the login route.

use std::net::IpAddr;

use private_webcam::throttle::{LoginThrottle, TooManyFailures};

const START_TIME: u64 = 1_800_000_000;
const WINDOW_SECONDS: u64 = 15 * 60;

/// An address in a range reserved for documentation (RFC 5737).
fn address(last_number: u8) -> Option<IpAddr> {
    Some(IpAddr::from([203, 0, 113, last_number]))
}

/// Fails a login `count` times at `unix_time`, each under a username of its
/// own so that only the address's count fills up.
fn fail_from_address(
    throttle: &LoginThrottle,
    client_address: Option<IpAddr>,
    count: u8,
    unix_time: u64,
) {
    for attempt_number in 0..count {
        let username = format!("{client_address:?} attempt {attempt_number} at {unix_time}");
        throttle
            .begin_attempt(client_address, &username, unix_time)
            .expect("the attempt is let through");
    }
}

#[test]
fn sixth_failure_from_one_address_is_refused() {
    let throttle = LoginThrottle::default();
    fail_from_address(&throttle, address(1), 5, START_TIME);

    let sixth = throttle.begin_attempt(address(1), "alice", START_TIME);
    assert_eq!(
        sixth,
        Err(TooManyFailures {
            retry_after_seconds: WINDOW_SECONDS
        })
    );
}

#[test]
fn sixth_failure_for_one_username_from_six_addresses_is_refused() {
    let throttle = LoginThrottle::default();
    for last_number in 1..=5 {
        let attempt = throttle.begin_attempt(address(last_number), "alice", START_TIME);
        assert_eq!(attempt, Ok(()), "attempt from address {last_number}");
    }

    let sixth = throttle.begin_attempt(address(6), "alice", START_TIME);
    assert!(sixth.is_err());

    // The sixth address is not held back for another name, and the refused
    // attempt was not counted against it.
    fail_from_address(&throttle, address(6), 5, START_TIME);
}

#[test]
fn one_address_does_not_count_towards_another() {
    let throttle = LoginThrottle::default();
    fail_from_address(&throttle, address(1), 5, START_TIME);

    assert!(
        throttle
            .begin_attempt(address(1), "alice", START_TIME)
            .is_err()
    );
    assert_eq!(
        throttle.begin_attempt(address(2), "alice", START_TIME),
        Ok(())
    );
}

#[test]
fn one_username_does_not_count_towards_another() {
    let throttle = LoginThrottle::default();
    for last_number in 1..=5 {
        let attempt = throttle.begin_attempt(address(last_number), "alice", START_TIME);
        assert_eq!(attempt, Ok(()));
    }

    assert!(
        throttle
            .begin_attempt(address(6), "alice", START_TIME)
            .is_err()
    );
    assert_eq!(
        throttle.begin_attempt(address(6), "bob", START_TIME),
        Ok(())
    );
}

#[test]
fn failures_stop_counting_when_the_window_has_passed() {
    let throttle = LoginThrottle::default();
    fail_from_address(&throttle, address(1), 5, START_TIME);

    let last_second = START_TIME + WINDOW_SECONDS - 1;
    assert_eq!(
        throttle.begin_attempt(address(1), "alice", last_second),
        Err(TooManyFailures {
            retry_after_seconds: 1
        })
    );

    let window_passed = START_TIME + WINDOW_SECONDS;
    assert_eq!(
        throttle.begin_attempt(address(1), "alice", window_passed),
        Ok(())
    );
}

#[test]
fn each_failure_leaves_the_window_at_its_own_time() {
    let throttle = LoginThrottle::default();
    // One failure a minute, for five minutes.
    for minute in 0..5 {
        fail_from_address(&throttle, address(1), 1, START_TIME + minute * 60);
    }

    // When the first failure is 15 minutes old, there is room for one more.
    let first_has_left = START_TIME + WINDOW_SECONDS;
    fail_from_address(&throttle, address(1), 1, first_has_left);

    // The next room comes when the second failure leaves, a minute later.
    assert_eq!(
        throttle.begin_attempt(address(1), "alice", first_has_left),
        Err(TooManyFailures {
            retry_after_seconds: 60
        })
    );
}

#[test]
fn when_both_limits_are_reached_the_longer_wait_is_given() {
    let throttle = LoginThrottle::default();
    // The address reaches its limit first, the username five minutes later.
    fail_from_address(&throttle, address(1), 5, START_TIME);
    for last_number in 2..=6 {
        let attempt = throttle.begin_attempt(address(last_number), "alice", START_TIME + 300);
        assert_eq!(attempt, Ok(()));
    }

    let refused = throttle.begin_attempt(address(1), "alice", START_TIME + 600);
    assert_eq!(
        refused,
        Err(TooManyFailures {
            retry_after_seconds: 600
        })
    );
}

#[test]
fn successful_logins_are_not_counted() {
    let throttle = LoginThrottle::default();
    for _ in 0..20 {
        assert_eq!(
            throttle.begin_attempt(address(1), "alice", START_TIME),
            Ok(())
        );
        throttle.attempt_succeeded(address(1), "alice", START_TIME);
    }
}

#[test]
fn a_successful_login_does_not_wipe_out_earlier_failures() {
    let throttle = LoginThrottle::default();
    for _ in 0..4 {
        assert_eq!(
            throttle.begin_attempt(address(1), "alice", START_TIME),
            Ok(())
        );
    }

    assert_eq!(
        throttle.begin_attempt(address(1), "alice", START_TIME + 10),
        Ok(())
    );
    throttle.attempt_succeeded(address(1), "alice", START_TIME + 10);

    // Four failures are still counted: one more is let through, then no more.
    assert_eq!(
        throttle.begin_attempt(address(1), "alice", START_TIME + 20),
        Ok(())
    );
    assert!(
        throttle
            .begin_attempt(address(1), "alice", START_TIME + 30)
            .is_err()
    );
}

#[test]
fn attempts_still_being_checked_count_as_failures() {
    let throttle = LoginThrottle::default();
    // Six requests arrive at the same moment, before any has an outcome.
    let let_through = (0..6)
        .filter(|_| {
            throttle
                .begin_attempt(address(1), "alice", START_TIME)
                .is_ok()
        })
        .count();

    assert_eq!(let_through, 5);
}

#[test]
fn requests_without_an_address_share_one_count() {
    let throttle = LoginThrottle::default();
    fail_from_address(&throttle, None, 5, START_TIME);

    assert!(throttle.begin_attempt(None, "alice", START_TIME).is_err());
    assert_eq!(
        throttle.begin_attempt(address(1), "alice", START_TIME),
        Ok(())
    );
}
