use std::path::PathBuf;

use priority_core::activity::{ActivitySpan, LiveSnapshot};
use priority_core::goal::{
    AppMode, ControlLevel, Goal, GoalGroup, GoalId, GoalKind, GoalProgress, Schedule,
};
use priority_core::report::DailyRollup;
use priority_core::rule::{Attribution, MatchExpr, Rule, RuleId, UnassignedBucket};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Today,
    Timeline,
    Goals,
    Insights,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatcherKind {
    ExeEquals,
    TitleContains,
    WorkspaceEquals,
    AudioExeEquals,
}

impl MatcherKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ExeEquals => "exe equals",
            Self::TitleContains => "title contains",
            Self::WorkspaceEquals => "workspace equals",
            Self::AudioExeEquals => "audio exe equals",
        }
    }

    pub fn build(self, value: String) -> MatchExpr {
        match self {
            Self::ExeEquals => MatchExpr::ExeEquals { value },
            Self::TitleContains => MatchExpr::TitleContains { value },
            Self::WorkspaceEquals => MatchExpr::WorkspaceEquals { value },
            Self::AudioExeEquals => MatchExpr::AudioExeEquals { value },
        }
    }
}

/// Editable draft backing the Goals detail studio.
#[derive(Debug, Clone)]
pub struct GoalDraft {
    pub id: Option<GoalId>,
    pub name: String,
    pub group: GoalGroup,
    pub kind: GoalKind,
    pub target_mins: u32,
    pub min_streak_mins: u32,
    pub use_streak_floor: bool,
    pub active_days_mask: u8,
    pub control: ControlLevel,
    pub priority: i32,
}

impl GoalDraft {
    pub fn from_goal(goal: &Goal) -> Self {
        Self {
            id: Some(goal.id),
            name: goal.name.clone(),
            group: goal.group,
            kind: goal.kind,
            target_mins: goal.target_mins,
            min_streak_mins: goal.min_streak_mins.unwrap_or(15),
            use_streak_floor: goal.min_streak_mins.is_some(),
            active_days_mask: goal.schedule.active_days_mask,
            control: goal.control,
            priority: goal.priority,
        }
    }

    pub fn blank() -> Self {
        Self {
            id: None,
            name: String::new(),
            group: GoalGroup::Build,
            kind: GoalKind::Target,
            target_mins: 60,
            min_streak_mins: 20,
            use_streak_floor: true,
            active_days_mask: 0b0111_1111,
            control: ControlLevel::Gentle,
            priority: 10,
        }
    }

    pub fn to_goal(&self) -> Goal {
        Goal {
            id: self.id.unwrap_or(GoalId(0)),
            name: self.name.trim().to_owned(),
            group: self.group,
            kind: self.kind,
            target_mins: self.target_mins.max(1),
            min_streak_mins: self.use_streak_floor.then_some(self.min_streak_mins.max(1)),
            schedule: Schedule {
                active_days_mask: self.active_days_mask,
                window_start_hour: None,
                window_end_hour: None,
            },
            control: self.control,
            priority: self.priority,
            archived: false,
        }
    }
}

/// Commands emitted by views so drawing stays free of SQLite and filesystem I/O.
pub enum UiAction {
    RefreshNow,
    SetMode(AppMode),
    SeedStarterGoals,
    SaveGoal(GoalDraft),
    DeleteGoal(GoalId),
    AddRule {
        goal_id: GoalId,
        matcher: MatchExpr,
        attribution: Attribution,
        priority: i32,
    },
    DeleteRule(RuleId),
    AssignExeToGoal {
        exe: String,
        goal_id: GoalId,
    },
    ExportCsv,
    ExportMarkdown,
}

pub struct UiState {
    pub active_tab: Tab,
    pub mode: AppMode,
    pub db_path: PathBuf,
    pub live: Option<LiveSnapshot>,
    pub goals: Vec<Goal>,
    pub rules: Vec<Rule>,
    pub progress: Vec<GoalProgress>,
    pub today_spans: Vec<ActivitySpan>,
    pub recent_spans: Vec<ActivitySpan>,
    pub today_rollups: Vec<DailyRollup>,
    pub unassigned: Vec<UnassignedBucket>,
    pub selected_goal: Option<GoalId>,
    pub goal_draft: GoalDraft,
    pub new_rule_kind: MatcherKind,
    pub new_rule_value: String,
    pub new_rule_attribution: Attribution,
    pub status_message: Option<String>,
    pub pending_actions: Vec<UiAction>,
}

impl UiState {
    pub fn empty(db_path: PathBuf) -> Self {
        Self {
            active_tab: Tab::Today,
            mode: AppMode::Normal,
            db_path,
            live: None,
            goals: Vec::new(),
            rules: Vec::new(),
            progress: Vec::new(),
            today_spans: Vec::new(),
            recent_spans: Vec::new(),
            today_rollups: Vec::new(),
            unassigned: Vec::new(),
            selected_goal: None,
            goal_draft: GoalDraft::blank(),
            new_rule_kind: MatcherKind::ExeEquals,
            new_rule_value: String::new(),
            new_rule_attribution: Attribution::Exclusive,
            status_message: None,
            pending_actions: Vec::new(),
        }
    }

    pub fn select_goal(&mut self, id: GoalId) {
        if let Some(goal) = self.goals.iter().find(|g| g.id == id) {
            self.selected_goal = Some(id);
            self.goal_draft = GoalDraft::from_goal(goal);
            self.new_rule_value.clear();
        }
    }

    pub fn start_new_goal(&mut self) {
        self.selected_goal = None;
        self.goal_draft = GoalDraft::blank();
        self.new_rule_value.clear();
    }

    pub fn active_goal_ids(&self) -> Vec<GoalId> {
        let Some(live) = self.live.as_ref() else {
            return Vec::new();
        };
        let Some(exe) = live.active_exe.as_ref() else {
            return Vec::new();
        };

        let synthetic = ActivitySpan {
            start_ms: live.timestamp_ms,
            end_ms: live.timestamp_ms,
            layer: priority_core::activity::ActivityLayer::Primary,
            exe: exe.clone(),
            title: live.active_title.clone().unwrap_or_default(),
            workspace: live.workspace.clone(),
            presence: live.presence,
        };
        priority_core::rule::resolve_goals(&synthetic, &self.rules, None)
    }
}
