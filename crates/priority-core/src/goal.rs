use serde::{Deserialize, Serialize};

/// Stable identifier independent of displayed goal names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GoalId(pub i64);

/// Color and semantic bucket for organizing goals without deep nesting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalGroup {
    Build,
    Learn,
    Limit,
    Project,
    Rest,
}

/// Type of commitment tracked by a goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    /// Minimum time to reach per period (e.g., Blender >= 60m/day).
    Target,
    /// Maximum time allowed per period (e.g., Gaming <= 90m/day).
    Cap,
    /// Flexible weekly quota paced across active days.
    WeeklyQuota,
    /// Finite project pool that counts down until completed/archived.
    Budget,
}

/// Enforcement level chosen per goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlLevel {
    Silent,
    Gentle,
    Confirm,
    Strict,
}

/// Global operating mode that temporarily overrides schedules and nudges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppMode {
    Normal,
    Focus,
    Chill,
    Paused,
}

/// Active days mask using Monday = bit 0 through Sunday = bit 6.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    pub active_days_mask: u8,
    pub window_start_hour: Option<u8>,
    pub window_end_hour: Option<u8>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            active_days_mask: 0b0111_1111,
            window_start_hour: None,
            window_end_hour: None,
        }
    }
}

impl Schedule {
    pub fn is_active_on_weekday(&self, weekday_mon_zero: u8) -> bool {
        if weekday_mon_zero >= 7 {
            return false;
        }

        (self.active_days_mask & (1 << weekday_mon_zero)) != 0
    }
}

/// Full definition of a user commitment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub id: GoalId,
    pub name: String,
    pub group: GoalGroup,
    pub kind: GoalKind,
    /// Primary target, cap, or project budget in minutes.
    pub target_mins: u32,
    /// Optional lower threshold that keeps a streak alive on busy days.
    pub min_streak_mins: Option<u32>,
    pub schedule: Schedule,
    pub control: ControlLevel,
    /// Higher values win when rules overlap and `Attribution::Exclusive` applies.
    pub priority: i32,
    pub archived: bool,
}

/// Derived runtime state displayed in the UI and tray/Zebar readouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalRuntimeState {
    Scheduled,
    Active,
    Met,
    NearCap,
    OverCap,
    Snoozed,
    Frozen,
}

/// Snapshot of a goal's progress for a single logical period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalProgress {
    pub goal_id: GoalId,
    pub tracked_ms: i64,
    pub target_ms: i64,
    pub streak_days: u32,
    pub state: GoalRuntimeState,
}

impl GoalProgress {
    pub fn evaluate(
        goal: &Goal,
        tracked_ms: i64,
        streak_days: u32,
        is_active_now: bool,
        mode: AppMode,
    ) -> Self {
        let target_ms = i64::from(goal.target_mins) * 60_000;
        let state = classify_state(goal.kind, tracked_ms, target_ms, is_active_now, mode);

        Self {
            goal_id: goal.id,
            tracked_ms,
            target_ms,
            streak_days,
            state,
        }
    }

    pub fn ratio(&self) -> f32 {
        if self.target_ms <= 0 {
            return 0.0;
        }

        (self.tracked_ms as f64 / self.target_ms as f64).clamp(0.0, 1.0) as f32
    }

    pub fn remaining_ms(&self) -> i64 {
        (self.target_ms - self.tracked_ms).max(0)
    }

    pub fn overage_ms(&self) -> i64 {
        (self.tracked_ms - self.target_ms).max(0)
    }
}

fn classify_state(
    kind: GoalKind,
    tracked_ms: i64,
    target_ms: i64,
    is_active_now: bool,
    mode: AppMode,
) -> GoalRuntimeState {
    if mode == AppMode::Chill || mode == AppMode::Paused {
        return GoalRuntimeState::Frozen;
    }

    match kind {
        GoalKind::Cap => {
            if target_ms > 0 && tracked_ms >= target_ms {
                GoalRuntimeState::OverCap
            } else if target_ms > 0 && tracked_ms * 5 >= target_ms * 4 {
                GoalRuntimeState::NearCap
            } else if is_active_now {
                GoalRuntimeState::Active
            } else {
                GoalRuntimeState::Scheduled
            }
        }
        GoalKind::Target | GoalKind::WeeklyQuota | GoalKind::Budget => {
            if target_ms > 0 && tracked_ms >= target_ms {
                GoalRuntimeState::Met
            } else if is_active_now {
                GoalRuntimeState::Active
            } else {
                GoalRuntimeState::Scheduled
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_goal(kind: GoalKind, target_mins: u32) -> Goal {
        Goal {
            id: GoalId(1),
            name: "Sample".to_owned(),
            group: GoalGroup::Build,
            kind,
            target_mins,
            min_streak_mins: Some(20),
            schedule: Schedule::default(),
            control: ControlLevel::Gentle,
            priority: 10,
            archived: false,
        }
    }

    #[test]
    fn cap_transitions_through_near_and_over() {
        let cap = sample_goal(GoalKind::Cap, 100);

        let near = GoalProgress::evaluate(&cap, 80 * 60_000, 0, true, AppMode::Normal);
        assert_eq!(near.state, GoalRuntimeState::NearCap);

        let over = GoalProgress::evaluate(&cap, 105 * 60_000, 0, true, AppMode::Normal);
        assert_eq!(over.state, GoalRuntimeState::OverCap);
        assert_eq!(over.overage_ms(), 5 * 60_000);
    }

    #[test]
    fn chill_mode_freezes_goals() {
        let target = sample_goal(GoalKind::Target, 60);
        let progress = GoalProgress::evaluate(&target, 10 * 60_000, 4, false, AppMode::Chill);

        assert_eq!(progress.state, GoalRuntimeState::Frozen);
    }
}
