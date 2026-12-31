use priority_core::goal::{
    AppMode, ControlLevel, Goal, GoalGroup, GoalId, GoalKind, GoalProgress, Schedule,
};
use priority_core::rule::{Attribution, MatchExpr, Rule, RuleId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Today,
    Timeline,
    Goals,
    Insights,
}

pub struct UiState {
    pub active_tab: Tab,
    pub mode: AppMode,
    pub goals: Vec<Goal>,
    pub rules: Vec<Rule>,
    pub progress: Vec<GoalProgress>,
    pub selected_goal: Option<GoalId>,
    pub active_label: String,
    pub active_detail: String,
    pub active_secondary: Option<String>,
    pub unassigned_count: usize,
    pub unassigned_mins: u32,
}

impl UiState {
    pub fn seeded_preview() -> Self {
        let mode = AppMode::Normal;
        let goals = vec![
            Goal {
                id: GoalId(1),
                name: "Coding".to_owned(),
                group: GoalGroup::Build,
                kind: GoalKind::Target,
                target_mins: 120,
                min_streak_mins: Some(30),
                schedule: Schedule::default(),
                control: ControlLevel::Gentle,
                priority: 20,
                archived: false,
            },
            Goal {
                id: GoalId(2),
                name: "Blender".to_owned(),
                group: GoalGroup::Build,
                kind: GoalKind::Target,
                target_mins: 60,
                min_streak_mins: Some(20),
                schedule: Schedule::default(),
                control: ControlLevel::Gentle,
                priority: 15,
                archived: false,
            },
            Goal {
                id: GoalId(3),
                name: "Learning".to_owned(),
                group: GoalGroup::Learn,
                kind: GoalKind::Target,
                target_mins: 45,
                min_streak_mins: Some(15),
                schedule: Schedule::default(),
                control: ControlLevel::Silent,
                priority: 10,
                archived: false,
            },
            Goal {
                id: GoalId(4),
                name: "Gaming".to_owned(),
                group: GoalGroup::Limit,
                kind: GoalKind::Cap,
                target_mins: 90,
                min_streak_mins: None,
                schedule: Schedule::default(),
                control: ControlLevel::Confirm,
                priority: 10,
                archived: false,
            },
            Goal {
                id: GoalId(5),
                name: "YouTube (fun)".to_owned(),
                group: GoalGroup::Limit,
                kind: GoalKind::Cap,
                target_mins: 30,
                min_streak_mins: None,
                schedule: Schedule::default(),
                control: ControlLevel::Gentle,
                priority: 5,
                archived: false,
            },
        ];

        let rules = vec![
            Rule {
                id: RuleId(1),
                goal_id: GoalId(1),
                matcher: MatchExpr::ExeEquals {
                    value: "code.exe".to_owned(),
                },
                attribution: Attribution::Exclusive,
                priority: 10,
            },
            Rule {
                id: RuleId(2),
                goal_id: GoalId(2),
                matcher: MatchExpr::ExeEquals {
                    value: "blender.exe".to_owned(),
                },
                attribution: Attribution::Exclusive,
                priority: 10,
            },
            Rule {
                id: RuleId(3),
                goal_id: GoalId(3),
                matcher: MatchExpr::TitleContains {
                    value: "tutorial".to_owned(),
                },
                attribution: Attribution::CoCount,
                priority: 10,
            },
        ];

        let tracked = [
            (126 * 60_000, 12, false),
            (42 * 60_000, 5, true),
            (24 * 60_000, 4, true),
            (55 * 60_000, 0, false),
            (34 * 60_000, 0, false),
        ];

        let progress = goals
            .iter()
            .zip(tracked)
            .map(|(goal, (ms, streak, active))| {
                GoalProgress::evaluate(goal, ms, streak, active, mode)
            })
            .collect();

        Self {
            active_tab: Tab::Today,
            mode,
            goals,
            rules,
            progress,
            selected_goal: Some(GoalId(2)),
            active_label: "Blender".to_owned(),
            active_detail: "doughnut.blend".to_owned(),
            active_secondary: Some("Audio: Blender Guru Ep 4 (co-counted: Learning)".to_owned()),
            unassigned_count: 2,
            unassigned_mins: 14,
        }
    }

    pub fn set_mode(&mut self, mode: AppMode) {
        self.mode = mode;
        for progress in &mut self.progress {
            if let Some(goal) = self.goals.iter().find(|g| g.id == progress.goal_id) {
                let active = goal.name == self.active_label;
                *progress = GoalProgress::evaluate(
                    goal,
                    progress.tracked_ms,
                    progress.streak_days,
                    active,
                    mode,
                );
            }
        }
    }
}
