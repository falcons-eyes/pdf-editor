//! Where the app may write, rename or delete (port of `desktop/src/writeguard.js`).
//!
//! A write is allowed only
//! - inside the app's own data folder (the roots: the store),
//! - at a place the person chose in this session: a file picked in a save panel, a PDF picked in an
//!   open panel or opened from the OS (Finder "Open With", the command line), or anything inside a
//!   folder picked in an open panel,
//! - next to a PDF the person opened that way: a **new** `.pdf` file only (created exclusively,
//!   never replacing or deleting anything), so "save next to the original" works without a panel.
//!
//! Private folders (the sealer key folder `seal/`) are refused even inside the roots; moving,
//! replacing or deleting a folder that contains one is refused too.
//!
//! Grants live in memory for this launch only. Paths are compared after resolving symlinks of the
//! longest existing prefix, in Unicode NFC and, on macOS and Windows, case-insensitively, so a
//! symlinked folder or another spelling can't step outside a grant. Writing through a dangling
//! symlink is refused (it would create its target, wherever that is). Unlike the JS, a path with a
//! `..` component is refused outright.

use crate::atomic;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use sw_model::{Error, Result};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOp {
    /// create or overwrite a file
    Write,
    /// create a folder (`mkdir -p`)
    Mkdir,
    /// delete, trash, or the source of a rename
    Remove,
    /// the target of a rename or copy
    Replace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    AppData,
    Folder,
    File,
    NextToOpened,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    /// the file must be created new (never replace an existing one)
    pub exclusive: bool,
    pub via: Via,
}

#[derive(Clone, Debug)]
pub struct WriteGuard {
    roots: Vec<PathBuf>,
    private: Vec<PathBuf>,
    files: BTreeSet<PathBuf>,
    folders: BTreeSet<PathBuf>,
    siblings: BTreeSet<PathBuf>,
    case_insensitive: bool,
    /// extension (lower case, without the dot) of the new files allowed next to an opened file
    sibling_ext: String,
}

impl WriteGuard {
    /// `roots`: the app's own data folder(s) (the store directory).
    pub fn new<I, P>(roots: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: AsRef<Path>,
    {
        let case_insensitive = cfg!(any(target_os = "macos", windows));
        let mut g = WriteGuard {
            roots: Vec::new(),
            private: Vec::new(),
            files: BTreeSet::new(),
            folders: BTreeSet::new(),
            siblings: BTreeSet::new(),
            case_insensitive,
            sibling_ext: "pdf".into(),
        };
        g.roots = roots.into_iter().filter_map(|r| g.canon(r.as_ref(), false).ok()).collect();
        g
    }

    /// No operation may touch this path or anything inside it (the sealer key folder).
    pub fn protect(&mut self, path: impl AsRef<Path>) {
        if let Ok(c) = self.canon(path.as_ref(), false) {
            self.private.push(c);
        }
    }

    /// A file the person chose (save panel, open panel, opened from the OS). With `siblings`, a new
    /// `.pdf` may also be created in its folder.
    pub fn grant_file(&mut self, path: impl AsRef<Path>, siblings: bool) {
        if let Ok(c) = self.canon(path.as_ref(), false) {
            if siblings {
                if let Some(d) = c.parent() {
                    self.siblings.insert(d.to_path_buf());
                }
            }
            self.files.insert(c);
        }
    }

    /// A folder the person picked: anything inside it.
    pub fn grant_folder(&mut self, path: impl AsRef<Path>) {
        if let Ok(c) = self.canon(path.as_ref(), false) {
            self.folders.insert(c);
        }
    }

    /// May `op` land at `path`? `Err(Error::NotAllowed)` if not.
    pub fn check(&self, path: &Path, op: WriteOp) -> Result<Allowed> {
        if path.components().any(|c| c == Component::ParentDir) {
            return Err(Error::NotAllowed(format!("a path with \"..\": {}", path.display())));
        }
        let c = self.canon(path, true)?;
        for p in &self.private {
            if c == *p || c.starts_with(p) {
                return Err(Error::NotAllowed(format!("this folder is private to the app: {}", path.display())));
            }
            // moving, replacing or deleting a folder that holds it would expose or destroy it
            if matches!(op, WriteOp::Remove | WriteOp::Replace) && p.starts_with(&c) {
                return Err(Error::NotAllowed(format!("this folder holds private app data: {}", path.display())));
            }
        }
        // the root or a granted folder itself may be created, never removed or replaced
        let under = |base: &PathBuf| (c != *base && c.starts_with(base)) || (op == WriteOp::Mkdir && c == *base);
        if self.roots.iter().any(under) {
            return Ok(Allowed { exclusive: false, via: Via::AppData });
        }
        if self.folders.iter().any(under) {
            return Ok(Allowed { exclusive: false, via: Via::Folder });
        }
        if op != WriteOp::Mkdir && self.files.contains(&c) {
            return Ok(Allowed { exclusive: false, via: Via::File });
        }
        if op == WriteOp::Write {
            let ext_ok = c.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&self.sibling_ext));
            if ext_ok && c.parent().is_some_and(|d| self.siblings.contains(d)) {
                return Ok(Allowed { exclusive: true, via: Via::NextToOpened });
            }
        }
        Err(Error::NotAllowed(format!(
            "the app may only write into its own data folder or where you chose in this session (save panel, opened file or folder): {}",
            path.display()
        )))
    }

    /// Writes `bytes` to `path` if allowed: atomically (temp file + rename), or, next to an opened
    /// file, as a new file only. A new file made that way may be saved again this session.
    pub fn write(&mut self, path: &Path, bytes: &[u8]) -> Result<Allowed> {
        let allow = self.check(path, WriteOp::Write)?;
        if allow.exclusive {
            atomic::write_new(path, bytes).map_err(|e| match e.io_kind() {
                Some(std::io::ErrorKind::AlreadyExists) => Error::NotAllowed(format!("replacing an existing file needs the save panel: {}", path.display())),
                _ => e,
            })?;
            self.grant_file(path, false);
        } else {
            atomic::write_atomic(path, bytes)?;
        }
        Ok(allow)
    }

    /// What is granted now: (files, folders, folders where a new .pdf may be created)
    pub fn granted(&self) -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
        (self.files.iter().cloned().collect(), self.folders.iter().cloned().collect(), self.siblings.iter().cloned().collect())
    }

    /// Canonical form for comparisons: absolute, symlinks of the longest existing prefix resolved,
    /// NFC, lower case where the file system is case-insensitive. With `strict`, a dangling symlink
    /// on the way is refused.
    pub fn canon(&self, p: &Path, strict: bool) -> Result<PathBuf> {
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().map_err(|e| Error::io("getcwd", p, e))?.join(p)
        };
        // lexical clean-up (`.` and repeated separators); `..` is folded like path.resolve
        let mut clean = PathBuf::new();
        for comp in abs.components() {
            match comp {
                Component::CurDir => {}
                Component::ParentDir => {
                    clean.pop();
                }
                other => clean.push(other.as_os_str()),
            }
        }
        let mut probe = clean;
        let mut rest: Vec<std::ffi::OsString> = Vec::new();
        let resolved = loop {
            match std::fs::canonicalize(&probe) {
                Ok(real) => break rest.iter().rev().fold(real, |acc, r| acc.join(r)),
                Err(_) => {
                    if strict && std::fs::symlink_metadata(&probe).is_ok_and(|m| m.file_type().is_symlink()) {
                        return Err(Error::NotAllowed(format!("refusing to write through a broken symbolic link: {}", p.display())));
                    }
                    match (probe.parent(), probe.file_name()) {
                        (Some(up), Some(name)) => {
                            rest.push(name.to_os_string());
                            probe = up.to_path_buf();
                        }
                        _ => break rest.iter().rev().fold(probe.clone(), |acc, r| acc.join(r)),
                    }
                }
            }
        };
        let s: String = resolved.to_string_lossy().nfc().collect();
        // Windows: canonicalize gives \\?\C:\…; keep one form
        let s = s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s);
        Ok(PathBuf::from(if self.case_insensitive { s.to_lowercase() } else { s }))
    }
}
