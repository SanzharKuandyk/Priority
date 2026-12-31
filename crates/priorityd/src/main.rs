use std::env;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use priority_core::config::Settings;
use priority_core::store::Store;

mod collector;
mod ipc;
mod tracker;

use collector::{PlatformSignalSource, SignalSource};
use ipc::LiveSnapshot;
use tracker::Tracker;

fn main() {
    let settings = Settings::default();
    if let Err(err) = settings.validate() {
        eprintln!("invalid settings: {err}");
        std::process::exit(1);
    }

    let db_path = settings.db_path.clone().unwrap_or_else(default_db_path);
    if let Some(parent) = db_path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "failed to create data directory {}: {err}",
            parent.display()
        );
        std::process::exit(1);
    }

    let mut store = match Store::open(&db_path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("failed to open store {}: {err}", db_path.display());
            std::process::exit(1);
        }
    };

    let source = PlatformSignalSource::new();
    let now_ms = current_epoch_ms();
    let snapshot = source.snapshot(now_ms);
    let mut tracker = Tracker::new(settings.afk_threshold_ms());
    tracker.ingest(&snapshot);

    let live = LiveSnapshot::from_snapshot(&snapshot, settings.afk_threshold_ms());
    let finished = tracker.finish_all(now_ms);
    if !finished.is_empty()
        && let Err(err) = store.insert_spans(&finished, 0, settings.day_rollover_hour)
    {
        eprintln!("failed to flush initial spans: {err}");
    }

    println!(
        "priorityd ready | db={} | active={} | presence={:?}",
        db_path.display(),
        live.active_exe.as_deref().unwrap_or("none"),
        live.presence,
    );
}

fn default_db_path() -> PathBuf {
    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("Priority")
            .join("priority.db");
    }

    PathBuf::from("priority.db")
}

fn current_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
