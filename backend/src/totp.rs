//! The second login factor: time-based one-time codes (TOTP, RFC 6238).
//!
//! A user's secret is stored in `app.toml` as base32 text, the form that
//! authenticator apps use. Nothing in this module logs or returns a secret
//! or a code, apart from `generate_secret` and `enrolment_url`, whose whole
//! purpose is to hand the secret to the person enrolling.

use totp_rs::{Algorithm, Builder, Secret, Totp};

/// The name the authenticator app shows above the code.
pub const ISSUER: &str = "Private Webcam";

// SHA-1, six digits and a 30-second step are what every authenticator app
// supports; apps are known to ignore other settings without saying so.
const CODE_DIGITS: u8 = 6;
const STEP_SECONDS: u64 = 30;

/// How many steps before and after the current one are also accepted, to
/// allow for a phone clock that is slightly off and for typing time.
const STEPS_OF_SKEW: u16 = 1;

/// Makes a new random secret of 160 bits, as base32 text.
pub fn generate_secret() -> String {
    Secret::generate().to_base32()
}

/// Builds the `otpauth://` URL that an authenticator app reads, usually from
/// a QR code. It contains the secret, so treat it like the secret.
pub fn enrolment_url(secret: &str, username: &str) -> Result<String, String> {
    let secret = Secret::try_from_base32(secret)
        .map_err(|_| "the TOTP secret is not base32 text".to_string())?;
    let totp = builder_with_our_settings(secret)
        .with_issuer(Some(ISSUER))
        .with_account_name(username)
        .build()
        .map_err(|_| "cannot build an enrolment URL for this username and secret".to_string())?;
    totp.to_url()
        .map_err(|_| "cannot build an enrolment URL for this username".to_string())
}

/// Checks a code typed by the user. On success it returns the time step the
/// code belongs to; the caller must remember it as that user's last accepted
/// step and pass it back next time.
///
/// `last_accepted_step` is what makes a code single-use. A code is valid for
/// about 90 seconds, so someone who watches it being typed could otherwise
/// log in with it too. A code for the last accepted step, or for any earlier
/// one, is refused.
///
/// `unix_time` is the current time in seconds since 1970.
pub fn verify(
    secret: &str,
    code: &str,
    unix_time: u64,
    last_accepted_step: Option<u64>,
) -> Option<u64> {
    let totp = totp_for_checking(secret)?;
    let matched_step = totp.check(code, unix_time)?;

    let already_used = last_accepted_step.is_some_and(|last_step| matched_step <= last_step);
    if already_used {
        return None;
    }
    Some(matched_step)
}

/// Answers whether `text` is a secret that `verify` can use: base32, and at
/// least the 128 bits that RFC 4226 requires. The config check calls this so
/// that a damaged secret stops the app at start instead of quietly locking
/// that user out.
pub fn is_usable_secret(text: &str) -> bool {
    totp_for_checking(text).is_some()
}

fn totp_for_checking(secret: &str) -> Option<Totp> {
    let secret = Secret::try_from_base32(secret).ok()?;
    builder_with_our_settings(secret).build().ok()
}

/// Every setting is given here, even where it equals the crate's default, so
/// that an upgrade of the crate cannot change what codes we accept.
fn builder_with_our_settings(secret: Secret) -> Builder {
    Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_digits(CODE_DIGITS)
        .with_step_duration(STEP_SECONDS)
        .with_skew(STEPS_OF_SKEW)
        .with_secret(secret)
}
