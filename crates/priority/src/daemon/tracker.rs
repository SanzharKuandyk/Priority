use std::collections::BTreeMap;

use priority_core::activity::{ActivityLayer, ActivitySpan, PresenceState, SignalSnapshot};

/// Coalesces consecutive identical observations into compact layered `ActivitySpan` records.
///
/// Tracks `Primary`/`State` as a single lane plus `Visible` and `Audio` lanes keyed by executable
/// so tiled siblings and active audio sessions record cleanly without colliding.
pub struct Tracker {
    afk_threshold_ms: u64,
    active_primary: Option<ActivitySpan>,
    active_visible: BTreeMap<String, ActivitySpan>,
    active_audio: BTreeMap<String, ActivitySpan>,
    pending: Vec<ActivitySpan>,
}

impl Tracker {
    pub fn new(afk_threshold_ms: u64) -> Self {
        Self {
            afk_threshold_ms,
            active_primary: None,
            active_visible: BTreeMap::new(),
            active_audio: BTreeMap::new(),
            pending: Vec::new(),
        }
    }

    pub fn ingest(&mut self, snapshot: &SignalSnapshot) {
        let presence = snapshot.presence_state(self.afk_threshold_ms);
        let next_primary = primary_span_from_snapshot(snapshot, presence);
        self.update_primary(snapshot.timestamp_ms, next_primary);

        let next_visible = visible_map_from_snapshot(snapshot, presence);
        reconcile_layer(
            &mut self.active_visible,
            next_visible,
            snapshot.timestamp_ms,
            &mut self.pending,
        );

        let next_audio = audio_map_from_snapshot(snapshot, presence);
        reconcile_layer(
            &mut self.active_audio,
            next_audio,
            snapshot.timestamp_ms,
            &mut self.pending,
        );
    }

    /// Emits all completed spans plus an elapsed slice of every active span up to `now_ms`,
    /// advancing start timestamps so long sessions appear live without double-counting.
    pub fn checkpoint(&mut self, now_ms: i64) -> Vec<ActivitySpan> {
        if let Some(current) = self.active_primary.as_mut() {
            checkpoint_span(current, now_ms, &mut self.pending);
        }
        for current in self.active_visible.values_mut() {
            checkpoint_span(current, now_ms, &mut self.pending);
        }
        for current in self.active_audio.values_mut() {
            checkpoint_span(current, now_ms, &mut self.pending);
        }

        self.drain_finished()
    }

    pub fn drain_finished(&mut self) -> Vec<ActivitySpan> {
        std::mem::take(&mut self.pending)
    }

    pub fn finish_all(&mut self, now_ms: i64) -> Vec<ActivitySpan> {
        if let Some(mut current) = self.active_primary.take() {
            current.end_ms = now_ms.max(current.end_ms);
            self.pending.push(current);
        }
        for (_, mut current) in std::mem::take(&mut self.active_visible) {
            current.end_ms = now_ms.max(current.end_ms);
            self.pending.push(current);
        }
        for (_, mut current) in std::mem::take(&mut self.active_audio) {
            current.end_ms = now_ms.max(current.end_ms);
            self.pending.push(current);
        }

        self.drain_finished()
    }

    fn update_primary(&mut self, now_ms: i64, next: Option<ActivitySpan>) {
        match (&mut self.active_primary, next) {
            (Some(current), Some(candidate)) if current.matches_state(&candidate) => {
                current.end_ms = candidate.end_ms.max(current.end_ms);
            }
            (Some(current), Some(candidate)) => {
                let mut finished = current.clone();
                finished.end_ms = candidate.start_ms.max(finished.end_ms);
                self.pending.push(finished);
                self.active_primary = Some(candidate);
            }
            (Some(current), None) => {
                let mut finished = current.clone();
                finished.end_ms = now_ms.max(finished.end_ms);
                self.pending.push(finished);
                self.active_primary = None;
            }
            (None, Some(candidate)) => {
                self.active_primary = Some(candidate);
            }
            (None, None) => {}
        }
    }
}

fn checkpoint_span(current: &mut ActivitySpan, now_ms: i64, pending: &mut Vec<ActivitySpan>) {
    if now_ms <= current.start_ms {
        return;
    }

    let mut slice = current.clone();
    slice.end_ms = now_ms;
    pending.push(slice);
    current.start_ms = now_ms;
    current.end_ms = now_ms;
}

fn reconcile_layer(
    active: &mut BTreeMap<String, ActivitySpan>,
    mut next: BTreeMap<String, ActivitySpan>,
    now_ms: i64,
    pending: &mut Vec<ActivitySpan>,
) {
    let keys: Vec<String> = active.keys().cloned().collect();
    for key in keys {
        match next.remove(&key) {
            Some(candidate) => {
                if let Some(current) = active.get_mut(&key) {
                    if current.matches_state(&candidate) {
                        current.end_ms = candidate.end_ms.max(current.end_ms);
                    } else {
                        let mut finished = current.clone();
                        finished.end_ms = now_ms.max(finished.end_ms);
                        pending.push(finished);
                        *current = candidate;
                    }
                }
            }
            None => {
                if let Some(mut finished) = active.remove(&key) {
                    finished.end_ms = now_ms.max(finished.end_ms);
                    pending.push(finished);
                }
            }
        }
    }

    for (key, candidate) in next {
        active.insert(key, candidate);
    }
}

fn primary_span_from_snapshot(
    snapshot: &SignalSnapshot,
    presence: PresenceState,
) -> Option<ActivitySpan> {
    if presence == PresenceState::Idle {
        return Some(ActivitySpan {
            start_ms: snapshot.timestamp_ms,
            end_ms: snapshot.timestamp_ms,
            layer: ActivityLayer::State,
            exe: "idle".to_owned(),
            title: "AFK".to_owned(),
            workspace: snapshot.workspace.clone(),
            presence,
        });
    }

    let window = snapshot.primary.as_ref()?;
    Some(ActivitySpan {
        start_ms: snapshot.timestamp_ms,
        end_ms: snapshot.timestamp_ms,
        layer: ActivityLayer::Primary,
        exe: window.exe.clone(),
        title: window.title.clone(),
        workspace: snapshot.workspace.clone(),
        presence,
    })
}

fn visible_map_from_snapshot(
    snapshot: &SignalSnapshot,
    presence: PresenceState,
) -> BTreeMap<String, ActivitySpan> {
    let mut map = BTreeMap::new();
    if presence == PresenceState::Idle {
        return map;
    }

    for window in &snapshot.visible {
        let key = window.exe.to_ascii_lowercase();
        map.entry(key).or_insert_with(|| ActivitySpan {
            start_ms: snapshot.timestamp_ms,
            end_ms: snapshot.timestamp_ms,
            layer: ActivityLayer::Visible,
            exe: window.exe.clone(),
            title: window.title.clone(),
            workspace: snapshot.workspace.clone(),
            presence,
        });
    }
    map
}

fn audio_map_from_snapshot(
    snapshot: &SignalSnapshot,
    presence: PresenceState,
) -> BTreeMap<String, ActivitySpan> {
    let mut map = BTreeMap::new();
    for session in &snapshot.audio {
        let key = session.exe.to_ascii_lowercase();
        map.entry(key).or_insert_with(|| ActivitySpan {
            start_ms: snapshot.timestamp_ms,
            end_ms: snapshot.timestamp_ms,
            layer: ActivityLayer::Audio,
            exe: session.exe.clone(),
            title: String::new(),
            workspace: snapshot.workspace.clone(),
            presence,
        });
    }
    map
}

#[cfg(test)]
mod tests {
    use priority_core::activity::{AudioSession, WindowInfo};

    use super::*;

    fn snapshot(ts: i64, exe: &str, title: &str, idle_ms: u64) -> SignalSnapshot {
        SignalSnapshot {
            timestamp_ms: ts,
            primary: Some(WindowInfo {
                exe: exe.to_owned(),
                exe_path: None,
                title: title.to_owned(),
                pid: 1,
                is_fullscreen: false,
            }),
            visible: Vec::new(),
            audio: Vec::new(),
            workspace: None,
            idle_ms,
        }
    }

    #[test]
    fn coalesces_matching_spans_and_splits_on_focus_change() {
        let mut tracker = Tracker::new(180_000);
        tracker.ingest(&snapshot(1_000, "blender.exe", "a.blend", 0));
        tracker.ingest(&snapshot(11_000, "blender.exe", "a.blend", 0));
        tracker.ingest(&snapshot(21_000, "code.exe", "main.rs", 0));

        let done = tracker.finish_all(31_000);
        assert_eq!(done.len(), 2);
        assert_eq!(done[0].exe, "blender.exe");
        assert_eq!(done[0].duration_ms(), 20_000);
        assert_eq!(done[1].exe, "code.exe");
        assert_eq!(done[1].duration_ms(), 10_000);
    }

    #[test]
    fn checkpoint_splits_long_active_span_without_double_counting() {
        let mut tracker = Tracker::new(180_000);
        tracker.ingest(&snapshot(0, "blender.exe", "scene.blend", 0));

        let first = tracker.checkpoint(30_000);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].start_ms, 0);
        assert_eq!(first[0].end_ms, 30_000);

        let rest = tracker.finish_all(75_000);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].start_ms, 30_000);
        assert_eq!(rest[0].end_ms, 75_000);
    }

    #[test]
    fn tracks_visible_and_audio_layers_independently() {
        let mut tracker = Tracker::new(180_000);
        let mut s1 = snapshot(0, "blender.exe", "doughnut.blend", 0);
        s1.visible.push(WindowInfo {
            exe: "chrome.exe".to_owned(),
            exe_path: None,
            title: "Tutorial".to_owned(),
            pid: 2,
            is_fullscreen: false,
        });
        s1.audio.push(AudioSession {
            exe: "chrome.exe".to_owned(),
            pid: 2,
        });
        tracker.ingest(&s1);

        let s2 = snapshot(60_000, "blender.exe", "doughnut.blend", 0);
        tracker.ingest(&s2);

        let done = tracker.finish_all(120_000);
        assert!(done.iter().any(|s| s.layer == ActivityLayer::Visible
            && s.exe == "chrome.exe"
            && s.duration_ms() == 60_000));
        assert!(done.iter().any(|s| s.layer == ActivityLayer::Audio
            && s.exe == "chrome.exe"
            && s.duration_ms() == 60_000));
        assert!(done.iter().any(|s| s.layer == ActivityLayer::Primary
            && s.exe == "blender.exe"
            && s.duration_ms() == 120_000));
    }
}
