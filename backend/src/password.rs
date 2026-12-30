//! Password hashing and checking with argon2id.
//!
//! Passwords are stored only as argon2id hashes in the PHC text format
//! (`$argon2id$v=19$m=...,t=...,p=...$salt$hash`). Nothing in this module logs
//! or returns a password.

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params};

/// A real argon2id hash, made by `hash` with the crate's default cost, that
/// belongs to no user. `verify` checks against it when the username is
/// unknown, so that an unknown name takes as long to refuse as a wrong
/// password does. Without it, a fast answer would tell an attacker which
/// usernames exist.
///
/// It is not a secret: `verify` answers `false` for an unknown user whatever
/// this check finds. A test keeps its cost equal to the crate defaults.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$bevHos2lVxUjLoIRJYR/MA$bm1CObJo3Pd5ifrIN+cKVSZel74McDnK9dbhMPGVVEw";

/// Hashes a new password for storing in `app.toml`. The salt is random, so
/// hashing the same password twice gives two different strings.
pub fn hash(password: &str) -> Result<String, String> {
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|error| format!("cannot hash the password: {error}"))?;
    Ok(password_hash.to_string())
}

/// Answers whether `password` is the one `stored_hash` was made from.
///
/// Pass `None` as `stored_hash` when no user has the given name. The answer
/// is then always `false`, but only after the same amount of work as a real
/// check (see `DUMMY_HASH`).
///
/// Hashing is slow on purpose and would stall the other requests, so it runs
/// on tokio's thread pool for blocking work.
pub async fn verify(password: String, stored_hash: Option<String>) -> bool {
    let user_is_known = stored_hash.is_some();
    let hash_to_check = stored_hash.unwrap_or_else(|| DUMMY_HASH.to_string());

    let check =
        tokio::task::spawn_blocking(move || password_matches_hash(&password, &hash_to_check));

    match check.await {
        Ok(password_matches) => password_matches && user_is_known,
        Err(_) => {
            // The check panicked or was cancelled. Refuse the login. The
            // error is not logged because it could quote what the task held.
            tracing::error!("a password check did not finish; refusing the login");
            false
        }
    }
}

/// Answers whether `text` is a complete argon2id hash that `verify` can use.
/// The config check calls this so that a damaged hash stops the app at start
/// instead of quietly locking that user out.
pub fn is_argon2id_hash(text: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(text) else {
        return false;
    };
    parsed_hash.algorithm == Algorithm::Argon2id.ident()
        && parsed_hash.salt.is_some()
        && parsed_hash.hash.is_some()
        && Params::try_from(&parsed_hash).is_ok()
}

/// The slow part of `verify`. The cost settings come from the stored hash,
/// not from `Argon2::default()`, so hashes made with older defaults keep
/// working. The crate compares the two hash outputs in constant time.
fn password_matches_hash(password: &str, stored_hash: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(stored_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The password `DUMMY_HASH` was made from. Only the tests need it.
    const DUMMY_PASSWORD: &str = "the password of nobody";

    // If this fails after an argon2 upgrade, the crate's default cost has
    // changed. Replace `DUMMY_HASH` with the output of
    // `cargo test --lib -- --ignored --nocapture print_a_new_dummy_hash`.
    #[test]
    fn dummy_hash_costs_the_same_as_a_new_hash() {
        let dummy = PasswordHash::new(DUMMY_HASH).expect("the dummy hash parses");
        let dummy_cost = Params::try_from(&dummy).expect("the dummy hash has cost settings");
        let default_cost = Params::default();

        assert!(is_argon2id_hash(DUMMY_HASH));
        assert_eq!(dummy_cost.m_cost(), default_cost.m_cost());
        assert_eq!(dummy_cost.t_cost(), default_cost.t_cost());
        assert_eq!(dummy_cost.p_cost(), default_cost.p_cost());
    }

    #[test]
    fn dummy_hash_is_checked_in_full() {
        // If the dummy were malformed, the check would fail at once and an
        // unknown username would be refused faster than a wrong password.
        assert!(password_matches_hash(DUMMY_PASSWORD, DUMMY_HASH));
    }

    #[tokio::test]
    async fn unknown_user_is_refused_even_with_the_dummy_password() {
        assert!(!verify(DUMMY_PASSWORD.to_string(), None).await);
    }

    #[test]
    #[ignore = "prints a new value for DUMMY_HASH; run by hand"]
    fn print_a_new_dummy_hash() {
        println!("{}", hash(DUMMY_PASSWORD).expect("hashing works"));
    }
}
