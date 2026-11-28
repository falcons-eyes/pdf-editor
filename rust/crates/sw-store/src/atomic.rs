//! Atomic file writes: a temporary file next to the target, then a rename over it (the page's
//! `writeJSON`: `<name>.<uid>.tmp`, then `fs.rename`). A reader sees the old file or the new one,
//! never half of either.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use sw_model::{Error, Result};

/// The temporary name used for `path`: `<file name>.<uid>.tmp` in the same folder.
pub fn temp_path(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{name}.{}.tmp", sw_model::uid()))
}

/// Writes `bytes` to `path` through a temporary file and a rename. The folder must exist.
/// On failure the temporary file is removed and the old file (if any) is left as it was.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = temp_path(path);
    let run = || -> Result<()> {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| Error::io("create", &tmp, e))?;
        f.write_all(bytes).map_err(|e| Error::io("write", &tmp, e))?;
        f.sync_all().map_err(|e| Error::io("sync", &tmp, e))?;
        drop(f);
        // std::fs::rename replaces an existing target on Unix and Windows (MOVEFILE_REPLACE_EXISTING)
        fs::rename(&tmp, path).map_err(|e| Error::io("rename", path, e))
    };
    let r = run();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

/// Creates `path` with `bytes`; fails if it already exists (the page's `"wx"` for a new file next
/// to an opened one). Not atomic, but it never replaces anything.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| Error::io("create", path, e))?;
    let r = f.write_all(bytes).and_then(|_| f.sync_all());
    if let Err(e) = r {
        drop(f);
        let _ = fs::remove_file(path);
        return Err(Error::io("write", path, e));
    }
    Ok(())
}
