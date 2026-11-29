//! The restored copy: the original PDF with only the ink the other side added (signatures, stamps) placed
//! where it was, plus a footer saying what this is, and the original and the received photos attached as
//! proof. Never made when anything changed or needs a look, never sealed (it would look as if we vouched
//! for the other side's ink); a sealed original stays verifiable as the attachment.

use crate::diff::Decision;
use crate::roundtrip::RoundTrip;
use crate::{Error, Result};
use lopdf::{dictionary, Document, Object, Stream, StringFormat};
use sw_pdf::stamp::{render_text, FontSet, StampFont};
use sw_pdf::{build, AssetMap, BuildOptions, ImageKind, Item, PdfDoc};

/// Footer line (spec copy), with the date filled in.
pub fn footer(date: &str) -> String {
    format!("되살린 사본: 받은 사진과 원본을 대조해 서명·도장만 옮김, {date}")
}

fn pdf_err(e: impl std::fmt::Display) -> Error {
    Error::Pdf(e.to_string())
}

/// The original without its seal: signature fields, the AcroForm and DocMDP permissions removed.
fn unsealed(pdf: &[u8]) -> Result<Vec<u8>> {
    let mut doc = Document::load_mem(pdf).map_err(pdf_err)?;
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(pdf_err)?;
    {
        let cat = doc.get_dictionary_mut(root).map_err(pdf_err)?;
        cat.remove(b"AcroForm");
        cat.remove(b"Perms");
    }
    // the restored copy is a new document: the original's fingerprint stays with the original (attached)
    if let Some(xml) = sw_seal::xmp::metadata_of(&doc) {
        let stripped = crate::xmp::strip_print(&xml);
        if stripped != xml {
            let id = doc.add_object(lopdf::Stream::new(lopdf::dictionary! { "Type" => "Metadata", "Subtype" => "XML" }, stripped.into_bytes()));
            doc.get_dictionary_mut(root).map_err(pdf_err)?.set("Metadata", id);
        }
    }
    let page_ids: Vec<_> = doc.get_pages().values().copied().collect();
    for pid in page_ids {
        let annots: Vec<Object> = match doc.get_dictionary(pid).ok().and_then(|d| d.get(b"Annots").ok().cloned()) {
            Some(Object::Array(a)) => a,
            Some(Object::Reference(r)) => doc.get_object(r).ok().and_then(|o| o.as_array().ok().cloned()).unwrap_or_default(),
            _ => continue,
        };
        let keep: Vec<Object> = annots
            .into_iter()
            .filter(|a| {
                let d = match a {
                    Object::Reference(r) => doc.get_dictionary(*r).ok(),
                    Object::Dictionary(d) => Some(d),
                    _ => None,
                };
                !d.is_some_and(|d| d.get(b"FT").and_then(Object::as_name).map(|n| n == b"Sig").unwrap_or(false))
            })
            .collect();
        if let Ok(d) = doc.get_dictionary_mut(pid) {
            d.set("Annots", Object::Array(keep));
        }
    }
    // the signature dictionaries are now unreferenced; drop them so nothing in the file looks like a seal
    doc.prune_objects();
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(pdf_err)?;
    Ok(out)
}

/// Attach files (`name`, bytes, MIME type) as embedded files.
fn attach(pdf: &[u8], files: &[(&str, &[u8], &str)]) -> Result<Vec<u8>> {
    let mut doc = Document::load_mem(pdf).map_err(pdf_err)?;
    let mut names = Vec::new();
    for (name, bytes, mime) in files {
        // compressed, so an attached sealed PDF's signature bytes are not read as this file's own seal
        let mut s = Stream::new(dictionary! { "Type" => "EmbeddedFile", "Subtype" => Object::Name(mime.replace('/', "#2F").into_bytes()) }, bytes.to_vec());
        s.compress().map_err(pdf_err)?;
        let st = doc.add_object(s);
        let spec = doc.add_object(dictionary! {
            "Type" => "Filespec",
            "F" => Object::String(name.as_bytes().to_vec(), StringFormat::Literal),
            "UF" => Object::String(name.as_bytes().to_vec(), StringFormat::Literal),
            "EF" => dictionary! { "F" => st },
        });
        names.push(Object::String(name.as_bytes().to_vec(), StringFormat::Literal));
        names.push(Object::Reference(spec));
    }
    let ef = doc.add_object(dictionary! { "Names" => names });
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(pdf_err)?;
    doc.get_dictionary_mut(root).map_err(pdf_err)?.set("Names", dictionary! { "EmbeddedFiles" => ef });
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(pdf_err)?;
    Ok(out)
}

/// Build the restored copy. `photos`: (file name, JPEG bytes) of what was received.
pub fn restore(original_pdf: &[u8], rt: &RoundTrip, photos: &[(String, Vec<u8>)], date: &str, fonts: &FontSet) -> Result<Vec<u8>> {
    if let Some(c) = rt.pages.iter().flat_map(|p| &p.changes).find(|c| matches!(c.decision, Decision::Changed | Decision::NeedsCheck | Decision::Unseen)) {
        return Err(Error::Refused(format!("{:?}: {} → {}", c.decision, c.orig_text, c.seen_text)));
    }
    // only a full, matched round trip with nothing but ink added
    if !matches!(rt.verdict, crate::roundtrip::Verdict::Same | crate::roundtrip::Verdict::InkOnly) || !rt.missing_pages.is_empty() || rt.pages.iter().any(|p| p.original_page.is_none()) {
        return Err(Error::Refused(format!("{:?}: not every page came back unchanged", rt.verdict)));
    }
    let base = PdfDoc::open(unsealed(original_pdf)?).map_err(pdf_err)?;
    let mut assets = AssetMap::new();
    let mut items = Vec::new();
    for p in &rt.pages {
        let Some(page) = p.original_page else { continue };
        for (k, ink) in p.ink.iter().enumerate() {
            let id = format!("ink-{page}-{k}");
            assets.insert(&id, ImageKind::Png, sw_pdf::embed::png_bytes(&ink.crop).map_err(pdf_err)?);
            let b = ink.box_orig;
            items.push(Item { id: id.clone(), asset_id: Some(id), page, x: b[0] as f64, y: b[1] as f64, w: (b[2] - b[0]) as f64, h: (b[3] - b[1]) as f64, ..Item::default() });
        }
    }
    // the footer on the last page's bottom margin, 8 pt high
    let last = base.page_count().saturating_sub(1);
    let (_, ph) = base.page_size_f64(last);
    let line = render_text(fonts, &footer(date), StampFont::Sans, [90, 90, 90]);
    let h = 8.0;
    let w = h * line.width() as f64 / line.height().max(1) as f64;
    assets.insert("footer", ImageKind::Png, sw_pdf::embed::png_bytes(&line).map_err(pdf_err)?);
    items.push(Item { id: "footer".into(), asset_id: Some("footer".into()), page: last, x: 36.0, y: ph - 20.0, w, h, ..Item::default() });
    let built = build(&base, &items, &assets, &BuildOptions::default()).map_err(pdf_err)?;
    let mut files: Vec<(&str, &[u8], &str)> = vec![("original.pdf", original_pdf, "application/pdf")];
    for (n, b) in photos {
        files.push((n.as_str(), b.as_slice(), "image/jpeg"));
    }
    attach(&built, &files)
}
