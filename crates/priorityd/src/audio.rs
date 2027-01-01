use priority_core::activity::AudioSession;

/// Returns processes with an active WASAPI render session (skipping system sounds).
#[cfg(windows)]
pub fn active_audio_sessions<F>(resolve_exe: F) -> Vec<AudioSession>
where
    F: Fn(u32) -> Option<String>,
{
    windows_audio::enumerate(resolve_exe)
}

#[cfg(not(windows))]
pub fn active_audio_sessions<F>(_resolve_exe: F) -> Vec<AudioSession>
where
    F: Fn(u32) -> Option<String>,
{
    Vec::new()
}

#[cfg(windows)]
mod windows_audio {
    use std::collections::BTreeSet;
    use std::ffi::c_void;
    use std::ptr;

    use priority_core::activity::AudioSession;
    use windows_sys::Win32::Media::Audio::AudioSessionStateActive;
    use windows_sys::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows_sys::core::{GUID, HRESULT};

    // Standard Windows Core Audio CLSID / IID constants.
    const CLSID_MM_DEVICE_ENUMERATOR: GUID =
        GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
    const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
    const IID_IAUDIO_SESSION_MANAGER2: GUID =
        GUID::from_u128(0x77aa99a0_1bd6_484f_8bc7_2c654c9a9b6f);
    const IID_IAUDIO_SESSION_CONTROL2: GUID =
        GUID::from_u128(0xbfb7ff88_7239_4fc9_8fa2_07c950be9c6d);

    const E_RENDER: i32 = 0;
    const E_MULTIMEDIA: i32 = 1;
    const S_OK: HRESULT = 0;

    thread_local! {
        static COM_INIT: bool = unsafe {
            let hr = CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32);
            // S_OK (0), S_FALSE (1), or RPC_E_CHANGED_MODE (already initialized) are all usable.
            hr == 0 || hr == 1 || hr == -2147417850
        };
    }

    /// Minimal RAII wrapper calling `IUnknown::Release` (vtable slot 2) on drop.
    struct ComPtr(*mut c_void);

    impl ComPtr {
        unsafe fn vtable_fn(&self, index: usize) -> *const c_void {
            let vtbl = unsafe { *(self.0 as *const *const *const c_void) };
            unsafe { *vtbl.add(index) }
        }

        unsafe fn query_interface(&self, iid: &GUID) -> Option<Self> {
            type QueryInterfaceFn =
                unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
            let f: QueryInterfaceFn = unsafe { std::mem::transmute(self.vtable_fn(0)) };
            let mut out: *mut c_void = ptr::null_mut();
            if unsafe { f(self.0, iid, &mut out) } == S_OK && !out.is_null() {
                Some(Self(out))
            } else {
                None
            }
        }
    }

    impl Drop for ComPtr {
        fn drop(&mut self) {
            if !self.0.is_null() {
                type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
                let f: ReleaseFn = unsafe { std::mem::transmute(self.vtable_fn(2)) };
                unsafe {
                    f(self.0);
                }
            }
        }
    }

    pub fn enumerate<F>(resolve_exe: F) -> Vec<AudioSession>
    where
        F: Fn(u32) -> Option<String>,
    {
        if !COM_INIT.with(|ok| *ok) {
            return Vec::new();
        }

        let Some(enumerator) = create_device_enumerator() else {
            return Vec::new();
        };
        let Some(device) = get_default_render_device(&enumerator) else {
            return Vec::new();
        };
        let Some(manager) = activate_session_manager(&device) else {
            return Vec::new();
        };
        let Some(sessions) = get_session_enumerator(&manager) else {
            return Vec::new();
        };

        let count = session_count(&sessions);
        let mut seen_pids = BTreeSet::new();
        let mut results = Vec::new();

        for idx in 0..count {
            let Some(ctrl) = get_session(&sessions, idx) else {
                continue;
            };
            if session_state(&ctrl) != AudioSessionStateActive {
                continue;
            }
            let Some(ctrl2) = (unsafe { ctrl.query_interface(&IID_IAUDIO_SESSION_CONTROL2) })
            else {
                continue;
            };
            if is_system_sounds(&ctrl2) {
                continue;
            }
            let pid = session_pid(&ctrl2);
            if pid == 0 || !seen_pids.insert(pid) {
                continue;
            }
            if let Some(exe) = resolve_exe(pid) {
                results.push(AudioSession { exe, pid });
            }
        }

        results
    }

    fn create_device_enumerator() -> Option<ComPtr> {
        let mut out: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_MM_DEVICE_ENUMERATOR,
                ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IMM_DEVICE_ENUMERATOR,
                &mut out,
            )
        };
        (hr == S_OK && !out.is_null()).then_some(ComPtr(out))
    }

    fn get_default_render_device(enumerator: &ComPtr) -> Option<ComPtr> {
        type Fn = unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(enumerator.vtable_fn(4)) };
        let mut out: *mut c_void = ptr::null_mut();
        if unsafe { f(enumerator.0, E_RENDER, E_MULTIMEDIA, &mut out) } == S_OK && !out.is_null() {
            Some(ComPtr(out))
        } else {
            None
        }
    }

    fn activate_session_manager(device: &ComPtr) -> Option<ComPtr> {
        type Fn = unsafe extern "system" fn(
            *mut c_void,
            *const GUID,
            u32,
            *mut c_void,
            *mut *mut c_void,
        ) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(device.vtable_fn(3)) };
        let mut out: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            f(
                device.0,
                &IID_IAUDIO_SESSION_MANAGER2,
                CLSCTX_ALL,
                ptr::null_mut(),
                &mut out,
            )
        };
        (hr == S_OK && !out.is_null()).then_some(ComPtr(out))
    }

    fn get_session_enumerator(manager: &ComPtr) -> Option<ComPtr> {
        type Fn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(manager.vtable_fn(5)) };
        let mut out: *mut c_void = ptr::null_mut();
        if unsafe { f(manager.0, &mut out) } == S_OK && !out.is_null() {
            Some(ComPtr(out))
        } else {
            None
        }
    }

    fn session_count(enumerator: &ComPtr) -> i32 {
        type Fn = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(enumerator.vtable_fn(3)) };
        let mut count = 0i32;
        if unsafe { f(enumerator.0, &mut count) } == S_OK {
            count.max(0)
        } else {
            0
        }
    }

    fn get_session(enumerator: &ComPtr, index: i32) -> Option<ComPtr> {
        type Fn = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(enumerator.vtable_fn(4)) };
        let mut out: *mut c_void = ptr::null_mut();
        if unsafe { f(enumerator.0, index, &mut out) } == S_OK && !out.is_null() {
            Some(ComPtr(out))
        } else {
            None
        }
    }

    fn session_state(ctrl: &ComPtr) -> i32 {
        type Fn = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(ctrl.vtable_fn(3)) };
        let mut state = 0i32;
        if unsafe { f(ctrl.0, &mut state) } == S_OK {
            state
        } else {
            0
        }
    }

    fn session_pid(ctrl2: &ComPtr) -> u32 {
        type Fn = unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(ctrl2.vtable_fn(14)) };
        let mut pid = 0u32;
        if unsafe { f(ctrl2.0, &mut pid) } == S_OK {
            pid
        } else {
            0
        }
    }

    fn is_system_sounds(ctrl2: &ComPtr) -> bool {
        type Fn = unsafe extern "system" fn(*mut c_void) -> HRESULT;
        let f: Fn = unsafe { std::mem::transmute(ctrl2.vtable_fn(15)) };
        unsafe { f(ctrl2.0) == S_OK }
    }
}
