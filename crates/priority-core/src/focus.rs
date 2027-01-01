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

/// Computes `(aligned_ms, distraction_ms)` for a focus session against recorded primary spans.
///
/// A span counts as aligned when it matches `session.goal_id` via `rules` (including co-counted
/// rules) or is passive media under the goal; otherwise non-idle primary time counts as distraction.
pub fn compute_session_purity(
    session_goal_id: GoalId,
    start_ms: i64,
    end_ms: i64,
    spans: &[crate::activity::ActivitySpan],
    rules: &[crate::rule::Rule],
) -> (i64, i64) {
    use crate::activity::{ActivityLayer, PresenceState};
    use crate::rule::resolve_goals;

    let mut aligned = 0i64;
    let mut distraction = 0i64;

    for span in spans {
        if span.layer != ActivityLayer::Primary || span.presence == PresenceState::Idle {
            continue;
        }
        let overlap_start = span.start_ms.max(start_ms);
        let overlap_end = span.end_ms.min(end_ms);
        let overlap = overlap_end - overlap_start;
        if overlap <= 0 {
            continue;
        }

        let resolved = resolve_goals(span, rules, None);
        if resolved.contains(&session_goal_id) {
            aligned += overlap;
        } else {
            distraction += overlap;
        }
    }

    (aligned, distraction)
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

    #[test]
    fn computes_session_purity_from_overlapping_spans() {
        use crate::activity::{ActivityLayer, ActivitySpan, PresenceState};
        use crate::rule::{Attribution, MatchExpr, Rule, RuleId};

        let rules = vec![Rule {
            id: RuleId(1),
            goal_id: GoalId(7),
            matcher: MatchExpr::ExeEquals {
                value: "blender.exe".to_owned(),
            },
            attribution: Attribution::Exclusive,
            priority: 10,
        }];
        let spans = vec![
            ActivitySpan {
                start_ms: 0,
                end_ms: 40_000,
                layer: ActivityLayer::Primary,
                exe: "blender.exe".to_owned(),
                title: "scene.blend".to_owned(),
                workspace: None,
                presence: PresenceState::Active,
            },
            ActivitySpan {
                start_ms: 40_000,
                end_ms: 50_000,
                layer: ActivityLayer::Primary,
                exe: "discord.exe".to_owned(),
                title: "Chat".to_owned(),
                workspace: None,
                presence: PresenceState::Active,
            },
        ];

        let (aligned, distraction) =
            compute_session_purity(GoalId(7), 10_000, 45_000, &spans, &rules);
        assert_eq!(aligned, 30_000);
        assert_eq!(distraction, 5_000);
    }
}
