use serde::{Deserialize, Serialize};

use priority_core::activity::{PresenceState, SignalSnapshot};

/// Compact readout published for the tray icon, Zebar widgets and `priority-ui`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSnapshot {
    pub timestamp_ms: i64,
    pub active_exe: Option<String>,
    pub active_title: Option<String>,
    pub workspace: Option<String>,
    pub presence: PresenceState,
}

impl LiveSnapshot {
    pub fn from_snapshot(snapshot: &SignalSnapshot, afk_threshold_ms: u64) -> Self {
        let presence = snapshot.presence_state(afk_threshold_ms);
        let (active_exe, active_title) = match snapshot.primary.as_ref() {
            Some(window) => (Some(window.exe.clone()), Some(window.title.clone())),
            None => (None, None),
        };

        Self {
            timestamp_ms: snapshot.timestamp_ms,
            active_exe,
            active_title,
            workspace: snapshot.workspace.clone(),
            presence,
        }
    }
}
