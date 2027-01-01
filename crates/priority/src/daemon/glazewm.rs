use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::Value;

const GLAZEWM_ADDR: &str = "127.0.0.1:6123";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(60);
const IO_TIMEOUT: Duration = Duration::from_millis(80);

/// Queries GlazeWM's local IPC WebSocket for the currently focused workspace name.
///
/// Fails silently and returns `None` when GlazeWM is not running so users without a tiling WM
/// pay no overhead beyond a fast refused-connect check (throttled by the caller).
pub fn query_focused_workspace() -> Option<String> {
    let addr: SocketAddr = GLAZEWM_ADDR.parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).ok()?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    let handshake = concat!(
        "GET / HTTP/1.1\r\n",
        "Host: 127.0.0.1:6123\r\n",
        "Upgrade: websocket\r\n",
        "Connection: Upgrade\r\n",
        "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
        "Sec-WebSocket-Version: 13\r\n\r\n",
    );
    stream.write_all(handshake.as_bytes()).ok()?;
    read_http_headers(&mut stream)?;

    write_ws_text_frame(&mut stream, "query workspaces")?;
    let payload = read_ws_text_frame(&mut stream)?;
    parse_focused_workspace_name(&payload)
}

fn read_http_headers(stream: &mut TcpStream) -> Option<()> {
    let mut buf = [0u8; 512];
    let mut total = Vec::new();
    while total.len() < 4096 {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        total.extend_from_slice(&buf[..n]);
        if total.windows(4).any(|w| w == b"\r\n\r\n") {
            let head = std::str::from_utf8(&total).ok()?;
            return head.starts_with("HTTP/1.1 101").then_some(());
        }
    }
    None
}

fn write_ws_text_frame(stream: &mut TcpStream, text: &str) -> Option<()> {
    let bytes = text.as_bytes();
    if bytes.len() > 125 {
        return None;
    }

    let mask = [0x12u8, 0x34, 0x56, 0x78];
    let mut frame = Vec::with_capacity(6 + bytes.len());
    frame.push(0x81); // FIN + text frame
    frame.push(0x80 | bytes.len() as u8); // MASK + short len
    frame.extend_from_slice(&mask);
    for (idx, b) in bytes.iter().enumerate() {
        frame.push(b ^ mask[idx & 3]);
    }
    stream.write_all(&frame).ok()
}

fn read_ws_text_frame(stream: &mut TcpStream) -> Option<String> {
    let mut header = [0u8; 2];
    stream.read_exact(&mut header).ok()?;
    let opcode = header[0] & 0x0F;
    if opcode != 0x01 {
        return None;
    }

    let masked = (header[1] & 0x80) != 0;
    let raw_len = header[1] & 0x7F;
    let len = match raw_len {
        0..=125 => raw_len as usize,
        126 => {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).ok()?;
            u16::from_be_bytes(ext) as usize
        }
        _ => return None,
    };
    if len > 256 * 1024 {
        return None;
    }

    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask).ok()?;
    }

    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).ok()?;
    if masked {
        for (idx, b) in payload.iter_mut().enumerate() {
            *b ^= mask[idx & 3];
        }
    }

    String::from_utf8(payload).ok()
}

/// Extracts the focused workspace display name (or name) from GlazeWM's JSON response.
pub fn parse_focused_workspace_name(json: &str) -> Option<String> {
    let root: Value = serde_json::from_str(json).ok()?;
    let workspaces = root.get("data")?.get("workspaces")?.as_array()?;
    let focused = workspaces
        .iter()
        .find(|ws| ws.get("hasFocus").and_then(Value::as_bool) == Some(true))?;

    let display = focused
        .get("displayName")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let name = focused
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());

    display.or(name).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_focused_glazewm_workspace() {
        let sample = r#"{
            "data": {
                "workspaces": [
                    {"name": "1", "displayName": "code", "hasFocus": false},
                    {"name": "3", "displayName": "blender", "hasFocus": true}
                ]
            }
        }"#;
        assert_eq!(
            parse_focused_workspace_name(sample).as_deref(),
            Some("blender")
        );
    }

    #[test]
    fn falls_back_to_name_when_display_name_empty() {
        let sample = r#"{
            "data": {
                "workspaces": [
                    {"name": "2", "displayName": "", "hasFocus": true}
                ]
            }
        }"#;
        assert_eq!(parse_focused_workspace_name(sample).as_deref(), Some("2"));
    }
}
