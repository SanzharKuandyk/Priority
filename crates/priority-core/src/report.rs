use serde::{Deserialize, Serialize};

use crate::goal::GoalId;

/// Pre-aggregated daily total for fast multi-month and yearly reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyRollup {
    pub day_index: i64,
    pub goal_id: Option<GoalId>,
    pub exe: String,
    pub total_ms: i64,
    pub active_ms: i64,
    pub passive_media_ms: i64,
}

/// High-level metrics for a daily/weekly/custom report view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeriodSummary {
    pub label: String,
    pub total_tracked_ms: i64,
    pub focus_sessions: u32,
    pub avg_purity_pct: f32,
    pub deep_blocks_45m: u32,
    pub goals_met: u32,
    pub goals_scheduled: u32,
}

pub fn format_duration(duration_ms: i64) -> String {
    let total_mins = (duration_ms.max(0) / 60_000) as u64;
    let hours = total_mins / 60;
    let mins = total_mins % 60;

    if hours > 0 {
        format!("{hours}h {mins:02}m")
    } else {
        format!("{mins}m")
    }
}

pub fn format_timer(duration_ms: i64) -> String {
    let total_secs = (duration_ms.max(0) / 1_000) as u64;
    let hours = total_secs / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;

    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

/// Computes a 7×24 density grid (`[weekday_mon_zero][local_hour]`) in milliseconds from spans.
pub fn peak_hours_grid(
    spans: &[crate::activity::ActivitySpan],
    tz_offset_secs: i64,
) -> [[i64; 24]; 7] {
    use crate::activity::{ActivityLayer, PresenceState};

    let mut grid = [[0i64; 24]; 7];
    for span in spans {
        if span.layer != ActivityLayer::Primary || span.presence == PresenceState::Idle {
            continue;
        }
        let duration = span.duration_ms();
        if duration <= 0 {
            continue;
        }

        let local_secs = span.start_ms.div_euclid(1_000) + tz_offset_secs;
        let days_since_epoch = local_secs.div_euclid(86_400);
        // 1970-01-01 was Thursday (index 3 when Monday = 0).
        let weekday = (days_since_epoch + 3).rem_euclid(7) as usize;
        let hour = local_secs.rem_euclid(86_400).div_euclid(3_600) as usize;
        grid[weekday][hour] += duration;
    }

    grid
}

/// Computes consecutive streak days ending on `today_day` (or `today_day - 1` if today isn't met yet).
pub fn compute_streak_days(
    daily_totals: &std::collections::BTreeMap<i64, i64>,
    today_day: i64,
    threshold_ms: i64,
) -> u32 {
    if threshold_ms <= 0 {
        return 0;
    }

    let mut day = if daily_totals.get(&today_day).copied().unwrap_or(0) >= threshold_ms {
        today_day
    } else {
        today_day - 1
    };

    let mut streak = 0u32;
    while daily_totals.get(&day).copied().unwrap_or(0) >= threshold_ms {
        streak += 1;
        day -= 1;
    }
    streak
}

/// Per-day stacked breakdown used by multi-day trend bar charts in Insights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyBreakdown {
    pub day_index: i64,
    pub target_ms: i64,
    pub cap_ms: i64,
    pub unassigned_ms: i64,
}

impl DailyBreakdown {
    pub fn total_ms(&self) -> i64 {
        self.target_ms + self.cap_ms + self.unassigned_ms
    }
}

/// Computes `(active_ms, passive_media_ms)` per hour slot (`0..24` relative to `day_start_ms`).
pub fn hourly_activity_buckets(
    spans: &[crate::activity::ActivitySpan],
    day_start_ms: i64,
) -> [(i64, i64); 24] {
    use crate::activity::{ActivityLayer, PresenceState};

    const MS_PER_HOUR: i64 = 3_600_000;
    let mut buckets = [(0i64, 0i64); 24];

    for span in spans {
        if span.layer != ActivityLayer::Primary || span.presence == PresenceState::Idle {
            continue;
        }
        for (hour, slot) in buckets.iter_mut().enumerate() {
            let h_start = day_start_ms + (hour as i64) * MS_PER_HOUR;
            let h_end = h_start + MS_PER_HOUR;
            let overlap = span.end_ms.min(h_end) - span.start_ms.max(h_start);
            if overlap <= 0 {
                continue;
            }
            match span.presence {
                PresenceState::Active => slot.0 += overlap,
                PresenceState::PassiveMedia => slot.1 += overlap,
                PresenceState::Idle => {}
            }
        }
    }

    buckets
}

/// Computes stacked daily totals (`target_ms`, `cap_ms`, `unassigned_ms`) across `[start_day, start_day + days)`.
pub fn daily_category_series(
    spans: &[crate::activity::ActivitySpan],
    goals: &[crate::goal::Goal],
    rules: &[crate::rule::Rule],
    start_day: i64,
    days: i64,
    tz_offset_secs: i64,
    rollover_hour: u8,
) -> Vec<DailyBreakdown> {
    use crate::activity::{ActivityLayer, PresenceState};
    use crate::config::logical_day_index;
    use crate::goal::GoalKind;
    use crate::rule::resolve_goals;

    let count = days.max(1) as usize;
    let mut series: Vec<DailyBreakdown> = (0..count)
        .map(|offset| DailyBreakdown {
            day_index: start_day + offset as i64,
            target_ms: 0,
            cap_ms: 0,
            unassigned_ms: 0,
        })
        .collect();

    for span in spans {
        if span.layer != ActivityLayer::Primary || span.presence == PresenceState::Idle {
            continue;
        }
        let dur = span.duration_ms();
        if dur <= 0 {
            continue;
        }
        let day = logical_day_index(span.start_ms, tz_offset_secs, rollover_hour);
        if day < start_day || day >= start_day + days {
            continue;
        }
        let entry = &mut series[(day - start_day) as usize];
        let resolved = resolve_goals(span, rules, None);
        if let Some(first_id) = resolved.first()
            && let Some(goal) = goals.iter().find(|g| g.id == *first_id)
        {
            if goal.kind == GoalKind::Cap {
                entry.cap_ms += dur;
            } else {
                entry.target_ms += dur;
            }
        } else {
            entry.unassigned_ms += dur;
        }
    }

    series
}

pub fn export_markdown(summary: &PeriodSummary) -> String {
    format!(
        "# Priority Report — {}\n\n- Tracked: {}\n- Focus sessions: {}\n- Avg purity: {:.0}%\n- Deep blocks (45m+): {}\n- Goals met: {}/{}\n",
        summary.label,
        format_duration(summary.total_tracked_ms),
        summary.focus_sessions,
        summary.avg_purity_pct,
        summary.deep_blocks_45m,
        summary.goals_met,
        summary.goals_scheduled,
    )
}

pub fn export_rollups_csv(rollups: &[DailyRollup]) -> String {
    let mut out = String::from("day_index,goal_id,exe,total_ms,active_ms,passive_media_ms\n");
    for row in rollups {
        let goal_cell = row.goal_id.map(|id| id.0.to_string()).unwrap_or_default();
        out.push_str(&format!(
            "{},{},\"{}\",{},{},{}\n",
            row.day_index,
            goal_cell,
            row.exe.replace('"', "\"\""),
            row.total_ms,
            row.active_ms,
            row.passive_media_ms,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_compact_durations() {
        assert_eq!(format_duration(0), "0m");
        assert_eq!(format_duration(42 * 60_000), "42m");
        assert_eq!(format_duration(126 * 60_000), "2h 06m");
    }

    #[test]
    fn formats_timer_and_computes_streaks() {
        use std::collections::BTreeMap;

        assert_eq!(format_timer(65_000), "01:05");
        assert_eq!(format_timer(3_665_000), "1:01:05");

        let mut days = BTreeMap::new();
        days.insert(10, 30 * 60_000);
        days.insert(11, 25 * 60_000);
        days.insert(12, 20 * 60_000);
        assert_eq!(compute_streak_days(&days, 12, 20 * 60_000), 3);
        // Today not met yet keeps yesterday's streak alive.
        assert_eq!(compute_streak_days(&days, 13, 20 * 60_000), 3);
        assert_eq!(compute_streak_days(&days, 14, 20 * 60_000), 0);
    }

    #[test]
    fn splits_span_across_hourly_buckets() {
        use crate::activity::{ActivityLayer, ActivitySpan, PresenceState};

        let day_start = 0;
        let span = ActivitySpan {
            start_ms: 90 * 60_000,
            end_ms: 150 * 60_000,
            layer: ActivityLayer::Primary,
            exe: "blender.exe".to_owned(),
            title: "scene.blend".to_owned(),
            workspace: None,
            presence: PresenceState::Active,
        };
        let buckets = hourly_activity_buckets(&[span], day_start);
        assert_eq!(buckets[1], (30 * 60_000, 0));
        assert_eq!(buckets[2], (30 * 60_000, 0));
    }
}
