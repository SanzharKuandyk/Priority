use std::collections::HashMap;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

/// Caches extracted Windows executable icons as `egui` GPU textures (loaded once per app).
pub struct AppIconCache {
    textures: HashMap<String, Option<TextureHandle>>,
}

impl AppIconCache {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    pub fn get_or_load(
        &mut self,
        ctx: &egui::Context,
        exe: &str,
        exe_path: Option<&str>,
    ) -> Option<TextureHandle> {
        let key = exe.to_ascii_lowercase();
        if let Some(cached) = self.textures.get(&key)
            && (cached.is_some() || exe_path.is_none())
        {
            return cached.clone();
        }

        let loaded = exe_path
            .and_then(extract_exe_icon_rgba)
            .map(|(w, h, rgba)| {
                let image = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                ctx.load_texture(format!("app_icon_{key}"), image, TextureOptions::LINEAR)
            });

        self.textures.insert(key, loaded.clone());
        loaded
    }
}

#[cfg(windows)]
fn extract_exe_icon_rgba(path: &str) -> Option<(usize, usize, Vec<u8>)> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits, GetObjectW,
    };
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    let wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut shfi = SHFILEINFOW::default();
    let res = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || shfi.hIcon.is_null() {
        return None;
    }

    let mut icon_info = ICONINFO::default();
    let ok = unsafe { GetIconInfo(shfi.hIcon, &mut icon_info) };
    unsafe {
        DestroyIcon(shfi.hIcon);
    }
    if ok == 0 {
        return None;
    }

    let bitmap_handle = if !icon_info.hbmColor.is_null() {
        icon_info.hbmColor
    } else {
        icon_info.hbmMask
    };

    let result = if !bitmap_handle.is_null() {
        let mut bmp = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                bitmap_handle,
                size_of::<BITMAP>() as i32,
                (&mut bmp as *mut BITMAP).cast(),
            )
        };
        if got > 0 && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
            let w = bmp.bmWidth as usize;
            let h = bmp.bmHeight as usize;
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bmp.bmWidth,
                    biHeight: -bmp.bmHeight, // top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bgra = vec![0u8; w * h * 4];
            let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
            if !hdc.is_null() {
                let lines = unsafe {
                    GetDIBits(
                        hdc,
                        bitmap_handle,
                        0,
                        bmp.bmHeight as u32,
                        bgra.as_mut_ptr().cast(),
                        &mut bi,
                        DIB_RGB_COLORS,
                    )
                };
                unsafe {
                    DeleteDC(hdc);
                }
                if lines > 0 {
                    // Convert BGRA -> RGBA and handle legacy icons without an alpha channel.
                    let has_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
                    for px in bgra.as_chunks_mut::<4>().0 {
                        px.swap(0, 2);
                        if !has_alpha {
                            let visible = px[0] != 0 || px[1] != 0 || px[2] != 0;
                            px[3] = if visible { 255 } else { 0 };
                        }
                    }
                    Some((w, h, bgra))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if !icon_info.hbmColor.is_null() {
        unsafe {
            DeleteObject(icon_info.hbmColor);
        }
    }
    if !icon_info.hbmMask.is_null() {
        unsafe {
            DeleteObject(icon_info.hbmMask);
        }
    }

    result
}

#[cfg(not(windows))]
fn extract_exe_icon_rgba(_path: &str) -> Option<(usize, usize, Vec<u8>)> {
    None
}
