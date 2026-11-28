//! `sw-bench wait-window --pid N|- [--timeout-ms 30000]`: polls the macOS window list (CoreGraphics, every ~1 ms)
//! until process N has a normal on-screen window (layer 0, not fully transparent, larger than 50 x 50), then prints
//! the wall-clock time in ms since the Unix epoch. Used by js/bench-app.mjs to time "start -> first window" the
//! same way for the Electron app and the Rust app. Needs no screen-recording permission (owner, layer, bounds and
//! alpha are always readable).

use std::ffi::c_void;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type CFTypeRef = *const c_void;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFArrayGetCount(a: CFTypeRef) -> isize;
    fn CFArrayGetValueAtIndex(a: CFTypeRef, i: isize) -> CFTypeRef;
    fn CFDictionaryGetValue(d: CFTypeRef, k: CFTypeRef) -> CFTypeRef;
    fn CFNumberGetValue(n: CFTypeRef, kind: isize, out: *mut c_void) -> bool;
    fn CFRelease(o: CFTypeRef);
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFTypeRef;
    fn CGRectMakeWithDictionaryRepresentation(d: CFTypeRef, rect: *mut CGRect) -> bool;
    static kCGWindowOwnerPID: CFTypeRef;
    static kCGWindowLayer: CFTypeRef;
    static kCGWindowAlpha: CFTypeRef;
    static kCGWindowBounds: CFTypeRef;
}
const ON_SCREEN_ONLY: u32 = 1;
const SINT32: isize = 3;
const FLOAT64: isize = 6;

unsafe fn num_i32(d: CFTypeRef, k: CFTypeRef) -> Option<i32> {
    let v = CFDictionaryGetValue(d, k);
    let mut out = 0i32;
    (!v.is_null() && CFNumberGetValue(v, SINT32, &mut out as *mut i32 as *mut c_void)).then_some(out)
}
unsafe fn num_f64(d: CFTypeRef, k: CFTypeRef) -> Option<f64> {
    let v = CFDictionaryGetValue(d, k);
    let mut out = 0f64;
    (!v.is_null() && CFNumberGetValue(v, FLOAT64, &mut out as *mut f64 as *mut c_void)).then_some(out)
}

fn has_window(pid: i32) -> bool {
    unsafe {
        let list = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY, 0);
        if list.is_null() {
            return false;
        }
        let mut found = false;
        for i in 0..CFArrayGetCount(list) {
            let w = CFArrayGetValueAtIndex(list, i);
            if num_i32(w, kCGWindowOwnerPID) != Some(pid) || num_i32(w, kCGWindowLayer) != Some(0) {
                continue;
            }
            if num_f64(w, kCGWindowAlpha).unwrap_or(1.0) <= 0.0 {
                continue;
            }
            let mut r = CGRect::default();
            let b = CFDictionaryGetValue(w, kCGWindowBounds);
            if !b.is_null() && CGRectMakeWithDictionaryRepresentation(b, &mut r) && r.w > 50.0 && r.h > 50.0 {
                found = true;
                break;
            }
        }
        CFRelease(list);
        found
    }
}

pub fn main(args: &[String]) -> i32 {
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    // `--pid -`: load CoreGraphics first (the first window list call takes a few hundred ms), print "ready", then
    // read the pid from stdin, so the caller can start the app only once the poller is warm
    let pid = match flag("--pid").as_deref() {
        Some("-") => {
            has_window(0);
            println!("ready");
            use std::io::Write;
            std::io::stdout().flush().ok();
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).ok();
            line.trim().parse::<i32>().ok()
        }
        Some(v) => v.parse::<i32>().ok(),
        None => None,
    };
    let Some(pid) = pid else {
        eprintln!("usage: sw-bench wait-window --pid N|- [--timeout-ms 30000]");
        return 2;
    };
    let timeout = Duration::from_millis(flag("--timeout-ms").and_then(|v| v.parse().ok()).unwrap_or(30000));
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        if has_window(pid) {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
            println!("{:.3}", now.as_secs_f64() * 1000.0);
            return 0;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    eprintln!("no window for pid {pid} within {timeout:?}");
    1
}
