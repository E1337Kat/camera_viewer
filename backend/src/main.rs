//! Starts the server: find the config file, check it, listen, and stop cleanly.
//! With `add-user` as the first argument it runs that command instead.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use private_webcam::{cli, config, web};
use tokio::net::TcpListener;
use tokio::signal::unix::{Signal, SignalKind, signal};

#[tokio::main]
async fn main() -> ExitCode {
    let first_argument = std::env::args_os().nth(1);
    if first_argument.is_some_and(|argument| argument == "add-user") {
        return add_user();
    }

    // Logs go to stderr at INFO and above. `docker compose logs` shows them.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            tracing::error!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the `add-user` command. It talks to a person at a terminal, so a
/// problem is printed plainly instead of being logged.
fn add_user() -> ExitCode {
    match cli::add_user() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("add-user: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the server until it is asked to stop. An error is a message for the
/// operator saying why the app could not start or keep running.
async fn run() -> Result<(), String> {
    let config_path = config_path_from_argument_or_environment()?;
    let config = config::load(&config_path).map_err(|problem| {
        format!(
            "refusing to start, config file {}: {problem}",
            config_path.display()
        )
    })?;

    let ui_directory = ui_directory_from_environment()?;

    let listener = TcpListener::bind(config.listen)
        .await
        .map_err(|error| format!("cannot listen on {}: {error}", config.listen))?;
    let terminate_signal = signal(SignalKind::terminate())
        .map_err(|error| format!("cannot watch for the stop signal: {error}"))?;

    tracing::info!(
        listen = %config.listen,
        users = config.users.len(),
        cameras = config.cameras.len(),
        "started"
    );

    let state = Arc::new(web::AppState::new(config, ui_directory));
    axum::serve(listener, web::router(state))
        .with_graceful_shutdown(wait_for_stop_request(terminate_signal))
        .await
        .map_err(|error| format!("server stopped with an error: {error}"))?;

    tracing::info!("stopped");
    Ok(())
}

/// The config file's path: the first command-line argument, or else `APP_CONFIG`.
fn config_path_from_argument_or_environment() -> Result<PathBuf, String> {
    std::env::args_os()
        .nth(1)
        .or_else(|| std::env::var_os("APP_CONFIG"))
        .map(PathBuf::from)
        .ok_or_else(|| {
            "no config file given: pass its path as the first argument or set APP_CONFIG"
                .to_string()
        })
}

/// The folder that holds the built UI, from `APP_UI_DIR`. The image sets it
/// (see the `Dockerfile`); outside Docker it is `frontend/dist`.
fn ui_directory_from_environment() -> Result<PathBuf, String> {
    let ui_directory = std::env::var_os("APP_UI_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| {
            "no UI directory given: set APP_UI_DIR to the folder that frontend/build.sh fills \
             (frontend/dist)"
                .to_string()
        })?;

    // Checked now because a wrong path would otherwise start without
    // complaint and then answer every page with 404.
    if !ui_directory.join("index.html").is_file() {
        return Err(format!(
            "refusing to start, UI directory {} has no index.html: run frontend/build.sh",
            ui_directory.display()
        ));
    }
    Ok(ui_directory)
}

/// Finishes when the process is asked to stop: SIGTERM from `docker stop`, or
/// Ctrl-C in a terminal. axum then stops accepting connections and lets
/// requests that are already running finish.
async fn wait_for_stop_request(mut terminate_signal: Signal) {
    tokio::select! {
        _ = terminate_signal.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("stop requested, finishing open requests");
}
