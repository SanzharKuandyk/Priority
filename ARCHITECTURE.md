# Architecture

Priority is a Windows-first Rust workspace split into a tiny always-on collector daemon and an on-demand `egui` desktop UI. The critical boundary separates **data collection and domain rules** from **presentation**: closing the dashboard releases 100% of UI memory while tracking continues at single-digit MB RAM.

```mermaid
flowchart LR
    subgraph OS["Windows Signals (Event-Driven)"]
        A["Win32 Hooks (Focus + Title)"]
        B["WASAPI Audio Sessions"]
        C["Window Z-Order + Fullscreen"]
        D["Input Idle (Smart AFK)"]
        E["GlazeWM IPC (Optional)"]
    end

    subgraph Daemon["priorityd (~2-6 MB RAM)"]
        F["Signal Fusion"]
        G["Rule & Goal Engine"]
        H["Interval Compactor"]
    end

    subgraph Core["priority-core (Shared Domain)"]
        DB[("SQLite WAL (Interned Spans + Rollups)")]
    end

    subgraph Surfaces["On-Demand Surfaces"]
        UI["priority-ui (egui, exits on close)"]
        Tray["Tray / Live Readout"]
        Zebar["Zebar Feed"]
    end

    A --> F
    B --> F
    C --> F
    D --> F
    E --> F
    F --> G --> H --> DB
    DB --> UI
    G --> Tray
    G --> Zebar
```

## Workspace Ownership

| Crate / Module | Responsibility |
| --- | --- |
| `priority-core::config` | Validated settings with explicit units (day rollover hour, AFK threshold, flush interval, audio poll interval). |
| `priority-core::activity` | Signal snapshots, layered activity records (`Primary`, `Visible`, `Audio`, `State`), AFK classification and merged spans. |
| `priority-core::goal` | Goal definitions (`Target`, `Cap`, `Quota`, `Budget`), schedules, modes, control levels, streak thresholds and runtime state evaluation. |
| `priority-core::rule` | Matching expressions (`Exe`, `TitleContains`, `Workspace`, `AudioExe`), priority resolution, `Exclusive` vs. `CoCount` attribution and historical preview helpers. |
| `priority-core::focus` | Focus session modes (`Stopwatch`, `Countdown`, `Pomodoro`, `Flowtime`), session lifecycle, break suggestions and Focus Purity calculation. |
| `priority-core::report` | Daily rollup structures, Goal vs. Actual summaries, Focus reports, peak-hour buckets and export payloads (CSV / JSON / Markdown). |
| `priority-core::store` | Embedded SQLite (WAL mode) persistence with string interning for executables, titles and workspaces, plus indexed daily rollups. |
| `priorityd::collector` | Platform signal collection behind a `SignalSource` trait. Windows implementation subscribes to Win32 focus/title events via `SetWinEventHook` and queries idle time via `GetLastInputInfo` (extended with WASAPI, Z-order/fullscreen and GlazeWM IPC in Phase 2). |
| `priorityd::tracker` | Fuses incoming signals into compacted spans, applies smart media-aware AFK rules and flushes batches on threshold or shutdown. |
| `priorityd::ipc` | Lightweight local state snapshot and command channel for `priority-ui`, tray indicators and optional Zebar widgets. |
| `priority-ui` | On-demand `eframe`/`egui` dashboard (`Today`, `Timeline`, `Goals`, `Insights`) plus command palette. Zero I/O during frame construction; exits cleanly on window close. |

## Contracts

- **Event-driven collection.** Prefer OS hooks over tight polling. When focus and title are steady, `priorityd` sleeps near 0% CPU.
- **Layered context.** Never collapse desktop state into a single focused window string. Store primary focus, uncovered visible windows (tiled/PiP), active audio sessions and workspace context as distinct layers.
- **Smart AFK.** Lack of mouse/keyboard input marks the user `Idle` only when no active media/audio or fullscreen playback overrides it.
- **No double-counting by accident.** Each tracked interval resolves through deterministic priority: `Pinned Goal` > specific rule > app rule. Multiple goals share a minute only when a rule explicitly opts into `CoCount`.
- **Single source of truth for goals and timers.** Manual focus sessions (`Stopwatch`, `Countdown`, `Pomodoro`, `Flowtime`) pin a goal while underlying app activity keeps recording, yielding real Focus Purity percentages inside one database.
- **Compact local storage.** Strings (`exe`, `title`, `workspace`) are interned into lookup tables and repeated states coalesce into `(start_ms, end_ms)` spans. Daily rollups keep multi-month/year reports instant without scanning raw history.
- **Historical honesty.** Goal targets are effective-dated / versioned so changing a daily target today never rewrites prior days' pass/fail history.
- **Day-start rollover.** Rollups group activity by a configurable day-start hour (default `04:00` local) so late-night sessions belong to the logical working day.
- **Process isolation & memory budget.** `priorityd` carries no UI or webview dependency. `priority-ui` opens on demand and terminates on close.
- **Local-only privacy.** Zero telemetry, zero accounts, zero network calls. Ignore lists and title-stripping apply before spans are written to disk.

## Build Phases

1. **Foundation / MVP:** `priority-core` domain + SQLite WAL store + rollups, `priorityd` Win32 focus/title/AFK collector + interval compactor, `priority-ui` clean `egui` shell (`Today`, `Goals`, `Timeline`, `Insights`).
2. **Smart Signals:** WASAPI active audio detection, Z-order/visibility and fullscreen game detection, GlazeWM IPC workspace + sibling tracking, 4-lane scrubbable timeline.
3. **Focus & Polish:** Full timer modes + mini-timer / Zebar live feed, Focus Purity reports, streaks & gentle/confirm/strict nudges, global hotkeys, privacy rules and CSV/JSON/Markdown export.

Use [CODE_TASTE.md](docs/CODE_TASTE.md) for implementation conventions and verification commands.
