#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bootstrap::{LogSource, Setup};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

const AFTER_LOSS: &str = "--after-graphics-loss";
const SHORTEST_RUN: Duration = Duration::from_mins(1);

fn main() -> ExitCode {
    let setup = match Setup::load() {
        Ok(setup) => Arc::new(setup),
        Err(error) => {
            ui::show_start_error(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    if !setup.is_ready() {
        return finish(&ui::run_setup(setup));
    }
    let config = setup.config();
    bootstrap::record(&config.data_dir, LogSource::Window);
    let (core, surface) = match bootstrap::start_with_player(&config) {
        Ok(started) => started,
        Err(error) => {
            bootstrap::note_failed_start(&error);
            ui::show_start_problem(setup.as_ref(), error.explained());
            return finish(&ui::run_setup(setup));
        }
    };
    let after_loss = std::env::args().any(|argument| argument == AFTER_LOSS);
    let started = Instant::now();
    let ran = catch_unwind(AssertUnwindSafe(|| {
        let setup = Arc::clone(&setup);
        ui::run(Arc::new(core), Arc::clone(&surface), setup, after_loss)
    }));
    if surface.is_lost() {
        if after_loss && started.elapsed() < SHORTEST_RUN {
            ui::show_graphics_error(setup.as_ref());
            return ExitCode::FAILURE;
        }
        if setup.start_again(&[AFTER_LOSS]).is_ok() {
            return ExitCode::SUCCESS;
        }
        ui::show_graphics_error(setup.as_ref());
        return ExitCode::FAILURE;
    }
    match ran {
        Ok(ran) => finish_with_window(&ran, setup.as_ref()),
        Err(stop) => resume_unwind(stop),
    }
}

fn finish_with_window(ran: &ui::Finished, setup: &Setup) -> ExitCode {
    if ui::has_no_graphics(ran) {
        ui::show_graphics_error(setup);
        return ExitCode::FAILURE;
    }
    finish(ran)
}

fn finish(ran: &ui::Finished) -> ExitCode {
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            ui::show_start_error(&error.to_string());
            ExitCode::FAILURE
        }
    }
}
