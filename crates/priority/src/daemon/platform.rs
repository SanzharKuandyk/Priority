#[cfg(windows)]
pub use windows_platform::{SingleInstance, local_tz_offset_secs};

#[cfg(not(windows))]
pub struct SingleInstance;

#[cfg(not(windows))]
impl SingleInstance {
    pub fn acquire() -> Result<Self, String> {
        Ok(Self)
    }
}

#[cfg(not(windows))]
pub fn local_tz_offset_secs() -> i64 {
    0
}

#[cfg(windows)]
mod windows_platform {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};

    const MUTEX_NAME: &str = "Local\\PriorityDaemonMutex";
    const TIME_ZONE_ID_STANDARD: u32 = 1;
    const TIME_ZONE_ID_DAYLIGHT: u32 = 2;

    /// RAII guard preventing two `priorityd` processes from double-recording into the same DB.
    pub struct SingleInstance {
        handle: HANDLE,
    }

    impl SingleInstance {
        pub fn acquire() -> Result<Self, String> {
            let wide: Vec<u16> = OsStr::new(MUTEX_NAME)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let handle = unsafe { CreateMutexW(std::ptr::null(), 1, wide.as_ptr()) };
            if handle.is_null() {
                return Err("failed to create single-instance mutex".to_owned());
            }

            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    CloseHandle(handle);
                }
                return Err("priorityd is already running".to_owned());
            }

            Ok(Self { handle })
        }
    }

    impl Drop for SingleInstance {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }

    /// Returns the local UTC offset in seconds (positive east of UTC, e.g. +18000 for UTC+5).
    pub fn local_tz_offset_secs() -> i64 {
        let mut info = TIME_ZONE_INFORMATION::default();
        let state = unsafe { GetTimeZoneInformation(&mut info) };
        let bias_mins = match state {
            TIME_ZONE_ID_DAYLIGHT => info.Bias + info.DaylightBias,
            TIME_ZONE_ID_STANDARD => info.Bias + info.StandardBias,
            _ => info.Bias,
        };

        // Win32 Bias satisfies: UTC = local + Bias, so local - UTC = -Bias.
        -i64::from(bias_mins) * 60
    }
}
