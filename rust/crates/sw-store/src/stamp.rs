//! File-change detection, as the page records it (`hashBytes`, `fingerprintPath`, `fileStateOf`).
//!
//! For the original of each document (`source`) and the file saved last (`export`) the app keeps
//! `{ path, size, mtime, hash }` and later tells whether that file is still the same:
//! - same size and an mtime within 1.5 s: same;
//! - otherwise, same size, a hash and under 80 MiB: compare the contents' hash;
//! - gone (`ENOENT`, `ENOTDIR`): missing; no permission (`EPERM`, `EACCES`): no access, never "missing".

use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::UNIX_EPOCH;
use sw_model::{FileStamp, Maybe};

/// Files larger than this are not hashed to confirm they are unchanged.
pub const HASH_LIMIT: u64 = 80 * 1024 * 1024;
/// mtimes this close (ms) count as the same (file systems round differently).
pub const MTIME_SLACK_MS: f64 = 1500.0;

/// The page's `hashBytes`: SHA-256, first 16 bytes, lower-case hex (32 characters).
/// Used for `copyHash`, `source.hash` and `export.hash`.
pub fn content_hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes)[..16])
}

/// The page's `sha256Hex`: the full SHA-256, lower-case hex (64 characters). Used by the seal log
/// and the forms' text fingerprint.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

/// `stat().size` and `stat().mtimeMs` (ms since the epoch, with a fraction), following symlinks.
pub fn stat(os_path: &Path) -> std::io::Result<(u64, f64)> {
    let m = std::fs::metadata(os_path)?;
    let mtime = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    Ok((m.len(), mtime))
}

/// The page's `fingerprintPath(path, bytes)`: `{ path, size, mtime, hash }`, where `page_path` is
/// what is recorded and `os_path` what is looked at. If `stat` fails, `size` is the bytes' length and
/// `mtime` is `null`.
pub fn fingerprint(page_path: &str, os_path: &Path, bytes: &[u8]) -> FileStamp {
    let st = stat(os_path).ok();
    FileStamp {
        path: Maybe::Some(page_path.to_string()),
        size: Some(st.map(|s| s.0).unwrap_or(bytes.len() as u64)),
        mtime: st.map(|s| s.1).into(),
        hash: Maybe::Some(content_hash(bytes)),
        extra: Default::default(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    Same,
    Changed,
    /// moved, renamed or deleted
    Missing,
    /// the OS won't let the app look (sandbox, permissions)
    NoAccess,
    /// no path recorded, or an unexpected error
    Unknown,
}

/// The page's `fileStateOf(fp)`; `os_path` is `fp.path` mapped to the OS (see `paths`).
pub fn file_state(fp: &FileStamp, os_path: Option<&Path>) -> FileState {
    let Some(os_path) = os_path.filter(|_| fp.path.get().is_some()) else { return FileState::Unknown };
    let (size, mtime) = match stat(os_path) {
        Ok(s) => s,
        Err(e) => return io_state(&e),
    };
    let (Some(fsize), Some(fmtime)) = (fp.size, fp.mtime.get().copied()) else { return FileState::Same };
    if size == fsize && (mtime - fmtime).abs() < MTIME_SLACK_MS {
        return FileState::Same;
    }
    // touched but maybe not changed: compare contents when the size still matches
    if let Some(h) = fp.hash.get() {
        if size == fsize && size < HASH_LIMIT {
            match std::fs::read(os_path) {
                Ok(b) if content_hash(&b) == *h => return FileState::Same,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return FileState::NoAccess,
                Err(_) => {}
            }
        }
    }
    FileState::Changed
}

fn io_state(e: &std::io::Error) -> FileState {
    use std::io::ErrorKind::*;
    match e.kind() {
        PermissionDenied => FileState::NoAccess,
        NotFound => FileState::Missing,
        // ENOTDIR: a folder on the way is now a file
        _ if e.raw_os_error() == Some(20) && cfg!(unix) => FileState::Missing,
        NotADirectory => FileState::Missing,
        _ => FileState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes() {
        assert_eq!(content_hash(b"abc"), "ba7816bf8f01cfea414140de5dae2223");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
