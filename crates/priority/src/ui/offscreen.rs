use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, ImageData, Pos2, RawInput, Rect, TextureId, epaint};
use priority_core::activity::{ActivityLayer, ActivitySpan, LiveSnapshot, PresenceState};
use priority_core::focus::{FocusMode, FocusSession, FocusSessionId, FocusStatus};
use priority_core::goal::{
    AppMode, ControlLevel, Goal, GoalGroup, GoalId, GoalKind, GoalProgress, Schedule,
};
use priority_core::report::DailyRollup;
use priority_core::rule::{
    Attribution, MatchExpr, Rule, RuleId, goal_durations_ms, unassigned_buckets,
};

use super::app::draw_shell;
use super::icons::AppIconCache;
use super::state::{GoalDraft, ReportRange, Tab, UiState};
use super::theme::{Palette, apply_theme};

struct TextureStore {
    textures: HashMap<TextureId, (usize, usize, Vec<Color32>)>,
}

impl TextureStore {
    fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    fn apply_delta(&mut self, delta: &egui::TexturesDelta) {
        for (id, deltas) in &delta.set {
            for image_delta in deltas {
                let (dw, dh, pixels) = match &image_delta.image {
                    ImageData::Color(img) => {
                        let [w, h] = img.resolution();
                        (w, h, img.pixels().to_vec())
                    }
                };
                if let Some([px, py]) = image_delta.pos {
                    if let Some((tw, th, buf)) = self.textures.get_mut(id) {
                        for y in 0..dh {
                            for x in 0..dw {
                                let dx = px + x;
                                let dy = py + y;
                                if dx < *tw && dy < *th {
                                    buf[dy * *tw + dx] = pixels[y * dw + x];
                                }
                            }
                        }
                    }
                } else {
                    self.textures.insert(*id, (dw, dh, pixels));
                }
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    fn sample(&self, id: TextureId, u: f32, v: f32) -> Color32 {
        let Some((w, h, pixels)) = self.textures.get(&id) else {
            return Color32::WHITE;
        };
        if *w == 0 || *h == 0 {
            return Color32::WHITE;
        }
        let fx = (u.clamp(0.0, 1.0) * (*w as f32 - 1.0)).max(0.0);
        let fy = (v.clamp(0.0, 1.0) * (*h as f32 - 1.0)).max(0.0);
        let x0 = (fx.floor() as usize).min(*w - 1);
        let y0 = (fy.floor() as usize).min(*h - 1);
        let x1 = (x0 + 1).min(*w - 1);
        let y1 = (y0 + 1).min(*h - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let c00 = pixels[y0 * *w + x0];
        let c10 = pixels[y0 * *w + x1];
        let c01 = pixels[y1 * *w + x0];
        let c11 = pixels[y1 * *w + x1];

        let lerp = |a: u8, b: u8, c: u8, d: u8| -> u8 {
            let top = a as f32 * (1.0 - tx) + b as f32 * tx;
            let bot = c as f32 * (1.0 - tx) + d as f32 * tx;
            (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8
        };

        Color32::from_rgba_premultiplied(
            lerp(c00.r(), c10.r(), c01.r(), c11.r()),
            lerp(c00.g(), c10.g(), c01.g(), c11.g()),
            lerp(c00.b(), c10.b(), c01.b(), c11.b()),
            lerp(c00.a(), c10.a(), c01.a(), c11.a()),
        )
    }
}

fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (p.x - a.x) * (b.y - a.y) - (p.y - a.y) * (b.x - a.x)
}

fn rasterize_mesh(
    fb: &mut [u8],
    fb_w: usize,
    fb_h: usize,
    clip: Rect,
    mesh: &epaint::Mesh,
    textures: &TextureStore,
) {
    let clip_min_x = (clip.min.x.floor() as isize).clamp(0, fb_w as isize) as usize;
    let clip_min_y = (clip.min.y.floor() as isize).clamp(0, fb_h as isize) as usize;
    let clip_max_x = (clip.max.x.ceil() as isize).clamp(0, fb_w as isize) as usize;
    let clip_max_y = (clip.max.y.ceil() as isize).clamp(0, fb_h as isize) as usize;

    for tri in mesh.indices.as_chunks::<3>().0 {
        let v0 = mesh.vertices[tri[0] as usize];
        let v1 = mesh.vertices[tri[1] as usize];
        let v2 = mesh.vertices[tri[2] as usize];

        let area = edge(v0.pos, v1.pos, v2.pos);
        if area.abs() < 1e-4 {
            continue;
        }
        let inv_area = 1.0 / area;

        let min_x = (v0.pos.x.min(v1.pos.x).min(v2.pos.x).floor() as isize)
            .clamp(clip_min_x as isize, clip_max_x as isize) as usize;
        let max_x = (v0.pos.x.max(v1.pos.x).max(v2.pos.x).ceil() as isize)
            .clamp(clip_min_x as isize, clip_max_x as isize) as usize;
        let min_y = (v0.pos.y.min(v1.pos.y).min(v2.pos.y).floor() as isize)
            .clamp(clip_min_y as isize, clip_max_y as isize) as usize;
        let max_y = (v0.pos.y.max(v1.pos.y).max(v2.pos.y).ceil() as isize)
            .clamp(clip_min_y as isize, clip_max_y as isize) as usize;

        let uniform_color = v0.color == v1.color && v1.color == v2.color;
        let white_uv = v0.uv == Pos2::ZERO && v1.uv == Pos2::ZERO && v2.uv == Pos2::ZERO;

        for y in min_y..max_y {
            let py = y as f32 + 0.5;
            for x in min_x..max_x {
                let p = Pos2::new(x as f32 + 0.5, py);
                let w0 = edge(v1.pos, v2.pos, p) * inv_area;
                let w1 = edge(v2.pos, v0.pos, p) * inv_area;
                let w2 = edge(v0.pos, v1.pos, p) * inv_area;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }

                let vc = if uniform_color {
                    v0.color
                } else {
                    Color32::from_rgba_premultiplied(
                        (v0.color.r() as f32 * w0
                            + v1.color.r() as f32 * w1
                            + v2.color.r() as f32 * w2)
                            .clamp(0.0, 255.0) as u8,
                        (v0.color.g() as f32 * w0
                            + v1.color.g() as f32 * w1
                            + v2.color.g() as f32 * w2)
                            .clamp(0.0, 255.0) as u8,
                        (v0.color.b() as f32 * w0
                            + v1.color.b() as f32 * w1
                            + v2.color.b() as f32 * w2)
                            .clamp(0.0, 255.0) as u8,
                        (v0.color.a() as f32 * w0
                            + v1.color.a() as f32 * w1
                            + v2.color.a() as f32 * w2)
                            .clamp(0.0, 255.0) as u8,
                    )
                };

                let tc = if white_uv {
                    Color32::WHITE
                } else {
                    let u = v0.uv.x * w0 + v1.uv.x * w1 + v2.uv.x * w2;
                    let v = v0.uv.y * w0 + v1.uv.y * w1 + v2.uv.y * w2;
                    textures.sample(mesh.texture_id, u, v)
                };

                // Both `vc` and `tc` are premultiplied RGBA; modulate and Porter-Duff Over.
                let sr = (vc.r() as f32 * tc.r() as f32) / 255.0;
                let sg = (vc.g() as f32 * tc.g() as f32) / 255.0;
                let sb = (vc.b() as f32 * tc.b() as f32) / 255.0;
                let sa = (vc.a() as f32 * tc.a() as f32) / (255.0 * 255.0);
                let inv_a = 1.0 - sa;

                let idx = (y * fb_w + x) * 4;
                fb[idx] = (sr + fb[idx] as f32 * inv_a).clamp(0.0, 255.0) as u8;
                fb[idx + 1] = (sg + fb[idx + 1] as f32 * inv_a).clamp(0.0, 255.0) as u8;
                fb[idx + 2] = (sb + fb[idx + 2] as f32 * inv_a).clamp(0.0, 255.0) as u8;
                fb[idx + 3] = 255;
            }
        }
    }
}

fn render_state_to_png(
    state: &mut UiState,
    width: usize,
    height: usize,
    scroll_y: f32,
    out_path: &Path,
) {
    let ctx = egui::Context::default();
    apply_theme(&ctx);
    let mut textures = TextureStore::new();
    let mut icons = AppIconCache::new();

    let base_input = RawInput {
        screen_rect: Some(Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(width as f32, height as f32),
        )),
        ..Default::default()
    };

    // Run frames so fonts, icon textures, and scroll/layout measurements settle cleanly.
    let mut final_primitives = Vec::new();
    let frames = if scroll_y > 0.0 { 5 } else { 3 };
    for frame_idx in 0..frames {
        let mut input = base_input.clone();
        if scroll_y > 0.0 && frame_idx == 2 {
            input.events.push(egui::Event::PointerMoved(Pos2::new(
                width as f32 * 0.5,
                height as f32 * 0.5,
            )));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -scroll_y),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let output = ctx.run_ui(input, |ui| {
            draw_shell(ui, state, &mut icons);
        });
        textures.apply_delta(&output.textures_delta);
        final_primitives = ctx.tessellate(output.shapes, 1.0);
    }

    let mut fb = vec![0u8; width * height * 4];
    for px in fb.as_chunks_mut::<4>().0 {
        px[0] = Palette::BG.r();
        px[1] = Palette::BG.g();
        px[2] = Palette::BG.b();
        px[3] = 255;
    }

    for clipped in &final_primitives {
        if let epaint::Primitive::Mesh(mesh) = &clipped.primitive {
            rasterize_mesh(&mut fb, width, height, clipped.clip_rect, mesh, &textures);
        }
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).expect("create screenshot dir");
    }
    let file = File::create(out_path).expect("create png");
    let mut encoder = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("write png header");
    writer.write_image_data(&fb).expect("write png pixels");
}

fn synthetic_state(tab: Tab) -> UiState {
    let h = 3_600_000i64;
    let m = 60_000i64;
    let day_start = 20_000 * 24 * h;
    let now_ms = day_start + 10 * h + 45 * m;

    let mut state = UiState::empty(PathBuf::from("synthetic.db"), 4, 5 * 3_600);
    state.active_tab = tab;
    state.report_range = ReportRange::Week;
    state.now_ms = now_ms;
    state.day_start_ms = day_start;
    state.daemon_running = true;
    state.startup_enabled = true;

    let goals = vec![
        Goal {
            id: GoalId(1),
            name: "Coding".to_owned(),
            group: GoalGroup::Build,
            kind: GoalKind::Target,
            target_mins: 150,
            min_streak_mins: Some(30),
            schedule: Schedule::default(),
            control: ControlLevel::Gentle,
            priority: 20,
            archived: false,
        },
        Goal {
            id: GoalId(2),
            name: "Blender".to_owned(),
            group: GoalGroup::Project,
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
    ];

    let rules = vec![
        Rule {
            id: RuleId(1),
            goal_id: GoalId(1),
            matcher: MatchExpr::ExeEquals {
                value: "wezterm-gui.exe".to_owned(),
            },
            attribution: Attribution::Exclusive,
            priority: 10,
        },
        Rule {
            id: RuleId(2),
            goal_id: GoalId(1),
            matcher: MatchExpr::ExeEquals {
                value: "code.exe".to_owned(),
            },
            attribution: Attribution::Exclusive,
            priority: 10,
        },
        Rule {
            id: RuleId(3),
            goal_id: GoalId(2),
            matcher: MatchExpr::ExeEquals {
                value: "blender.exe".to_owned(),
            },
            attribution: Attribution::Exclusive,
            priority: 10,
        },
        Rule {
            id: RuleId(4),
            goal_id: GoalId(3),
            matcher: MatchExpr::TitleContains {
                value: "tutorial".to_owned(),
            },
            attribution: Attribution::CoCount,
            priority: 10,
        },
        Rule {
            id: RuleId(5),
            goal_id: GoalId(4),
            matcher: MatchExpr::ExeEquals {
                value: "PathOfExileSteam.exe".to_owned(),
            },
            attribution: Attribution::Exclusive,
            priority: 10,
        },
    ];

    // Pick real installed system/user exe paths if present so real Windows icons appear.
    for (exe, paths) in [
        (
            "wezterm-gui.exe",
            &[
                r"C:\Program Files\WezTerm\wezterm-gui.exe",
                r"C:\Windows\System32\cmd.exe",
            ][..],
        ),
        (
            "brave.exe",
            &[
                r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
                r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe",
            ][..],
        ),
        (
            "code.exe",
            &[
                r"C:\Program Files\Microsoft VS Code\Code.exe",
                r"C:\Windows\System32\notepad.exe",
            ][..],
        ),
    ] {
        if let Some(p) = paths.iter().find(|p| Path::new(p).exists()) {
            state
                .app_paths
                .insert(exe.to_ascii_lowercase(), (*p).to_owned());
        }
    }

    let today_spans = vec![
        ActivitySpan {
            start_ms: day_start + 5 * h,
            end_ms: day_start + 6 * h + 45 * m,
            layer: ActivityLayer::Primary,
            exe: "wezterm-gui.exe".to_owned(),
            title: "C:\\Projects\\Priority - cargo build --release".to_owned(),
            workspace: Some("1".to_owned()),
            presence: PresenceState::Active,
        },
        ActivitySpan {
            start_ms: day_start + 6 * h + 45 * m,
            end_ms: day_start + 7 * h + 25 * m,
            layer: ActivityLayer::Primary,
            exe: "code.exe".to_owned(),
            title: "components.rs - Priority".to_owned(),
            workspace: Some("1".to_owned()),
            presence: PresenceState::Active,
        },
        ActivitySpan {
            start_ms: day_start + 7 * h + 30 * m,
            end_ms: day_start + 8 * h + 12 * m,
            layer: ActivityLayer::Primary,
            exe: "blender.exe".to_owned(),
            title: "mecha_arm.blend - Blender".to_owned(),
            workspace: Some("3".to_owned()),
            presence: PresenceState::Active,
        },
        ActivitySpan {
            start_ms: day_start + 7 * h + 30 * m,
            end_ms: day_start + 8 * h + 12 * m,
            layer: ActivityLayer::Visible,
            exe: "brave.exe".to_owned(),
            title: "Hard-surface topology tutorial - YouTube".to_owned(),
            workspace: Some("3".to_owned()),
            presence: PresenceState::Active,
        },
        ActivitySpan {
            start_ms: day_start + 7 * h + 30 * m,
            end_ms: day_start + 8 * h + 12 * m,
            layer: ActivityLayer::Audio,
            exe: "brave.exe".to_owned(),
            title: String::new(),
            workspace: Some("3".to_owned()),
            presence: PresenceState::Active,
        },
        ActivitySpan {
            start_ms: day_start + 8 * h + 15 * m,
            end_ms: day_start + 8 * h + 45 * m,
            layer: ActivityLayer::Primary,
            exe: "brave.exe".to_owned(),
            title: "Geometry nodes tutorial - YouTube".to_owned(),
            workspace: Some("2".to_owned()),
            presence: PresenceState::PassiveMedia,
        },
        ActivitySpan {
            start_ms: day_start + 9 * h,
            end_ms: day_start + 9 * h + 55 * m,
            layer: ActivityLayer::Primary,
            exe: "PathOfExileSteam.exe".to_owned(),
            title: "Path of Exile".to_owned(),
            workspace: Some("4".to_owned()),
            presence: PresenceState::Active,
        },
        ActivitySpan {
            start_ms: day_start + 10 * h,
            end_ms: day_start + 10 * h + 22 * m,
            layer: ActivityLayer::Primary,
            exe: "brave.exe".to_owned(),
            title: "GitHub - Priority Releases".to_owned(),
            workspace: Some("2".to_owned()),
            presence: PresenceState::Active,
        },
        ActivitySpan {
            start_ms: day_start + 10 * h + 25 * m,
            end_ms: day_start + 10 * h + 40 * m,
            layer: ActivityLayer::State,
            exe: "idle".to_owned(),
            title: "AFK".to_owned(),
            workspace: None,
            presence: PresenceState::Idle,
        },
    ];

    let mut range_spans = today_spans.clone();
    for offset in 1..=5i64 {
        let ds = day_start - offset * 24 * h;
        range_spans.push(ActivitySpan {
            start_ms: ds + 5 * h,
            end_ms: ds + 7 * h + 20 * m,
            layer: ActivityLayer::Primary,
            exe: "wezterm-gui.exe".to_owned(),
            title: "Priority".to_owned(),
            workspace: Some("1".to_owned()),
            presence: PresenceState::Active,
        });
        range_spans.push(ActivitySpan {
            start_ms: ds + 9 * h,
            end_ms: ds + 10 * h + 15 * m,
            layer: ActivityLayer::Primary,
            exe: "blender.exe".to_owned(),
            title: "doughnut.blend".to_owned(),
            workspace: Some("3".to_owned()),
            presence: PresenceState::Active,
        });
        range_spans.push(ActivitySpan {
            start_ms: ds + 14 * h,
            end_ms: ds + 15 * h + 10 * m,
            layer: ActivityLayer::Primary,
            exe: "PathOfExileSteam.exe".to_owned(),
            title: "Path of Exile".to_owned(),
            workspace: Some("4".to_owned()),
            presence: PresenceState::Active,
        });
    }

    let totals = goal_durations_ms(&today_spans, &rules, None);
    let streaks = BTreeMap::from([(GoalId(1), 6u32), (GoalId(2), 5u32), (GoalId(3), 3u32)]);
    let progress = goals
        .iter()
        .map(|g| {
            let ms = totals.get(&g.id).copied().unwrap_or(0);
            let streak = streaks.get(&g.id).copied().unwrap_or(0);
            GoalProgress::evaluate(g, ms, streak, g.id == GoalId(1), AppMode::Normal)
        })
        .collect();

    state.live = Some(LiveSnapshot {
        timestamp_ms: now_ms,
        active_exe: Some("wezterm-gui.exe".to_owned()),
        active_exe_path: state.app_paths.get("wezterm-gui.exe").cloned(),
        active_title: Some("C:\\Projects\\Priority - cargo build --release".to_owned()),
        workspace: Some("1".to_owned()),
        is_fullscreen: false,
        visible_count: 2,
        audio_exes: vec!["brave.exe".to_owned()],
        presence: PresenceState::Active,
    });
    state.unassigned = unassigned_buckets(&today_spans, &rules);
    state.range_rollups = vec![
        DailyRollup {
            day_index: 20_000,
            goal_id: None,
            exe: "wezterm-gui.exe".to_owned(),
            total_ms: 13 * h,
            active_ms: 13 * h,
            passive_media_ms: 0,
        },
        DailyRollup {
            day_index: 20_000,
            goal_id: None,
            exe: "blender.exe".to_owned(),
            total_ms: 7 * h,
            active_ms: 7 * h,
            passive_media_ms: 0,
        },
        DailyRollup {
            day_index: 20_000,
            goal_id: None,
            exe: "PathOfExileSteam.exe".to_owned(),
            total_ms: 6 * h + 45 * m,
            active_ms: 6 * h + 45 * m,
            passive_media_ms: 0,
        },
        DailyRollup {
            day_index: 20_000,
            goal_id: None,
            exe: "brave.exe".to_owned(),
            total_ms: 4 * h + 12 * m,
            active_ms: 3 * h + 12 * m,
            passive_media_ms: h,
        },
    ];
    state.recent_sessions = vec![
        FocusSession {
            id: FocusSessionId(1),
            goal_id: GoalId(1),
            mode: FocusMode::Countdown { target_mins: 45 },
            status: FocusStatus::Completed,
            started_ms: day_start + 5 * h,
            ended_ms: Some(day_start + 5 * h + 45 * m),
            note: "Built shared egui component library and charts".to_owned(),
            aligned_ms: 43 * m,
            distraction_ms: 2 * m,
        },
        FocusSession {
            id: FocusSessionId(2),
            goal_id: GoalId(2),
            mode: FocusMode::Flowtime,
            status: FocusStatus::Completed,
            started_ms: day_start + 7 * h + 30 * m,
            ended_ms: Some(day_start + 8 * h + 12 * m),
            note: "Blocked elbow joint & bevel modifiers".to_owned(),
            aligned_ms: 39 * m,
            distraction_ms: 3 * m,
        },
    ];
    state.selected_goal = Some(GoalId(1));
    state.goal_draft = GoalDraft::from_goal(&goals[0]);
    state.focus_goal_id = Some(GoalId(1));
    state.goals = goals;
    state.rules = rules;
    state.progress = progress;
    state.goal_streaks = streaks;
    state.today_spans = today_spans;
    state.recent_spans = range_spans.clone();
    state.range_spans = range_spans;
    state.ignored_apps.insert("taskmgr.exe".to_owned());
    state.app_aliases.insert(
        "pathofexilesteam.exe".to_owned(),
        "Path of Exile".to_owned(),
    );
    state
}

/// Renders all four Priority views completely offscreen (zero window opened) at both
/// wide desktop (`1200x820`) and GlazeWM half-screen (`780x960`) sizes.
///
/// Run with: `cargo test -p priority render_ui_offscreen -- --ignored`
#[test]
#[ignore]
fn render_ui_offscreen() {
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("priority-ui");

    for (suffix, w, h) in [("wide", 1200, 820), ("half", 780, 960)] {
        for (tab, name) in [
            (Tab::Today, "today"),
            (Tab::Timeline, "timeline"),
            (Tab::Goals, "goals"),
            (Tab::Insights, "insights"),
            (Tab::Settings, "settings"),
        ] {
            let mut state = synthetic_state(tab);
            if tab == Tab::Today && suffix == "wide" {
                state.status_message = Some("Disabled Start with Windows.".to_owned());
            }
            let path = out_dir.join(format!("{name}-{suffix}.png"));
            render_state_to_png(&mut state, w, h, 0.0, &path);
        }
    }

    // Verify scrolled states clip cleanly beneath the top bar with zero bleed-over.
    for (tab, name, scroll_y) in [
        (Tab::Today, "today", 95.0),
        (Tab::Timeline, "timeline", 110.0),
        (Tab::Insights, "insights", 95.0),
    ] {
        let mut state = synthetic_state(tab);
        let path = out_dir.join(format!("{name}-scrolled.png"));
        render_state_to_png(&mut state, 900, 760, scroll_y, &path);
    }
}
