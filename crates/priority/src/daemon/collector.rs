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
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongW, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        WS_EX_TOOLWINDOW,
    };
    use windows_sys::core::BOOL;

    const MIN_VISIBLE_SIDE_PX: i32 = 160;

    pub fn foreground_window() -> (Option<WindowInfo>, HWND) {
        let hwnd: HWND = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return (None, std::ptr::null_mut());
        }

        let info = build_window_info(hwnd);
        (Some(info), hwnd)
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

        let title = window_title(hwnd);
        if title.is_empty() {
            return 1;
        }

        collector.found.push(build_window_info(hwnd));
        1
    }

    fn build_window_info(hwnd: HWND) -> WindowInfo {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        let title = window_title(hwnd);
        let exe = process_exe_name(pid).unwrap_or_else(|| "unknown".to_owned());
        let is_fullscreen = is_window_fullscreen(hwnd);

        WindowInfo {
            exe,
            title,
            pid,
            is_fullscreen,
        }
    }

    fn is_window_fullscreen(hwnd: HWND) -> bool {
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

    pub fn process_exe_name(pid: u32) -> Option<String> {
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
        Path::new(&full)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    }
}
