#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::PathBuf;

mod daemon;
mod ui;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let db_override = parse_db_arg(&args);

    if args.iter().any(|arg| arg == "--once") {
        attach_parent_console();
        daemon::run_once(db_override);
        return;
    }

    if args.iter().any(|arg| arg == "--daemon") {
        daemon::run_daemon(db_override);
        return;
    }

    // Default launch: ensure the tiny headless tracker is running, then open the UI.
    // Closing the UI exits only this process so background RAM stays ~2 MB.
    let _ = daemon::spawn_background_daemon();
    if let Err(err) = ui::run(db_override) {
        eprintln!("priority UI failed: {err}");
        std::process::exit(1);
    }
}

fn parse_db_arg(args: &[String]) -> Option<PathBuf> {
    let idx = args.iter().position(|a| a == "--db")?;
    args.get(idx + 1).map(PathBuf::from)
}

#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_parent_console() {}
