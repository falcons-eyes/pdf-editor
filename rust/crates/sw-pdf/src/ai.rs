//! The No AI notice (AI 사용 거부 표시), ported from `aiXmp`, `addAiNotice` and `drawAiLine`:
//!
//! * an XMP packet in the catalog's `/Metadata` with the W3C TDMRep reservation (`tdm:reservation` = 1), the IPTC
//!   PLUS data-mining property (`plus:DataMining` = DMI-PROHIBITED-AIMLTRAINING) and a rights sentence (`dc:rights`,
//!   x-default and the document's language first, then the other one). An existing packet keeps everything else
//!   it says; only these three properties are replaced.
//! * optionally a visible line of real text in dark grey at the foot of every page (as the page is shown, also
//!   when it's rotated): the standard Korean font (HYGoThic-Medium, Adobe-Korea1, not embedded) for Korean,
//!   Helvetica for English.
//!
//! This is a statement of rights, not a technical barrier.
use crate::util::{add_resource, append_content, fmt, name, q_streams, wrap_contents};
use crate::Result;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ko,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiNotice {
    /// the document's language ([`doc_lang`])
    pub lang: Lang,
    /// also draw the visible line at the foot of every page
    pub line: bool,
}

pub const NS_X: &str = "adobe:ns:meta/";
pub const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
pub const NS_TDM: &str = "http://www.w3.org/ns/tdmrep/";
pub const NS_PLUS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
pub const PLUS_NO_AI: &str = "http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING";

/// `ai.rights` in the page's strings.
pub fn rights(lang: Lang) -> &'static str {
    match lang {
        Lang::Ko => "권리자는 이 문서를 AI 학습과 분석을 포함한 텍스트와 데이터 마이닝에 쓰는 것을 허락하지 않습니다.",
        Lang::En => "The rights holder reserves this document from text and data mining, including AI training and analysis.",
    }
}

/// `ai.line` in the page's strings.
pub fn line_text(lang: Lang) -> &'static str {
    match lang {
        Lang::Ko => "권리자의 허락 없이 이 문서를 AI 학습이나 분석에 쓸 수 없습니다.",
        Lang::En => "This document may not be used for AI training or analysis without the rights holder's permission.",
    }
}

/// `docLang`: Korean when the text of the first pages has Hangul, English when it has Latin words, else the UI's.
/// (The text comes from sw-render's text runs of the first three pages, up to about 4000 characters.)
pub fn doc_lang(text: &str, ui: Lang) -> Lang {
    if text.chars().any(|c| ('가'..='힣').contains(&c)) {
        return Lang::Ko;
    }
    let mut run = 0;
    for c in text.chars() {
        if c.is_ascii_alphabetic() {
            run += 1;
            if run >= 3 {
                return Lang::En;
            }
        } else {
            run = 0;
        }
    }
    ui
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Our rdf:Description, serialized as Chrome's XMLSerializer writes the element the page builds.
fn our_description(lang: Lang, declare_rdf: bool) -> String {
    let other = if lang == Lang::En { Lang::Ko } else { Lang::En };
    let tag = |l: Lang| if l == Lang::En { "en" } else { "ko" };
    let mut s = String::from("<rdf:Description");
    if declare_rdf {
        s += &format!(" xmlns:rdf=\"{NS_RDF}\"");
    }
    s += &format!(" rdf:about=\"\" xmlns:dc=\"{NS_DC}\" xmlns:tdm=\"{NS_TDM}\" xmlns:plus=\"{NS_PLUS}\">");
    s += "<tdm:reservation>1</tdm:reservation>";
    s += &format!("<plus:DataMining>{PLUS_NO_AI}</plus:DataMining>");
    s += "<dc:rights><rdf:Alt>";
    for (t, l) in [("x-default", lang), (tag(lang), lang), (tag(other), other)] {
        s += &format!("<rdf:li xml:lang=\"{t}\">{}</rdf:li>", esc(rights(l)));
    }
    s += "</rdf:Alt></dc:rights></rdf:Description>";
    s
}

fn wrap_packet(body: &str) -> String {
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n{body}\n{}<?xpacket end=\"w\"?>",
        (" ".repeat(99) + "\n").repeat(20)
    )
}

/// `aiXmp(existing, lang)`: the XMP packet with the notice, merged into `existing` when it parses.
pub fn xmp(existing: Option<&str>, lang: Lang) -> String {
    if let Some(e) = existing {
        if let Some(body) = merge(e, lang) {
            return wrap_packet(&body);
        }
    }
    let body = format!(
        "<x:xmpmeta xmlns:x=\"{NS_X}\"><rdf:RDF xmlns:rdf=\"{NS_RDF}\">{}</rdf:RDF></x:xmpmeta>",
        our_description(lang, false)
    );
    wrap_packet(&body)
}

fn is_ours(ns: &[u8], local: &[u8]) -> bool {
    ns == NS_TDM.as_bytes() || (ns == NS_PLUS.as_bytes() && local == b"DataMining") || (ns == NS_DC.as_bytes() && local == b"rights")
}

/// The existing packet's root element with our three properties removed from every rdf:Description and our
/// Description appended to the first rdf:RDF; None when it doesn't parse or has no rdf:RDF.
fn merge(existing: &str, lang: Lang) -> Option<String> {
    let mut r = NsReader::from_str(existing);
    r.config_mut().expand_empty_elements = false;
    let mut out = String::new();
    let mut depth = 0usize; // element depth
    let mut root_seen = false;
    let mut root_done = false;
    let mut skip_until: Option<usize> = None; // dropping an element of ours: skip until depth falls back to this
    let mut desc_depth: Vec<usize> = vec![]; // open rdf:Description depths
    let mut rdf_open: Option<(usize, bool)> = None; // (depth, prefix is "rdf")
    let mut inserted = false;
    loop {
        let (res, ev) = r.read_resolved_event().ok()?;
        let ns: Vec<u8> = match res {
            ResolveResult::Bound(n) => n.as_ref().to_vec(),
            _ => vec![],
        };
        match ev {
            Event::Eof => break,
            Event::Decl(_) | Event::PI(_) | Event::DocType(_) if depth == 0 => continue, // xpacket PIs: outside the root
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(ev, Event::Empty(_));
                if depth == 0 {
                    if root_done {
                        return None;
                    }
                    root_seen = true;
                }
                if skip_until.is_some() {
                    if !empty {
                        depth += 1;
                    }
                    continue;
                }
                let local = e.local_name().as_ref().to_vec();
                // a child of an rdf:Description that is ours: drop it with everything inside
                if desc_depth.last() == Some(&depth) && is_ours(&ns, &local) {
                    if !empty {
                        skip_until = Some(depth);
                        depth += 1;
                    }
                    continue;
                }
                let is_desc = ns == NS_RDF.as_bytes() && local == b"Description";
                let tag = rebuild_tag(&r, e, is_desc)?;
                out.push('<');
                out.push_str(&tag);
                if empty {
                    if ns == NS_RDF.as_bytes() && local == b"RDF" && !inserted {
                        // <rdf:RDF/>: open it to hold our Description
                        out.push('>');
                        out.push_str(&our_description(lang, e.name().prefix().map(|p| p.as_ref() != b"rdf").unwrap_or(true)));
                        out.push_str(&format!("</{}>", String::from_utf8_lossy(e.name().as_ref())));
                        inserted = true;
                    } else {
                        out.push_str("/>");
                    }
                    if depth == 0 {
                        root_done = true;
                    }
                } else {
                    out.push('>');
                    depth += 1;
                    if is_desc {
                        desc_depth.push(depth);
                    }
                    if ns == NS_RDF.as_bytes() && local == b"RDF" && rdf_open.is_none() && !inserted {
                        let rdf_prefix = e.name().prefix().map(|p| p.as_ref() == b"rdf").unwrap_or(false);
                        rdf_open = Some((depth, rdf_prefix));
                    }
                }
            }
            Event::End(ref e) => {
                depth = depth.checked_sub(1)?;
                if let Some(d) = skip_until {
                    if depth == d {
                        skip_until = None;
                    }
                    continue;
                }
                if desc_depth.last() == Some(&(depth + 1)) {
                    desc_depth.pop();
                }
                if let Some((d, rdf_prefix)) = rdf_open {
                    if d == depth + 1 && !inserted {
                        out.push_str(&our_description(lang, !rdf_prefix));
                        inserted = true;
                        rdf_open = None;
                    }
                }
                out.push_str(&format!("</{}>", String::from_utf8_lossy(e.name().as_ref())));
                if depth == 0 {
                    root_done = true;
                }
            }
            Event::Text(ref t) => {
                if skip_until.is_some() || depth == 0 {
                    continue;
                }
                let s = t.decode().ok()?;
                let s = quick_xml::escape::unescape(&s).ok()?;
                out.push_str(&esc(&s));
            }
            Event::GeneralRef(ref g) => {
                if skip_until.is_some() || depth == 0 {
                    continue;
                }
                let n = g.decode().ok()?;
                let r = format!("&{n};");
                let s = quick_xml::escape::unescape(&r).ok()?.into_owned();
                out.push_str(&esc(&s));
            }
            Event::CData(ref c) => {
                if skip_until.is_some() || depth == 0 {
                    continue;
                }
                out.push_str(&esc(&String::from_utf8_lossy(c.as_ref())));
            }
            Event::Comment(ref c) => {
                if skip_until.is_some() || depth == 0 {
                    continue;
                }
                out.push_str(&format!("<!--{}-->", String::from_utf8_lossy(c.as_ref())));
            }
            Event::PI(ref p) => {
                if skip_until.is_some() {
                    continue;
                }
                out.push_str(&format!("<?{}?>", String::from_utf8_lossy(p.as_ref())));
            }
            _ => {}
        }
    }
    (root_seen && inserted && depth == 0).then_some(out)
}

fn attr_value(a: &quick_xml::events::attributes::Attribute) -> Option<String> {
    let raw = String::from_utf8_lossy(&a.value).into_owned();
    let v = quick_xml::escape::unescape(&raw).ok()?.into_owned();
    Some(v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"))
}

/// A start tag as Chrome's XMLSerializer writes a parsed element: the namespace declarations first, then the
/// other attributes in order, double quotes. `drop_ours`: leave out attributes of ours (an rdf:Description with
/// e.g. `tdm:reservation="0"` in attribute form).
fn rebuild_tag(r: &NsReader<&[u8]>, e: &BytesStart, drop_ours: bool) -> Option<String> {
    let mut decls = String::new();
    let mut rest = String::new();
    for a in e.attributes() {
        let a = a.ok()?;
        let key = a.key;
        let is_xmlns = key.as_ref() == b"xmlns" || key.as_ref().starts_with(b"xmlns:");
        if !is_xmlns && drop_ours {
            let (res, local) = r.resolve_attribute(key);
            if let ResolveResult::Bound(n) = res {
                if is_ours(n.as_ref(), local.as_ref()) {
                    continue;
                }
            }
        }
        let text = format!(" {}=\"{}\"", String::from_utf8_lossy(key.as_ref()), attr_value(&a)?);
        if is_xmlns {
            decls.push_str(&text);
        } else {
            rest.push_str(&text);
        }
    }
    Some(format!("{}{decls}{rest}", String::from_utf8_lossy(e.name().as_ref())))
}

/// Does an XMP packet carry a "no AI" reservation (`aiNoticeIn`)?
pub fn notice_in(xml: &str) -> bool {
    let mut r = NsReader::from_str(xml);
    let mut stack: Vec<(Vec<u8>, Vec<u8>)> = vec![];
    let hit = |ns: &[u8], local: &[u8], v: &str| {
        (ns == NS_TDM.as_bytes() && local == b"reservation" && v.trim() == "1")
            || (ns == NS_PLUS.as_bytes() && local == b"DataMining" && v.to_ascii_uppercase().contains("DMI-PROHIBITED"))
    };
    let mut ok = true;
    loop {
        match r.read_resolved_event() {
            Ok((res, Event::Start(e))) | Ok((res, Event::Empty(e))) => {
                let ns = match res {
                    ResolveResult::Bound(n) => n.as_ref().to_vec(),
                    _ => vec![],
                };
                let local = e.local_name().as_ref().to_vec();
                for a in e.attributes().flatten() {
                    let v = String::from_utf8_lossy(&a.value).into_owned();
                    let (ares, alocal) = r.resolve_attribute(a.key);
                    if let ResolveResult::Bound(n) = ares {
                        if hit(n.as_ref(), alocal.as_ref(), &v) {
                            return true;
                        }
                    }
                    if ns == NS_PLUS.as_bytes() && local == b"DataMining" && v.to_ascii_uppercase().contains("DMI-PROHIBITED") {
                        return true;
                    }
                }
                stack.push((ns, local));
            }
            Ok((_, Event::Text(t))) => {
                if let Some((ns, local)) = stack.last() {
                    let v = t.decode().map(|c| c.into_owned()).unwrap_or_default();
                    if hit(ns, local, &v) {
                        return true;
                    }
                }
            }
            Ok((_, Event::End(_))) => {
                stack.pop();
            }
            Ok((_, Event::Eof)) => break,
            Ok(_) => {}
            Err(_) => {
                ok = false;
                break;
            }
        }
    }
    if ok {
        return false;
    }
    // unparsable: the page's regular expressions
    let up = xml.to_ascii_uppercase();
    if up.contains("DMI-PROHIBITED") {
        return true;
    }
    let mut rest = xml;
    while let Some(i) = rest.find("tdm:reservation") {
        let tail = rest[i + "tdm:reservation".len()..].trim_start();
        if let Some(t) = tail.strip_prefix('=') {
            let t = t.trim_start();
            if (t.starts_with('"') || t.starts_with('\'')) && t[1..].trim_start().starts_with('1') {
                return true;
            }
        } else if let Some(t) = tail.strip_prefix('>') {
            let t = t.trim_start();
            if t.starts_with('1') && t[1..].trim_start().starts_with('<') {
                return true;
            }
        }
        rest = &rest[i + 1..];
    }
    false
}

/// Helvetica advance widths (AFM, 1/1000 em) for WinAnsi 32..=126.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, // 32..47
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, // 48..63
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, // 64..79
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, // 80..95
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, // 96..111
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, // 112..126
];

/// Helvetica AFM kerning pairs (KPX, 1/1000 em) between WinAnsi 32..=126, as pdf-lib applies them in
/// `widthOfTextAtSize`.
const HELVETICA_KERN: &[(u8, u8, i16)] = &[
    (32,84,-50), (32,86,-50), (32,87,-40), (32,89,-90), (46,32,-60), (58,32,-50), (59,32,-50), (65,67,-30), (65,71,-30), (65,79,-30),
    (65,81,-30), (65,84,-120), (65,85,-50), (65,86,-70), (65,87,-50), (65,89,-100), (65,117,-30), (65,118,-40), (65,119,-40), (65,121,-40),
    (66,44,-20), (66,46,-20), (66,85,-10), (67,44,-30), (67,46,-30), (68,44,-70), (68,46,-70), (68,65,-40), (68,86,-70), (68,87,-40),
    (68,89,-90), (70,44,-150), (70,46,-150), (70,65,-80), (70,97,-50), (70,101,-30), (70,111,-30), (70,114,-45), (74,44,-30), (74,46,-30),
    (74,65,-20), (74,97,-20), (74,117,-20), (75,79,-50), (75,101,-40), (75,111,-40), (75,117,-30), (75,121,-50), (76,84,-110), (76,86,-110),
    (76,87,-70), (76,89,-140), (76,121,-30), (79,44,-40), (79,46,-40), (79,65,-20), (79,84,-40), (79,86,-50), (79,87,-30), (79,88,-60),
    (79,89,-70), (80,44,-180), (80,46,-180), (80,65,-120), (80,97,-40), (80,101,-50), (80,111,-50), (81,85,-10), (82,79,-20), (82,84,-30),
    (82,85,-40), (82,86,-50), (82,87,-30), (82,89,-50), (83,44,-20), (83,46,-20), (84,44,-120), (84,45,-140), (84,46,-120), (84,58,-20),
    (84,59,-20), (84,65,-120), (84,79,-40), (84,97,-120), (84,101,-120), (84,111,-120), (84,114,-120), (84,117,-120), (84,119,-120), (84,121,-120),
    (85,44,-40), (85,46,-40), (85,65,-40), (86,44,-125), (86,45,-80), (86,46,-125), (86,58,-40), (86,59,-40), (86,65,-80), (86,71,-40),
    (86,79,-40), (86,97,-70), (86,101,-80), (86,111,-80), (86,117,-70), (87,44,-80), (87,45,-40), (87,46,-80), (87,65,-50), (87,79,-20),
    (87,97,-40), (87,101,-30), (87,111,-30), (87,117,-30), (87,121,-20), (89,44,-140), (89,45,-140), (89,46,-140), (89,58,-60), (89,59,-60),
    (89,65,-110), (89,79,-85), (89,97,-140), (89,101,-140), (89,105,-20), (89,111,-140), (89,117,-110), (97,118,-20), (97,119,-20), (97,121,-30),
    (98,44,-40), (98,46,-40), (98,98,-10), (98,108,-20), (98,117,-20), (98,118,-20), (98,121,-20), (99,44,-15), (99,107,-20), (101,44,-15),
    (101,46,-15), (101,118,-30), (101,119,-20), (101,120,-30), (101,121,-20), (102,44,-30), (102,46,-30), (102,97,-30), (102,101,-30), (102,111,-30),
    (103,114,-10), (104,121,-30), (107,101,-20), (107,111,-20), (109,117,-10), (109,121,-15), (110,117,-10), (110,118,-20), (110,121,-15), (111,44,-40),
    (111,46,-40), (111,118,-15), (111,119,-15), (111,120,-30), (111,121,-30), (112,44,-35), (112,46,-35), (112,121,-30), (114,44,-50), (114,46,-50),
    (114,58,30), (114,59,30), (114,97,-10), (114,105,15), (114,107,15), (114,108,15), (114,109,25), (114,110,25), (114,112,30), (114,116,40),
    (114,117,15), (114,118,30), (114,121,30), (115,44,-15), (115,46,-15), (115,119,-30), (118,44,-80), (118,46,-80), (118,97,-25), (118,101,-25),
    (118,111,-25), (119,44,-60), (119,46,-60), (119,97,-15), (119,101,-10), (119,111,-10), (120,101,-30), (121,44,-100), (121,46,-100), (121,97,-20),
    (121,101,-20), (121,111,-20), (122,101,-15), (122,111,-15),
];

/// Adds the notice to `doc`: `/Metadata` in the catalog, and the line on every page when asked.
pub fn add_notice(doc: &mut Document, notice: AiNotice) -> Result<()> {
    let existing = {
        let cat = doc.catalog()?;
        cat.get(b"Metadata").ok().and_then(|o| o.as_reference().ok()).and_then(|id| {
            let s = doc.get_object(id).ok()?.as_stream().ok()?;
            let data = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
            String::from_utf8(data).ok()
        })
    };
    let packet = xmp(existing.as_deref(), notice.lang);
    let mut d = Dictionary::new();
    d.set("Type", name("Metadata"));
    d.set("Subtype", name("XML"));
    let mut s = Stream::new(d, packet.into_bytes());
    s.allows_compression = false;
    let id = doc.add_object(s);
    doc.catalog_mut()?.set("Metadata", Object::Reference(id));
    if notice.line {
        draw_line(doc, notice.lang)?;
    }
    Ok(())
}

fn draw_line(doc: &mut Document, lang: Lang) -> Result<()> {
    const SIZE: f64 = 7.0;
    const GAP: f64 = 14.0;
    let text = line_text(lang);
    let font_id: ObjectId;
    let encoded: Vec<u8>;
    let em: f64; // width in em at size 1
    if text.chars().any(|c| c as u32 > 0xFF) {
        let fd = doc.add_object(Object::Dictionary({
            let mut d = Dictionary::new();
            d.set("Type", name("FontDescriptor"));
            d.set("FontName", name("HYGoThic-Medium"));
            d.set("Flags", 6);
            d.set("FontBBox", Object::Array([-6, -145, 1003, 880].iter().map(|&v| Object::Integer(v)).collect()));
            d.set("ItalicAngle", 0);
            d.set("Ascent", 880);
            d.set("Descent", -120);
            d.set("CapHeight", 880);
            d.set("StemV", 93);
            d
        }));
        let cid = doc.add_object(Object::Dictionary({
            let mut d = Dictionary::new();
            d.set("Type", name("Font"));
            d.set("Subtype", name("CIDFontType0"));
            d.set("BaseFont", name("HYGoThic-Medium"));
            let mut si = Dictionary::new();
            si.set("Registry", Object::String(b"Adobe".to_vec(), StringFormat::Literal));
            si.set("Ordering", Object::String(b"Korea1".to_vec(), StringFormat::Literal));
            si.set("Supplement", 2);
            d.set("CIDSystemInfo", Object::Dictionary(si));
            d.set("FontDescriptor", Object::Reference(fd));
            d.set("DW", 1000);
            d.set(
                "W",
                Object::Array(vec![1.into(), Object::Array(vec![333.into()]), 2.into(), 95.into(), 500.into()]),
            );
            d
        }));
        font_id = doc.add_object(Object::Dictionary({
            let mut d = Dictionary::new();
            d.set("Type", name("Font"));
            d.set("Subtype", name("Type0"));
            d.set("BaseFont", name("HYGoThic-Medium-UniKS-UTF16-H"));
            d.set("Encoding", name("UniKS-UTF16-H"));
            d.set("DescendantFonts", Object::Array(vec![Object::Reference(cid)]));
            d
        }));
        encoded = text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        em = text.chars().map(|c| if c == ' ' { 0.333 } else if (c as u32) < 0x80 { 0.5 } else { 1.0 }).sum();
    } else {
        font_id = doc.add_object(Object::Dictionary({
            let mut d = Dictionary::new();
            d.set("Type", name("Font"));
            d.set("Subtype", name("Type1"));
            d.set("BaseFont", name("Helvetica"));
            d.set("Encoding", name("WinAnsiEncoding"));
            d
        }));
        encoded = text.bytes().collect();
        let b = text.as_bytes();
        em = (0..b.len())
            .map(|i| {
                let w = if (32..=126).contains(&b[i]) { HELVETICA[(b[i] - 32) as usize] as f64 } else { 0.0 };
                let k = b.get(i + 1).and_then(|&n| HELVETICA_KERN.iter().find(|p| p.0 == b[i] && p.1 == n)).map(|p| p.2 as f64).unwrap_or(0.0);
                (w + k) / 1000.0
            })
            .sum();
    }
    let (q, qq) = q_streams(doc);
    let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    for page in pages {
        let g = crate::geom::PageGeom::of(doc, page);
        let [bx, by, bw, bh] = g.crop_box;
        let rot = (((g.raw_rotate as f64 / 90.0).round() as i64 * 90) % 360 + 360) % 360;
        let across = if rot % 180 != 0 { bh } else { bw };
        let size = (SIZE * (across - 36.0) / (em * SIZE)).min(SIZE).max(4.0);
        let w = em * size;
        let rad = (rot as f64).to_radians();
        let (c, s) = (rad.cos().round(), rad.sin().round());
        let (x, y) = match rot {
            90 => (bx + bw - GAP, by + bh / 2.0 - w / 2.0),
            180 => (bx + bw / 2.0 + w / 2.0, by + bh - GAP),
            270 => (bx + GAP, by + bh / 2.0 + w / 2.0),
            _ => (bx + bw / 2.0 - w / 2.0, by + GAP),
        };
        wrap_contents(doc, page, q, qq);
        let key = add_resource(doc, page, "Font", "SwNoAI", Object::Reference(font_id));
        let hex: String = encoded.iter().map(|b| format!("{b:02X}")).collect();
        let ops = format!(
            "q\n0.35 g\nBT\n/{key} {} Tf\n{} {} {} {} {} {} Tm\n<{hex}> Tj\nET\nQ\n",
            fmt(size),
            fmt(c),
            fmt(s),
            fmt(-s),
            fmt(c),
            fmt(x),
            fmt(y)
        );
        append_content(doc, page, ops.as_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_packet() {
        let x = xmp(None, Lang::Ko);
        assert!(x.starts_with("<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta"));
        assert!(x.ends_with("<?xpacket end=\"w\"?>"));
        assert!(x.contains("<tdm:reservation>1</tdm:reservation>"));
        assert!(x.contains("<rdf:li xml:lang=\"x-default\">권리자는"));
        assert!(x.contains("<rdf:li xml:lang=\"en\">The rights holder"));
        assert!(notice_in(&x));
    }

    #[test]
    fn merge_keeps_other_properties_and_replaces_ours() {
        let old = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:tdm="http://www.w3.org/ns/tdmrep/" tdm:reservation="0" xmp:CreatorTool="Writer &amp; Co">
<xmp:CreateDate>2026-01-02</xmp:CreateDate>
<tdm:policy>https://example.invalid/p</tdm:policy>
</rdf:Description>
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Lease</rdf:li></rdf:Alt></dc:title><dc:rights>old</dc:rights></rdf:Description>
</rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>"#;
        let x = xmp(Some(old), Lang::En);
        assert!(x.contains("<xmp:CreateDate>2026-01-02</xmp:CreateDate>"));
        assert!(x.contains("xmp:CreatorTool=\"Writer &amp; Co\""));
        assert!(!x.contains("tdm:reservation=\"0\""));
        assert!(!x.contains("tdm:policy"));
        assert!(!x.contains(">old<"));
        assert!(x.contains("<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Lease</rdf:li></rdf:Alt></dc:title>"));
        assert_eq!(x.matches("<tdm:reservation>1</tdm:reservation>").count(), 1);
        assert!(x.contains("</rdf:Description></rdf:RDF></x:xmpmeta>"));
        assert!(x.contains("<rdf:li xml:lang=\"x-default\">The rights holder"));
        assert!(notice_in(&x));
    }

    #[test]
    fn unparsable_existing_starts_over() {
        let x = xmp(Some("<x:xmpmeta><broken"), Lang::En);
        assert!(x.contains("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF"));
    }

    #[test]
    fn languages() {
        assert_eq!(doc_lang("계약서 PAGE", Lang::En), Lang::Ko);
        assert_eq!(doc_lang("12 ab 34", Lang::Ko), Lang::Ko);
        assert_eq!(doc_lang("Lease", Lang::Ko), Lang::En);
    }
}
