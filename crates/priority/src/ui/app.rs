use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, CornerRadius, Key, Margin, Modifiers, RichText, Stroke, Vec2};
use priority_core::activity::{
    ActivityLayer, ActivitySpan, LiveSnapshot, PresenceState, is_system_noise_exe,
};
use priority_core::config::{
    Settings, default_db_path, default_live_path, logical_day_bounds_ms, logical_day_index,
};
use priority_core::focus::{
    FocusMode, FocusSession, FocusSessionId, FocusStatus, compute_session_purity,
    flowtime_break_mins,
};
use priority_core::goal::{AppMode, GoalKind, GoalProgress, GoalRuntimeState};
use priority_core::report::{
    PeriodSummary, compute_streak_days, export_markdown, export_rollups_csv,
};
use priority_core::rule::{
    Attribution, MatchExpr, Rule, RuleId, goal_durations_ms, resolve_goals, unassigned_buckets,
};
use priority_core::store::Store;

use crate::daemon;
use crate::daemon::platform::local_tz_offset_secs;

use super::components::{ButtonKind, CONTROL_H, action_button, close_icon_button};
use super::icons::AppIconCache;
use super::state::{GoalDraft, Tab, UiAction, UiState, UpdateCheckState};
use super::theme::{Palette, apply_theme, status_dot};
use super::updater::{
    UpdateCheckEvent, UpdateInstallEvent, open_data_folder, open_releases_page,
    spawn_install_update, spawn_release_check,
};
use super::views;

const IDLE_REFRESH_INTERVAL: Duration = Duration::from_secs(2);
const FOCUS_REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const SEVEN_DAYS_MS: i64 = 7 * 86_400_000;
const THIRTY_DAYS_MS: i64 = 30 * 86_400_000;

pub struct PriorityApp {
    settings: Settings,
    store: Option<Store>,
    live_path: PathBuf,
    tz_offset_secs: i64,
    last_refresh: Instant,
    update_check_rx: Option<Receiver<UpdateCheckEvent>>,
    update_check_manual: bool,
    update_install_rx: Option<Receiver<UpdateInstallEvent>>,
    pending_close: bool,
    egui_ctx: egui::Context,
    icons: AppIconCache,
    state: UiState,
}

impl PriorityApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        db_override: Option<PathBuf>,
        initial_tab: Tab,
    ) -> Self {
        apply_theme(&cc.egui_ctx);

        let settings = Settings::default();
        let db_path = db_override
            .or_else(|| settings.db_path.clone())
            .unwrap_or_else(default_db_path);
        let live_path = db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.join("live.json"))
            .unwrap_or_else(default_live_path);
        let tz_offset_secs = local_tz_offset_secs();
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }

        let mut state = UiState::empty(db_path.clone(), settings.day_rollover_hour, tz_offset_secs);
        state.active_tab = initial_tab;
        let store = match Store::open(&db_path) {
            Ok(store) => Some(store),
            Err(err) => {
                state.status_message = Some(format!("Database error: {err}"));
                None
            }
        };

        state.update_check_state = UpdateCheckState::Checking;
        let egui_ctx = cc.egui_ctx.clone();
        let mut app = Self {
            settings,
            store,
            live_path,
            tz_offset_secs,
            last_refresh: Instant::now() - IDLE_REFRESH_INTERVAL,
            update_check_rx: Some(spawn_release_check(egui_ctx.clone())),
            update_check_manual: false,
            update_install_rx: None,
            pending_close: false,
            egui_ctx,
            icons: AppIconCache::new(),
            state,
        };
        app.refresh_snapshot();
        app
    }

    fn poll_update_channels(&mut self) {
        if let Some(rx) = self.update_check_rx.as_ref()
            && let Ok(event) = rx.try_recv()
        {
            match event {
                UpdateCheckEvent::Available(update) => {
                    if self.update_check_manual {
                        self.state.status_message = Some(format!(
                            "Priority v{} is available on GitHub.",
                            update.version
                        ));
                    }
                    self.state.available_update = Some(update);
                    self.state.update_check_state = UpdateCheckState::Available;
                }
                UpdateCheckEvent::UpToDate => {
                    self.state.available_update = None;
                    self.state.update_check_state = UpdateCheckState::UpToDate;
                    if self.update_check_manual {
                        self.state.status_message = Some("Priority is up to date.".to_owned());
                    }
                }
                UpdateCheckEvent::Failed(err) => {
                    if self.update_check_manual {
                        self.state.update_check_state = UpdateCheckState::Error(err.clone());
                        self.state.status_message = Some(format!("Update check failed: {err}"));
                    } else {
                        self.state.update_check_state = UpdateCheckState::Idle;
                    }
                }
            }
            self.update_check_manual = false;
            self.update_check_rx = None;
        }

        if let Some(rx) = self.update_install_rx.as_ref()
            && let Ok(event) = rx.try_recv()
        {
            self.state.update_installing = false;
            self.update_install_rx = None;
            match event {
                UpdateInstallEvent::LaunchedInstaller => {
                    self.state.status_message = Some("Launching installer...".to_owned());
                    self.pending_close = true;
                }
                UpdateInstallEvent::OpenedReleasePage => {
                    self.state.status_message =
                        Some("Opened GitHub release page in your browser.".to_owned());
                }
                UpdateInstallEvent::Failed(err) => {
                    self.state.status_message = Some(format!("Update failed: {err}"));
                }
            }
        }
    }

    fn refresh_snapshot(&mut self) {
        self.last_refresh = Instant::now();
        self.state.daemon_running = daemon::startup::is_daemon_running();
        self.state.startup_enabled = daemon::startup::is_windows_startup_enabled();
        self.state.live = read_live_snapshot(&self.live_path).filter(|live| {
            self.state.daemon_running || (current_epoch_ms() - live.timestamp_ms).abs() < 60_000
        });

        let Some(store) = self.store.as_ref() else {
            return;
        };

        let now_ms = current_epoch_ms();
        let today = logical_day_index(now_ms, self.tz_offset_secs, self.settings.day_rollover_hour);
        let (day_start_ms, _) =
            logical_day_bounds_ms(today, self.tz_offset_secs, self.settings.day_rollover_hour);
        self.state.now_ms = now_ms;
        self.state.day_start_ms = day_start_ms;

        let goals = match store.list_goals() {
            Ok(goals) => goals,
            Err(err) => {
                self.state.status_message = Some(format!("Failed to load goals: {err}"));
                return;
            }
        };
        let rules = match store.list_rules() {
            Ok(rules) => rules,
            Err(err) => {
                self.state.status_message = Some(format!("Failed to load rules: {err}"));
                return;
            }
        };

        let ignored_apps = store.load_ignored_apps().unwrap_or_default();
        let app_aliases = store.load_app_aliases().unwrap_or_default();
        let hide_window_titles = store
            .get_pref("hide_window_titles")
            .ok()
            .flatten()
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let keep_span = |s: &ActivitySpan| -> bool {
            s.presence == PresenceState::Idle
                || s.layer == ActivityLayer::State
                || (!is_system_noise_exe(&s.exe)
                    && !ignored_apps.contains(&s.exe.to_ascii_lowercase()))
        };

        let today_spans: Vec<ActivitySpan> = store
            .load_spans_for_day(today, self.tz_offset_secs, self.settings.day_rollover_hour)
            .unwrap_or_default()
            .into_iter()
            .filter(&keep_span)
            .collect();
        let recent_spans: Vec<ActivitySpan> = store
            .load_spans_between(now_ms - SEVEN_DAYS_MS, now_ms + 60_000)
            .unwrap_or_default()
            .into_iter()
            .filter(&keep_span)
            .collect();

        let range_days = self.state.report_range.days();
        let start_day = today - (range_days - 1);
        let (range_start_ms, _) = logical_day_bounds_ms(
            start_day,
            self.tz_offset_secs,
            self.settings.day_rollover_hour,
        );
        let range_spans: Vec<ActivitySpan> = store
            .load_spans_between(range_start_ms, now_ms + 60_000)
            .unwrap_or_default()
            .into_iter()
            .filter(&keep_span)
            .collect();
        let range_rollups: Vec<_> = store
            .load_rollups(start_day, today)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                !is_system_noise_exe(&r.exe) && !ignored_apps.contains(&r.exe.to_ascii_lowercase())
            })
            .collect();
        let streak_spans: Vec<ActivitySpan> = store
            .load_spans_between(now_ms - THIRTY_DAYS_MS, now_ms + 60_000)
            .unwrap_or_default()
            .into_iter()
            .filter(&keep_span)
            .collect();
        let app_paths = store.load_app_paths().unwrap_or_default();
        self.state.ignored_apps = ignored_apps;
        self.state.app_aliases = app_aliases;
        self.state.hide_window_titles = hide_window_titles;

        let mut running_focus = store.load_running_focus_session().unwrap_or(None);
        if let Some(session) = running_focus.as_mut() {
            let (aligned, distraction) = compute_session_purity(
                session.goal_id,
                session.started_ms,
                now_ms,
                &recent_spans,
                &rules,
            );
            session.aligned_ms = aligned;
            session.distraction_ms = distraction;
        }
        let recent_sessions = store
            .list_focus_sessions_between(range_start_ms, now_ms + 60_000)
            .unwrap_or_default();

        self.state.goal_streaks = compute_all_streaks(
            &goals,
            &rules,
            &streak_spans,
            today,
            self.tz_offset_secs,
            self.settings.day_rollover_hour,
        );
        self.state.goals = goals;
        self.state.rules = rules;
        self.state.unassigned = unassigned_buckets(&today_spans, &self.state.rules);
        self.state.today_spans = today_spans;
        self.state.recent_spans = recent_spans;
        self.state.range_spans = range_spans;
        self.state.range_rollups = range_rollups;
        self.state.app_paths = app_paths;
        self.state.running_focus = running_focus;
        self.state.recent_sessions = recent_sessions;

        if self.state.focus_goal_id.is_none()
            && let Some(first) = self.state.goals.iter().find(|g| g.kind != GoalKind::Cap)
        {
            self.state.focus_goal_id = Some(first.id);
        }

        if self.state.selected_goal.is_none()
            && self.state.goal_draft.name.is_empty()
            && let Some(first) = self.state.goals.first()
        {
            self.state.selected_goal = Some(first.id);
            self.state.goal_draft = GoalDraft::from_goal(first);
        } else if let Some(selected) = self.state.selected_goal
            && !self.state.goals.iter().any(|g| g.id == selected)
        {
            self.state.start_new_goal();
        }

        self.recompute_progress();
    }

    fn recompute_progress(&mut self) {
        let pinned = self.state.running_focus.as_ref().map(|s| s.goal_id);
        let totals = goal_durations_ms(&self.state.today_spans, &self.state.rules, pinned);
        let active_ids = self.state.active_goal_ids();

        self.state.progress = self
            .state
            .goals
            .iter()
            .map(|goal| {
                let tracked_ms = totals.get(&goal.id).copied().unwrap_or(0);
                let streak = self.state.goal_streaks.get(&goal.id).copied().unwrap_or(0);
                let is_active = pinned == Some(goal.id) || active_ids.contains(&goal.id);
                GoalProgress::evaluate(goal, tracked_ms, streak, is_active, self.state.mode)
            })
            .collect();
    }

    fn apply_actions(&mut self) {
        let actions = std::mem::take(&mut self.state.pending_actions);
        if actions.is_empty() {
            return;
        }

        let mut needs_refresh = false;
        for action in actions {
            match action {
                UiAction::RefreshNow => needs_refresh = true,
                UiAction::DismissStatus => self.state.status_message = None,
                UiAction::StartDaemon => match daemon::spawn_background_daemon() {
                    Ok(()) => {
                        self.state.status_message =
                            Some("Tracker started in background.".to_owned());
                        needs_refresh = true;
                    }
                    Err(err) => self.state.status_message = Some(err),
                },
                UiAction::StopDaemon => match daemon::startup::signal_stop_daemon() {
                    Ok(true) => {
                        self.state.live = None;
                        self.state.daemon_running = false;
                        self.state.status_message =
                            Some("Background tracker stopped cleanly.".to_owned());
                        needs_refresh = true;
                    }
                    Ok(false) => {
                        self.state.daemon_running = false;
                        self.state.status_message =
                            Some("Background tracker was already stopped.".to_owned());
                    }
                    Err(err) => self.state.status_message = Some(err),
                },
                UiAction::ToggleStartup => {
                    let result = if self.state.startup_enabled {
                        daemon::startup::disable_windows_startup().map(|()| false)
                    } else {
                        daemon::startup::enable_windows_startup().map(|()| true)
                    };
                    match result {
                        Ok(enabled) => {
                            self.state.startup_enabled = enabled;
                            self.state.status_message = Some(if enabled {
                                "Enabled Start with Windows (PriorityTracker in Task Manager -> Startup apps)."
                                    .to_owned()
                            } else {
                                "Disabled Start with Windows.".to_owned()
                            });
                        }
                        Err(err) => self.state.status_message = Some(err),
                    }
                }
                UiAction::SetMode(mode) => {
                    self.state.mode = mode;
                    self.recompute_progress();
                }
                UiAction::SetReportRange(range) => {
                    self.state.report_range = range;
                    needs_refresh = true;
                }
                UiAction::SeedStarterGoals => {
                    if let Some(store) = self.store.as_ref() {
                        match store.seed_starter_goals() {
                            Ok(()) => {
                                self.state.status_message = Some("Added starter goals.".to_owned());
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message = Some(format!("Seed failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::SaveGoal(draft) => {
                    if draft.name.trim().is_empty() {
                        self.state.status_message = Some("Goal name cannot be empty.".to_owned());
                        continue;
                    }
                    let goal = draft.to_goal();
                    if let Some(store) = self.store.as_ref() {
                        let res = if draft.id.is_some() {
                            store.update_goal(&goal).map(|()| goal.id)
                        } else {
                            store.insert_goal(&goal)
                        };
                        match res {
                            Ok(id) => {
                                self.state.selected_goal = Some(id);
                                self.state.status_message =
                                    Some(format!("Saved \"{}\".", goal.name));
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message = Some(format!("Save failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::DeleteGoal(id) => {
                    if let Some(store) = self.store.as_ref() {
                        match store.delete_goal(id) {
                            Ok(()) => {
                                self.state.start_new_goal();
                                self.state.status_message = Some("Deleted goal.".to_owned());
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message = Some(format!("Delete failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::AddRule {
                    goal_id,
                    matcher,
                    attribution,
                    priority,
                } => {
                    if let Some(store) = self.store.as_ref() {
                        let rule = Rule {
                            id: RuleId(0),
                            goal_id,
                            matcher,
                            attribution,
                            priority,
                        };
                        match store.insert_rule(&rule) {
                            Ok(_) => {
                                self.state.new_rule_value.clear();
                                self.state.status_message = Some("Added rule.".to_owned());
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message = Some(format!("Rule failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::DeleteRule(id) => {
                    if let Some(store) = self.store.as_ref() {
                        match store.delete_rule(id) {
                            Ok(()) => {
                                self.state.status_message = Some("Removed rule.".to_owned());
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message =
                                    Some(format!("Delete rule failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::AssignExeToGoal { exe, goal_id } => {
                    if let Some(store) = self.store.as_ref() {
                        let priority = self
                            .state
                            .goals
                            .iter()
                            .find(|g| g.id == goal_id)
                            .map(|g| g.priority)
                            .unwrap_or(10);
                        let res = store.insert_rule(&Rule {
                            id: RuleId(0),
                            goal_id,
                            matcher: MatchExpr::ExeEquals { value: exe.clone() },
                            attribution: Attribution::Exclusive,
                            priority,
                        });
                        match res {
                            Ok(_) => {
                                self.state.status_message =
                                    Some(format!("Assigned {exe} via new rule."));
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message = Some(format!("Assign failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::LogManualMins { goal_id, mins } => {
                    let exe = self
                        .state
                        .rules
                        .iter()
                        .find_map(|r| match (&r.matcher, r.goal_id == goal_id) {
                            (MatchExpr::ExeEquals { value }, true) => Some(value.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "manual".to_owned());
                    let now_ms = current_epoch_ms();
                    let duration_ms = i64::from(mins) * 60_000;
                    let span = ActivitySpan {
                        start_ms: now_ms - duration_ms,
                        end_ms: now_ms,
                        layer: ActivityLayer::Primary,
                        exe,
                        title: format!("Manual log (+{mins}m)"),
                        workspace: None,
                        presence: PresenceState::Active,
                    };
                    if let Some(store) = self.store.as_mut() {
                        match store.insert_spans(
                            &[span],
                            self.tz_offset_secs,
                            self.settings.day_rollover_hour,
                        ) {
                            Ok(()) => {
                                self.state.status_message = Some(format!(
                                    "Logged +{mins}m to {}.",
                                    self.state.goal_name(goal_id)
                                ));
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message = Some(format!("Log failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::StartFocus { goal_id, mode } => {
                    if let Some(store) = self.store.as_ref() {
                        let session = FocusSession {
                            id: FocusSessionId(0),
                            goal_id,
                            mode,
                            status: FocusStatus::Running,
                            started_ms: current_epoch_ms(),
                            ended_ms: None,
                            note: String::new(),
                            aligned_ms: 0,
                            distraction_ms: 0,
                        };
                        match store.insert_focus_session(&session) {
                            Ok(_) => {
                                self.state.focus_note.clear();
                                self.state.status_message =
                                    Some("Focus session started.".to_owned());
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message = Some(format!("Focus failed: {err}"));
                            }
                        }
                    }
                }
                UiAction::CompleteFocus => self.finish_focus(FocusStatus::Completed),
                UiAction::CancelFocus => self.finish_focus(FocusStatus::Cancelled),
                UiAction::ExportCsv => self.export_csv(),
                UiAction::ExportMarkdown => self.export_markdown(),
                UiAction::IgnoreExe(exe) => {
                    let clean = exe.trim().to_owned();
                    if !clean.is_empty()
                        && let Some(store) = self.store.as_ref()
                    {
                        match store.add_ignored_app(&clean) {
                            Ok(()) => {
                                self.state.new_ignore_exe.clear();
                                self.state.status_message =
                                    Some(format!("Ignored {clean} across views."));
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message =
                                    Some(format!("Failed to ignore app: {err}"));
                            }
                        }
                    }
                }
                UiAction::RestoreIgnoredExe(exe) => {
                    if let Some(store) = self.store.as_ref() {
                        match store.remove_ignored_app(&exe) {
                            Ok(()) => {
                                self.state.status_message = Some(format!("Restored {exe}."));
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message =
                                    Some(format!("Failed to restore app: {err}"));
                            }
                        }
                    }
                }
                UiAction::SetAppAlias { exe, alias } => {
                    let clean_exe = exe.trim().to_owned();
                    let clean_alias = alias.trim().to_owned();
                    if !clean_exe.is_empty()
                        && !clean_alias.is_empty()
                        && let Some(store) = self.store.as_ref()
                    {
                        match store.upsert_app_alias(&clean_exe, &clean_alias) {
                            Ok(()) => {
                                self.state.new_alias_exe.clear();
                                self.state.new_alias_label.clear();
                                self.state.status_message =
                                    Some(format!("Aliased {clean_exe} -> {clean_alias}."));
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message =
                                    Some(format!("Failed to save alias: {err}"));
                            }
                        }
                    }
                }
                UiAction::DeleteAppAlias(exe) => {
                    if let Some(store) = self.store.as_ref() {
                        match store.delete_app_alias(&exe) {
                            Ok(()) => {
                                self.state.status_message =
                                    Some(format!("Removed alias for {exe}."));
                                needs_refresh = true;
                            }
                            Err(err) => {
                                self.state.status_message =
                                    Some(format!("Failed to delete alias: {err}"));
                            }
                        }
                    }
                }
                UiAction::SetHideWindowTitles(hide) => {
                    self.state.hide_window_titles = hide;
                    if let Some(store) = self.store.as_ref() {
                        let _ = store.set_pref("hide_window_titles", if hide { "1" } else { "0" });
                    }
                    self.state.status_message = Some(if hide {
                        "Privacy mode enabled: window titles hidden in UI.".to_owned()
                    } else {
                        "Window titles visible in UI.".to_owned()
                    });
                }
                UiAction::CheckForUpdates => {
                    if self.update_check_rx.is_none() && !self.state.update_installing {
                        self.state.update_check_state = UpdateCheckState::Checking;
                        self.update_check_manual = true;
                        self.update_check_rx = Some(spawn_release_check(self.egui_ctx.clone()));
                    }
                }
                UiAction::InstallUpdate => {
                    if !self.state.update_installing
                        && let Some(update) = self.state.available_update.clone()
                    {
                        self.state.update_installing = true;
                        self.state.status_message = Some(format!(
                            "Downloading Priority v{} from GitHub...",
                            update.version
                        ));
                        self.update_install_rx =
                            Some(spawn_install_update(update, self.egui_ctx.clone()));
                    }
                }
                UiAction::OpenReleasesPage => {
                    let url = self
                        .state
                        .available_update
                        .as_ref()
                        .map(|u| u.html_url.as_str());
                    open_releases_page(url);
                }
                UiAction::OpenDataFolder => {
                    if let Some(dir) = self.state.db_path.parent() {
                        open_data_folder(dir);
                    }
                }
            }
        }

        if needs_refresh {
            self.refresh_snapshot();
            if let Some(id) = self.state.selected_goal
                && let Some(goal) = self.state.goals.iter().find(|g| g.id == id)
            {
                self.state.goal_draft = GoalDraft::from_goal(goal);
            }
        }
    }

    fn finish_focus(&mut self, status: FocusStatus) {
        let Some(mut session) = self.state.running_focus.take() else {
            return;
        };
        let now_ms = current_epoch_ms();
        let (aligned, distraction) = compute_session_purity(
            session.goal_id,
            session.started_ms,
            now_ms,
            &self.state.recent_spans,
            &self.state.rules,
        );
        session.status = status;
        session.ended_ms = Some(now_ms);
        session.note = self.state.focus_note.trim().to_owned();
        session.aligned_ms = aligned;
        session.distraction_ms = distraction;

        if let Some(store) = self.store.as_ref() {
            if let Err(err) = store.update_focus_session(&session) {
                self.state.status_message = Some(format!("Failed to save session: {err}"));
            } else {
                let worked_mins = (session.elapsed_ms(now_ms) / 60_000) as u32;
                let suffix = match (status, session.mode) {
                    (FocusStatus::Completed, FocusMode::Flowtime) => {
                        format!(" Suggested break: {}m.", flowtime_break_mins(worked_mins))
                    }
                    (FocusStatus::Completed, _) => " Saved to Insights.".to_owned(),
                    _ => String::new(),
                };
                self.state.status_message = Some(format!(
                    "Session {} ({:.0}% purity).{suffix}",
                    if status == FocusStatus::Completed {
                        "completed"
                    } else {
                        "cancelled"
                    },
                    session.purity_ratio() * 100.0,
                ));
            }
        }

        self.state.focus_note.clear();
        self.refresh_snapshot();
    }

    fn export_csv(&mut self) {
        let Some(dir) = self.state.db_path.parent() else {
            return;
        };
        let path = dir.join("priority-rollups.csv");
        let csv = export_rollups_csv(&self.state.range_rollups);
        match fs::write(&path, csv) {
            Ok(()) => self.state.status_message = Some(format!("Exported {}", path.display())),
            Err(err) => self.state.status_message = Some(format!("Export failed: {err}")),
        }
    }

    fn export_markdown(&mut self) {
        let Some(dir) = self.state.db_path.parent() else {
            return;
        };
        let total_ms: i64 = self.state.range_rollups.iter().map(|r| r.total_ms).sum();
        let completed: Vec<&FocusSession> = self
            .state
            .recent_sessions
            .iter()
            .filter(|s| s.status == FocusStatus::Completed)
            .collect();
        let avg_purity = if completed.is_empty() {
            100.0
        } else {
            completed
                .iter()
                .map(|s| s.purity_ratio() * 100.0)
                .sum::<f32>()
                / completed.len() as f32
        };
        let deep_blocks = completed
            .iter()
            .filter(|s| s.elapsed_ms(self.state.now_ms) >= 45 * 60_000)
            .count() as u32;
        let goals_met = self
            .state
            .progress
            .iter()
            .filter(|p| p.state == GoalRuntimeState::Met)
            .count() as u32;
        let summary = PeriodSummary {
            label: self.state.report_range.label().to_owned(),
            total_tracked_ms: total_ms,
            focus_sessions: completed.len() as u32,
            avg_purity_pct: avg_purity,
            deep_blocks_45m: deep_blocks,
            goals_met,
            goals_scheduled: self.state.goals.len() as u32,
        };
        let path = dir.join("priority-report.md");
        match fs::write(&path, export_markdown(&summary)) {
            Ok(()) => self.state.status_message = Some(format!("Exported {}", path.display())),
            Err(err) => self.state.status_message = Some(format!("Export failed: {err}")),
        }
    }
}

impl eframe::App for PriorityApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|i| i.modifiers.matches_logically(Modifiers::COMMAND) && i.key_pressed(Key::K))
        {
            self.state.palette_open = !self.state.palette_open;
            self.state.palette_query.clear();
        }
        if self.state.palette_open && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.state.palette_open = false;
        }

        let interval = if self.state.running_focus.is_some() || self.state.update_installing {
            FOCUS_REFRESH_INTERVAL
        } else {
            IDLE_REFRESH_INTERVAL
        };
        self.poll_update_channels();
        if self.pending_close {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.last_refresh.elapsed() >= interval {
            self.refresh_snapshot();
        }
        self.state.now_ms = current_epoch_ms();
        ui.request_repaint_after(interval);

        draw_shell(ui, &mut self.state, &mut self.icons);

        self.apply_actions();
    }
}

/// Pure UI rendering entry point shared between the live `eframe` window and headless offscreen
/// screenshot tests (zero I/O inside frame construction).
pub fn draw_shell(ui: &mut egui::Ui, state: &mut UiState, icons: &mut AppIconCache) {
    egui::Panel::top("top_bar")
        .frame(
            egui::Frame::new()
                .fill(Palette::BG)
                .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
                .inner_margin(Margin::symmetric(20, 11)),
        )
        .show(ui, |ui| {
            top_bar(ui, state);
        });

    // Outer full-bleed scroll container keeps the scrollbar flush at the window edge
    // so it never overlaps cards inside the page margin.
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Palette::BG)
                .inner_margin(Margin::ZERO),
        )
        .show(ui, |ui| match state.active_tab {
            Tab::Goals => {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        views::goals::show(ui, state);
                    });
            }
            _ => {
                egui::ScrollArea::vertical()
                    .id_salt(("page_scroll", state.active_tab as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(Margin {
                                left: 20,
                                right: 26,
                                top: 16,
                                bottom: 24,
                            })
                            .show(ui, |ui| match state.active_tab {
                                Tab::Today => {
                                    views::today::show(ui, state, icons);
                                }
                                Tab::Timeline => {
                                    views::timeline::show(ui, state, icons);
                                }
                                Tab::Insights => {
                                    views::insights::show(ui, state, icons);
                                }
                                Tab::Settings => {
                                    views::settings::show(ui, state);
                                }
                                Tab::Goals => {}
                            });
                    });
            }
        });

    if state.palette_open {
        command_palette(ui, state);
    }
}

fn top_bar(ui: &mut egui::Ui, state: &mut UiState) {
    let wide = ui.available_width() >= 900.0;
    ui.horizontal(|ui| {
        let dot_color = if state.running_focus.is_some() {
            Palette::MET
        } else if state.live.is_some() {
            Palette::ACCENT
        } else {
            Palette::FAINT
        };
        status_dot(
            ui,
            dot_color,
            state.live.is_some() || state.running_focus.is_some(),
        );
        ui.label(
            RichText::new("Priority")
                .size(16.0)
                .strong()
                .color(Palette::TEXT),
        );
        ui.add_space(if wide { 16.0 } else { 8.0 });

        egui::Frame::new()
            .fill(Palette::SURFACE)
            .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (tab, label) in [
                        (Tab::Today, "Today"),
                        (Tab::Timeline, "Timeline"),
                        (Tab::Goals, "Goals"),
                        (Tab::Insights, "Insights"),
                        (Tab::Settings, "Settings"),
                    ] {
                        let selected = state.active_tab == tab;
                        let text_color = if selected {
                            Palette::TEXT
                        } else {
                            Palette::MUTED
                        };
                        let fill = if selected {
                            Palette::SURFACE_HOVER
                        } else {
                            egui::Color32::TRANSPARENT
                        };
                        let button =
                            egui::Button::new(RichText::new(label).size(12.5).color(text_color))
                                .fill(fill)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(0.0, 26.0));
                        if ui.add(button).clicked() {
                            state.active_tab = tab;
                        }
                    }
                });
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut next_mode = state.mode;
            egui::ComboBox::from_id_salt("mode_switch")
                .selected_text(mode_label(state.mode))
                .width(76.0)
                .height(CONTROL_H)
                .show_ui(ui, |ui| {
                    for mode in [
                        AppMode::Normal,
                        AppMode::Focus,
                        AppMode::Chill,
                        AppMode::Paused,
                    ] {
                        ui.selectable_value(&mut next_mode, mode, mode_label(mode));
                    }
                });
            if next_mode != state.mode {
                state.pending_actions.push(UiAction::SetMode(next_mode));
            }

            if action_button(ui, "Ctrl+K", ButtonKind::Subtle).clicked() {
                state.palette_open = true;
                state.palette_query.clear();
            }

            if wide && action_button(ui, "Refresh", ButtonKind::Subtle).clicked() {
                state.pending_actions.push(UiAction::RefreshNow);
            }

            if let Some(update) = state.available_update.clone() {
                let label = if state.update_installing {
                    "Updating...".to_owned()
                } else {
                    format!("Update v{}", update.version)
                };
                let tip = format!(
                    "New GitHub release v{} available. Click to download and install.",
                    update.version
                );
                if ui
                    .add_enabled_ui(!state.update_installing, |ui| {
                        action_button(ui, &label, ButtonKind::Primary)
                    })
                    .inner
                    .on_hover_text(tip)
                    .clicked()
                {
                    state.pending_actions.push(UiAction::InstallUpdate);
                }
            }
        });
    });

    if let Some(msg) = state.status_message.clone() {
        ui.add_space(8.0);
        egui::Frame::new()
            .fill(Palette::SURFACE)
            .stroke(Stroke::new(1.0, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(msg).size(12.5).color(Palette::TEXT_SECONDARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if close_icon_button(ui).on_hover_text("Dismiss").clicked() {
                            state.pending_actions.push(UiAction::DismissStatus);
                        }
                    });
                });
            });
    }
}

fn command_palette(ui: &mut egui::Ui, state: &mut UiState) {
    let mut open = state.palette_open;
    let mut close = false;
    egui::Window::new("Command Palette")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 90.0])
        .fixed_size([440.0, 0.0])
        .open(&mut open)
        .show(ui, |ui| {
            let input = ui.add(
                egui::TextEdit::singleline(&mut state.palette_query)
                    .hint_text("Type a command... (Tab, Mode, Focus, Export)")
                    .desired_width(f32::INFINITY),
            );
            input.request_focus();
            ui.add_space(6.0);

            let q = state.palette_query.trim().to_lowercase();

            let entries: Vec<(&str, &str)> = vec![
                ("Go to Today", "tab_today"),
                ("Go to Timeline", "tab_timeline"),
                ("Go to Goals", "tab_goals"),
                ("Go to Insights", "tab_insights"),
                ("Create New Goal", "new_goal"),
                ("Switch Mode: Normal", "mode_normal"),
                ("Switch Mode: Focus", "mode_focus"),
                ("Switch Mode: Chill (freeze streaks)", "mode_chill"),
                ("Switch Mode: Paused", "mode_paused"),
                ("Start Background Tracker", "start_daemon"),
                ("Stop Background Tracker", "stop_daemon"),
                ("Toggle Start with Windows", "toggle_startup"),
                ("Export Rollups CSV", "export_csv"),
                ("Export Report Markdown", "export_md"),
            ];

            for (label, cmd) in entries {
                if !q.is_empty() && !label.to_lowercase().contains(&q) {
                    continue;
                }
                let btn = egui::Button::new(RichText::new(label).color(Palette::TEXT))
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6));
                if ui
                    .add_sized([ui.available_width(), CONTROL_H], btn)
                    .clicked()
                {
                    match cmd {
                        "tab_today" => state.active_tab = Tab::Today,
                        "tab_timeline" => state.active_tab = Tab::Timeline,
                        "tab_goals" => state.active_tab = Tab::Goals,
                        "tab_insights" => state.active_tab = Tab::Insights,
                        "new_goal" => {
                            state.active_tab = Tab::Goals;
                            state.start_new_goal();
                        }
                        "mode_normal" => state
                            .pending_actions
                            .push(UiAction::SetMode(AppMode::Normal)),
                        "mode_focus" => state
                            .pending_actions
                            .push(UiAction::SetMode(AppMode::Focus)),
                        "mode_chill" => state
                            .pending_actions
                            .push(UiAction::SetMode(AppMode::Chill)),
                        "mode_paused" => state
                            .pending_actions
                            .push(UiAction::SetMode(AppMode::Paused)),
                        "start_daemon" => state.pending_actions.push(UiAction::StartDaemon),
                        "stop_daemon" => state.pending_actions.push(UiAction::StopDaemon),
                        "toggle_startup" => state.pending_actions.push(UiAction::ToggleStartup),
                        "export_csv" => state.pending_actions.push(UiAction::ExportCsv),
                        "export_md" => state.pending_actions.push(UiAction::ExportMarkdown),
                        _ => {}
                    }
                    close = true;
                }
            }
        });
    state.palette_open = open && !close;
}

fn compute_all_streaks(
    goals: &[priority_core::goal::Goal],
    rules: &[Rule],
    spans: &[ActivitySpan],
    today: i64,
    tz_offset_secs: i64,
    rollover_hour: u8,
) -> BTreeMap<priority_core::goal::GoalId, u32> {
    let mut per_goal_days: BTreeMap<priority_core::goal::GoalId, BTreeMap<i64, i64>> =
        BTreeMap::new();

    for span in spans {
        if span.layer == ActivityLayer::State || span.presence == PresenceState::Idle {
            continue;
        }
        let duration = span.duration_ms();
        if duration <= 0 {
            continue;
        }
        let day = logical_day_index(span.start_ms, tz_offset_secs, rollover_hour);
        for goal_id in resolve_goals(span, rules, None) {
            *per_goal_days
                .entry(goal_id)
                .or_default()
                .entry(day)
                .or_insert(0) += duration;
        }
    }

    let mut streaks = BTreeMap::new();
    for goal in goals {
        if goal.kind == GoalKind::Cap {
            continue;
        }
        let threshold_mins = goal.min_streak_mins.unwrap_or(goal.target_mins);
        let threshold_ms = i64::from(threshold_mins) * 60_000;
        let streak = per_goal_days
            .get(&goal.id)
            .map(|days| compute_streak_days(days, today, threshold_ms))
            .unwrap_or(0);
        streaks.insert(goal.id, streak);
    }

    streaks
}

fn mode_label(mode: AppMode) -> &'static str {
    match mode {
        AppMode::Normal => "Normal",
        AppMode::Focus => "Focus",
        AppMode::Chill => "Chill",
        AppMode::Paused => "Paused",
    }
}

fn read_live_snapshot(path: &std::path::Path) -> Option<LiveSnapshot> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn current_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
