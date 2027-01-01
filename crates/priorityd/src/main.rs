use std::env;
use std::path::PathBuf;

use priority_core::config::{Settings, default_db_path, default_live_path};
use priority_core::store::Store;

mod audio;
mod collector;
mod events;
mod glazewm;
mod ipc;
mod platform;
mod tracker;

use collector::{PlatformSignalSource, SignalSource};
use events::{DaemonState, current_epoch_ms, run_event_loop};
use platform::{SingleInstance, local_tz_offset_secs};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let once = args.iter().any(|arg| arg == "--once");

    let settings = Settings::default();
    if let Err(err) = settings.validate() {
        eprintln!("invalid settings: {err}");
        std::process::exit(1);
    }

    let db_path = parse_db_arg(&args)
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

    let _guard = if once {
        None
    } else {
        match SingleInstance::acquire() {
            Ok(guard) => Some(guard),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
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

    if once {
        let now_ms = current_epoch_ms();
        let snapshot = source.snapshot(now_ms);
        let exe = snapshot
            .primary
            .as_ref()
            .map(|w| w.exe.as_str())
            .unwrap_or("none");
        let fullscreen = snapshot.primary.as_ref().is_some_and(|w| w.is_fullscreen);
        let presence = snapshot.presence_state(settings.afk_threshold_ms());
        let audio_exes: Vec<&str> = snapshot.audio.iter().map(|a| a.exe.as_str()).collect();
        println!(
            "priorityd --once | db={} | active={} | fullscreen={} | visible={} | audio=[{}] | workspace={} | presence={presence:?} | tz_offset_secs={tz_offset_secs}",
            db_path.display(),
            exe,
            fullscreen,
            snapshot.visible.len(),
            audio_exes.join(","),
            snapshot.workspace.as_deref().unwrap_or("none"),
        );
        return;
    }

    println!(
        "priorityd running | db={} | live={} | flush={}s | aux={}ms",
        db_path.display(),
        live_path.display(),
        settings.flush_interval_secs,
        settings.aux_check_interval_ms,
    );

    let mut daemon = DaemonState::new(&settings, &mut store, &source, &live_path, tz_offset_secs);
    run_event_loop(&mut daemon, settings.aux_check_interval_ms);
    println!("priorityd stopped cleanly.");
}

fn parse_db_arg(args: &[String]) -> Option<PathBuf> {
    let idx = args.iter().position(|a| a == "--db")?;
    args.get(idx + 1).map(PathBuf::from)
}
