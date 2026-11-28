use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-light".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("slint compile");

    // The stamp fonts (sw-pdf::stamp reads fonts.css + files/*.woff2): only the three looks the stamp dialog
    // offers (IBM Plex Sans KR 600, Nanum Pen Script 400, Nanum Myeongjo 800) are embedded; the app writes them
    // to its cache folder on first use.
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let fonts = manifest.join("../../desktop/app/fonts");
    let css_path = fonts.join("fonts.css");
    println!("cargo:rerun-if-changed={}", css_path.display());
    let css = std::fs::read_to_string(&css_path).expect("desktop/app/fonts/fonts.css");
    let want = [("IBM Plex Sans KR", "600"), ("Nanum Pen Script", "400"), ("Nanum Myeongjo", "800")];
    let mut out_css = String::new();
    let mut files = vec![];
    for block in css.split("@font-face").skip(1) {
        let body = block.split('}').next().unwrap_or("");
        let keep = want.iter().any(|(f, w)| body.contains(&format!("font-family: '{f}'")) && body.contains(&format!("font-weight: {w};")));
        if !keep {
            continue;
        }
        let url = body.split("url(").nth(1).and_then(|r| r.split(')').next()).unwrap();
        files.push(url.to_string());
        write!(out_css, "@font-face{}}}\n", body).unwrap();
    }
    let mut rs = String::new();
    writeln!(rs, "pub const CSS: &str = {:?};", out_css).unwrap();
    writeln!(rs, "pub const FILES: &[(&str, &[u8])] = &[").unwrap();
    for f in &files {
        let abs = fonts.join(f).canonicalize().unwrap();
        writeln!(rs, "    ({:?}, include_bytes!({:?})),", f, abs.display().to_string()).unwrap();
    }
    writeln!(rs, "];").unwrap();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("stamp_fonts.rs");
    std::fs::write(out, rs).unwrap();
}
