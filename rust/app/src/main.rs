//! sealworks [--selftest <out-dir> [--hold <secs>] [--pages <n>]]
fn main() {
    let t0 = std::time::Instant::now();
    let args: Vec<String> = std::env::args().collect();
    let val = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let script = val("--selftest").map(|out| sealworks::selftest::Script {
        out: out.into(),
        hold_secs: val("--hold").and_then(|s| s.parse().ok()).unwrap_or(0),
        pages: val("--pages").and_then(|s| s.parse().ok()).unwrap_or(20),
        quit: true,
    });
    if script.is_some() && std::env::var_os("PDFE_HOME_OVERRIDE").is_none() {
        eprintln!("--selftest needs PDFE_HOME_OVERRIDE (never the real store)");
        std::process::exit(2);
    }
    if let Err(e) = sealworks::run_desktop(script, t0) {
        eprintln!("sealworks: {e}");
        std::process::exit(1);
    }
}
