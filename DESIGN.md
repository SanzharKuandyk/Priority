# Design

Priority is a calm, local-first Windows productivity tracker, goal controller and focus timer. It should feel lightweight at first glance, stay out of the way while you work, and tell you where your day stands in half a second.

## Calm Workspace

- Keep navigation to four tabs: **Today**, **Timeline**, **Goals** and **Insights**, with a compact top bar holding the global **Mode** switch (`Normal`, `Focus`, `Chill`, `Paused`) and quick command trigger (`Ctrl+K`).
- Give the primary view generous whitespace and restrained dark surface steps. Separate sections through spacing and type hierarchy instead of nested borders.
- Keep one active focus strip at the top of **Today**, followed by **Daily Goals**, **Limits**, and a collapsible unassigned-review bar only when there is something to review.
- Keep `egui` looking like a deliberate desktop tool: aligned baselines, consistent control heights, centered icons, muted neutral chrome and zero geometry shift on hover, focus or selection.

## Goal Clarity

- Every goal row answers three questions without hover: **how much**, **how close**, and **what is left**.
- Reserve color for meaning and never rely on color alone — pair state color with text labels and icons:
  - Neutral / muted: scheduled, idle, or inactive
  - Accent: active progress
  - Green: target met
  - Amber: approaching cap (80%+)
  - Coral: over cap
- Render all timers, counters and progress ratios with tabular monospace numerals so digits never jitter while ticking.
- Use progressive disclosure in the **Goals** studio: show type, target, minimum streak threshold, active days, control level and plain rules by default; tuck regex, co-count and audio rules behind **Advanced**.
- Show a live rule match preview (`matches Xh Ym in last 7 days`) before saving so rules are verified against real history.

## Control & Friction

- Each goal chooses its own enforcement level: `Silent`, `Gentle`, `Confirm`, or opt-in `Strict` (short cooldown before override, never locking the user out of Windows).
- Support real-life flexibility: configurable day-start rollover, two-tier streaks (minimum viable vs. full target), rest days and global `Chill` mode to pause minimums guilt-free.
- Route equivalent buttons, menu items and keyboard shortcuts through the same command. Keep `Ctrl+K` fast for pinning a goal, starting a timer, snoozing a cap, switching mode or logging offline time.
- Animate only when motion clarifies state change. Keep opening, tab switching and closing immediate.
