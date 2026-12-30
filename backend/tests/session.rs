//! The session store: tokens, expiry, and ending a session.

use private_webcam::session::{SessionKey, SessionStore};

const ONE_HOUR: u64 = 60 * 60;
const START_TIME: u64 = 1_800_000_000;

#[test]
fn token_finds_the_user_it_was_made_for() {
    let store = SessionStore::new(24);
    let alice_token = store.start("alice", START_TIME);
    let bob_token = store.start("bob", START_TIME);

    assert_eq!(
        store.username_for(&SessionKey::of(&alice_token), START_TIME),
        Some("alice".to_string())
    );
    assert_eq!(
        store.username_for(&SessionKey::of(&bob_token), START_TIME),
        Some("bob".to_string())
    );
}

#[test]
fn token_is_64_hexadecimal_characters_and_differs_each_time() {
    let store = SessionStore::new(24);
    let first_token = store.start("alice", START_TIME);
    let second_token = store.start("alice", START_TIME);

    // 32 random bytes, two characters each.
    assert_eq!(first_token.len(), 64);
    assert!(
        first_token
            .chars()
            .all(|character| matches!(character, '0'..='9' | 'a'..='f'))
    );
    assert_ne!(first_token, second_token);
}

#[test]
fn unknown_tokens_find_nobody() {
    let store = SessionStore::new(24);
    let token = store.start("alice", START_TIME);
    let token_with_last_character_changed = format!("{}{}", &token[..63], "g");

    assert_eq!(store.username_for(&SessionKey::of(""), START_TIME), None);
    assert_eq!(
        store.username_for(&SessionKey::of("not a token"), START_TIME),
        None
    );
    assert_eq!(
        store.username_for(
            &SessionKey::of(&token_with_last_character_changed),
            START_TIME
        ),
        None
    );
    assert_eq!(
        store.username_for(&SessionKey::of(&token.to_uppercase()), START_TIME),
        None
    );
}

#[test]
fn session_expires_when_its_hours_are_up() {
    let store = SessionStore::new(24);
    let token = store.start("alice", START_TIME);
    let expiry_time = START_TIME + 24 * ONE_HOUR;

    assert!(
        store
            .username_for(&SessionKey::of(&token), expiry_time - 1)
            .is_some()
    );
    assert_eq!(
        store.username_for(&SessionKey::of(&token), expiry_time),
        None
    );
    assert_eq!(
        store.username_for(&SessionKey::of(&token), expiry_time + ONE_HOUR),
        None
    );
}

#[test]
fn using_a_session_does_not_extend_it() {
    let store = SessionStore::new(24);
    let token = store.start("alice", START_TIME);

    // Used every hour, the session still ends 24 hours after it started.
    for hours_later in 1..24 {
        let time = START_TIME + hours_later * ONE_HOUR;
        assert!(store.username_for(&SessionKey::of(&token), time).is_some());
    }
    assert_eq!(
        store.username_for(&SessionKey::of(&token), START_TIME + 24 * ONE_HOUR),
        None
    );
}

#[test]
fn ended_session_finds_nobody_and_leaves_others_alone() {
    let store = SessionStore::new(24);
    let ended_token = store.start("alice", START_TIME);
    let other_token = store.start("alice", START_TIME);

    store.end(&SessionKey::of(&ended_token));
    store.end(&SessionKey::of("not a token"));

    assert_eq!(
        store.username_for(&SessionKey::of(&ended_token), START_TIME),
        None
    );
    assert!(
        store
            .username_for(&SessionKey::of(&other_token), START_TIME)
            .is_some()
    );
}

#[test]
fn session_length_is_given_in_seconds_for_the_cookie() {
    assert_eq!(SessionStore::new(168).session_ttl_seconds(), 604_800);
}
