//! Dev tool: merges the app's split web fonts (Google Fonts subsets, `unicode-range` WOFF2 files listed in
//! `desktop/app/fonts/fonts.css`) into one TrueType file per family and weight, so Slint can use IBM Plex Sans KR
//! as one family. Run once; the outputs live in `rust/app/fonts/` (OFL, see the LICENSE files copied there).
//!
//!   cargo run -p sealworks --example fontpack -- <fonts.css> "<family>" <weight> <out.ttf>
//!
//! Only what a renderer needs is kept: glyf/loca, cmap (format 12), hmtx/hhea, maxp, head, OS/2, name, post (v3).
//! Hinting (fpgm/prep/cvt and glyph instructions) and layout tables (GSUB/GPOS/kern) are dropped: Hangul and
//! Latin UI text render fine without them, and the subsets' hinting programs can't be mixed.

use std::collections::BTreeMap;
use std::path::Path;

fn u16b(d: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([d[o], d[o + 1]])
}
fn i16b(d: &[u8], o: usize) -> i16 {
    u16b(d, o) as i16
}
fn u32b(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

struct Font {
    data: Vec<u8>,
    tables: BTreeMap<[u8; 4], (usize, usize)>,
}

impl Font {
    fn parse(data: Vec<u8>) -> Font {
        let n = u16b(&data, 4) as usize;
        let mut tables = BTreeMap::new();
        for i in 0..n {
            let r = 12 + 16 * i;
            let tag: [u8; 4] = data[r..r + 4].try_into().unwrap();
            tables.insert(tag, (u32b(&data, r + 8) as usize, u32b(&data, r + 12) as usize));
        }
        Font { data, tables }
    }
    fn t(&self, tag: &[u8; 4]) -> &[u8] {
        let (o, l) = self.tables.get(tag).unwrap_or_else(|| panic!("missing table {}", String::from_utf8_lossy(tag)));
        &self.data[*o..*o + *l]
    }
    fn num_glyphs(&self) -> usize {
        u16b(self.t(b"maxp"), 4) as usize
    }
    fn glyph(&self, g: usize) -> &[u8] {
        let long = i16b(self.t(b"head"), 50) == 1;
        let loca = self.t(b"loca");
        let (a, b) = if long {
            (u32b(loca, g * 4) as usize, u32b(loca, g * 4 + 4) as usize)
        } else {
            (u16b(loca, g * 2) as usize * 2, u16b(loca, g * 2 + 2) as usize * 2)
        };
        &self.t(b"glyf")[a..b]
    }
    fn metric(&self, g: usize) -> (u16, i16) {
        let nh = u16b(self.t(b"hhea"), 34) as usize;
        let hm = self.t(b"hmtx");
        if g < nh {
            (u16b(hm, g * 4), i16b(hm, g * 4 + 2))
        } else {
            (u16b(hm, (nh - 1) * 4), i16b(hm, nh * 4 + (g - nh) * 2))
        }
    }
    /// char -> glyph from the best Unicode cmap subtable (format 12 or 4).
    fn cmap(&self) -> Vec<(u32, u16)> {
        let c = self.t(b"cmap");
        let n = u16b(c, 2) as usize;
        let mut best: Option<usize> = None;
        for i in 0..n {
            let (pid, eid, off) = (u16b(c, 4 + i * 8), u16b(c, 6 + i * 8), u32b(c, 8 + i * 8) as usize);
            let fmt = u16b(c, off);
            if (pid == 3 && (eid == 1 || eid == 10)) || pid == 0 {
                if best.map(|b| u16b(c, b) != 12).unwrap_or(true) && (fmt == 4 || fmt == 12) {
                    best = Some(off);
                }
            }
        }
        let off = best.expect("no unicode cmap");
        let mut out = vec![];
        match u16b(c, off) {
            12 => {
                let groups = u32b(c, off + 12) as usize;
                for g in 0..groups {
                    let r = off + 16 + g * 12;
                    let (s, e, gid) = (u32b(c, r), u32b(c, r + 4), u32b(c, r + 8));
                    for ch in s..=e {
                        out.push((ch, (gid + ch - s) as u16));
                    }
                }
            }
            4 => {
                let segx2 = u16b(c, off + 6) as usize;
                let ends = off + 14;
                let starts = ends + segx2 + 2;
                let deltas = starts + segx2;
                let ranges = deltas + segx2;
                for s in 0..segx2 / 2 {
                    let (end, start) = (u16b(c, ends + s * 2) as u32, u16b(c, starts + s * 2) as u32);
                    let delta = u16b(c, deltas + s * 2);
                    let ro = u16b(c, ranges + s * 2) as usize;
                    if start == 0xFFFF {
                        continue;
                    }
                    for ch in start..=end {
                        let gid = if ro == 0 {
                            (ch as u16).wrapping_add(delta)
                        } else {
                            let p = ranges + s * 2 + ro + (ch - start) as usize * 2;
                            let g = u16b(c, p);
                            if g == 0 { 0 } else { g.wrapping_add(delta) }
                        };
                        if gid != 0 {
                            out.push((ch, gid));
                        }
                    }
                }
            }
            f => panic!("cmap format {f}"),
        }
        out
    }
}

/// Copies a glyph with component ids remapped and instructions removed.
fn rewrite_glyph(src: &[u8], map: &dyn Fn(u16) -> u16) -> Vec<u8> {
    if src.is_empty() {
        return vec![];
    }
    let nc = i16b(src, 0);
    let mut out = src[..10].to_vec();
    if nc >= 0 {
        let nc = nc as usize;
        let ends = &src[10..10 + nc * 2];
        out.extend_from_slice(ends);
        let il = u16b(src, 10 + nc * 2) as usize;
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&src[10 + nc * 2 + 2 + il..]);
    } else {
        let mut p = 10;
        loop {
            let flags = u16b(src, p);
            let gid = u16b(src, p + 2);
            let mut len = 4 + if flags & 1 != 0 { 4 } else { 2 };
            if flags & 0x8 != 0 {
                len += 2
            } else if flags & 0x40 != 0 {
                len += 4
            } else if flags & 0x80 != 0 {
                len += 8
            }
            let mut comp = src[p..p + len].to_vec();
            let nf = flags & !0x100; // no instructions
            comp[0..2].copy_from_slice(&nf.to_be_bytes());
            comp[2..4].copy_from_slice(&map(gid).to_be_bytes());
            out.extend_from_slice(&comp);
            p += len;
            if flags & 0x20 == 0 {
                break;
            }
        }
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

fn checksum(d: &[u8]) -> u32 {
    let mut s = 0u32;
    for c in d.chunks(4) {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        s = s.wrapping_add(u32::from_be_bytes(w));
    }
    s
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (css_path, family, weight, out) = (Path::new(&a[1]), a[2].as_str(), a[3].as_str(), Path::new(&a[4]));
    let css = std::fs::read_to_string(css_path).unwrap();
    let dir = css_path.parent().unwrap();
    let mut files = vec![];
    for block in css.split("@font-face").skip(1) {
        let fam_ok = block.contains(&format!("font-family: '{family}'"));
        let wt_ok = block.contains(&format!("font-weight: {weight};"));
        if fam_ok && wt_ok {
            let url = block.split("url(").nth(1).unwrap().split(')').next().unwrap();
            files.push(dir.join(url));
        }
    }
    // The CSS lists the Korean subsets first and Latin last; the browser prefers the last matching face, so the
    // Latin subset's glyphs win for shared characters (digits, punctuation): process in reverse.
    files.reverse();
    assert!(!files.is_empty(), "no faces for {family} {weight}");
    let fonts: Vec<Font> = files
        .iter()
        .map(|f| {
            let raw = std::fs::read(f).unwrap();
            Font::parse(if raw.starts_with(b"wOF2") { wuff::decompress_woff2(&raw).unwrap() } else { raw })
        })
        .collect();

    let mut glyphs: Vec<Vec<u8>> = vec![];
    let mut metrics: Vec<(u16, i16)> = vec![];
    let mut cmap: BTreeMap<u32, u16> = BTreeMap::new();
    let mut maxp_max = [0u16; 13];
    for (fi, f) in fonts.iter().enumerate() {
        let base = glyphs.len() as u16;
        let skip = if fi == 0 { 0 } else { 1 }; // .notdef only from the first
        let map = |g: u16| if g == 0 { 0 } else { base + g - skip as u16 };
        for g in skip..f.num_glyphs() {
            glyphs.push(rewrite_glyph(f.glyph(g), &map));
            metrics.push(f.metric(g));
        }
        for (ch, g) in f.cmap() {
            cmap.entry(ch).or_insert(map(g));
        }
        let m = f.t(b"maxp");
        if m.len() >= 32 {
            for i in 0..13 {
                maxp_max[i] = maxp_max[i].max(u16b(m, 6 + i * 2));
            }
        }
    }
    let n = glyphs.len();
    assert!(n < 65535, "too many glyphs: {n}");
    let f0 = &fonts[0];

    // glyf + loca (long)
    let mut glyf = vec![];
    let mut loca = vec![];
    for g in &glyphs {
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
    // hmtx: all long metrics
    let mut hmtx = vec![];
    let mut adv_max = 0u16;
    for (adv, lsb) in &metrics {
        hmtx.extend_from_slice(&adv.to_be_bytes());
        hmtx.extend_from_slice(&lsb.to_be_bytes());
        adv_max = adv_max.max(*adv);
    }
    let mut hhea = f0.t(b"hhea").to_vec();
    hhea[10..12].copy_from_slice(&adv_max.to_be_bytes());
    hhea[34..36].copy_from_slice(&(n as u16).to_be_bytes());
    let mut head = f0.t(b"head").to_vec();
    head[8..12].copy_from_slice(&[0; 4]);
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let mut maxp = f0.t(b"maxp").to_vec();
    maxp[4..6].copy_from_slice(&(n as u16).to_be_bytes());
    if maxp.len() >= 32 {
        for i in 0..13 {
            maxp[6 + i * 2..8 + i * 2].copy_from_slice(&maxp_max[i].to_be_bytes());
        }
        // no hinting programs any more
        maxp[14..16].copy_from_slice(&1u16.to_be_bytes()); // maxZones = 1
        maxp[26..28].copy_from_slice(&0u16.to_be_bytes()); // maxSizeOfInstructions
    }
    let mut post = f0.t(b"post")[..32].to_vec();
    post[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());
    // cmap: one format 12 subtable for (0,4) and (3,10)
    let mut groups: Vec<(u32, u32, u32)> = vec![];
    for (&ch, &g) in &cmap {
        if let Some(last) = groups.last_mut() {
            if last.1 + 1 == ch && last.2 + (ch - last.0) == g as u32 {
                last.1 = ch;
                continue;
            }
        }
        groups.push((ch, ch, g as u32));
    }
    let mut sub = vec![];
    sub.extend_from_slice(&12u16.to_be_bytes());
    sub.extend_from_slice(&0u16.to_be_bytes());
    sub.extend_from_slice(&((16 + groups.len() * 12) as u32).to_be_bytes());
    sub.extend_from_slice(&0u32.to_be_bytes());
    sub.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    for (s, e, g) in &groups {
        for v in [s, e, g] {
            sub.extend_from_slice(&v.to_be_bytes());
        }
    }
    let mut cmapt = vec![0, 0, 0, 2];
    for (pid, eid) in [(0u16, 4u16), (3, 10)] {
        cmapt.extend_from_slice(&pid.to_be_bytes());
        cmapt.extend_from_slice(&eid.to_be_bytes());
        cmapt.extend_from_slice(&20u32.to_be_bytes());
    }
    cmapt.extend_from_slice(&sub);

    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"OS/2", f0.t(b"OS/2").to_vec()),
        (*b"cmap", cmapt),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", f0.t(b"name").to_vec()),
        (*b"post", post),
    ];
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let nt = tables.len() as u16;
    let es = 15 - nt.leading_zeros() as u16; // floor(log2)
    let mut font = vec![];
    font.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    font.extend_from_slice(&nt.to_be_bytes());
    font.extend_from_slice(&((1u16 << es) * 16).to_be_bytes());
    font.extend_from_slice(&es.to_be_bytes());
    font.extend_from_slice(&(nt * 16 - (1u16 << es) * 16).to_be_bytes());
    let mut off = 12 + 16 * tables.len();
    let mut body = vec![];
    let mut head_at = 0;
    for (tag, d) in &tables {
        font.extend_from_slice(tag);
        font.extend_from_slice(&checksum(d).to_be_bytes());
        font.extend_from_slice(&(off as u32).to_be_bytes());
        font.extend_from_slice(&(d.len() as u32).to_be_bytes());
        if tag == b"head" {
            head_at = off;
        }
        body.extend_from_slice(d);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        off = 12 + 16 * tables.len() + body.len();
    }
    font.extend_from_slice(&body);
    let adj = 0xB1B0_AFBAu32.wrapping_sub(checksum(&font));
    font[head_at + 8..head_at + 12].copy_from_slice(&adj.to_be_bytes());
    std::fs::write(out, &font).unwrap();
    eprintln!("{family} {weight}: {} subsets, {n} glyphs, {} chars, {} bytes -> {}", fonts.len(), cmap.len(), font.len(), out.display());
}
