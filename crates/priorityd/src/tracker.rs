use priority_core::activity::{ActivityLayer, ActivitySpan, PresenceState, SignalSnapshot};

/// Coalesces consecutive identical observations into compact `ActivitySpan` records.
pub struct Tracker {
    afk_threshold_ms: u64,
    active_primary: Option<ActivitySpan>,
    pending: Vec<ActivitySpan>,
}

impl Tracker {
    pub fn new(afk_threshold_ms: u64) -> Self {
        Self {
            afk_threshold_ms,
            active_primary: None,
            pending: Vec::new(),
        }
    }

    pub fn ingest(&mut self, snapshot: &SignalSnapshot) {
        let presence = snapshot.presence_state(self.afk_threshold_ms);
        let next = span_from_snapshot(snapshot, presence);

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
                finished.end_ms = snapshot.timestamp_ms.max(finished.end_ms);
                self.pending.push(finished);
                self.active_primary = None;
            }
            (None, Some(candidate)) => {
                self.active_primary = Some(candidate);
            }
            (None, None) => {}
        }
    }

    /// Emits all completed spans plus an elapsed slice of the active span up to `now_ms`,
    /// advancing the active span's start so long sessions appear live without double-counting.
    pub fn checkpoint(&mut self, now_ms: i64) -> Vec<ActivitySpan> {
        if let Some(current) = self.active_primary.as_mut()
            && now_ms > current.start_ms
        {
            let mut slice = current.clone();
            slice.end_ms = now_ms;
            self.pending.push(slice);
            current.start_ms = now_ms;
            current.end_ms = now_ms;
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

        self.drain_finished()
    }
}

fn span_from_snapshot(snapshot: &SignalSnapshot, presence: PresenceState) -> Option<ActivitySpan> {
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

#[cfg(test)]
mod tests {
    use priority_core::activity::WindowInfo;

    use super::*;

    fn snapshot(ts: i64, exe: &str, title: &str, idle_ms: u64) -> SignalSnapshot {
        SignalSnapshot {
            timestamp_ms: ts,
            primary: Some(WindowInfo {
                exe: exe.to_owned(),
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
}
