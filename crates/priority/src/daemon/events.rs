use std::collections::BTreeSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use priority_core::activity::LiveSnapshot;
use priority_core::config::Settings;
use priority_core::store::Store;

use crate::daemon::collector::SignalSource;
use crate::daemon::ipc::write_live_snapshot;
use crate::daemon::tracker::Tracker;

pub struct DaemonState<'a, S: SignalSource> {
    settings: &'a Settings,
    store: &'a mut Store,
    source: &'a S,
    tracker: Tracker,
    live_path: &'a Path,
    tz_offset_secs: i64,
    last_flush_ms: i64,
    last_live: Option<LiveSnapshot>,
    recorded_paths: BTreeSet<String>,
}

impl<'a, S: SignalSource> DaemonState<'a, S> {
    pub fn new(
        settings: &'a Settings,
        store: &'a mut Store,
        source: &'a S,
        live_path: &'a Path,
        tz_offset_secs: i64,
    ) -> Self {
        let now_ms = current_epoch_ms();
        Self {
            settings,
            store,
            source,
            tracker: Tracker::new(settings.afk_threshold_ms()),
            live_path,
            tz_offset_secs,
            last_flush_ms: now_ms,
            last_live: None,
            recorded_paths: BTreeSet::new(),
        }
    }

    pub fn capture(&mut self, force_checkpoint: bool) {
        let now_ms = current_epoch_ms();
        let mut snapshot = self.source.snapshot(now_ms);

        // Remember executable paths for Windows icon extraction in the UI.
        if let Some(window) = snapshot.primary.as_ref()
            && let Some(path) = window.exe_path.as_deref()
        {
            self.record_app_path(&window.exe, path);
        }
        for window in &snapshot.visible {
            if let Some(path) = window.exe_path.as_deref() {
                self.record_app_path(&window.exe, path);
            }
        }

        // Ignore Priority's own window or filtered transient OS shell chrome so checking the
        // dashboard or switching workspaces doesn't overwrite the real active app.
        let ignore_primary = snapshot
            .primary
            .as_ref()
            .is_none_or(|w| w.exe.eq_ignore_ascii_case("priority.exe"));
        if ignore_primary {
            snapshot.primary = None;
            if let Some(prev) = self.last_live.as_ref()
                && let Some(exe) = prev.active_exe.as_ref()
            {
                snapshot.primary = Some(priority_core::activity::WindowInfo {
                    exe: exe.clone(),
                    exe_path: prev.active_exe_path.clone(),
                    title: prev.active_title.clone().unwrap_or_default(),
                    pid: 0,
                    is_fullscreen: prev.is_fullscreen,
                });
            }
        }

        if !ignore_primary {
            self.tracker.ingest(&snapshot);
        }

        let live = LiveSnapshot::from_snapshot(&snapshot, self.settings.afk_threshold_ms());
        let state_changed = self.last_live.as_ref().is_none_or(|prev| {
            prev.active_exe != live.active_exe
                || prev.active_title != live.active_title
                || prev.workspace != live.workspace
                || prev.is_fullscreen != live.is_fullscreen
                || prev.visible_count != live.visible_count
                || prev.audio_exes != live.audio_exes
                || prev.presence != live.presence
        });

        let flush_due =
            (now_ms - self.last_flush_ms) >= (self.settings.flush_interval_secs as i64 * 1_000);

        if force_checkpoint || flush_due {
            let spans = self.tracker.checkpoint(now_ms);
            self.flush_spans(&spans);
            self.last_flush_ms = now_ms;
        } else {
            let completed = self.tracker.drain_finished();
            self.flush_spans(&completed);
        }

        if state_changed || flush_due {
            if let Err(err) = write_live_snapshot(self.live_path, &live) {
                eprintln!("failed to write live snapshot: {err}");
            }
            self.last_live = Some(live);
        }
    }

    pub fn shutdown(&mut self) {
        let now_ms = current_epoch_ms();
        let spans = self.tracker.finish_all(now_ms);
        self.flush_spans(&spans);
        let _ = std::fs::remove_file(self.live_path);
    }

    fn record_app_path(&mut self, exe: &str, path: &str) {
        let key = exe.to_ascii_lowercase();
        if self.recorded_paths.insert(key) {
            let _ = self.store.upsert_app_path(exe, path);
        }
    }

    fn flush_spans(&mut self, spans: &[priority_core::activity::ActivitySpan]) {
        if spans.is_empty() {
            return;
        }

        if let Err(err) =
            self.store
                .insert_spans(spans, self.tz_offset_secs, self.settings.day_rollover_hour)
        {
            eprintln!("failed to persist {} span(s): {err}", spans.len());
        }
    }
}

pub fn current_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(windows)]
pub fn run_event_loop<S: SignalSource>(daemon: &mut DaemonState<'_, S>, aux_interval_ms: u64) {
    windows_loop::run(daemon, aux_interval_ms);
}

#[cfg(not(windows))]
pub fn run_event_loop<S: SignalSource>(daemon: &mut DaemonState<'_, S>, _aux_interval_ms: u64) {
    daemon.capture(true);
    daemon.shutdown();
}

#[cfg(windows)]
mod windows_loop {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use windows_sys::Win32::Foundation::{CloseHandle, HWND, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    use windows_sys::Win32::System::Threading::{
        CreateEventW, GetCurrentThreadId, INFINITE, ResetEvent,
    };
    use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, EVENT_OBJECT_NAMECHANGE, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow,
        KillTimer, MSG, MsgWaitForMultipleObjects, OBJID_WINDOW, PM_REMOVE, PeekMessageW,
        PostThreadMessageW, QS_ALLINPUT, SetTimer, TranslateMessage, WINEVENT_OUTOFCONTEXT,
        WINEVENT_SKIPOWNPROCESS, WM_APP, WM_QUIT, WM_TIMER,
    };

    use crate::daemon::collector::SignalSource;
    use crate::daemon::events::DaemonState;

    const TIMER_ID: usize = 1;
    const WM_APP_SIGNAL: u32 = WM_APP + 1;
    const STOP_EVENT_NAME: &str = "Local\\PriorityDaemonStopEvent";

    static LOOP_THREAD_ID: AtomicU32 = AtomicU32::new(0);
    static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

    pub fn run<S: SignalSource>(daemon: &mut DaemonState<'_, S>, aux_interval_ms: u64) {
        let thread_id = unsafe { GetCurrentThreadId() };
        LOOP_THREAD_ID.store(thread_id, Ordering::SeqCst);
        SHUTDOWN_REQUESTED.store(false, Ordering::SeqCst);

        unsafe {
            SetConsoleCtrlHandler(Some(ctrl_handler), 1);
        }

        let stop_wide: Vec<u16> = OsStr::new(STOP_EVENT_NAME)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let stop_event = unsafe { CreateEventW(std::ptr::null(), 1, 0, stop_wide.as_ptr()) };
        if !stop_event.is_null() {
            unsafe {
                ResetEvent(stop_event);
            }
        }

        // Capture immediately on startup so the active session starts right away.
        daemon.capture(false);

        let fg_hook = install_hook(EVENT_SYSTEM_FOREGROUND);
        let title_hook = install_hook(EVENT_OBJECT_NAMECHANGE);
        let timer =
            unsafe { SetTimer(std::ptr::null_mut(), TIMER_ID, aux_interval_ms as u32, None) };

        let mut msg = MSG::default();
        'main: while !SHUTDOWN_REQUESTED.load(Ordering::Relaxed) {
            let wait = if !stop_event.is_null() {
                unsafe { MsgWaitForMultipleObjects(1, &stop_event, 0, INFINITE, QS_ALLINPUT) }
            } else {
                WAIT_OBJECT_0 + 1
            };

            // Named stop event fired (--stop-daemon or UI "Stop Tracker").
            if !stop_event.is_null() && wait == WAIT_OBJECT_0 {
                break 'main;
            }

            while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == WM_QUIT {
                    break 'main;
                }

                if msg.message == WM_TIMER || msg.message == WM_APP_SIGNAL {
                    daemon.capture(false);
                    continue;
                }

                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        if timer != 0 {
            unsafe {
                KillTimer(std::ptr::null_mut(), timer);
            }
        }
        unhook(fg_hook);
        unhook(title_hook);
        if !stop_event.is_null() {
            unsafe {
                CloseHandle(stop_event);
            }
        }

        daemon.shutdown();
    }

    fn install_hook(event: u32) -> HWINEVENTHOOK {
        unsafe {
            SetWinEventHook(
                event,
                event,
                std::ptr::null_mut(),
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        }
    }

    fn unhook(hook: HWINEVENTHOOK) {
        if !hook.is_null() {
            unsafe {
                UnhookWinEvent(hook);
            }
        }
    }

    unsafe extern "system" fn win_event_proc(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        _id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        if SHUTDOWN_REQUESTED.load(Ordering::Relaxed) || hwnd.is_null() {
            return;
        }

        if event == EVENT_OBJECT_NAMECHANGE {
            if id_object != OBJID_WINDOW {
                return;
            }
            let foreground = unsafe { GetForegroundWindow() };
            if hwnd != foreground {
                return;
            }
        }

        let thread_id = LOOP_THREAD_ID.load(Ordering::Relaxed);
        if thread_id != 0 {
            unsafe {
                PostThreadMessageW(thread_id, WM_APP_SIGNAL, 0, 0);
            }
        }
    }

    unsafe extern "system" fn ctrl_handler(_ctrl_type: u32) -> i32 {
        SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
        let thread_id = LOOP_THREAD_ID.load(Ordering::SeqCst);
        if thread_id != 0 {
            unsafe {
                PostThreadMessageW(thread_id, WM_QUIT, 0, 0);
            }
        }
        1
    }
}
