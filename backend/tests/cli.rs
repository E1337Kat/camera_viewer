//! The `add-user` command, without the typing: what it accepts and prints.

use private_webcam::{cli, config, password, totp};

const NEW_PASSWORD: &str = "correct horse battery staple";

/// A config file that is complete except for its `[[users]]` block.
const CONFIG_WITHOUT_USERS: &str = r#"
public_origin = "https://cameras.example.net"
listen = "0.0.0.0:8080"
go2rtc_url = "ws://go2rtc:1984"

[[cameras]]
id = "cam1"
label = "Front room"
"#;

#[tokio::test]
async fn printed_block_makes_a_config_the_app_accepts() {
    let enrolment = cli::enrol("alice", NEW_PASSWORD).expect("enrolment works");

    let config_text = format!("{CONFIG_WITHOUT_USERS}\n{}", enrolment.users_block);
    let config = config::parse(&config_text).expect("the config is accepted");
    let user = &config.users[0];

    assert_eq!(user.name, "alice");
    assert!(password::verify(NEW_PASSWORD.to_string(), Some(user.password_hash.clone())).await);
    assert!(totp::is_usable_secret(&user.totp_secret));
}

#[test]
fn printed_block_does_not_contain_the_password() {
    let enrolment = cli::enrol("alice", NEW_PASSWORD).expect("enrolment works");

    assert!(!enrolment.users_block.contains(NEW_PASSWORD));
    assert!(!enrolment.enrolment_url.contains(NEW_PASSWORD));
}

#[test]
fn enrolment_url_carries_the_secret_from_the_block() {
    let enrolment = cli::enrol("alice", NEW_PASSWORD).expect("enrolment works");

    let config_text = format!("{CONFIG_WITHOUT_USERS}\n{}", enrolment.users_block);
    let config = config::parse(&config_text).expect("the config is accepted");
    let expected_url = totp::enrolment_url(&config.users[0].totp_secret, "alice").unwrap();

    assert_eq!(enrolment.enrolment_url, expected_url);
}

#[test]
fn each_enrolment_gets_its_own_secret() {
    let first = cli::enrol("alice", NEW_PASSWORD).expect("enrolment works");
    let second = cli::enrol("alice", NEW_PASSWORD).expect("enrolment works");

    assert_ne!(first.enrolment_url, second.enrolment_url);
}

#[test]
fn qr_code_is_a_square_block_of_text() {
    let enrolment = cli::enrol("alice", NEW_PASSWORD).expect("enrolment works");

    let line_widths: Vec<usize> = enrolment
        .qr_code
        .lines()
        .map(|line| line.chars().count())
        .collect();
    let width = line_widths[0];

    assert!(width > 20, "the code is only {width} characters wide");
    assert!(line_widths.iter().all(|line_width| *line_width == width));
    // Each line of text shows two rows of the code.
    assert_eq!(line_widths.len(), width.div_ceil(2));
}

#[test]
fn password_shorter_than_12_characters_is_refused() {
    assert!(cli::check_new_password("elevenchars").is_err());
    assert!(cli::check_new_password("twelve chars").is_ok());
    // Eleven characters that take 22 bytes: characters are counted, not bytes.
    assert!(cli::check_new_password("ééééééééééé").is_err());

    let refusal = cli::enrol("alice", "elevenchars").err().expect("refused");
    assert!(refusal.contains("at least 12 characters"), "{refusal}");
    assert!(!refusal.contains("elevenchars"), "{refusal}");
}

#[test]
fn usernames_that_are_unsafe_in_the_config_or_the_url_are_refused() {
    for good_name in ["alice", "Bob2", "a.b-c_d", "carol@example.net"] {
        assert!(cli::check_username(good_name).is_ok(), "{good_name}");
    }
    for bad_name in [
        "", "al ice", "al:ice", "al\"ice", "al\\ice", "al\nice", "alicé",
    ] {
        assert!(cli::check_username(bad_name).is_err(), "{bad_name:?}");
        assert!(cli::enrol(bad_name, NEW_PASSWORD).is_err(), "{bad_name:?}");
    }
}
