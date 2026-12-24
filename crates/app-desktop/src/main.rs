#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bootstrap::Config;
use std::process::ExitCode;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_env("VIDEO_EDITOR_LOG").unwrap_or_else(|_| "error".into());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let started = Config::from_env()
        .map_err(Into::into)
        .and_then(|config| bootstrap::start_with_player(&config));
    let (core, surface) = match started {
        Ok(started) => started,
        Err(error) => {
            ui::show_start_error(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    match ui::run(Arc::new(core), surface) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            ui::show_start_error(&error.to_string());
            ExitCode::FAILURE
        }
    }
}
