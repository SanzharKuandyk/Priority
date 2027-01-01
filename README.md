# Priority

Ultra-low-memory, local-first Windows desktop tracker, goal controller and focus timer shipped as **one single executable (`priority.exe`)**.

- **`priority.exe`** — launches the `egui` dashboard (no console window in release) and automatically starts the background tracker if it isn't already running. Closing the window releases 100% of UI memory while tracking continues silently.
- **`priority.exe --daemon`** — runs only the headless Win32 event-driven collector (`SetWinEventHook` + coarse idle/audio/workspace timer) at ~2 MB private RAM and near-0% idle CPU.
- **`priority.exe --once`** — prints a single live smart-signal snapshot (foreground exe, fullscreen flag, visible siblings, active WASAPI audio sessions, GlazeWM workspace, presence, timezone offset).

## Workspace

- **`crates/priority-core`** — pure domain model for layered activities, goals, rules, focus sessions, Focus Purity, streaks, peak-hour heatmaps, rollups, CSV/Markdown export and SQLite (WAL) storage.
- **`crates/priority`** — single binary containing both `daemon` (Win32 hooks, WASAPI COM, GlazeWM IPC, compactor) and `ui` (`eframe`/`egui` dashboard + `Ctrl+K` command palette).

## Docs

- [DESIGN.md](DESIGN.md) — UI clarity, visual hierarchy, goal presentation and control levels.
- [ARCHITECTURE.md](ARCHITECTURE.md) — workspace ownership, contracts, signal pipeline and build phases.
- [docs/CODE_TASTE.md](docs/CODE_TASTE.md) — Rust conventions, imports and checks.

## Build & Run

```powershell
cargo build --release
.\target\release\priority.exe
```

Diagnostic snapshot:

```powershell
.\target\release\priority.exe --once
```

## Checks

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
