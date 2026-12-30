//! Config loading: one good file, and a row for each way a file can be wrong.

use private_webcam::config;

// Made-up values that only look like a hash and a secret. The tests check
// that neither ever appears in an error message.
const PASSWORD_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$bm90LWEtcmVhbC1zYWx0$bm90LWEtcmVhbC1oYXNo";
const TOTP_SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

const GOOD_CONFIG: &str = r#"
public_origin = "https://cameras.example.net"
listen = "0.0.0.0:8080"
go2rtc_url = "ws://go2rtc:1984"
session_ttl_hours = 24

[[users]]
name = "alice"
password_hash = "$argon2id$v=19$m=19456,t=2,p=1$bm90LWEtcmVhbC1zYWx0$bm90LWEtcmVhbC1oYXNo"
totp_secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP"

[[cameras]]
id = "cam1"
label = "Front room"

[[cameras]]
id = "cam2"
label = "Back room"
"#;

/// Returns `GOOD_CONFIG` with one piece of text swapped for another.
fn good_config_with(original: &str, replacement: &str) -> String {
    assert!(
        GOOD_CONFIG.contains(original),
        "test bug: {original:?} is not in GOOD_CONFIG"
    );
    GOOD_CONFIG.replacen(original, replacement, 1)
}

/// Returns the error message for a config that must be refused.
fn refusal_message(config_text: &str) -> String {
    match config::parse(config_text) {
        Ok(_) => panic!("this config should have been refused:\n{config_text}"),
        Err(message) => message,
    }
}

#[test]
fn good_config_is_accepted() {
    let config = config::parse(GOOD_CONFIG).expect("the good config should load");

    assert_eq!(config.public_origin, "https://cameras.example.net");
    assert_eq!(config.listen.to_string(), "0.0.0.0:8080");
    assert_eq!(config.go2rtc_url, "ws://go2rtc:1984");
    assert_eq!(config.session_ttl_hours, 24);

    assert_eq!(config.users.len(), 1);
    assert_eq!(config.users[0].name, "alice");
    assert_eq!(config.users[0].password_hash, PASSWORD_HASH);
    assert_eq!(config.users[0].totp_secret, TOTP_SECRET);

    let camera_ids: Vec<&str> = config
        .cameras
        .iter()
        .map(|camera| camera.id.as_str())
        .collect();
    assert_eq!(camera_ids, ["cam1", "cam2"]);
    assert_eq!(config.cameras[0].label, "Front room");
}

#[test]
fn session_lasts_a_week_when_not_set() {
    let config_text = good_config_with("session_ttl_hours = 24\n", "");
    let config = config::parse(&config_text).expect("the config should load");
    assert_eq!(config.session_ttl_hours, 168);
}

#[test]
fn user_without_totp_secret_is_refused() {
    let config_text = good_config_with("totp_secret = \"JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\"\n", "");
    let message = refusal_message(&config_text);
    assert!(message.contains("[[users]] block 1"), "{message}");
    assert!(message.contains("`totp_secret` is missing"), "{message}");
}

#[test]
fn user_with_blank_totp_secret_is_refused() {
    let config_text = good_config_with(
        "totp_secret = \"JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\"",
        "totp_secret = \"  \"",
    );
    assert!(refusal_message(&config_text).contains("`totp_secret` is missing"));
}

#[test]
fn damaged_totp_secrets_are_refused() {
    let damaged_secrets = [
        // Too short: 80 bits, where at least 128 are required.
        "MFRGGZDFMZTWQ2LK",
        // `1` and `8` are not base32 characters.
        "MFRGGZDFMZTWQ2LKMFRGGZDFMZTWQ118",
        // The placeholder from the example file.
        "REPLACE-WITH-SECRET-FROM-ADD-USER",
    ];
    for damaged_secret in damaged_secrets {
        let message = refusal_message(&good_config_with(TOTP_SECRET, damaged_secret));
        assert!(
            message.contains("`totp_secret` must be a secret made by the add-user command"),
            "{damaged_secret} gave: {message}"
        );
        assert!(
            !message.contains("MFRGGZDFMZTWQ2LK"),
            "the message quotes part of the secret: {message}"
        );
    }
}

#[test]
fn user_without_password_hash_is_refused() {
    let hash_line = format!("password_hash = \"{PASSWORD_HASH}\"\n");
    let message = refusal_message(&good_config_with(&hash_line, ""));
    assert!(message.contains("`password_hash` is missing"), "{message}");
}

#[test]
fn damaged_password_hashes_are_refused() {
    let damaged_hashes = [
        // Cut short while pasting: the hash output is gone.
        "$argon2id$v=19$m=19456,t=2,p=1$bm90LWEtcmVhbC1zYWx0",
        // Starts like a hash and stops.
        "$argon2id$",
        // A weaker variant of argon2.
        "$argon2i$v=19$m=19456,t=2,p=1$bm90LWEtcmVhbC1zYWx0$bm90LWEtcmVhbC1oYXNo",
        // A cost setting that is not a number.
        "$argon2id$v=19$m=lots,t=2,p=1$bm90LWEtcmVhbC1zYWx0$bm90LWEtcmVhbC1oYXNo",
    ];
    for damaged_hash in damaged_hashes {
        let message = refusal_message(&good_config_with(PASSWORD_HASH, damaged_hash));
        assert!(
            message.contains("`password_hash` must be an argon2id hash"),
            "{damaged_hash} gave: {message}"
        );
        assert!(
            !message.contains("bm90LWEtcmVhbC1zYWx0"),
            "the message quotes part of the hash: {message}"
        );
    }
}

#[test]
fn plain_password_in_place_of_a_hash_is_refused() {
    let config_text = good_config_with(PASSWORD_HASH, "correct horse battery staple");
    let message = refusal_message(&config_text);
    assert!(
        message.contains("`password_hash` must be an argon2id hash"),
        "{message}"
    );
    assert!(
        !message.contains("correct horse"),
        "the message quotes the password: {message}"
    );
}

/// Each row: what is wrong, the text to swap in `GOOD_CONFIG`, and the field
/// that the error message has to name.
#[test]
fn each_bad_setting_is_refused_with_a_message_that_names_it() {
    let bad_settings = [
        (
            "origin is not https",
            "https://cameras",
            "http://cameras",
            "`public_origin`",
        ),
        (
            "origin has a trailing slash",
            "example.net\"",
            "example.net/\"",
            "`public_origin`",
        ),
        (
            "origin would add a rule to the Content-Security-Policy",
            "example.net\"",
            "example.net;script-src\"",
            "`public_origin`",
        ),
        (
            "origin is missing",
            "public_origin = \"https://cameras.example.net\"",
            "",
            "`public_origin`",
        ),
        ("listen has no port", "0.0.0.0:8080", "0.0.0.0", "`listen`"),
        (
            "go2rtc url is http",
            "ws://go2rtc",
            "http://go2rtc",
            "`go2rtc_url`",
        ),
        (
            "go2rtc url has a path",
            "go2rtc:1984",
            "go2rtc:1984/api/ws",
            "`go2rtc_url`",
        ),
        (
            "session never starts",
            "session_ttl_hours = 24",
            "session_ttl_hours = 0",
            "`session_ttl_hours`",
        ),
        ("user has no name", "name = \"alice\"", "", "`name`"),
        (
            "camera id has a slash",
            "id = \"cam1\"",
            "id = \"cam1/../x\"",
            "`id`",
        ),
        (
            "camera id has a query",
            "id = \"cam1\"",
            "id = \"cam1&src=exec:sh\"",
            "`id`",
        ),
        (
            "camera id is repeated",
            "id = \"cam2\"",
            "id = \"cam1\"",
            "`id` is already used",
        ),
        (
            "camera has no label",
            "label = \"Back room\"",
            "",
            "`label`",
        ),
    ];

    for (what_is_wrong, original, replacement, expected_in_message) in bad_settings {
        let message = refusal_message(&good_config_with(original, replacement));
        assert!(
            message.contains(expected_in_message),
            "{what_is_wrong}: got {message:?}"
        );
        assert!(
            !message.contains(PASSWORD_HASH),
            "{what_is_wrong}: message shows the hash"
        );
        assert!(
            !message.contains(TOTP_SECRET),
            "{what_is_wrong}: message shows the secret"
        );
    }
}

#[test]
fn config_with_no_users_or_no_cameras_is_refused() {
    let without_users = GOOD_CONFIG.split("[[users]]").next().unwrap().to_string()
        + "[[cameras]]\nid = \"cam1\"\nlabel = \"Front room\"\n";
    assert!(refusal_message(&without_users).contains("`users` is missing"));

    let without_cameras = GOOD_CONFIG.split("[[cameras]]").next().unwrap();
    assert!(refusal_message(without_cameras).contains("`cameras` is missing"));
}

#[test]
fn duplicate_user_name_is_refused() {
    let second_user = format!(
        "[[users]]\nname = \"alice\"\npassword_hash = \"{PASSWORD_HASH}\"\ntotp_secret = \"{TOTP_SECRET}\"\n"
    );
    let message = refusal_message(&format!("{GOOD_CONFIG}{second_user}"));
    assert!(message.contains("[[users]] block 2"), "{message}");
    assert!(message.contains("`name` is already used"), "{message}");
}

#[test]
fn misspelled_key_is_refused_with_its_line_number() {
    // Line 5 of GOOD_CONFIG, counting the blank first line.
    let config_text = good_config_with("session_ttl_hours", "session_ttl_hour");
    let message = refusal_message(&config_text);
    assert!(message.contains("line 5, column 1"), "{message}");
}

/// A TOML mistake on a secret's own line must not echo that line back.
#[test]
fn toml_mistake_on_a_secret_line_does_not_show_the_secret() {
    let unclosed_quote = good_config_with(
        "totp_secret = \"JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\"",
        "totp_secret = \"JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
    );
    let secret_without_quotes = good_config_with(
        "\"JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\"",
        "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
    );
    let hash_of_wrong_type = good_config_with(&format!("\"{PASSWORD_HASH}\""), "1234567890");

    for config_text in [unclosed_quote, secret_without_quotes, hash_of_wrong_type] {
        let message = refusal_message(&config_text);
        assert!(message.contains("problem at line"), "{message}");
        assert!(
            !message.contains("JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP"),
            "message shows the secret: {message}"
        );
        assert!(
            !message.contains("1234567890"),
            "message shows the value: {message}"
        );
    }
}

#[test]
fn debug_output_of_a_user_hides_hash_and_secret() {
    let config = config::parse(GOOD_CONFIG).expect("the good config should load");
    let debug_output = format!("{config:?}");

    assert!(debug_output.contains("alice"));
    assert!(!debug_output.contains(PASSWORD_HASH), "{debug_output}");
    assert!(!debug_output.contains(TOTP_SECRET), "{debug_output}");
}

/// The committed example must keep the same keys as the code expects, and must
/// not start the server until its placeholder user has been replaced.
#[test]
fn committed_example_is_well_formed_but_refused_until_filled_in() {
    let example_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../config/app.example.toml");
    let message = match config::load(example_path.as_ref()) {
        Ok(_) => panic!("the example config was accepted with its placeholder user"),
        Err(message) => message,
    };
    assert_eq!(
        message,
        "[[users]] block 1: `password_hash` must be an argon2id hash made by the add-user command"
    );
}

#[test]
fn missing_file_is_reported() {
    let message = match config::load("/nonexistent/app.toml".as_ref()) {
        Ok(_) => panic!("a missing file was accepted"),
        Err(message) => message,
    };
    assert!(message.starts_with("cannot read it"), "{message}");
}
