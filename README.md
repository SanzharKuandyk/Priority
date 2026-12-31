# Priority

Ultra-low-memory, local-first Windows desktop tracker, goal controller and focus timer written in Rust.

- **Always-on daemon (`priorityd`)**: headless Win32 event-driven collector targeting single-digit MB RAM and near-0% idle CPU.
- **Shared core (`priority-core`)**: pure domain model for layered activities, goals, rules, focus sessions, rollups and SQLite (WAL) storage.
- **On-demand dashboard (`priority-ui`)**: clean `egui` interface that launches fast and exits completely on close.

## Docs

- [DESIGN.md](DESIGN.md) — UI clarity, visual hierarchy, goal presentation and control levels.
- [ARCHITECTURE.md](ARCHITECTURE.md) — workspace ownership, contracts, signal pipeline and build phases.
- [docs/CODE_TASTE.md](docs/CODE_TASTE.md) — Rust conventions, imports and checks.

## Status

Foundation phase: domain core, SQLite WAL store with interned spans and daily rollups, event-driven Windows collector skeleton and clean `egui` shell.

## Commands

```powershell
cargo check
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
