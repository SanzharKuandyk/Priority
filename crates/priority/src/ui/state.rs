use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use priority_core::activity::{ActivityLayer, ActivitySpan, LiveSnapshot, display_app_name};
use priority_core::focus::{FocusMode, FocusSession};
use priority_core::goal::{
    AppMode, ControlLevel, Goal, GoalGroup, GoalId, GoalKind, GoalProgress, Schedule,
};
use priority_core::report::DailyRollup;
use priority_core::rule::{Attribution, MatchExpr, Rule, RuleId, UnassignedBucket};

use super::updater::ReleaseUpdate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Today,
    Timeline,
    Goals,
    Insights,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckState {
    Idle,
    Checking,
    UpToDate,
    Available,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineRange {
    Fit,
    Day24h,
    Zoom2x,
    Zoom4x,
}

impl TimelineRange {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fit => "Fit",
            Self::Day24h => "24h",
            Self::Zoom2x => "2x",
            Self::Zoom4x => "4x",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportRange {
    Today,
    Week,
    Month,
}

impl ReportRange {
    pub fn days(self) -> i64 {
        match self {
            Self::Today => 1,
            Self::Week => 7,
            Self::Month => 30,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "7 Days",
            Self::Month => "30 Days",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPreset {
    Stopwatch,
    Countdown25,
    Countdown45,
    Pomodoro25,
    Flowtime,
}

impl FocusPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stopwatch => "Open",
            Self::Countdown25 => "25m",
            Self::Countdown45 => "45m",
            Self::Pomodoro25 => "Pomo",
            Self::Flowtime => "Flow",
        }
    }

    pub fn to_mode(self) -> FocusMode {
        match self {
            Self::Stopwatch => FocusMode::Stopwatch,
            Self::Countdown25 => FocusMode::Countdown { target_mins: 25 },
            Self::Countdown45 => FocusMode::Countdown { target_mins: 45 },
            Self::Pomodoro25 => FocusMode::Pomodoro {
                work_mins: 25,
                break_mins: 5,
            },
            Self::Flowtime => FocusMode::Flowtime,
        }
    }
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
    StartDaemon,
    StopDaemon,
    ToggleStartup,
    SetMode(AppMode),
    SetReportRange(ReportRange),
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
    LogManualMins {
        goal_id: GoalId,
        mins: u32,
    },
    StartFocus {
        goal_id: GoalId,
        mode: FocusMode,
    },
    CompleteFocus,
    CancelFocus,
    ExportCsv,
    ExportMarkdown,
    IgnoreExe(String),
    RestoreIgnoredExe(String),
    SetAppAlias {
        exe: String,
        alias: String,
    },
    DeleteAppAlias(String),
    SetHideWindowTitles(bool),
    CheckForUpdates,
    InstallUpdate,
    OpenReleasesPage,
    OpenDataFolder,
    DismissStatus,
}

pub struct UiState {
    pub active_tab: Tab,
    pub mode: AppMode,
    pub report_range: ReportRange,
    pub now_ms: i64,
    pub day_start_ms: i64,
    pub rollover_hour: u8,
    pub tz_offset_secs: i64,
    pub db_path: PathBuf,
    pub daemon_running: bool,
    pub startup_enabled: bool,
    pub live: Option<LiveSnapshot>,
    pub goals: Vec<Goal>,
    pub rules: Vec<Rule>,
    pub progress: Vec<GoalProgress>,
    pub goal_streaks: BTreeMap<GoalId, u32>,
    pub today_spans: Vec<ActivitySpan>,
    pub recent_spans: Vec<ActivitySpan>,
    pub range_spans: Vec<ActivitySpan>,
    pub range_rollups: Vec<DailyRollup>,
    pub app_paths: BTreeMap<String, String>,
    pub ignored_apps: BTreeSet<String>,
    pub app_aliases: BTreeMap<String, String>,
    pub hide_window_titles: bool,
    pub new_ignore_exe: String,
    pub new_alias_exe: String,
    pub new_alias_label: String,
    pub unassigned: Vec<UnassignedBucket>,
    pub running_focus: Option<FocusSession>,
    pub focus_goal_id: Option<GoalId>,
    pub focus_preset: FocusPreset,
    pub focus_note: String,
    pub expanded_goal: Option<GoalId>,
    pub recent_sessions: Vec<FocusSession>,
    pub timeline_range: TimelineRange,
    pub timeline_filter: Option<ActivityLayer>,
    pub timeline_selected: Option<usize>,
    pub palette_open: bool,
    pub palette_query: String,
    pub selected_goal: Option<GoalId>,
    pub goal_draft: GoalDraft,
    pub new_rule_kind: MatcherKind,
    pub new_rule_value: String,
    pub new_rule_attribution: Attribution,
    pub available_update: Option<ReleaseUpdate>,
    pub update_check_state: UpdateCheckState,
    pub update_installing: bool,
    pub status_message: Option<String>,
    pub pending_actions: Vec<UiAction>,
}

impl UiState {
    pub fn empty(db_path: PathBuf, rollover_hour: u8, tz_offset_secs: i64) -> Self {
        Self {
            active_tab: Tab::Today,
            mode: AppMode::Normal,
            report_range: ReportRange::Week,
            now_ms: 0,
            day_start_ms: 0,
            rollover_hour,
            tz_offset_secs,
            db_path,
            daemon_running: false,
            startup_enabled: false,
            live: None,
            goals: Vec::new(),
            rules: Vec::new(),
            progress: Vec::new(),
            goal_streaks: BTreeMap::new(),
            today_spans: Vec::new(),
            recent_spans: Vec::new(),
            range_spans: Vec::new(),
            range_rollups: Vec::new(),
            app_paths: BTreeMap::new(),
            ignored_apps: BTreeSet::new(),
            app_aliases: BTreeMap::new(),
            hide_window_titles: false,
            new_ignore_exe: String::new(),
            new_alias_exe: String::new(),
            new_alias_label: String::new(),
            unassigned: Vec::new(),
            running_focus: None,
            focus_goal_id: None,
            focus_preset: FocusPreset::Countdown45,
            focus_note: String::new(),
            expanded_goal: None,
            recent_sessions: Vec::new(),
            timeline_range: TimelineRange::Fit,
            timeline_filter: None,
            timeline_selected: None,
            palette_open: false,
            palette_query: String::new(),
            selected_goal: None,
            goal_draft: GoalDraft::blank(),
            new_rule_kind: MatcherKind::ExeEquals,
            new_rule_value: String::new(),
            new_rule_attribution: Attribution::Exclusive,
            available_update: None,
            update_check_state: UpdateCheckState::Idle,
            update_installing: false,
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
            layer: ActivityLayer::Primary,
            exe: exe.clone(),
            title: live.active_title.clone().unwrap_or_default(),
            workspace: live.workspace.clone(),
            presence: live.presence,
        };
        priority_core::rule::resolve_goals(&synthetic, &self.rules, None)
    }

    pub fn exe_path_for(&self, exe: &str) -> Option<&str> {
        let key = exe.to_ascii_lowercase();
        if let Some(p) = self.app_paths.get(&key) {
            return Some(p.as_str());
        }
        if let Some(live) = self.live.as_ref()
            && live
                .active_exe
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case(exe))
        {
            return live.active_exe_path.as_deref();
        }
        None
    }

    pub fn goal_name(&self, id: GoalId) -> &str {
        self.goals
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.name.as_str())
            .unwrap_or("Unknown")
    }

    pub fn display_name(&self, exe: &str) -> String {
        display_app_name(exe, &self.app_aliases)
    }

    pub fn visible_title<'a>(&self, title: &'a str) -> Option<&'a str> {
        if self.hide_window_titles || title.is_empty() {
            None
        } else {
            Some(title)
        }
    }
}
