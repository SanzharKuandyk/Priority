use std::path::PathBuf;
use std::process::Command;

use priority_core::config::{Settings, default_db_path, default_live_path};
use priority_core::store::Store;

mod audio;
mod collector;
mod events;
mod glazewm;
mod ipc;
pub mod platform;
pub mod startup;
mod tracker;

use collector::{PlatformSignalSource, SignalSource};
use events::{DaemonState, current_epoch_ms, run_event_loop};
use platform::{SingleInstance, local_tz_offset_secs};

pub fn run_once(db_override: Option<PathBuf>) {
    let settings = Settings::default();
    if let Err(err) = settings.validate() {
        eprintln!("invalid settings: {err}");
        std::process::exit(1);
    }

    let db_path = db_override
        .or_else(|| settings.db_path.clone())
        .unwrap_or_else(default_db_path);
    let source = PlatformSignalSource::new();
    let tz_offset_secs = local_tz_offset_secs();
    let snapshot = source.snapshot(current_epoch_ms());
    let exe = snapshot
        .primary
        .as_ref()
        .map(|w| w.exe.as_str())
        .unwrap_or("none");
    let fullscreen = snapshot.primary.as_ref().is_some_and(|w| w.is_fullscreen);
    let presence = snapshot.presence_state(settings.afk_threshold_ms());
    let audio_exes: Vec<&str> = snapshot.audio.iter().map(|a| a.exe.as_str()).collect();
    println!(
        "priority --once | db={} | active={} | fullscreen={} | visible={} | audio=[{}] | workspace={} | presence={presence:?} | tz_offset_secs={tz_offset_secs}",
        db_path.display(),
        exe,
        fullscreen,
        snapshot.visible.len(),
        audio_exes.join(","),
        snapshot.workspace.as_deref().unwrap_or("none"),
    );
}

pub fn run_daemon(db_override: Option<PathBuf>) {
    let settings = Settings::default();
    if let Err(err) = settings.validate() {
        eprintln!("invalid settings: {err}");
        std::process::exit(1);
    }

    let db_path = db_override
        .or_else(|| settings.db_path.clone())
        .unwrap_or_else(default_db_path);
    let live_path = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.join("live.json"))
        .unwrap_or_else(default_live_path);

    if let Some(parent) = db_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "failed to create data directory {}: {err}",
            parent.display()
        );
        std::process::exit(1);
    }

    let _guard = match SingleInstance::acquire() {
        Ok(guard) => guard,
        Err(err) => {
            eprintln!("{err}");
            return;
        }
    };

    let mut store = match Store::open(&db_path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("failed to open store {}: {err}", db_path.display());
            std::process::exit(1);
        }
    };

    let source = PlatformSignalSource::new();
    let tz_offset_secs = local_tz_offset_secs();
    let mut daemon = DaemonState::new(&settings, &mut store, &source, &live_path, tz_offset_secs);
    run_event_loop(&mut daemon, settings.aux_check_interval_ms);
}

/// Ensures a background `priority.exe --daemon` process is running without blocking the UI.
/// If one is already running, its single-instance mutex causes the spawned child to exit cleanly.
pub fn spawn_background_daemon() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("--daemon");

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    }

    cmd.spawn()
        .map(|_| ())
        .map_err(|err| format!("failed to launch background daemon: {err}"))
}
