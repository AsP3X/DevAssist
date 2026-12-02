//! The `DevAssist` window.
//!
//! `devassist-gui [--config PATH] [--screenshot OUT.png] [--light|--dark] [--backdrop KEY] [--no-blur] [--no-sidebar] [--no-motion] [--page NAME] [--no-update-check] [--demo [--show NAME]]`
//!
//! `--page NAME` opens the window on that page (home, repositories, queue, last-update) instead of Repositories.
//!
//! `--no-update-check` does not look for a newer version at this start, as the terminal app's option of that name.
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
    // The built-in files are checked on a thread of their own while the window is made, which takes far longer;
    // the window asks for the answer before it shows anything. Without a thread they are checked here.
    let checked = match std::thread::Builder::new().spawn(assets::check) {
        Ok(thread) => app::Checked::Later(thread),
        Err(_) => app::Checked::Now(assets::check()),
    };
    bench::mark("the arguments are read");
    let settings = app::load_settings(&launch);
    bench::mark("the settings are read");
    if let Some(warning) = app::settings_warning(&settings) {
        complain(&warning);
    }
    match app::run(launch, settings, checked) {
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
