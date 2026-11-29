//! The fingerprint inside the PDF: hashes only (line digests, MinHash, places, page hashes), never text, in
//! the document's XMP under `sw:print`. Sealing after this puts it inside the signed bytes.

use crate::print::DocPrint;
use crate::{Error, Result};
use base64::Engine as _;
use lopdf::{dictionary, Document, Object, Stream};

pub const NS: &str = "https://sealworks.falconoon.com/ns/print/1.0/";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HashLine {
    pub bbox: [f32; 4],
    pub digest: [u8; 32],
    pub minhash: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HashPage {
    pub page: usize,
    pub size_pt: (f32, f32),
    pub lines: Vec<HashLine>,
    pub ink_hash: u64,
}

/// A fingerprint without its text.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PrintHashes {
    pub version: u32,
    pub pages: Vec<HashPage>,
    pub doc_digest: [u8; 32],
}

impl From<&DocPrint> for PrintHashes {
    fn from(p: &DocPrint) -> Self {
        PrintHashes {
            version: p.version,
            doc_digest: p.doc_digest,
            pages: p
                .pages
                .iter()
                .map(|pg| HashPage {
                    page: pg.page,
                    size_pt: pg.size_pt,
                    ink_hash: pg.ink_hash,
                    lines: pg.lines.iter().map(|l| HashLine { bbox: l.bbox, digest: l.digest, minhash: l.minhash.to_vec() }).collect(),
                })
                .collect(),
        }
    }
}

const OPEN: &str = "<sw:print>";
const CLOSE: &str = "</sw:print>";

fn packet(existing: Option<&str>, b64: &str) -> String {
    let desc = format!("<rdf:Description rdf:about=\"\" xmlns:sw=\"{NS}\">{OPEN}{b64}{CLOSE}</rdf:Description>");
    if let Some(x) = existing {
        // drop an older print, then add ours before </rdf:RDF>
        let mut x = x.to_string();
        if let (Some(a), Some(b)) = (x.find("<rdf:Description rdf:about=\"\" xmlns:sw="), x.find(CLOSE)) {
            if let Some(end) = x[b..].find("</rdf:Description>") {
                x.replace_range(a..b + end + "</rdf:Description>".len(), "");
            }
        }
        if let Some(i) = x.find("</rdf:RDF>") {
            x.insert_str(i, &desc);
            return x;
        }
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">{desc}</rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    )
}

/// `pdf` with the print's hashes in its XMP (an older print replaced, other XMP kept).
pub fn put_print(pdf: &[u8], p: &DocPrint) -> Result<Vec<u8>> {
    let mut doc = Document::load_mem(pdf).map_err(|e| Error::Pdf(e.to_string()))?;
    let json = serde_json::to_vec(&PrintHashes::from(p)).map_err(|e| Error::Pdf(e.to_string()))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(json);
    let existing = sw_seal::xmp::metadata_of(&doc);
    let xml = packet(existing.as_deref(), &b64);
    let id = doc.add_object(Stream::new(dictionary! { "Type" => "Metadata", "Subtype" => "XML" }, xml.into_bytes()));
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(|e| Error::Pdf(e.to_string()))?;
    doc.get_dictionary_mut(root).map_err(|e| Error::Pdf(e.to_string()))?.set("Metadata", id);
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| Error::Pdf(e.to_string()))?;
    Ok(out)
}

/// The print hashes in a PDF's XMP, if any.
pub fn get_print(pdf: &[u8]) -> Option<PrintHashes> {
    let doc = Document::load_mem(pdf).ok()?;
    let xml = sw_seal::xmp::metadata_of(&doc)?;
    let a = xml.find(OPEN)? + OPEN.len();
    let b = a + xml[a..].find(CLOSE)?;
    let json = base64::engine::general_purpose::STANDARD.decode(xml[a..b].trim()).ok()?;
    serde_json::from_slice(&json).ok()
}

/// Put the print in, then seal (DocMDP P=1): changing the print afterwards breaks the seal.
pub fn seal_with_print(pdf: Vec<u8>, id: &sw_seal::Identity, reason: &str, p: &DocPrint) -> Result<Vec<u8>> {
    let with = put_print(&pdf, p)?;
    sw_seal::seal(with, id, reason).map_err(|e| Error::Pdf(e.to_string()))
}
