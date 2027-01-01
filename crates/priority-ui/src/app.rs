use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, CornerRadius, Margin, RichText};
use priority_core::activity::LiveSnapshot;
use priority_core::config::{Settings, default_db_path, default_live_path, logical_day_index};
use priority_core::goal::{AppMode, GoalProgress};
use priority_core::report::{PeriodSummary, export_markdown, export_rollups_csv};
use priority_core::rule::{
    Attribution, MatchExpr, Rule, RuleId, goal_durations_ms, unassigned_buckets,
};
use priority_core::store::Store;

use crate::state::{GoalDraft, Tab, UiAction, UiState};
use crate::theme::{Palette, apply_theme};
use crate::views;

const REFRESH_INTERVAL: Duration = Duration::from_secs(2);
const SEVEN_DAYS_MS: i64 = 7 * 86_400_000;

pub struct PriorityApp {
    settings: Settings,
    store: Option<Store>,
    live_path: PathBuf,
    tz_offset_secs: i64,
    last_refresh: Instant,
    state: UiState,
}

impl PriorityApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);

        let settings = Settings::default();
        let db_path = settings.db_path.clone().unwrap_or_else(default_db_path);
        let live_path = default_live_path();
        if let Some(parent) = db_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let mut state = UiState::empty(db_path.clone());
        let store = match Store::open(&db_path) {
            Ok(store) => Some(store),
            Err(err) => {
                state.status_message = Some(format!("Database error: {err}"));
                None
            }
        };

        let mut app = Self {
            settings,
            store,
            live_path,
            tz_offset_secs: local_tz_offset_secs(),
            last_refresh: Instant::now() - REFRESH_INTERVAL,
            state,
        };
        app.refresh_snapshot();
        app
    }

    fn refresh_snapshot(&mut self) {
        self.last_refresh = Instant::now();
        self.state.live = read_live_snapshot(&self.live_path);

        let Some(store) = self.store.as_ref() else {
            return;
        };

        let now_ms = current_epoch_ms();
        let today = logical_day_index(now_ms, self.tz_offset_secs, self.settings.day_rollover_hour);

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
        let today_spans = store
            .load_spans_for_day(today, self.tz_offset_secs, self.settings.day_rollover_hour)
            .unwrap_or_default();
        let recent_spans = store
            .load_spans_between(now_ms - SEVEN_DAYS_MS, now_ms + 60_000)
            .unwrap_or_default();
        let today_rollups = store.load_rollups(today, today).unwrap_or_default();

        self.state.goals = goals;
        self.state.rules = rules;
        self.state.unassigned = unassigned_buckets(&today_spans, &self.state.rules);
        self.state.today_spans = today_spans;
        self.state.recent_spans = recent_spans;
        self.state.today_rollups = today_rollups;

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
        let totals = goal_durations_ms(&self.state.today_spans, &self.state.rules, None);
        let active_ids = self.state.active_goal_ids();

        self.state.progress = self
            .state
            .goals
            .iter()
            .map(|goal| {
                let tracked_ms = totals.get(&goal.id).copied().unwrap_or(0);
                let is_active = active_ids.contains(&goal.id);
                GoalProgress::evaluate(goal, tracked_ms, 0, is_active, self.state.mode)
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
                UiAction::SetMode(mode) => {
                    self.state.mode = mode;
                    self.recompute_progress();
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
                UiAction::ExportCsv => self.export_csv(),
                UiAction::ExportMarkdown => self.export_markdown(),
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

    fn export_csv(&mut self) {
        let Some(dir) = self.state.db_path.parent() else {
            return;
        };
        let path = dir.join("priority-rollups-today.csv");
        let csv = export_rollups_csv(&self.state.today_rollups);
        match fs::write(&path, csv) {
            Ok(()) => self.state.status_message = Some(format!("Exported {}", path.display())),
            Err(err) => self.state.status_message = Some(format!("Export failed: {err}")),
        }
    }

    fn export_markdown(&mut self) {
        let Some(dir) = self.state.db_path.parent() else {
            return;
        };
        let total_ms: i64 = self.state.today_rollups.iter().map(|r| r.total_ms).sum();
        let goals_met = self
            .state
            .progress
            .iter()
            .filter(|p| p.state == priority_core::goal::GoalRuntimeState::Met)
            .count() as u32;
        let summary = PeriodSummary {
            label: "Today".to_owned(),
            total_tracked_ms: total_ms,
            focus_sessions: 0,
            avg_purity_pct: 100.0,
            deep_blocks_45m: 0,
            goals_met,
            goals_scheduled: self.state.goals.len() as u32,
        };
        let path = dir.join("priority-report-today.md");
        match fs::write(&path, export_markdown(&summary)) {
            Ok(()) => self.state.status_message = Some(format!("Exported {}", path.display())),
            Err(err) => self.state.status_message = Some(format!("Export failed: {err}")),
        }
    }
}

impl eframe::App for PriorityApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.last_refresh.elapsed() >= REFRESH_INTERVAL {
            self.refresh_snapshot();
        }
        ui.request_repaint_after(REFRESH_INTERVAL);

        egui::Panel::top("top_bar")
            .frame(
                egui::Frame::new()
                    .fill(Palette::BG)
                    .inner_margin(Margin::symmetric(24, 14)),
            )
            .show(ui, |ui| {
                top_bar(ui, &mut self.state);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Palette::BG)
                    .inner_margin(Margin::symmetric(24, 10)),
            )
            .show(ui, |ui| match self.state.active_tab {
                Tab::Today => views::today::show(ui, &mut self.state),
                Tab::Timeline => views::timeline::show(ui, &self.state),
                Tab::Goals => views::goals::show(ui, &mut self.state),
                Tab::Insights => views::insights::show(ui, &mut self.state),
            });

        self.apply_actions();
    }
}

fn top_bar(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Priority")
                .size(16.0)
                .strong()
                .color(Palette::TEXT),
        );
        ui.add_space(20.0);

        for (tab, label) in [
            (Tab::Today, "Today"),
            (Tab::Timeline, "Timeline"),
            (Tab::Goals, "Goals"),
            (Tab::Insights, "Insights"),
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
            let button = egui::Button::new(RichText::new(label).color(text_color))
                .fill(fill)
                .corner_radius(CornerRadius::same(6));
            if ui.add(button).clicked() {
                state.active_tab = tab;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut next_mode = state.mode;
            egui::ComboBox::from_id_salt("mode_switch")
                .selected_text(mode_label(state.mode))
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

            if ui
                .button(RichText::new("Refresh").color(Palette::MUTED))
                .clicked()
            {
                state.pending_actions.push(UiAction::RefreshNow);
            }
        });
    });

    if let Some(msg) = state.status_message.as_deref() {
        ui.add_space(4.0);
        ui.label(RichText::new(msg).size(11.5).color(Palette::MUTED));
    }
}

fn mode_label(mode: AppMode) -> &'static str {
    match mode {
        AppMode::Normal => "Mode: Normal",
        AppMode::Focus => "Mode: Focus",
        AppMode::Chill => "Mode: Chill",
        AppMode::Paused => "Mode: Paused",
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

#[cfg(windows)]
fn local_tz_offset_secs() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};

    const TIME_ZONE_ID_STANDARD: u32 = 1;
    const TIME_ZONE_ID_DAYLIGHT: u32 = 2;

    let mut info = TIME_ZONE_INFORMATION::default();
    let state = unsafe { GetTimeZoneInformation(&mut info) };
    let bias_mins = match state {
        TIME_ZONE_ID_DAYLIGHT => info.Bias + info.DaylightBias,
        TIME_ZONE_ID_STANDARD => info.Bias + info.StandardBias,
        _ => info.Bias,
    };

    -i64::from(bias_mins) * 60
}

#[cfg(not(windows))]
fn local_tz_offset_secs() -> i64 {
    0
}
