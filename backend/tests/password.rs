//! Password hashing: the right password, a wrong one, and an unknown user.

use private_webcam::password;

const PASSWORD: &str = "correct horse battery staple";

#[test]
fn hash_is_an_argon2id_string_that_does_not_contain_the_password() {
    let stored_hash = password::hash(PASSWORD).expect("hashing works");

    assert!(stored_hash.starts_with("$argon2id$v=19$"), "{stored_hash}");
    assert!(password::is_argon2id_hash(&stored_hash));
    assert!(!stored_hash.contains(PASSWORD));
}

#[test]
fn same_password_hashed_twice_gives_different_strings() {
    let first_hash = password::hash(PASSWORD).expect("hashing works");
    let second_hash = password::hash(PASSWORD).expect("hashing works");

    assert_ne!(first_hash, second_hash, "the salt must be random");
}

#[tokio::test]
async fn right_password_is_accepted() {
    let stored_hash = password::hash(PASSWORD).expect("hashing works");

    assert!(password::verify(PASSWORD.to_string(), Some(stored_hash)).await);
}

#[tokio::test]
async fn wrong_password_is_refused() {
    let stored_hash = password::hash(PASSWORD).expect("hashing works");

    let near_misses = [
        "correct horse battery stapl",
        "correct horse battery staple ",
        "Correct horse battery staple",
        "",
    ];
    for wrong_password in near_misses {
        let accepted =
            password::verify(wrong_password.to_string(), Some(stored_hash.clone())).await;
        assert!(!accepted, "accepted {wrong_password:?}");
    }
}

#[tokio::test]
async fn unknown_user_is_refused() {
    assert!(!password::verify(PASSWORD.to_string(), None).await);
}

#[tokio::test]
async fn damaged_stored_hash_refuses_every_password() {
    let stored_hash = password::hash(PASSWORD).expect("hashing works");
    let cut_short = &stored_hash[..stored_hash.len() - 10];

    assert!(!password::verify(PASSWORD.to_string(), Some(cut_short.to_string())).await);
    assert!(!password::verify(PASSWORD.to_string(), Some("not a hash".to_string())).await);
}

#[test]
fn only_complete_argon2id_hashes_count_as_hashes() {
    let stored_hash = password::hash(PASSWORD).expect("hashing works");
    let without_output = stored_hash.rsplit_once('$').expect("a hash has `$`").0;
    let weaker_variant = stored_hash.replacen("$argon2id$", "$argon2i$", 1);

    assert!(password::is_argon2id_hash(&stored_hash));
    assert!(!password::is_argon2id_hash(without_output));
    assert!(!password::is_argon2id_hash(&weaker_variant));
    assert!(!password::is_argon2id_hash(PASSWORD));
    assert!(!password::is_argon2id_hash(""));
}

#[tokio::test]
async fn checking_a_password_does_not_stall_other_requests() {
    // This test's runtime has one thread. If the hashing ran on it, the loop
    // below could not take a single extra turn until the check had finished.
    let stored_hash = password::hash(PASSWORD).expect("hashing works");
    let check = tokio::spawn(password::verify(PASSWORD.to_string(), Some(stored_hash)));

    let mut turns_taken_meanwhile = 0;
    while !check.is_finished() {
        turns_taken_meanwhile += 1;
        tokio::task::yield_now().await;
    }

    assert!(check.await.expect("the check finishes"));
    assert!(
        turns_taken_meanwhile > 100,
        "only {turns_taken_meanwhile} turns: the runtime thread was blocked"
    );
}
