# Priority

Ultra-low-memory, local-first Windows desktop tracker, goal controller and focus timer written in Rust.

- **Always-on daemon (`priorityd`)**: headless Win32 event-driven collector (`SetWinEventHook` + coarse idle/audio/workspace timer) capturing layered context (`Primary`, `Visible`, `Audio`, `State`), fullscreen detection, WASAPI active audio sessions, and optional GlazeWM IPC workspaces.
- **Shared core (`priority-core`)**: pure domain model for layered activities, goals, rules, focus sessions, Focus Purity, streaks, peak-hour heatmaps, rollups, CSV/Markdown export and SQLite (WAL) storage.
- **On-demand dashboard (`priority-ui`)**: clean `egui` interface that launches fast and exits completely on close.

## Features

- **Today**: live smart-signal readout (exe, title, workspace, fullscreen, visible siblings, active audio), interactive Focus Timer (`Stopwatch`, `25m/45m Timer`, `Pomodoro 25/5`, `Flowtime`) with live Focus Purity %, goal & limit progress bars with streaks, and one-click unassigned app assignment.
- **Timeline**: zoomable 4-lane graphical timeline (`Primary`, `Visible`, `Audio`, `State`) with hover tooltips plus recent span list.
- **Goals**: master-detail studio for goal CRUD (type, group, target, streak floor, weekday mask, control level, priority) and rule CRUD (`exe`, `title`, `workspace`, `audio`, `co-count`) with live 7-day match previews.
- **Insights**: `Today` / `7 Days` / `30 Days` KPIs, Goal vs Actual chart, 7×24 peak-hours heatmap, top apps from SQLite rollups, focus session log with notes & purity %, and CSV / Markdown export.

## Docs

- [DESIGN.md](DESIGN.md) — UI clarity, visual hierarchy, goal presentation and control levels.
- [ARCHITECTURE.md](ARCHITECTURE.md) — workspace ownership, contracts, signal pipeline and build phases.
- [docs/CODE_TASTE.md](docs/CODE_TASTE.md) — Rust conventions, imports and checks.

## Run

```powershell
cargo run --release -p priorityd
cargo run --release -p priority-ui
```

Single-snapshot diagnostic check:

```powershell
cargo run --release -p priorityd -- --once
```

## Checks

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
