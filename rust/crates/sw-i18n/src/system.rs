//! The system's preferred language, as a BCP 47-ish tag ("ko-KR", "en_US.UTF-8", "ko").
//!
//! Order: a tag the app set with `set_system_locale` (on Android the app passes
//! `Locale.getDefault().toLanguageTag()` from its JNI glue, the most reliable source there), then the platform API
//! (macOS: CFLocaleCopyPreferredLanguages; Windows: GetUserDefaultUILanguage; Android: the persist.sys.locale /
//! ro.product.locale properties), then LC_ALL / LC_MESSAGES / LANG.

use std::sync::RwLock;

static OVERRIDE: RwLock<Option<String>> = RwLock::new(None);

pub fn set_system_locale(tag: Option<&str>) {
    if let Ok(mut g) = OVERRIDE.write() {
        *g = tag.map(str::to_string);
    }
}

pub fn system_locale() -> Option<String> {
    if let Some(t) = OVERRIDE.read().ok().and_then(|g| g.clone()) {
        return Some(t);
    }
    platform_locale().filter(|s| !s.is_empty()).or_else(env_locale)
}

fn env_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|s| !s.is_empty() && s != "C" && s != "POSIX")
}

#[cfg(target_os = "macos")]
fn platform_locale() -> Option<String> {
    use std::ffi::{c_char, c_void, CStr};
    type CFTypeRef = *const c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> CFTypeRef;
        fn CFArrayGetCount(a: CFTypeRef) -> isize;
        fn CFArrayGetValueAtIndex(a: CFTypeRef, i: isize) -> CFTypeRef;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, len: isize, enc: u32) -> u8;
        fn CFRelease(o: CFTypeRef);
    }
    const UTF8: u32 = 0x0800_0100;
    // SAFETY: Copy rule: we own the array and release it; the element is borrowed from it and read before release.
    unsafe {
        let arr = CFLocaleCopyPreferredLanguages();
        if arr.is_null() {
            return None;
        }
        let mut out = None;
        if CFArrayGetCount(arr) > 0 {
            let s = CFArrayGetValueAtIndex(arr, 0);
            let mut buf = [0 as c_char; 128];
            if !s.is_null() && CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0 {
                out = Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned());
            }
        }
        CFRelease(arr);
        out
    }
}

#[cfg(target_os = "windows")]
fn platform_locale() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: no arguments, returns a LANGID.
    let id = unsafe { GetUserDefaultUILanguage() };
    // only the primary language matters here: LANG_KOREAN = 0x12
    Some(if id & 0x3ff == 0x12 { "ko-KR".into() } else { format!("langid-{id:04x}") })
}

#[cfg(target_os = "android")]
fn platform_locale() -> Option<String> {
    use std::ffi::{c_char, c_int, CStr};
    extern "C" {
        fn __system_property_get(name: *const c_char, value: *mut c_char) -> c_int;
    }
    for name in [c"persist.sys.locale", c"ro.product.locale"] {
        let mut buf = [0 as c_char; 92]; // PROP_VALUE_MAX
        // SAFETY: bionic writes at most PROP_VALUE_MAX bytes including the terminator.
        let n = unsafe { __system_property_get(name.as_ptr(), buf.as_mut_ptr()) };
        if n > 0 {
            // SAFETY: NUL-terminated by bionic
            return Some(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned());
        }
    }
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "android")))]
fn platform_locale() -> Option<String> {
    None
}
