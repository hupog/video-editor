#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bootstrap::Config;
use std::fs::{File, create_dir_all};
use std::process::ExitCode;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let started = Config::from_env()
        .inspect(record)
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

fn record(config: &Config) {
    let filter = EnvFilter::try_from_env("VIDEO_EDITOR_LOG").unwrap_or_else(|_| "warn".into());
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    let file = create_dir_all(&config.data_dir)
        .and_then(|()| File::create(config.data_dir.join("editor.log")));
    match file {
        Ok(file) => log.with_ansi(false).with_writer(file).init(),
        Err(_) => log.with_writer(std::io::stderr).init(),
    }
}
