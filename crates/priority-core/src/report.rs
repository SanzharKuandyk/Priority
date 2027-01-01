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
}
