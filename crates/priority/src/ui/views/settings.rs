use eframe::egui::{self, Align, Layout, RichText};
use priority_core::goal::AppMode;

use crate::ui::components::{
    ButtonKind, action_button, badge, card_in_rect, equal_pair_rects, full_card, pill_toggle,
    row_card,
};
use crate::ui::state::{UiAction, UiState, UpdateCheckState};
use crate::ui::theme::{Palette, section_heading, status_dot};
use crate::ui::updater::CURRENT_VERSION;

const TOP_CARDS_H: f32 = 208.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    section_heading(ui, "SETTINGS");
    ui.add_space(12.0);

    let (left_rect, right_rect) = equal_pair_rects(ui, TOP_CARDS_H, 740.0);
    card_in_rect(ui, left_rect, |ui| updates_card(ui, state));
    card_in_rect(ui, right_rect, |ui| tracker_card(ui, state));

    ui.add_space(16.0);
    tracking_preferences_card(ui, state);

    ui.add_space(16.0);
    ignored_apps_card(ui, state);

    ui.add_space(16.0);
    app_aliases_card(ui, state);

    ui.add_space(16.0);
    data_card(ui, state);
}

fn updates_card(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        section_heading(ui, "SOFTWARE UPDATES");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            match &state.update_check_state {
                UpdateCheckState::Checking => badge(ui, "Checking...", Palette::ACCENT),
                UpdateCheckState::UpToDate => badge(ui, "Up to date", Palette::MET),
                UpdateCheckState::Available => {
                    if let Some(u) = state.available_update.as_ref() {
                        badge(ui, &format!("v{} ready", u.version), Palette::ACCENT);
                    }
                }
                UpdateCheckState::Error(_) => badge(ui, "Check failed", Palette::WARN),
                UpdateCheckState::Idle => badge(ui, &format!("v{CURRENT_VERSION}"), Palette::MUTED),
            }
        });
    });

    ui.add_space(12.0);
    ui.label(
        RichText::new(format!("Priority v{CURRENT_VERSION}"))
            .size(18.0)
            .strong()
            .color(Palette::TEXT),
    );
    ui.add_space(4.0);

    let detail = match &state.update_check_state {
        UpdateCheckState::Checking => "Checking GitHub Releases for a newer version...".to_owned(),
        UpdateCheckState::UpToDate => {
            "You are running the latest published GitHub release.".to_owned()
        }
        UpdateCheckState::Available => {
            if let Some(u) = state.available_update.as_ref() {
                if state.update_installing {
                    format!("Downloading Priority v{} installer...", u.version)
                } else {
                    format!(
                        "Priority v{} is available on GitHub. Installing swaps the binary in place and keeps your database.",
                        u.version
                    )
                }
            } else {
                "A newer release is available on GitHub.".to_owned()
            }
        }
        UpdateCheckState::Error(err) => format!("Could not reach GitHub: {err}"),
        UpdateCheckState::Idle => {
            "Checks GitHub Releases once when Priority opens (never in the background daemon)."
                .to_owned()
        }
    };
    ui.label(
        RichText::new(detail)
            .size(12.5)
            .color(Palette::TEXT_SECONDARY),
    );

    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if let Some(update) = state.available_update.clone() {
            let label = if state.update_installing {
                "Updating...".to_owned()
            } else {
                format!("Install v{}", update.version)
            };
            if ui
                .add_enabled_ui(!state.update_installing, |ui| {
                    action_button(ui, &label, ButtonKind::Primary)
                })
                .inner
                .clicked()
            {
                state.pending_actions.push(UiAction::InstallUpdate);
            }
        }

        let checking = state.update_check_state == UpdateCheckState::Checking;
        if ui
            .add_enabled_ui(!checking && !state.update_installing, |ui| {
                action_button(
                    ui,
                    if checking {
                        "Checking..."
                    } else {
                        "Check for Updates"
                    },
                    if state.available_update.is_some() {
                        ButtonKind::Secondary
                    } else {
                        ButtonKind::Primary
                    },
                )
            })
            .inner
            .clicked()
        {
            state.pending_actions.push(UiAction::CheckForUpdates);
        }

        if action_button(ui, "GitHub Releases", ButtonKind::Subtle).clicked() {
            state.pending_actions.push(UiAction::OpenReleasesPage);
        }
    });
}

fn tracker_card(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        section_heading(ui, "BACKGROUND TRACKER");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if state.daemon_running {
                badge(ui, "Running", Palette::MET);
            } else {
                badge(ui, "Offline", Palette::WARN);
            }
        });
    });

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        status_dot(
            ui,
            if state.daemon_running {
                Palette::MET
            } else {
                Palette::WARN
            },
            state.daemon_running,
        );
        ui.label(
            RichText::new(if state.daemon_running {
                "Daemon active (~2.5 MB RAM)"
            } else {
                "Daemon is stopped"
            })
            .size(16.5)
            .strong()
            .color(Palette::TEXT),
        );
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new(if state.startup_enabled {
            "Registered as PriorityTracker in Windows Startup (Task Manager -> Startup apps)."
        } else {
            "Start with Windows is off. Enable it to track automatically after signing in."
        })
        .size(12.5)
        .color(Palette::TEXT_SECONDARY),
    );

    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if state.daemon_running {
            if action_button(ui, "Stop Tracker", ButtonKind::Danger).clicked() {
                state.pending_actions.push(UiAction::StopDaemon);
            }
        } else if action_button(ui, "Start Tracker", ButtonKind::Primary).clicked() {
            state.pending_actions.push(UiAction::StartDaemon);
        }

        let startup_label = if state.startup_enabled {
            "Disable Windows Startup"
        } else {
            "Enable Windows Startup"
        };
        if action_button(ui, startup_label, ButtonKind::Secondary).clicked() {
            state.pending_actions.push(UiAction::ToggleStartup);
        }
    });
}

fn tracking_preferences_card(ui: &mut egui::Ui, state: &mut UiState) {
    full_card(ui, |ui| {
        section_heading(ui, "TRACKING MODE & PRIVACY");
        ui.add_space(12.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Active Mode")
                    .size(13.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(10.0);
            for (mode, label) in [
                (AppMode::Normal, "Normal"),
                (AppMode::Focus, "Focus"),
                (AppMode::Chill, "Chill"),
                (AppMode::Paused, "Paused"),
            ] {
                if pill_toggle(ui, label, state.mode == mode).clicked() {
                    state.pending_actions.push(UiAction::SetMode(mode));
                }
            }
        });

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Window titles in UI")
                    .size(13.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(10.0);
            if pill_toggle(ui, "Visible", !state.hide_window_titles).clicked()
                && state.hide_window_titles
            {
                state
                    .pending_actions
                    .push(UiAction::SetHideWindowTitles(false));
            }
            if pill_toggle(ui, "Hidden (Privacy)", state.hide_window_titles).clicked()
                && !state.hide_window_titles
            {
                state
                    .pending_actions
                    .push(UiAction::SetHideWindowTitles(true));
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "Masks open tab and window titles in the UI while rules keep working",
                )
                .size(12.0)
                .color(Palette::MUTED),
            );
        });

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Day rollover")
                    .size(12.5)
                    .color(Palette::TEXT_SECONDARY),
            );
            badge(
                ui,
                &format!("{:02}:00 local", state.rollover_hour),
                Palette::ACCENT,
            );
            ui.add_space(14.0);
            ui.label(
                RichText::new("Idle timeout")
                    .size(12.5)
                    .color(Palette::TEXT_SECONDARY),
            );
            badge(ui, "3 min (audio overrides AFK)", Palette::LEARN);
        });
    });
}

fn ignored_apps_card(ui: &mut egui::Ui, state: &mut UiState) {
    full_card(ui, |ui| {
        ui.horizontal(|ui| {
            section_heading(ui, "IGNORED APPS");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge(
                    ui,
                    &format!("{} custom", state.ignored_apps.len()),
                    Palette::TEXT_SECONDARY,
                );
            });
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Ignored apps stay hidden from Today, Timeline, Insights, and Unassigned. Windows shell hosts (SearchHost, ShellExperienceHost, LockApp) are filtered automatically.",
            )
            .size(12.0)
            .color(Palette::MUTED),
        );
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.new_ignore_exe)
                    .hint_text("e.g. taskmgr.exe")
                    .desired_width(220.0),
            );
            let can_add = !state.new_ignore_exe.trim().is_empty();
            if ui
                .add_enabled_ui(can_add, |ui| {
                    action_button(ui, "Ignore App", ButtonKind::Secondary)
                })
                .inner
                .clicked()
            {
                let exe = state.new_ignore_exe.trim().to_owned();
                state.pending_actions.push(UiAction::IgnoreExe(exe));
            }
        });

        if !state.ignored_apps.is_empty() {
            ui.add_space(10.0);
            let items: Vec<String> = state.ignored_apps.iter().cloned().collect();
            for exe in items {
                row_card(ui, false, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&exe)
                                .monospace()
                                .size(12.5)
                                .color(Palette::TEXT),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if action_button(ui, "Restore", ButtonKind::Subtle).clicked() {
                                state
                                    .pending_actions
                                    .push(UiAction::RestoreIgnoredExe(exe.clone()));
                            }
                        });
                    });
                });
                ui.add_space(5.0);
            }
        }
    });
}

fn app_aliases_card(ui: &mut egui::Ui, state: &mut UiState) {
    full_card(ui, |ui| {
        ui.horizontal(|ui| {
            section_heading(ui, "APP ALIASES");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge(
                    ui,
                    &format!("{} aliases", state.app_aliases.len()),
                    Palette::TEXT_SECONDARY,
                );
            });
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Rename cryptic executable names into clean display names across all charts, timelines, and logs.",
            )
            .size(12.0)
            .color(Palette::MUTED),
        );
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.new_alias_exe)
                    .hint_text("Executable (e.g. PathOfExileSteam.exe)")
                    .desired_width(230.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.new_alias_label)
                    .hint_text("Display name (e.g. Path of Exile)")
                    .desired_width(210.0),
            );
            let can_save =
                !state.new_alias_exe.trim().is_empty() && !state.new_alias_label.trim().is_empty();
            if ui
                .add_enabled_ui(can_save, |ui| {
                    action_button(ui, "Save Alias", ButtonKind::Secondary)
                })
                .inner
                .clicked()
            {
                state.pending_actions.push(UiAction::SetAppAlias {
                    exe: state.new_alias_exe.trim().to_owned(),
                    alias: state.new_alias_label.trim().to_owned(),
                });
            }
        });

        if !state.app_aliases.is_empty() {
            ui.add_space(10.0);
            let pairs: Vec<(String, String)> = state
                .app_aliases
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (exe, alias) in pairs {
                row_card(ui, false, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&alias)
                                .size(13.0)
                                .strong()
                                .color(Palette::TEXT),
                        );
                        ui.label(
                            RichText::new(format!("({exe})"))
                                .monospace()
                                .size(12.0)
                                .color(Palette::MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if action_button(ui, "Remove", ButtonKind::Subtle).clicked() {
                                state
                                    .pending_actions
                                    .push(UiAction::DeleteAppAlias(exe.clone()));
                            }
                        });
                    });
                });
                ui.add_space(5.0);
            }
        }
    });
}

fn data_card(ui: &mut egui::Ui, state: &mut UiState) {
    full_card(ui, |ui| {
        section_heading(ui, "LOCAL DATA & EXPORTS");
        ui.add_space(10.0);

        ui.label(
            RichText::new(state.db_path.display().to_string())
                .monospace()
                .size(12.5)
                .color(Palette::TEXT_SECONDARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "All activity spans, goals, rules, and focus sessions stay 100% local in SQLite.",
            )
            .size(12.0)
            .color(Palette::MUTED),
        );
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if action_button(ui, "Open Data Folder", ButtonKind::Secondary).clicked() {
                state.pending_actions.push(UiAction::OpenDataFolder);
            }
            if action_button(ui, "Export CSV", ButtonKind::Subtle).clicked() {
                state.pending_actions.push(UiAction::ExportCsv);
            }
            if action_button(ui, "Export Markdown", ButtonKind::Subtle).clicked() {
                state.pending_actions.push(UiAction::ExportMarkdown);
            }
        });
    });
}
