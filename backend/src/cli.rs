//! The `add-user` command: asks for a name and a password, then prints what
//! the operator needs to enrol that person.
//!
//! The command writes no file. The operator pastes the printed block into
//! `app.toml` and the new user scans the QR code. Its output holds a password
//! hash and a TOTP secret, so it goes to the terminal only, never to the log.

use std::io::{self, BufRead, Write};

use qrcode::QrCode;
use qrcode::render::unicode::Dense1x2;

use crate::{password, totp};

/// Short passwords are refused because the password is the factor an
/// attacker can guess at without holding the user's phone.
const MINIMUM_PASSWORD_LENGTH: usize = 12;

/// Everything `add-user` prints for one new user.
pub struct Enrolment {
    /// The `[[users]]` block to paste into `app.toml`.
    pub users_block: String,
    /// The `otpauth://` URL, for apps that cannot scan the QR code.
    pub enrolment_url: String,
    /// The same URL as a QR code made of text characters.
    pub qr_code: String,
}

/// Runs the command in a terminal. An error is a message for the operator.
pub fn add_user() -> Result<(), String> {
    let username = ask_for_username()?;
    let new_password = ask_for_password_twice()?;
    let enrolment = enrol(&username, &new_password)?;
    print_enrolment(&enrolment);
    Ok(())
}

/// Hashes the password, makes a new TOTP secret, and lays out the result.
pub fn enrol(username: &str, new_password: &str) -> Result<Enrolment, String> {
    check_username(username)?;
    check_new_password(new_password)?;

    let password_hash = password::hash(new_password)?;
    let totp_secret = totp::generate_secret();
    let enrolment_url = totp::enrolment_url(&totp_secret, username)?;
    let qr_code = draw_qr_code(&enrolment_url)?;

    // `check_username` allows no quote or backslash, and neither a hash nor
    // a base32 secret contains one, so the values need no TOML escaping.
    let users_block = format!(
        "[[users]]\n\
         name = \"{username}\"\n\
         password_hash = \"{password_hash}\"\n\
         totp_secret = \"{totp_secret}\"\n"
    );

    Ok(Enrolment {
        users_block,
        enrolment_url,
        qr_code,
    })
}

/// A username goes into `app.toml` and into the enrolment URL as it is, so
/// only characters that are safe in both are allowed.
pub fn check_username(username: &str) -> Result<(), String> {
    if username.is_empty() {
        return Err("the username is empty".to_string());
    }
    let is_allowed = |character: char| {
        character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '@')
    };
    if !username.chars().all(is_allowed) {
        return Err("a username may contain only letters, digits and . _ - @".to_string());
    }
    Ok(())
}

pub fn check_new_password(new_password: &str) -> Result<(), String> {
    if new_password.chars().count() < MINIMUM_PASSWORD_LENGTH {
        return Err(format!(
            "the password must be at least {MINIMUM_PASSWORD_LENGTH} characters long"
        ));
    }
    Ok(())
}

fn ask_for_username() -> Result<String, String> {
    print!("Username: ");
    io::stdout()
        .flush()
        .map_err(|error| format!("cannot write to the terminal: {error}"))?;

    let mut line = String::new();
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|error| format!("cannot read the username: {error}"))?;

    let username = line.trim().to_string();
    check_username(&username)?;
    Ok(username)
}

/// The password is typed without being shown, so it is asked for twice: a
/// typing mistake would otherwise lock the new user out.
fn ask_for_password_twice() -> Result<String, String> {
    let new_password = ask_for_hidden_text(&format!(
        "Password (at least {MINIMUM_PASSWORD_LENGTH} characters, not shown): "
    ))?;
    check_new_password(&new_password)?;

    let repeated_password = ask_for_hidden_text("Same password again: ")?;
    if repeated_password != new_password {
        return Err("the two passwords differ; nothing was created".to_string());
    }
    Ok(new_password)
}

fn ask_for_hidden_text(prompt: &str) -> Result<String, String> {
    rpassword::prompt_password(prompt).map_err(|error| {
        format!("cannot read the password ({error}); add-user must be run in a terminal")
    })
}

/// Draws `text` as a QR code out of half-block characters, two rows of the
/// code per line of text.
fn draw_qr_code(text: &str) -> Result<String, String> {
    let qr_code = QrCode::new(text).map_err(|_| "cannot draw the QR code".to_string())?;

    // The colours are swapped on purpose. Most terminals show light text on
    // a dark background, where a solid block is the light colour. A phone
    // needs the code's dark squares to be the dark ones, so those are drawn
    // as spaces.
    Ok(qr_code
        .render::<Dense1x2>()
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .build())
}

fn print_enrolment(enrolment: &Enrolment) {
    println!();
    println!("1. Paste this block into config/app.toml, then restart the app:");
    println!();
    println!("{}", enrolment.users_block);
    println!("2. Scan this code with an authenticator app:");
    println!();
    println!("{}", enrolment.qr_code);
    println!();
    println!("   If the code cannot be scanned, open or type in this address instead:");
    println!("   {}", enrolment.enrolment_url);
    println!();
    println!("Everything above is secret. Clear the terminal when you are done.");
}
