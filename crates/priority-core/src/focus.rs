use serde::{Deserialize, Serialize};

use crate::goal::GoalId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FocusSessionId(pub i64);

/// Timer style used during an intentional focus session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum FocusMode {
    Stopwatch,
    Countdown { target_mins: u32 },
    Pomodoro { work_mins: u32, break_mins: u32 },
    Flowtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusStatus {
    Running,
    Completed,
    Cancelled,
}

/// Intentional timer session layered on top of automatic tracking.
///
/// While active, the session pins `goal_id`, yet underlying spans keep recording
/// so the resulting report can compute true Focus Purity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusSession {
    pub id: FocusSessionId,
    pub goal_id: GoalId,
    pub mode: FocusMode,
    pub status: FocusStatus,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub note: String,
    pub aligned_ms: i64,
    pub distraction_ms: i64,
}

impl FocusSession {
    /// Returns aligned focus ratio in `0.0..=1.0`, defaulting to `1.0` when empty.
    pub fn purity_ratio(&self) -> f32 {
        let total = self.aligned_ms + self.distraction_ms;
        if total <= 0 {
            return 1.0;
        }

        (self.aligned_ms as f64 / total as f64).clamp(0.0, 1.0) as f32
    }

    pub fn elapsed_ms(&self, now_ms: i64) -> i64 {
        let end = self.ended_ms.unwrap_or(now_ms);
        (end - self.started_ms).max(0)
    }
}

/// Suggests a break length (in minutes) proportional to a Flowtime work block.
/// Uses a 1:5 ratio clamped to 5..=30 minutes.
pub fn flowtime_break_mins(worked_mins: u32) -> u32 {
    (worked_mins / 5).clamp(5, 30)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purity_reflects_aligned_vs_distraction() {
        let session = FocusSession {
            id: FocusSessionId(1),
            goal_id: GoalId(1),
            mode: FocusMode::Countdown { target_mins: 45 },
            status: FocusStatus::Completed,
            started_ms: 0,
            ended_ms: Some(45 * 60_000),
            note: "Sculpted handle".to_owned(),
            aligned_ms: 43 * 60_000,
            distraction_ms: 2 * 60_000,
        };

        let expected = 43.0 / 45.0;
        assert!((session.purity_ratio() - expected).abs() < 1e-5);
    }

    #[test]
    fn flowtime_break_is_clamped() {
        assert_eq!(flowtime_break_mins(10), 5);
        assert_eq!(flowtime_break_mins(60), 12);
        assert_eq!(flowtime_break_mins(240), 30);
    }
}
