#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::PathBuf;

mod daemon;
mod ui;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let db_override = parse_arg(&args, "--db").map(PathBuf::from);
    let initial_tab = parse_arg(&args, "--tab");
    let no_daemon = args.iter().any(|arg| arg == "--no-daemon");

    if args.iter().any(|arg| arg == "--once") {
        attach_parent_console();
        daemon::run_once(db_override);
        return;
    }

    if args.iter().any(|arg| arg == "--status") {
        attach_parent_console();
        println!(
            "priority | daemon_running={} | windows_startup={}",
            daemon::startup::is_daemon_running(),
            daemon::startup::is_windows_startup_enabled(),
        );
        return;
    }

    if args.iter().any(|arg| arg == "--stop-daemon") {
        attach_parent_console();
        match daemon::startup::signal_stop_daemon() {
            Ok(true) => println!("Signaled Priority background tracker to stop."),
            Ok(false) => println!("Priority background tracker is not running."),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if args.iter().any(|arg| arg == "--enable-startup") {
        attach_parent_console();
        match daemon::startup::enable_windows_startup() {
            Ok(()) => println!("Registered PriorityTracker in Windows Startup."),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if args.iter().any(|arg| arg == "--disable-startup") {
        attach_parent_console();
        match daemon::startup::disable_windows_startup() {
            Ok(()) => println!("Removed PriorityTracker from Windows Startup."),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
        return;
    }

    if args.iter().any(|arg| arg == "--daemon") {
        daemon::run_daemon(db_override);
        return;
    }

    // Default launch: ensure the tiny headless tracker is running, then open the UI.
    // Closing the UI exits only this process so background RAM stays ~2.5 MB.
    if !no_daemon {
        let _ = daemon::spawn_background_daemon();
    }
    if let Err(err) = ui::run(db_override, initial_tab.as_deref()) {
        eprintln!("priority UI failed: {err}");
        std::process::exit(1);
    }
}

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    let idx = args.iter().position(|a| a == flag)?;
    args.get(idx + 1).cloned()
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
