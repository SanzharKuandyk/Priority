# Priority

Ultra-low-memory, local-first Windows desktop tracker, goal controller and focus timer shipped as **one single executable (`priority.exe`)**.

- **`priority.exe`** — launches the `egui` dashboard (no console window in release) and automatically starts the background tracker if it isn't already running. Closing the window releases 100% of UI memory while tracking continues silently.
- **`priority.exe --daemon`** — runs only the headless Win32 event-driven collector (`SetWinEventHook` + coarse idle/audio/workspace timer) at ~2.5 MB private RAM and near-0% idle CPU.
- **`priority.exe --stop-daemon`** — gracefully signals a running background tracker to flush SQLite and exit.
- **`priority.exe --enable-startup` / `--disable-startup`** — registers or removes `PriorityTracker` in Windows Startup (`HKCU\...\Run`, visible as **Priority Activity Tracker** with the Priority icon in Task Manager -> Startup apps). Also toggleable in the UI top bar and `Ctrl+K` palette.
- **`priority.exe --status`** — prints daemon running state and Windows Startup registration state.
- **`priority.exe --once`** — prints a single live smart-signal snapshot (foreground exe, fullscreen flag, visible siblings, active WASAPI audio sessions, GlazeWM workspace, presence, timezone offset).

## Workspace

- **`crates/priority-core`** — pure domain model for layered activities, goals, rules, focus sessions, Focus Purity, streaks, peak-hour heatmaps, rollups, CSV/Markdown export and SQLite (WAL) storage.
- **`crates/priority`** — single binary containing `daemon` (Win32 hooks, WASAPI COM, GlazeWM IPC, compactor, Windows Startup control), `ui` (`eframe`/`egui` dashboard + `Ctrl+K` command palette), and embedded Windows icon & PE metadata.

## Docs

- [DESIGN.md](DESIGN.md) — UI clarity, visual hierarchy, goal presentation and control levels.
- [ARCHITECTURE.md](ARCHITECTURE.md) — workspace ownership, contracts, signal pipeline and build phases.
- [docs/CODE_TASTE.md](docs/CODE_TASTE.md) — Rust conventions, imports and checks.

## Build & Run

```powershell
cargo build --release
.\target\release\priority.exe
```

## Checks

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
