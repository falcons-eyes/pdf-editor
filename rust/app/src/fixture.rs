//! Made-up test material: a PDF with invented parties and text (any number of pages), and a stamp picture on a
//! white background. Used by the scripted test, the benchmarks, and as the example document on Android.

use std::fmt::Write as _;

/// A made-up agreement, `pages` A4 pages, Helvetica text (no real people or data).
pub fn sample_pdf(pages: usize) -> Vec<u8> {
    let pages = pages.max(1);
    let mut objs: Vec<String> = vec![];
    // 1 catalog, 2 pages, 3 font, then per page: page, contents
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 4 + i * 2)).collect();
    objs.push(format!("<< /Type /Pages /Count {} /Kids [{}] >>", pages, kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into());
    for p in 0..pages {
        let mut s = String::new();
        let title = if p == 0 { "SAMPLE SERVICE AGREEMENT (MADE-UP)" } else { "SAMPLE SERVICE AGREEMENT - CONTINUED" };
        writeln!(s, "BT /F1 18 Tf 72 770 Td ({title}) Tj ET").unwrap();
        writeln!(s, "BT /F1 10 Tf 72 748 Td (Between Example Studio Ltd. and Jordan Lee. Both parties are fictional.) Tj ET").unwrap();
        let mut y = 715.0;
        for l in 0..30 {
            let line = format!(
                "{}.{} The parties agree to the made-up terms of clause {} for testing only; nothing here is real.",
                p + 1,
                l + 1,
                l + 1
            );
            writeln!(s, "BT /F1 10 Tf 72 {y:.1} Td ({line}) Tj ET").unwrap();
            y -= 18.0;
        }
        // signature lines
        writeln!(s, "0.2 0.2 0.2 RG 0.8 w 72 130 m 260 130 l S 330 130 m 520 130 l S").unwrap();
        writeln!(s, "BT /F1 9 Tf 72 116 Td (Example Studio Ltd.) Tj ET BT /F1 9 Tf 330 116 Td (Jordan Lee) Tj ET").unwrap();
        writeln!(s, "BT /F1 9 Tf 290 40 Td (Page {} of {}) Tj ET", p + 1, pages).unwrap();
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 5 + p * 2));
        objs.push(format!("<< /Length {} >>\nstream\n{}endstream", s.len(), s));
    }
    let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for o in offsets {
        writeln!(x, "{o:010} 00000 n ").unwrap();
    }
    write!(x, "trailer\n<< /Size {} /Root 1 0 R /Info << /Title (Sample agreement - made up) >> >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, xref).unwrap();
    out.extend_from_slice(x.as_bytes());
    out
}

/// A round red stamp (도장 look) on a white background, as a scanned stamp would come in: PNG bytes.
pub fn sample_stamp_png() -> Vec<u8> {
    let (w, h) = (360u32, 360u32);
    let mut pm = tiny_skia::Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::WHITE);
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(0xc6, 0x2a, 0x22, 255);
    paint.anti_alias = true;
    let ring = tiny_skia::PathBuilder::from_circle(180.0, 180.0, 150.0).unwrap();
    pm.stroke_path(&ring, &paint, &tiny_skia::Stroke { width: 18.0, ..Default::default() }, tiny_skia::Transform::identity(), None);
    // a made-up mark inside: a cross and a bar
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(110.0, 120.0);
    pb.line_to(250.0, 120.0);
    pb.move_to(180.0, 120.0);
    pb.line_to(180.0, 250.0);
    pb.move_to(110.0, 250.0);
    pb.line_to(250.0, 250.0);
    pm.stroke_path(&pb.finish().unwrap(), &paint, &tiny_skia::Stroke { width: 22.0, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, tiny_skia::Transform::identity(), None);
    pm.encode_png().unwrap()
}

/// Opens the made-up example document (Android has no file picker yet).
pub fn open_example(app: &mut crate::model::App) -> Result<(), String> {
    let name = if app.lang == sw_i18n::Lang::Ko { "예제 계약서.pdf" } else { "Example agreement.pdf" };
    app.open_pdf_bytes(name, sample_pdf(3), None)
}
