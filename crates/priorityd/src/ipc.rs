use std::fs;
use std::io;
use std::path::Path;

use priority_core::activity::LiveSnapshot;

/// Writes the live readout atomically via sibling temp file + rename so readers never see partial JSON.
pub fn write_live_snapshot(path: &Path, snapshot: &LiveSnapshot) -> io::Result<()> {
    let payload = serde_json::to_vec(snapshot)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, payload)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}
