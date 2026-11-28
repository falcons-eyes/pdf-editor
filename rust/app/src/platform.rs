//! Operating-system services: file dialogs (rfd on desktop), opening a file with its app.
//! Android has no picker in M1 (the Storage Access Framework needs an Activity result; see the report).

use std::path::{Path, PathBuf};

#[cfg(not(target_os = "android"))]
pub fn pick_pdf(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).add_filter("PDF", &["pdf", "PDF"]).pick_file()
}
#[cfg(not(target_os = "android"))]
pub fn pick_image(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).add_filter("PNG, JPEG", &["png", "jpg", "jpeg", "PNG", "JPG", "JPEG"]).pick_file()
}
#[cfg(not(target_os = "android"))]
pub fn pick_folder(title: &str, start: Option<&Path>) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().set_title(title);
    if let Some(s) = start {
        d = d.set_directory(s);
    }
    d.pick_folder()
}

#[cfg(target_os = "android")]
pub fn pick_pdf(_title: &str) -> Option<PathBuf> {
    None
}
#[cfg(target_os = "android")]
pub fn pick_image(_title: &str) -> Option<PathBuf> {
    None
}
#[cfg(target_os = "android")]
pub fn pick_folder(_title: &str, _start: Option<&Path>) -> Option<PathBuf> {
    None
}

pub const HAS_PICKER: bool = cfg!(not(target_os = "android"));

/// The user's Documents folder (where saving starts when a document has no original on disk).
pub fn documents_dir() -> Option<PathBuf> {
    if let Some(h) = sw_store::location::home_override() {
        return Some(h.join("Documents"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents")).filter(|p| p.is_dir())
}
