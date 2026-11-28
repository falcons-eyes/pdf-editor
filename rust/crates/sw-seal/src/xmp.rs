//! The 1.3 "No AI notice" (AI 사용 거부 표시) as Verify reads it: the catalog's XMP /Metadata carries a
//! W3C TDMRep reservation (`tdm:reservation` = 1) or an IPTC PLUS data mining prohibition
//! (`plus:DataMining` … DMI-PROHIBITED…). Port of web/pdf-editor.html `aiNoticeIn`.

use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::NsReader;

pub const NS_TDM: &str = "http://www.w3.org/ns/tdmrep/";
pub const NS_PLUS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";

/// The catalog's /Metadata stream, decoded, as text
pub fn metadata_of(doc: &lopdf::Document) -> Option<String> {
    let cat = doc.catalog().ok()?;
    let (_, m) = doc.dereference(cat.get(b"Metadata").ok()?).ok()?;
    let s = m.as_stream().ok()?;
    let bytes = if s.dict.has(b"Filter") { s.decompressed_content().ok()? } else { s.content.clone() };
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn hit(ns: &[u8], local: &[u8], v: &str) -> bool {
    (ns == NS_TDM.as_bytes() && local == b"reservation" && v.trim() == "1")
        || (ns == NS_PLUS.as_bytes() && local == b"DataMining" && v.to_ascii_uppercase().contains("DMI-PROHIBITED"))
}

/// Does an XMP packet carry a "no AI" reservation?
pub fn ai_notice_in(xml: &str) -> bool {
    if xml.is_empty() {
        return false;
    }
    match parse(xml) {
        Some(found) => found,
        None => fallback(xml),
    }
}

/// None when the packet isn't well-formed XML
fn parse(xml: &str) -> Option<bool> {
    let mut r = NsReader::from_str(xml);
    r.config_mut().check_end_names = true;
    // open elements: (namespace, local name, text so far)
    let mut stack: Vec<(Vec<u8>, Vec<u8>, String)> = Vec::new();
    let mut found = false;
    let mut root_seen = false;
    loop {
        let (res, ev) = r.read_resolved_event().ok()?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                root_seen = true;
                let ns = match res {
                    ResolveResult::Bound(n) => n.as_ref().to_vec(),
                    ResolveResult::Unbound => Vec::new(),
                    ResolveResult::Unknown(_) => return None, // undeclared prefix: not well-formed with namespaces
                };
                let local = e.local_name().as_ref().to_vec();
                for a in e.attributes() {
                    let a = a.ok()?;
                    let (ares, alocal) = r.resolver().resolve_attribute(a.key);
                    let v = a.unescape_value().ok()?.into_owned();
                    let ans = match ares {
                        ResolveResult::Bound(n) => n.as_ref().to_vec(),
                        _ => Vec::new(),
                    };
                    if hit(&ans, alocal.as_ref(), &v) || (ns == NS_PLUS.as_bytes() && local == b"DataMining" && v.to_ascii_uppercase().contains("DMI-PROHIBITED")) {
                        found = true;
                    }
                }
                if matches!(ev, Event::Start(_)) {
                    stack.push((ns, local, String::new()));
                } else if hit(&ns, &local, "") {
                    found = true;
                }
            }
            Event::Text(t) => {
                let s = t.decode().ok()?.into_owned();
                let s = quick_xml::escape::unescape(&s).ok()?.into_owned();
                for (_, _, acc) in stack.iter_mut() {
                    acc.push_str(&s);
                }
            }
            Event::CData(t) => {
                let s = String::from_utf8_lossy(&t).into_owned();
                for (_, _, acc) in stack.iter_mut() {
                    acc.push_str(&s);
                }
            }
            Event::GeneralRef(g) => {
                let name = g.decode().ok()?.into_owned();
                let s = quick_xml::escape::unescape(&format!("&{name};")).ok()?.into_owned();
                for (_, _, acc) in stack.iter_mut() {
                    acc.push_str(&s);
                }
            }
            Event::End(_) => {
                let (ns, local, text) = stack.pop()?;
                if hit(&ns, &local, &text) {
                    found = true;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() || !root_seen {
        return None;
    }
    Some(found)
}

fn fallback(xml: &str) -> bool {
    if xml.to_ascii_uppercase().contains("DMI-PROHIBITED") {
        return true;
    }
    // /tdm:reservation\s*(=\s*["']\s*1|>\s*1\s*<)/
    let b = xml.as_bytes();
    let mut i = 0;
    while let Some(p) = xml[i..].find("tdm:reservation") {
        let mut j = i + p + "tdm:reservation".len();
        let skip = |j: &mut usize| {
            while *j < b.len() && b[*j].is_ascii_whitespace() {
                *j += 1;
            }
        };
        skip(&mut j);
        if j < b.len() && b[j] == b'=' {
            j += 1;
            skip(&mut j);
            if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
                j += 1;
                skip(&mut j);
                if j < b.len() && b[j] == b'1' {
                    return true;
                }
            }
        } else if j < b.len() && b[j] == b'>' {
            j += 1;
            skip(&mut j);
            if j < b.len() && b[j] == b'1' {
                j += 1;
                skip(&mut j);
                if j < b.len() && b[j] == b'<' {
                    return true;
                }
            }
        }
        i += p + 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    const PACKET: &str = r#"<?xpacket begin="﻿" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:tdm="http://www.w3.org/ns/tdmrep/" xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"><tdm:reservation>1</tdm:reservation><plus:DataMining>http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING</plus:DataMining></rdf:Description></rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>"#;
    #[test]
    fn notice() {
        assert!(ai_notice_in(PACKET));
        assert!(ai_notice_in(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:tdm="http://www.w3.org/ns/tdmrep/" tdm:reservation="1"/></rdf:RDF></x:xmpmeta>"#));
        assert!(!ai_notice_in(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:tdm="http://www.w3.org/ns/tdmrep/" tdm:reservation="0"/></rdf:RDF></x:xmpmeta>"#));
        // a reservation in another namespace isn't one
        assert!(!ai_notice_in(r#"<a xmlns:tdm="urn:other"><tdm:reservation>1</tdm:reservation></a>"#));
        // not XML: the text fallback
        assert!(ai_notice_in("<broken <tdm:reservation>1</tdm:reservation>"));
        assert!(!ai_notice_in(""));
    }
}
