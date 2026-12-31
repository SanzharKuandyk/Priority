# Code taste

Optimize for the next person reading a change. They should be able to find the owner of a behavior, follow its normal path and tell what can fail without reading the whole workspace.

## Files and imports

Keep one responsibility per module. A parent wires its children together and exposes a small API. Keep helpers and their tests close to their caller. Extract a crate only when its domain, dependencies and tests can stand alone.

Import types first and use short names everywhere, including signatures. Alias collisions descriptively. Prefer explicit imports, grouped in this order (skip empty groups; keep test-only imports inside `#[cfg(test)]`):

```rust
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::goal::Goal;

use super::Rule;

mod matcher;

use matcher::matches_rule;
```

Leave a blank line between functions, methods, types, traits and `impl` blocks, even after a one-liner. Keep attributes and doc comments attached to the item they describe.

## Decisions in code

- Name operations after what the user or caller wants. Keep the normal path linear with early exits.
- Use an enum when a boolean needs a third meaning. Use a trait only for a real boundary (like `SignalSource`) or compile-time policy.
- Give state one owner. Route equivalent buttons, tray actions and shortcuts through the same operation.
- Keep `egui` view construction free of I/O, SQLite queries and blocking calls. Snapshot data outside the draw loop.
- Explain concept, representation and tradeoff once at its owner. Explain tricky constraints, units and failure modes. Omit comments that paraphrase syntax.
- Separate stable IDs from display names. Preserve user text. Migrate persisted keys before renaming them.

## Defaults, performance and checks

- Put tunable choices in validated settings with explicit units (`_ms`, `_secs`, `_hour`, `_mins`).
- Avoid per-event allocations in hot daemon paths, broad clones and idle redraws in `egui`.
- Audit dependencies before adding them. Keep `priority-core` free of GUI and Win32 crates, and keep `priorityd` free of UI crates.

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
