use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Role a signal plays in a layered desktop snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityLayer {
    /// Focused window receiving keyboard/mouse input.
    Primary,
    /// Uncovered secondary window (tiled sibling or picture-in-picture).
    Visible,
    /// Process currently outputting audio via WASAPI.
    Audio,
    /// Derived activity state (idle, passive media, focus lock).
    State,
}

impl ActivityLayer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Visible => "visible",
            Self::Audio => "audio",
            Self::State => "state",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "primary" => Some(Self::Primary),
            "visible" => Some(Self::Visible),
            "audio" => Some(Self::Audio),
            "state" => Some(Self::State),
            _ => None,
        }
    }
}

/// High-level presence state derived from input idle and media signals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresenceState {
    Active,
    PassiveMedia,
    Idle,
}

/// Metadata for a single captured window.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowInfo {
    pub exe: String,
    #[serde(default)]
    pub exe_path: Option<String>,
    pub title: String,
    pub pid: u32,
    pub is_fullscreen: bool,
}

/// Active audio output session tied to a process executable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AudioSession {
    pub exe: String,
    pub pid: u32,
}

/// Complete layered observation emitted by a `SignalSource`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalSnapshot {
    pub timestamp_ms: i64,
    pub primary: Option<WindowInfo>,
    pub visible: Vec<WindowInfo>,
    pub audio: Vec<AudioSession>,
    pub workspace: Option<String>,
    pub idle_ms: u64,
}

impl SignalSnapshot {
    pub fn has_active_media(&self) -> bool {
        let primary_fullscreen = self
            .primary
            .as_ref()
            .is_some_and(|window| window.is_fullscreen);
        !self.audio.is_empty() || primary_fullscreen
    }

    pub fn presence_state(&self, afk_threshold_ms: u64) -> PresenceState {
        if self.idle_ms < afk_threshold_ms {
            return PresenceState::Active;
        }

        if self.has_active_media() {
            return PresenceState::PassiveMedia;
        }

        PresenceState::Idle
    }
}

/// Coalesced time interval written to SQLite.
///
/// Storing `(start_ms, end_ms)` spans keeps disk usage compact while preserving
/// timeline precision. Strings are interned inside `priority-core::store`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySpan {
    pub start_ms: i64,
    pub end_ms: i64,
    pub layer: ActivityLayer,
    pub exe: String,
    pub title: String,
    pub workspace: Option<String>,
    pub presence: PresenceState,
}

impl ActivitySpan {
    pub fn duration_ms(&self) -> i64 {
        (self.end_ms - self.start_ms).max(0)
    }

    pub fn matches_state(&self, other: &Self) -> bool {
        self.layer == other.layer
            && self.exe == other.exe
            && self.title == other.title
            && self.workspace == other.workspace
            && self.presence == other.presence
    }
}

/// Compact readout written atomically by `priorityd` for `priority-ui`, tray, and Zebar feeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSnapshot {
    pub timestamp_ms: i64,
    pub active_exe: Option<String>,
    #[serde(default)]
    pub active_exe_path: Option<String>,
    pub active_title: Option<String>,
    pub workspace: Option<String>,
    #[serde(default)]
    pub is_fullscreen: bool,
    #[serde(default)]
    pub visible_count: usize,
    #[serde(default)]
    pub audio_exes: Vec<String>,
    pub presence: PresenceState,
}

impl LiveSnapshot {
    pub fn from_snapshot(snapshot: &SignalSnapshot, afk_threshold_ms: u64) -> Self {
        let presence = snapshot.presence_state(afk_threshold_ms);
        let (active_exe, active_exe_path, active_title, is_fullscreen) =
            match snapshot.primary.as_ref() {
                Some(window) => (
                    Some(window.exe.clone()),
                    window.exe_path.clone(),
                    Some(window.title.clone()),
                    window.is_fullscreen,
                ),
                None => (None, None, None, false),
            };
        let audio_exes = snapshot.audio.iter().map(|a| a.exe.clone()).collect();

        Self {
            timestamp_ms: snapshot.timestamp_ms,
            active_exe,
            active_exe_path,
            active_title,
            workspace: snapshot.workspace.clone(),
            is_fullscreen,
            visible_count: snapshot.visible.len(),
            audio_exes,
            presence,
        }
    }
}

/// Returns true for Windows shell/chrome host processes that should stay out of reports
/// and unassigned lists (both live and historically recorded).
pub fn is_system_noise_exe(exe: &str) -> bool {
    matches!(
        exe.to_ascii_lowercase().as_str(),
        "searchhost.exe"
            | "searchapp.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "lockapp.exe"
            | "textinputhost.exe"
            | "dwm.exe"
            | "applicationframehost.exe"
            | "priority.exe"
    )
}

/// Resolves a user-defined alias first, falling back to [`friendly_app_name`].
pub fn display_app_name(exe: &str, aliases: &BTreeMap<String, String>) -> String {
    let key = exe.to_ascii_lowercase();
    if let Some(alias) = aliases.get(&key)
        && !alias.trim().is_empty()
    {
        return alias.trim().to_owned();
    }
    friendly_app_name(exe)
}

/// Maps raw executable filenames into crisp human-readable app names for display.
pub fn friendly_app_name(exe: &str) -> String {
    let lower = exe.to_ascii_lowercase();
    let known = match lower.as_str() {
        "code.exe" => Some("VS Code"),
        "cursor.exe" => Some("Cursor"),
        "wezterm-gui.exe" | "wezterm.exe" => Some("WezTerm"),
        "windowsterminal.exe" => Some("Windows Terminal"),
        "blender.exe" => Some("Blender"),
        "brave.exe" => Some("Brave"),
        "chrome.exe" => Some("Chrome"),
        "msedge.exe" => Some("Edge"),
        "firefox.exe" => Some("Firefox"),
        "explorer.exe" => Some("File Explorer"),
        "taskmgr.exe" => Some("Task Manager"),
        "discord.exe" => Some("Discord"),
        "spotify.exe" => Some("Spotify"),
        "steam.exe" => Some("Steam"),
        "obsidian.exe" => Some("Obsidian"),
        "notion.exe" => Some("Notion"),
        "zed.exe" => Some("Zed"),
        "t3code.exe" | "t3-code.exe" => Some("T3 Code"),
        "alacritty.exe" => Some("Alacritty"),
        "powershell.exe" | "pwsh.exe" => Some("PowerShell"),
        "cmd.exe" => Some("Command Prompt"),
        _ => None,
    };
    if let Some(name) = known {
        return name.to_owned();
    }

    let stem = exe
        .strip_suffix(".exe")
        .or_else(|| exe.strip_suffix(".EXE"))
        .unwrap_or(exe);
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
        None => exe.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_prevents_false_afk() {
        let snapshot = SignalSnapshot {
            timestamp_ms: 0,
            primary: Some(WindowInfo {
                exe: "chrome.exe".to_owned(),
                exe_path: None,
                title: "Blender Tutorial - YouTube".to_owned(),
                pid: 42,
                is_fullscreen: false,
            }),
            visible: Vec::new(),
            audio: vec![AudioSession {
                exe: "chrome.exe".to_owned(),
                pid: 42,
            }],
            workspace: None,
            idle_ms: 300_000,
        };

        assert_eq!(
            snapshot.presence_state(180_000),
            PresenceState::PassiveMedia
        );
    }

    #[test]
    fn silence_and_inactivity_mark_idle() {
        let snapshot = SignalSnapshot {
            timestamp_ms: 0,
            primary: None,
            visible: Vec::new(),
            audio: Vec::new(),
            workspace: None,
            idle_ms: 300_000,
        };

        assert_eq!(snapshot.presence_state(180_000), PresenceState::Idle);
    }

    #[test]
    fn aliases_and_system_noise_filter_work_case_insensitively() {
        let mut aliases = BTreeMap::new();
        aliases.insert(
            "pathofexilesteam.exe".to_owned(),
            "Path of Exile".to_owned(),
        );
        assert_eq!(
            display_app_name("PathOfExileSteam.exe", &aliases),
            "Path of Exile"
        );
        assert_eq!(display_app_name("wezterm-gui.exe", &aliases), "WezTerm");
        assert!(is_system_noise_exe("SearchHost.exe"));
        assert!(is_system_noise_exe("ShellExperienceHost.exe"));
        assert!(!is_system_noise_exe("blender.exe"));
    }
}
