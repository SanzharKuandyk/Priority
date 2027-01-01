use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::activity::{ActivityLayer, ActivitySpan, PresenceState};
use crate::goal::GoalId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RuleId(pub i64);

/// Controls whether matching minutes are claimed exclusively or shared across goals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attribution {
    Exclusive,
    CoCount,
}

/// Simple, composable matchers. Matching is case-insensitive ASCII/Unicode lowercase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MatchExpr {
    ExeEquals { value: String },
    TitleContains { value: String },
    WorkspaceEquals { value: String },
    AudioExeEquals { value: String },
}

impl MatchExpr {
    pub fn matches(&self, span: &ActivitySpan) -> bool {
        match self {
            Self::ExeEquals { value } => {
                span.layer != ActivityLayer::Audio && span.exe.eq_ignore_ascii_case(value)
            }
            Self::TitleContains { value } => {
                span.title.to_lowercase().contains(&value.to_lowercase())
            }
            Self::WorkspaceEquals { value } => span
                .workspace
                .as_deref()
                .is_some_and(|ws| ws.eq_ignore_ascii_case(value)),
            Self::AudioExeEquals { value } => {
                span.layer == ActivityLayer::Audio && span.exe.eq_ignore_ascii_case(value)
            }
        }
    }

    /// Higher specificity beats broader rules when priorities tie.
    pub fn specificity(&self) -> u8 {
        match self {
            Self::TitleContains { .. } => 3,
            Self::WorkspaceEquals { .. } => 2,
            Self::AudioExeEquals { .. } => 2,
            Self::ExeEquals { .. } => 1,
        }
    }
}

/// Maps an observed activity span to a goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: RuleId,
    pub goal_id: GoalId,
    pub matcher: MatchExpr,
    pub attribution: Attribution,
    pub priority: i32,
}

/// Resolves which goal(s) receive credit for a single span.
///
/// Order: pinned goal override > highest-priority exclusive match > optional co-counted rules.
pub fn resolve_goals(span: &ActivitySpan, rules: &[Rule], pinned: Option<GoalId>) -> Vec<GoalId> {
    if let Some(pinned_id) = pinned {
        return vec![pinned_id];
    }

    let mut best_exclusive: Option<(i32, u8, GoalId)> = None;
    let mut co_counted = Vec::new();

    for rule in rules {
        if !rule.matcher.matches(span) {
            continue;
        }

        match rule.attribution {
            Attribution::CoCount => {
                if !co_counted.contains(&rule.goal_id) {
                    co_counted.push(rule.goal_id);
                }
            }
            Attribution::Exclusive => {
                let candidate = (rule.priority, rule.matcher.specificity(), rule.goal_id);
                let replaces =
                    best_exclusive.is_none_or(|best| (candidate.0, candidate.1) > (best.0, best.1));
                if replaces {
                    best_exclusive = Some(candidate);
                }
            }
        }
    }

    let mut result = Vec::with_capacity(co_counted.len() + usize::from(best_exclusive.is_some()));
    if let Some((_, _, goal_id)) = best_exclusive {
        result.push(goal_id);
    }

    for goal_id in co_counted {
        if !result.contains(&goal_id) {
            result.push(goal_id);
        }
    }

    result
}

/// Computes total historical milliseconds matched by a candidate rule for live UI previews.
pub fn preview_match_ms(rule: &Rule, spans: &[ActivitySpan]) -> i64 {
    spans
        .iter()
        .filter(|span| rule.matcher.matches(span))
        .map(ActivitySpan::duration_ms)
        .sum()
}

/// Aggregates active/media duration per resolved goal across a slice of spans.
pub fn goal_durations_ms(
    spans: &[ActivitySpan],
    rules: &[Rule],
    pinned: Option<GoalId>,
) -> BTreeMap<GoalId, i64> {
    let mut totals = BTreeMap::new();
    for span in spans {
        if span.presence == PresenceState::Idle || span.layer == ActivityLayer::State {
            continue;
        }

        let duration = span.duration_ms();
        if duration <= 0 {
            continue;
        }

        for goal_id in resolve_goals(span, rules, pinned) {
            *totals.entry(goal_id).or_insert(0) += duration;
        }
    }

    totals
}

/// Grouped untagged activity surfaced in the Review Inbox so users can turn it into a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnassignedBucket {
    pub exe: String,
    pub sample_title: String,
    pub total_ms: i64,
    pub span_count: usize,
}

/// Returns non-idle primary spans that matched no rules, grouped by executable (largest first).
pub fn unassigned_buckets(spans: &[ActivitySpan], rules: &[Rule]) -> Vec<UnassignedBucket> {
    let mut grouped: BTreeMap<String, UnassignedBucket> = BTreeMap::new();
    for span in spans {
        if span.layer != ActivityLayer::Primary || span.presence == PresenceState::Idle {
            continue;
        }

        let duration = span.duration_ms();
        if duration <= 0 || !resolve_goals(span, rules, None).is_empty() {
            continue;
        }

        let key = span.exe.to_ascii_lowercase();
        let entry = grouped.entry(key).or_insert_with(|| UnassignedBucket {
            exe: span.exe.clone(),
            sample_title: span.title.clone(),
            total_ms: 0,
            span_count: 0,
        });
        entry.total_ms += duration;
        entry.span_count += 1;
        if !span.title.is_empty() {
            entry.sample_title = span.title.clone();
        }
    }

    let mut buckets: Vec<UnassignedBucket> = grouped.into_values().collect();
    buckets.sort_by_key(|bucket| Reverse(bucket.total_ms));
    buckets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::PresenceState;

    fn span(layer: ActivityLayer, exe: &str, title: &str, duration_ms: i64) -> ActivitySpan {
        ActivitySpan {
            start_ms: 0,
            end_ms: duration_ms,
            layer,
            exe: exe.to_owned(),
            title: title.to_owned(),
            workspace: Some("3: blender".to_owned()),
            presence: PresenceState::Active,
        }
    }

    #[test]
    fn specific_rule_beats_broad_app_rule_and_keeps_cocount() {
        let rules = vec![
            Rule {
                id: RuleId(1),
                goal_id: GoalId(10),
                matcher: MatchExpr::ExeEquals {
                    value: "chrome.exe".to_owned(),
                },
                attribution: Attribution::Exclusive,
                priority: 0,
            },
            Rule {
                id: RuleId(2),
                goal_id: GoalId(20),
                matcher: MatchExpr::TitleContains {
                    value: "blender tutorial".to_owned(),
                },
                attribution: Attribution::Exclusive,
                priority: 0,
            },
            Rule {
                id: RuleId(3),
                goal_id: GoalId(30),
                matcher: MatchExpr::WorkspaceEquals {
                    value: "3: blender".to_owned(),
                },
                attribution: Attribution::CoCount,
                priority: 0,
            },
        ];

        let active = span(
            ActivityLayer::Primary,
            "chrome.exe",
            "Blender Tutorial Ep 4 - YouTube",
            60_000,
        );
        assert_eq!(
            resolve_goals(&active, &rules, None),
            vec![GoalId(20), GoalId(30)]
        );
        assert_eq!(
            resolve_goals(&active, &rules, Some(GoalId(99))),
            vec![GoalId(99)]
        );
    }

    #[test]
    fn groups_unassigned_primary_spans_and_skips_idle() {
        let rules = vec![Rule {
            id: RuleId(1),
            goal_id: GoalId(1),
            matcher: MatchExpr::ExeEquals {
                value: "blender.exe".to_owned(),
            },
            attribution: Attribution::Exclusive,
            priority: 1,
        }];

        let mut idle = span(ActivityLayer::State, "idle", "AFK", 120_000);
        idle.presence = PresenceState::Idle;

        let spans = vec![
            span(ActivityLayer::Primary, "blender.exe", "a.blend", 60_000),
            span(ActivityLayer::Primary, "discord.exe", "Chat", 30_000),
            span(ActivityLayer::Primary, "Discord.exe", "Voice", 45_000),
            idle,
        ];

        let totals = goal_durations_ms(&spans, &rules, None);
        assert_eq!(totals.get(&GoalId(1)), Some(&60_000));

        let unassigned = unassigned_buckets(&spans, &rules);
        assert_eq!(unassigned.len(), 1);
        assert_eq!(unassigned[0].total_ms, 75_000);
        assert_eq!(unassigned[0].span_count, 2);
        assert_eq!(unassigned[0].sample_title, "Voice");
    }
}
