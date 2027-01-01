/// Manages the per-user Windows Startup registration (`PriorityTracker`) in
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
///
/// Using a per-user Startup registration (instead of a Session-0 Windows NT Service) keeps
/// `priority.exe --daemon` inside the interactive desktop session so Win32 window hooks,
/// WASAPI audio sessions, and GlazeWM IPC work while still giving native toggle control in
/// Windows Task Manager -> Startup apps and Settings -> Apps -> Startup.
#[cfg(windows)]
pub use windows_startup::{
    disable_windows_startup, enable_windows_startup, is_daemon_running, is_windows_startup_enabled,
    signal_stop_daemon,
};

#[cfg(not(windows))]
pub fn is_windows_startup_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn enable_windows_startup() -> Result<(), String> {
    Err("Windows startup registration is only supported on Windows".to_owned())
}

#[cfg(not(windows))]
pub fn disable_windows_startup() -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
pub fn is_daemon_running() -> bool {
    false
}

#[cfg(not(windows))]
pub fn signal_stop_daemon() -> Result<bool, String> {
    Ok(false)
}

#[cfg(windows)]
mod windows_startup {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::System::Threading::{
        EVENT_MODIFY_STATE, OpenEventW, OpenMutexW, SetEvent,
    };

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "PriorityTracker";
    const MUTEX_NAME: &str = "Local\\PriorityDaemonMutex";
    pub const STOP_EVENT_NAME: &str = "Local\\PriorityDaemonStopEvent";
    const SYNCHRONIZE: u32 = 0x0010_0000;

    fn to_wide(text: &str) -> Vec<u16> {
        OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn is_windows_startup_enabled() -> bool {
        let subkey = to_wide(RUN_SUBKEY);
        let value = to_wide(VALUE_NAME);
        let mut hkey: HKEY = ptr::null_mut();

        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut hkey,
            )
        };
        if status != ERROR_SUCCESS {
            return false;
        }

        let exists = unsafe {
            RegQueryValueExW(
                hkey,
                value.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            ) == ERROR_SUCCESS
        };
        unsafe {
            RegCloseKey(hkey);
        }
        exists
    }

    pub fn enable_windows_startup() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|err| err.to_string())?;
        let command = format!("\"{}\" --daemon", exe.display());
        let command_wide = to_wide(&command);

        let subkey = to_wide(RUN_SUBKEY);
        let value = to_wide(VALUE_NAME);
        let mut hkey: HKEY = ptr::null_mut();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!(
                "failed to open Startup registry key (code {status})"
            ));
        }

        let byte_len = (command_wide.len() * size_of::<u16>()) as u32;
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                value.as_ptr(),
                0,
                REG_SZ,
                command_wide.as_ptr() as *const u8,
                byte_len,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }

        if set_status != ERROR_SUCCESS {
            return Err(format!(
                "failed to register Startup entry (code {set_status})"
            ));
        }
        Ok(())
    }

    pub fn disable_windows_startup() -> Result<(), String> {
        let subkey = to_wide(RUN_SUBKEY);
        let value = to_wide(VALUE_NAME);
        let mut hkey: HKEY = ptr::null_mut();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if status != ERROR_SUCCESS {
            return Ok(());
        }

        let del_status = unsafe { RegDeleteValueW(hkey, value.as_ptr()) };
        unsafe {
            RegCloseKey(hkey);
        }
        // ERROR_FILE_NOT_FOUND (2) means already unregistered.
        if del_status != ERROR_SUCCESS && del_status != 2 {
            return Err(format!(
                "failed to remove Startup entry (code {del_status})"
            ));
        }
        Ok(())
    }

    pub fn is_daemon_running() -> bool {
        let name = to_wide(MUTEX_NAME);
        let handle = unsafe { OpenMutexW(SYNCHRONIZE, 0, name.as_ptr()) };
        if handle.is_null() {
            return false;
        }
        unsafe {
            CloseHandle(handle);
        }
        true
    }

    /// Signals a running `priority.exe --daemon` to flush SQLite and exit cleanly.
    /// Returns `Ok(true)` if a running daemon was signaled, `Ok(false)` if none was running.
    pub fn signal_stop_daemon() -> Result<bool, String> {
        let name = to_wide(STOP_EVENT_NAME);
        let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
        if handle.is_null() {
            return Ok(false);
        }

        let ok = unsafe { SetEvent(handle) };
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 {
            return Err("failed to signal Priority daemon stop event".to_owned());
        }
        Ok(true)
    }
}
