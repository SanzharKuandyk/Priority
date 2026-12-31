use priority_core::activity::SignalSnapshot;

/// Platform boundary for gathering desktop signals.
///
/// Phase 1 reads foreground window title/exe and input idle time.
/// Phase 2 layers WASAPI audio sessions, Z-order/fullscreen checks and GlazeWM IPC.
pub trait SignalSource {
    fn snapshot(&self, timestamp_ms: i64) -> SignalSnapshot;
}

#[cfg(windows)]
pub struct PlatformSignalSource;

#[cfg(windows)]
impl PlatformSignalSource {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl SignalSource for PlatformSignalSource {
    fn snapshot(&self, timestamp_ms: i64) -> SignalSnapshot {
        let primary = windows_impl::foreground_window();
        let idle_ms = windows_impl::idle_time_ms();

        SignalSnapshot {
            timestamp_ms,
            primary,
            visible: Vec::new(),
            audio: Vec::new(),
            workspace: None,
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
    use windows_sys::Win32::Foundation::{CloseHandle, HWND};
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    };

    pub fn foreground_window() -> Option<WindowInfo> {
        let hwnd: HWND = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return None;
        }

        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }

        let title = window_title(hwnd);
        let exe = process_exe_name(pid).unwrap_or_else(|| "unknown".to_owned());

        Some(WindowInfo {
            exe,
            title,
            pid,
            is_fullscreen: false,
        })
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

    fn process_exe_name(pid: u32) -> Option<String> {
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
