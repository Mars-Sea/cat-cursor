#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod cli;
mod pets;
mod platform;
mod settings;
mod skill;
mod sound;
mod tray;

use std::{env, error::Error, process::ExitCode};
use winit::event_loop::EventLoop;

fn main() -> ExitCode {
    if platform::run_guard() {
        return ExitCode::SUCCESS;
    }
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() {
        platform::attach_console();
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        // The way main() prints it would put a list of problems on one line.
        Err(failure) => {
            eprintln!("{failure}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    if let Some(said) = cli::run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        println!("{}", said?);
        return Ok(());
    }
    let options = app::Options::from_args(args.iter().cloned())?;
    let mut builder = EventLoop::builder();
    platform::prepare(&mut builder);
    let mut app = app::App::new(options)?;
    builder.build()?.run_app(&mut app)?;
    app.finish()
}
