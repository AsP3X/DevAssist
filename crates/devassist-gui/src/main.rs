//! The `DevAssist` window.
//!
//! `devassist-gui [--config PATH] [--screenshot OUT.png] [--light|--dark] [--backdrop KEY] [--no-blur] [--no-sidebar] [--no-motion] [--demo [--show NAME]]`
//!
//! `--no-motion` draws every change at its end at once, nothing in the window moving; a `--screenshot` run is
//! drawn so too.
//!
//! A release build on Windows starts without a console window; the settings warning is then said in the status
//! bar for its first seconds as well.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

use devassist_gui::{app, assets, bench, launch, logger};

fn main() -> ExitCode {
    bench::mark_start();
    logger::install();
    let launch = match launch::parse(std::env::args().skip(1)) {
        Ok(launch) => launch,
        Err(message) => {
            complain(&format!("{message}\n{}", launch::USAGE));
            return ExitCode::from(2);
        }
    };
    if let Err(message) = assets::check() {
        complain(&format!("DevAssist's built-in files are not usable: {message}"));
        return ExitCode::FAILURE;
    }
    let settings = app::load_settings(&launch);
    if let Some(warning) = app::settings_warning(&settings) {
        complain(&warning);
    }
    match app::run(launch, settings) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            // Through the log, which says it with the program's name; a release build on Windows has no console
            // for a plain line on standard error.
            log::error!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[expect(clippy::print_stderr, reason = "start-up errors go to the terminal that started the window")]
fn complain(message: &str) {
    eprintln!("{message}");
}
