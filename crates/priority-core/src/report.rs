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
}
