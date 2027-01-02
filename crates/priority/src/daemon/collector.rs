use std::sync::Mutex;
use std::time::{Duration, Instant};

use priority_core::activity::SignalSnapshot;

use crate::daemon::audio;
use crate::daemon::glazewm;

const GLAZEWM_POLL_INTERVAL: Duration = Duration::from_secs(3);

/// Platform boundary for gathering layered desktop signals.
pub trait SignalSource {
    fn snapshot(&self, timestamp_ms: i64) -> SignalSnapshot;
}

#[cfg(windows)]
pub struct PlatformSignalSource {
    wm_cache: Mutex<(Option<Instant>, Option<String>, bool)>,
}

#[cfg(windows)]
impl PlatformSignalSource {
    pub fn new() -> Self {
        Self {
            wm_cache: Mutex::new((None, None, true)),
        }
    }

    fn cached_workspace(&self) -> Option<String> {
        let Ok(mut cache) = self.wm_cache.lock() else {
            return None;
        };

        let retry_after = if cache.2 {
            GLAZEWM_POLL_INTERVAL
        } else {
            Duration::from_secs(15)
        };
        if let Some(last) = cache.0
            && last.elapsed() < retry_after
        {
            return cache.1.clone();
        }

        let ws = glazewm::query_focused_workspace();
        cache.0 = Some(Instant::now());
        cache.2 = ws.is_some();
        cache.1 = ws.clone();
        ws
    }
}

#[cfg(windows)]
impl SignalSource for PlatformSignalSource {
    fn snapshot(&self, timestamp_ms: i64) -> SignalSnapshot {
        let (primary, primary_hwnd) = windows_impl::foreground_window();
        let visible = windows_impl::visible_secondary_windows(primary_hwnd, 6);
        let audio_sessions = audio::active_audio_sessions(windows_impl::process_exe_name);
        let idle_ms = windows_impl::idle_time_ms();
        let workspace = self.cached_workspace();

        SignalSnapshot {
            timestamp_ms,
            primary,
            visible,
            audio: audio_sessions,
            workspace,
            idle_ms,
        }
    }
}

#[cfg(not(windows))]
pub struct PlatformSignalSource;

#[cfg(not(windows))]
impl PlatformSignalSource {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(not(windows))]
impl SignalSource for PlatformSignalSource {
    fn snapshot(&self, timestamp_ms: i64) -> SignalSnapshot {
        SignalSnapshot {
            timestamp_ms,
            primary: None,
            visible: Vec::new(),
            audio: Vec::new(),
            workspace: None,
            idle_ms: 0,
        }
    }
}

#[cfg(windows)]
mod windows_impl {
    use std::path::Path;

    use priority_core::activity::WindowInfo;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow,
        GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_CAPTION, WS_EX_TOOLWINDOW,
    };
    use windows_sys::core::BOOL;

    const MIN_VISIBLE_SIDE_PX: i32 = 160;

    /// Transient Windows shell processes that briefly grab focus during taskbar clicks,
    /// Start menu popups, or tiling workspace switches and should never pollute activity logs.
    const IGNORED_SHELL_EXES: &[&str] = &[
        "searchhost.exe",
        "searchapp.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "shellhost.exe",
        "lockapp.exe",
        "textinputhost.exe",
        "dwm.exe",
        "csrss.exe",
        "applicationframehost.exe",
    ];

    pub fn foreground_window() -> (Option<WindowInfo>, HWND) {
        let hwnd: HWND = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return (None, std::ptr::null_mut());
        }

        match build_window_info(hwnd) {
            Some(info) => (Some(info), hwnd),
            None => (None, std::ptr::null_mut()),
        }
    }

    /// Lists up to `limit` top-level visible, non-minimized secondary windows not fully covered
    /// by the primary window (captures tiled GlazeWM siblings and PiP windows).
    pub fn visible_secondary_windows(primary: HWND, limit: usize) -> Vec<WindowInfo> {
        let mut primary_rect = RECT::default();
        let has_primary_rect =
            !primary.is_null() && unsafe { GetWindowRect(primary, &mut primary_rect) } != 0;

        let mut collector = VisibleCollector {
            primary,
            primary_rect: has_primary_rect.then_some(primary_rect),
            limit,
            found: Vec::with_capacity(limit),
        };

        unsafe {
            EnumWindows(
                Some(enum_visible_proc),
                (&mut collector as *mut VisibleCollector) as LPARAM,
            );
        }

        collector.found
    }

    struct VisibleCollector {
        primary: HWND,
        primary_rect: Option<RECT>,
        limit: usize,
        found: Vec<WindowInfo>,
    }

    unsafe extern "system" fn enum_visible_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let collector = unsafe { &mut *(lparam as *mut VisibleCollector) };
        if collector.found.len() >= collector.limit {
            return 0;
        }
        if hwnd.is_null() || hwnd == collector.primary {
            return 1;
        }
        if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
            return 1;
        }

        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if (ex_style & WS_EX_TOOLWINDOW) != 0 {
            return 1;
        }

        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return 1;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width < MIN_VISIBLE_SIDE_PX || height < MIN_VISIBLE_SIDE_PX {
            return 1;
        }

        if let Some(p_rect) = collector.primary_rect
            && rect_contains(&p_rect, &rect)
        {
            return 1;
        }

        if let Some(info) = build_window_info(hwnd)
            && !info.title.is_empty()
            && !info.exe.eq_ignore_ascii_case("priority.exe")
        {
            collector.found.push(info);
        }
        1
    }

    fn build_window_info(hwnd: HWND) -> Option<WindowInfo> {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }

        let class_name = window_class_name(hwnd);
        let (mut exe, mut exe_path) = process_exe_info(pid)?;

        // Unwrap UWP / Store apps hosted inside ApplicationFrameHost.exe.
        if exe.eq_ignore_ascii_case("applicationframehost.exe")
            && let Some(child_pid) = find_uwp_child_pid(hwnd, pid)
            && let Some((child_exe, child_path)) = process_exe_info(child_pid)
        {
            pid = child_pid;
            exe = child_exe;
            exe_path = child_path;
        }

        // Only treat explorer.exe as an app when it is an actual File Explorer window
        // (CabinetWClass), ignoring desktop/taskbar/tray/switcher chrome.
        if exe.eq_ignore_ascii_case("explorer.exe") && class_name != "CabinetWClass" {
            return None;
        }

        let lower = exe.to_ascii_lowercase();
        if IGNORED_SHELL_EXES.contains(&lower.as_str()) {
            return None;
        }

        let title = window_title(hwnd);
        let is_fullscreen = is_window_fullscreen(hwnd);

        Some(WindowInfo {
            exe,
            exe_path: Some(exe_path),
            title,
            pid,
            is_fullscreen,
        })
    }

    struct UwpChildSearch {
        host_pid: u32,
        found_pid: Option<u32>,
    }

    fn find_uwp_child_pid(parent: HWND, host_pid: u32) -> Option<u32> {
        let mut search = UwpChildSearch {
            host_pid,
            found_pid: None,
        };
        unsafe {
            EnumChildWindows(
                parent,
                Some(enum_uwp_child_proc),
                (&mut search as *mut UwpChildSearch) as LPARAM,
            );
        }
        search.found_pid
    }

    unsafe extern "system" fn enum_uwp_child_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam as *mut UwpChildSearch) };
        let mut child_pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut child_pid);
        }
        if child_pid != 0 && child_pid != search.host_pid {
            search.found_pid = Some(child_pid);
            return 0;
        }
        1
    }

    /// Distinguishes genuine borderless/D3D fullscreen games & video from tiled/maximized windows
    /// (such as GlazeWM tiles filling a monitor without a taskbar).
    fn is_window_fullscreen(hwnd: HWND) -> bool {
        let mut qstate = 0i32;
        if unsafe { SHQueryUserNotificationState(&mut qstate) } == 0
            && (qstate == QUNS_RUNNING_D3D_FULL_SCREEN || qstate == QUNS_BUSY)
        {
            return true;
        }

        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        let has_caption = (style & WS_CAPTION) == WS_CAPTION;
        if has_caption {
            return false;
        }

        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return false;
        }

        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if monitor.is_null() {
            return false;
        }

        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return false;
        }

        let m = info.rcMonitor;
        rect.left <= m.left && rect.top <= m.top && rect.right >= m.right && rect.bottom >= m.bottom
    }

    fn rect_contains(outer: &RECT, inner: &RECT) -> bool {
        outer.left <= inner.left
            && outer.top <= inner.top
            && outer.right >= inner.right
            && outer.bottom >= inner.bottom
    }

    pub fn idle_time_ms() -> u64 {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        let ok = unsafe { GetLastInputInfo(&mut info) };
        if ok == 0 {
            return 0;
        }

        let now = unsafe { GetTickCount() };
        u64::from(now.wrapping_sub(info.dwTime))
    }

    fn window_title(hwnd: HWND) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }

        let mut buf = vec![0u16; len as usize + 1];
        let written = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if written <= 0 {
            return String::new();
        }

        String::from_utf16_lossy(&buf[..written as usize])
    }

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let written = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if written <= 0 {
            return String::new();
        }

        String::from_utf16_lossy(&buf[..written as usize])
    }

    pub fn process_exe_name(pid: u32) -> Option<String> {
        process_exe_info(pid).map(|(name, _)| name)
    }

    fn process_exe_info(pid: u32) -> Option<(String, String)> {
        if pid == 0 {
            return None;
        }

        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }

        let mut buf = vec![0u16; 512];
        let mut size = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size) };
        unsafe {
            CloseHandle(handle);
        }

        if ok == 0 || size == 0 {
            return None;
        }

        let full = String::from_utf16_lossy(&buf[..size as usize]);
        let name = Path::new(&full)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())?;
        Some((name, full))
    }
}
