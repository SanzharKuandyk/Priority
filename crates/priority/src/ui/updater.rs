use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui;
use serde_json::Value;

const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/SanzharKuandyk/Priority/releases/latest";
const RELEASES_PAGE_URL: &str = "https://github.com/SanzharKuandyk/Priority/releases";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_JSON_BYTES: usize = 512 * 1024;
const MAX_INSTALLER_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ReleaseUpdate {
    pub version: String,
    pub html_url: String,
    pub installer_name: Option<String>,
    pub installer_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckEvent {
    Available(ReleaseUpdate),
    UpToDate,
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum UpdateInstallEvent {
    LaunchedInstaller,
    OpenedReleasePage,
    Failed(String),
}

/// Checks GitHub's latest release endpoint on a background thread and immediately wakes `egui`
/// when the response arrives. Never runs inside the headless daemon.
pub fn spawn_release_check(ctx: egui::Context) -> Receiver<UpdateCheckEvent> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("priority-update-check".to_owned())
        .spawn(move || {
            let event = match check_latest_release() {
                Ok(Some(update)) => UpdateCheckEvent::Available(update),
                Ok(None) => UpdateCheckEvent::UpToDate,
                Err(err) => UpdateCheckEvent::Failed(err),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    rx
}

/// Downloads the Windows installer from GitHub Releases and launches it silently with
/// `/CLOSEAPPLICATIONS /LAUNCHAFTERUPDATE /REOPENUI`, or falls back to opening the release page.
pub fn spawn_install_update(
    update: ReleaseUpdate,
    ctx: egui::Context,
) -> Receiver<UpdateInstallEvent> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("priority-update-install".to_owned())
        .spawn(move || {
            let event = install_or_open(&update);
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    rx
}

pub fn open_releases_page(url: Option<&str>) {
    let target = url.unwrap_or(RELEASES_PAGE_URL);
    if target.starts_with("https://") {
        platform::open_shell_target(target);
    }
}

pub fn open_data_folder(path: &Path) {
    if let Some(s) = path.to_str() {
        platform::open_shell_target(s);
    }
}

fn check_latest_release() -> Result<Option<ReleaseUpdate>, String> {
    let body = platform::http_get_bytes(
        LATEST_RELEASE_API_URL,
        Some("Accept: application/vnd.github+json\r\n"),
        MAX_JSON_BYTES,
        5_000,
    )?;
    parse_release_json(&body, CURRENT_VERSION)
}

fn install_or_open(update: &ReleaseUpdate) -> UpdateInstallEvent {
    let (Some(url), Some(name)) = (
        update.installer_url.as_deref(),
        update.installer_name.as_deref(),
    ) else {
        open_releases_page(Some(&update.html_url));
        return UpdateInstallEvent::OpenedReleasePage;
    };

    if !is_trusted_github_url(url) {
        open_releases_page(Some(&update.html_url));
        return UpdateInstallEvent::OpenedReleasePage;
    }

    let dir = std::env::temp_dir().join("Priority-Update");
    if let Err(err) = fs::create_dir_all(&dir) {
        return UpdateInstallEvent::Failed(format!("Could not prepare temp folder: {err}"));
    }
    let safe_name = sanitize_filename(name);
    let dest = dir.join(safe_name);

    if let Err(err) = platform::http_download_file(url, &dest, MAX_INSTALLER_BYTES, 60_000) {
        let _ = fs::remove_file(&dest);
        return UpdateInstallEvent::Failed(format!("Download failed: {err}"));
    }

    let spawn_res = Command::new(&dest)
        .args([
            "/SILENT",
            "/CLOSEAPPLICATIONS",
            "/LAUNCHAFTERUPDATE",
            "/REOPENUI",
        ])
        .spawn();
    match spawn_res {
        Ok(_) => UpdateInstallEvent::LaunchedInstaller,
        Err(err) => UpdateInstallEvent::Failed(format!("Could not start installer: {err}")),
    }
}

fn parse_release_json(
    bytes: &[u8],
    current_version: &str,
) -> Result<Option<ReleaseUpdate>, String> {
    let json: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if json.get("draft").and_then(Value::as_bool).unwrap_or(false)
        || json
            .get("prerelease")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return Ok(None);
    }

    let tag = json
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing tag_name".to_owned())?;
    if !is_newer_version(tag, current_version) {
        return Ok(None);
    }

    let html_url = json
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or(RELEASES_PAGE_URL)
        .to_owned();

    let mut installer_name = None;
    let mut installer_url = None;
    if let Some(assets) = json.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let Some(name) = asset.get("name").and_then(Value::as_str) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if (lower.ends_with("-windows-x64-setup.exe") || lower.ends_with("-setup.exe"))
                && let Some(url) = asset.get("browser_download_url").and_then(Value::as_str)
            {
                installer_name = Some(name.to_owned());
                installer_url = Some(url.to_owned());
                break;
            }
        }
    }

    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    Ok(Some(ReleaseUpdate {
        version,
        html_url,
        installer_name,
        installer_url,
    }))
}

pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    match (parse_semver(candidate), parse_semver(current)) {
        (Some(cand), Some(curr)) => cand > curr,
        _ => false,
    }
}

fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn parse_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "only https URLs are supported".to_owned())?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err("empty host".to_owned());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h.to_owned(),
            p.parse::<u16>().map_err(|_| "invalid port".to_owned())?,
        ),
        None => (authority.to_owned(), 443),
    };
    Ok((host, port, path.to_owned()))
}

fn is_trusted_github_url(url: &str) -> bool {
    let Ok((host, _, _)) = parse_https_url(url) else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    h == "github.com"
        || h.ends_with(".github.com")
        || h == "githubusercontent.com"
        || h.ends_with(".githubusercontent.com")
}

fn sanitize_filename(name: &str) -> String {
    let base = PathBuf::from(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Priority-setup.exe")
        .to_owned();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "Priority-setup.exe".to_owned()
    } else {
        cleaned
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
        WINHTTP_ADDREQ_FLAG_REPLACE, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    use super::{CURRENT_VERSION, File, PathBuf, Write, parse_https_url};

    struct WinHttpHandle(*mut c_void);

    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open_get_request_with_proxy(
        url: &str,
        extra_headers: Option<&str>,
        receive_timeout_ms: i32,
        access_type: u32,
    ) -> Result<(WinHttpHandle, WinHttpHandle, WinHttpHandle), String> {
        let (host, port, path) = parse_https_url(url)?;
        let ua = to_wide(&format!("Priority/{CURRENT_VERSION}"));
        let host_w = to_wide(&host);
        let path_w = to_wide(&path);
        let verb_w = to_wide("GET");

        unsafe {
            let session = WinHttpHandle(WinHttpOpen(
                ua.as_ptr(),
                access_type,
                ptr::null(),
                ptr::null(),
                0,
            ));
            if session.0.is_null() {
                return Err("WinHttpOpen failed".to_owned());
            }

            let _ = WinHttpSetTimeouts(session.0, 3_000, 4_000, 6_000, receive_timeout_ms);

            let connect = WinHttpHandle(WinHttpConnect(session.0, host_w.as_ptr(), port, 0));
            if connect.0.is_null() {
                return Err("WinHttpConnect failed".to_owned());
            }

            let request = WinHttpHandle(WinHttpOpenRequest(
                connect.0,
                verb_w.as_ptr(),
                path_w.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            ));
            if request.0.is_null() {
                return Err("WinHttpOpenRequest failed".to_owned());
            }

            if let Some(headers) = extra_headers {
                let headers_w = to_wide(headers);
                let _ = WinHttpAddRequestHeaders(
                    request.0,
                    headers_w.as_ptr(),
                    u32::MAX,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                );
            }

            if WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) == 0 {
                return Err("WinHttpSendRequest failed".to_owned());
            }
            if WinHttpReceiveResponse(request.0, ptr::null_mut()) == 0 {
                return Err("WinHttpReceiveResponse failed".to_owned());
            }

            let mut status_code: u32 = 0;
            let mut status_size = std::mem::size_of::<u32>() as u32;
            let ok = WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                &mut status_code as *mut u32 as *mut c_void,
                &mut status_size,
                ptr::null_mut(),
            );
            if ok == 0 || !(200..300).contains(&status_code) {
                return Err(format!("HTTP status {status_code}"));
            }

            Ok((session, connect, request))
        }
    }

    /// Tries direct HTTPS first to skip Windows WPAD auto-proxy stalls (which can add 5-10s),
    /// falling back to system automatic proxy only if a corporate/custom proxy is required.
    fn open_get_request(
        url: &str,
        extra_headers: Option<&str>,
        receive_timeout_ms: i32,
    ) -> Result<(WinHttpHandle, WinHttpHandle, WinHttpHandle), String> {
        open_get_request_with_proxy(
            url,
            extra_headers,
            receive_timeout_ms,
            WINHTTP_ACCESS_TYPE_NO_PROXY,
        )
        .or_else(|_| {
            open_get_request_with_proxy(
                url,
                extra_headers,
                receive_timeout_ms,
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            )
        })
    }

    pub fn http_get_bytes(
        url: &str,
        extra_headers: Option<&str>,
        max_bytes: usize,
        receive_timeout_ms: i32,
    ) -> Result<Vec<u8>, String> {
        let (_session, _connect, request) =
            open_get_request(url, extra_headers, receive_timeout_ms)?;
        let mut out = Vec::new();
        let mut buf = [0u8; 16 * 1024];

        unsafe {
            loop {
                let mut available: u32 = 0;
                if WinHttpQueryDataAvailable(request.0, &mut available) == 0 {
                    return Err("WinHttpQueryDataAvailable failed".to_owned());
                }
                if available == 0 {
                    break;
                }
                let to_read = (available as usize).min(buf.len()) as u32;
                let mut read: u32 = 0;
                if WinHttpReadData(
                    request.0,
                    buf.as_mut_ptr() as *mut c_void,
                    to_read,
                    &mut read,
                ) == 0
                {
                    return Err("WinHttpReadData failed".to_owned());
                }
                if read == 0 {
                    break;
                }
                if out.len() + read as usize > max_bytes {
                    return Err("response exceeded size limit".to_owned());
                }
                out.extend_from_slice(&buf[..read as usize]);
            }
        }
        Ok(out)
    }

    pub fn http_download_file(
        url: &str,
        dest: &PathBuf,
        max_bytes: usize,
        receive_timeout_ms: i32,
    ) -> Result<(), String> {
        let (_session, _connect, request) = open_get_request(url, None, receive_timeout_ms)?;
        let mut file = File::create(dest).map_err(|e| e.to_string())?;
        let mut total = 0usize;
        let mut buf = [0u8; 64 * 1024];

        unsafe {
            loop {
                let mut available: u32 = 0;
                if WinHttpQueryDataAvailable(request.0, &mut available) == 0 {
                    return Err("WinHttpQueryDataAvailable failed".to_owned());
                }
                if available == 0 {
                    break;
                }
                let to_read = (available as usize).min(buf.len()) as u32;
                let mut read: u32 = 0;
                if WinHttpReadData(
                    request.0,
                    buf.as_mut_ptr() as *mut c_void,
                    to_read,
                    &mut read,
                ) == 0
                {
                    return Err("WinHttpReadData failed".to_owned());
                }
                if read == 0 {
                    break;
                }
                total += read as usize;
                if total > max_bytes {
                    return Err("installer exceeded size limit".to_owned());
                }
                file.write_all(&buf[..read as usize])
                    .map_err(|e| e.to_string())?;
            }
        }

        if total < 64 * 1024 {
            return Err("downloaded installer is unexpectedly small".to_owned());
        }
        file.flush().map_err(|e| e.to_string())
    }

    pub fn open_shell_target(target: &str) {
        let verb = to_wide("open");
        let target_w = to_wide(target);
        unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                target_w.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::PathBuf;

    pub fn http_get_bytes(
        _url: &str,
        _extra_headers: Option<&str>,
        _max_bytes: usize,
        _receive_timeout_ms: i32,
    ) -> Result<Vec<u8>, String> {
        Err("unsupported platform".to_owned())
    }

    pub fn http_download_file(
        _url: &str,
        _dest: &PathBuf,
        _max_bytes: usize,
        _receive_timeout_ms: i32,
    ) -> Result<(), String> {
        Err("unsupported platform".to_owned())
    }

    pub fn open_shell_target(_target: &str) {}
}

#[cfg(test)]
mod tests {
    use super::{is_newer_version, is_trusted_github_url, parse_https_url, parse_release_json};

    #[test]
    fn compares_semver_tags_with_or_without_v_prefix() {
        assert!(is_newer_version("v0.3.1", "0.3.0"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(is_newer_version("0.4.0", "0.3.9"));
        assert!(!is_newer_version("v0.3.0", "0.3.0"));
        assert!(!is_newer_version("v0.2.9", "0.3.0"));
        assert!(!is_newer_version("invalid", "0.3.0"));
    }

    #[test]
    fn parses_github_release_and_picks_windows_setup_asset() {
        let payload = br#"{
            "tag_name": "v0.4.0",
            "html_url": "https://github.com/SanzharKuandyk/Priority/releases/tag/v0.4.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Priority-0.4.0-windows-x64.zip",
                    "browser_download_url": "https://github.com/SanzharKuandyk/Priority/releases/download/v0.4.0/Priority-0.4.0-windows-x64.zip"
                },
                {
                    "name": "Priority-0.4.0-windows-x64-setup.exe",
                    "browser_download_url": "https://github.com/SanzharKuandyk/Priority/releases/download/v0.4.0/Priority-0.4.0-windows-x64-setup.exe"
                }
            ]
        }"#;

        let update = parse_release_json(payload, "0.3.0")
            .expect("parse release json")
            .expect("update should be detected");
        assert_eq!(update.version, "0.4.0");
        assert_eq!(
            update.installer_name.as_deref(),
            Some("Priority-0.4.0-windows-x64-setup.exe")
        );
        assert!(
            update
                .installer_url
                .as_deref()
                .is_some_and(is_trusted_github_url)
        );
        assert!(
            parse_release_json(payload, "0.4.0")
                .expect("same version")
                .is_none()
        );
    }

    #[test]
    fn parses_https_urls_and_rejects_non_github_hosts() {
        let (host, port, path) =
            parse_https_url("https://api.github.com/repos/SanzharKuandyk/Priority/releases/latest")
                .expect("valid https url");
        assert_eq!(host, "api.github.com");
        assert_eq!(port, 443);
        assert_eq!(path, "/repos/SanzharKuandyk/Priority/releases/latest");
        assert!(is_trusted_github_url(
            "https://objects.githubusercontent.com/some/file.exe"
        ));
        assert!(!is_trusted_github_url("http://github.com/file.exe"));
        assert!(!is_trusted_github_url("https://evil.example.com/file.exe"));
    }
}
