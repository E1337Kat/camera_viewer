//! One-time codes: the RFC 6238 test vectors, clock skew, and replay.

use private_webcam::totp;

/// The RFC 6238 test secret, the ASCII text `12345678901234567890`, in base32.
const RFC_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

/// RFC 6238 appendix B, the SHA-1 rows: time in seconds, and the code.
/// The RFC prints eight digits. A six-digit code is the last six of them,
/// because the code is a number cut down to its lowest digits.
const RFC_VECTORS: [(u64, &str); 6] = [
    (59, "94287082"),
    (1_111_111_109, "07081804"),
    (1_111_111_111, "14050471"),
    (1_234_567_890, "89005924"),
    (2_000_000_000, "69279037"),
    (20_000_000_000, "65353130"),
];

const STEP_SECONDS: u64 = 30;

fn six_digits(rfc_code: &str) -> &str {
    &rfc_code[2..]
}

#[test]
fn rfc_6238_sha1_test_vectors_are_accepted() {
    for (unix_time, rfc_code) in RFC_VECTORS {
        let accepted_step = totp::verify(RFC_SECRET, six_digits(rfc_code), unix_time, None);
        assert_eq!(
            accepted_step,
            Some(unix_time / STEP_SECONDS),
            "at time {unix_time}"
        );
    }
}

#[test]
fn code_from_an_adjacent_step_is_accepted() {
    for (code_time, rfc_code) in RFC_VECTORS {
        let code = six_digits(rfc_code);
        let code_step = code_time / STEP_SECONDS;

        let one_step_later = totp::verify(RFC_SECRET, code, code_time + STEP_SECONDS, None);
        assert_eq!(one_step_later, Some(code_step), "server one step ahead");

        let one_step_earlier = totp::verify(RFC_SECRET, code, code_time - STEP_SECONDS, None);
        assert_eq!(one_step_earlier, Some(code_step), "server one step behind");
    }
}

#[test]
fn code_from_two_steps_away_is_refused() {
    for (code_time, rfc_code) in RFC_VECTORS {
        let code = six_digits(rfc_code);

        let two_steps_later = totp::verify(RFC_SECRET, code, code_time + 2 * STEP_SECONDS, None);
        assert_eq!(two_steps_later, None, "server two steps ahead");

        // The first vector is in step 1, so there is no time two steps before it.
        if let Some(earlier_time) = code_time.checked_sub(2 * STEP_SECONDS) {
            let two_steps_earlier = totp::verify(RFC_SECRET, code, earlier_time, None);
            assert_eq!(two_steps_earlier, None, "server two steps behind");
        }
    }
}

// The second and third RFC vectors are two seconds apart and fall in
// neighbouring steps, which makes them handy for the replay tests.
const EARLIER_TIME: u64 = 1_111_111_109;
const EARLIER_CODE: &str = "081804";
const LATER_TIME: u64 = 1_111_111_111;
const LATER_CODE: &str = "050471";

#[test]
fn replayed_code_is_refused() {
    let first_use = totp::verify(RFC_SECRET, EARLIER_CODE, EARLIER_TIME, None);
    assert!(first_use.is_some());

    let second_use = totp::verify(RFC_SECRET, EARLIER_CODE, EARLIER_TIME, first_use);
    assert_eq!(second_use, None, "the same code a second time");

    let second_use_a_step_later = totp::verify(RFC_SECRET, EARLIER_CODE, LATER_TIME, first_use);
    assert_eq!(second_use_a_step_later, None, "the same code one step on");
}

#[test]
fn code_older_than_the_last_accepted_one_is_refused() {
    let later_step = totp::verify(RFC_SECRET, LATER_CODE, LATER_TIME, None);
    assert!(later_step.is_some());

    // The earlier code is still inside the skew window, but a newer one has
    // been used since.
    let older_code = totp::verify(RFC_SECRET, EARLIER_CODE, LATER_TIME, later_step);
    assert_eq!(older_code, None);
}

#[test]
fn next_code_after_an_accepted_one_is_accepted() {
    let earlier_step = totp::verify(RFC_SECRET, EARLIER_CODE, EARLIER_TIME, None);
    let later_step = totp::verify(RFC_SECRET, LATER_CODE, LATER_TIME, earlier_step);

    assert_eq!(later_step, Some(LATER_TIME / STEP_SECONDS));
}

#[test]
fn wrong_and_malformed_codes_are_refused() {
    let not_the_code = [
        "000000", "08180", "0818044", "07081804", " 081804", "081 804", "+81804", "o81804", "",
    ];
    for code in not_the_code {
        let accepted_step = totp::verify(RFC_SECRET, code, EARLIER_TIME, None);
        assert_eq!(accepted_step, None, "accepted {code:?}");
    }
}

#[test]
fn code_for_another_secret_is_refused() {
    let other_secret = totp::generate_secret();
    assert_eq!(
        totp::verify(&other_secret, EARLIER_CODE, EARLIER_TIME, None),
        None
    );
}

#[test]
fn generated_secret_is_160_bits_of_base32_and_differs_each_time() {
    let first_secret = totp::generate_secret();
    let second_secret = totp::generate_secret();

    // Base32 carries 5 bits per character: 160 bits are 32 characters.
    assert_eq!(first_secret.len(), 32);
    assert!(
        first_secret
            .chars()
            .all(|character| matches!(character, 'A'..='Z' | '2'..='7'))
    );
    assert!(totp::is_usable_secret(&first_secret));
    assert_ne!(first_secret, second_secret);
}

#[test]
fn damaged_secrets_are_not_usable() {
    let damaged_secrets = [
        // Fewer than 128 bits.
        "GEZDGNBVGY3TQOJQ",
        // `1`, `8` and `!` are not base32 characters.
        "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQ118",
        "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJ!",
        "REPLACE-WITH-SECRET-FROM-ADD-USER",
        "",
    ];
    for secret in damaged_secrets {
        assert!(
            !totp::is_usable_secret(secret),
            "{secret:?} counted as usable"
        );
        assert_eq!(totp::verify(secret, "287082", 59, None), None);
    }
}

#[test]
fn enrolment_url_names_the_issuer_twice_and_carries_the_secret() {
    let url = totp::enrolment_url(RFC_SECRET, "alice").expect("the URL builds");

    assert_eq!(
        url,
        "otpauth://totp/Private%20Webcam:alice\
         ?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Private%20Webcam"
    );
}

#[test]
fn enrolment_url_is_refused_for_a_username_with_a_colon() {
    // A colon separates issuer and account in the URL, so it cannot be in either.
    assert!(totp::enrolment_url(RFC_SECRET, "al:ice").is_err());
    assert!(totp::enrolment_url("not base32!", "alice").is_err());
}
