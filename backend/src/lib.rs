//! Private Webcam backend.
//!
//! `main.rs` starts the server. The parts live in the modules below, in a
//! library so that the tests in `backend/tests/` can call them directly.

pub mod cli;
pub mod config;
pub mod password;
pub mod totp;
pub mod web;
