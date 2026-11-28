//! sw-pdf: read, modify and write PDFs for Sealworks (see rust/ARCHITECTURE.md).
//!
//! This is the Rust port of the writing side of `web/pdf-editor.html` (pdf-lib today):
//!
//! * [`PdfDoc`]: an opened PDF; [`PdfDoc::page_size`] is the size as displayed (CropBox ∩ MediaBox, turned by
//!   `/Rotate`), the same numbers as pdf.js `getViewport({ scale: 1 })` that the page uses for `S.pages[i].w/h`.
//! * [`build()`]: `buildPdf` — placed items as image XObjects at the same place, size, rotation and opacity,
//!   background removal and ink colour ([`fx`]), seal across pages halves, cover boxes and the text-free copy
//!   (pages replaced by pictures), a pages subset, and the No AI notice ([`ai`]).
//! * [`pages`]: `applyPagePlan` — insert pages from another PDF, pictures as A4 pages (1, 2, 4 or 6 a page),
//!   reorder, rotate, delete, extract; [`pages::remap_items`] makes items follow their page.
//! * [`stamp`]: text and date stamps rasterized with the bundled fonts the way the page's canvas does.
//! * [`sign`]: the hook for sw-seal (see "Sealing" below).
//!
//! # Coordinates
//!
//! An [`Item`] box (`x`, `y`, `w`, `h`) is in PDF points in the page's *displayed* space: origin at the top left of
//! the page as shown (after `/Rotate`), y down, the same as `S.overlays` in the page. `rot` is in degrees, clockwise
//! as shown. [`build()`] maps the box centre through the inverse of pdf.js's viewport transform, exactly as
//! `p.vp.convertToPdfPoint` does, and draws the image with pdf-lib's `drawImage` operator sequence
//! (`translate · rotate · scale`), so positions match the current app to floating point precision.
//!
//! # Sealing
//!
//! The current app seals by rewriting the whole file (pdf-lib, no object streams) with a signature dictionary
//! whose `/Contents` is a zero-filled placeholder, then fills `/ByteRange` and `/Contents` (@signpdf). sw-pdf
//! provides that PDF side so sw-seal only has to make the CMS:
//!
//! ```ignore
//! let prep = sw_pdf::sign::prepare_for_signature(&bytes, &SealPlaceholder { contents_len: 16384, .. })?;
//! // prep.byte_range = [0, a, b, c]; hash prep.covered() and build the CMS
//! let signed = prep.fill(&cms_der)?;
//! ```
//!
//! `prepare_for_signature` strips earlier signatures (as `stripSignatures` does), adds the signature dictionary
//! (`ETSI.CAdES.detached`, DocMDP P=1 `/Reference`, `/Prop_Build`), an invisible widget on page 1, `/AcroForm`
//! `/SigFlags 3`, catalog `/Perms /DocMDP` and the ESIC extension, and writes a classic cross-reference table. sw-seal
//! may also do this itself; both produce what `desktop/src/pdfsig.js` produces.

pub mod ai;
pub mod build;
pub mod embed;
pub mod fx;
pub mod geom;
mod jpeg;
pub mod model;
pub mod pages;
pub mod sign;
pub mod stamp;
mod util;

pub use build::{build, build_model, BuildOptions, PICTURE_DPI, MAX_PICTURE_PX};
pub use ai::{AiNotice, Lang};
pub use model::{
    items_from_model, model_item, update_model, AssetImage, AssetMap, AssetSource, CoverFill, DrawCtx, Fx, Gan, GanSide,
    ImageKind, Item, ModelAssets,
};

use lopdf::{Document, ObjectId};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// pdf-lib refuses encrypted files (`build.encrypted` / `pages.locked` in the page)
    #[error("the PDF is password-protected")]
    Encrypted,
    #[error("not a readable PDF: {0}")]
    NotPdf(String),
    #[error("the PDF has no pages")]
    NoPages,
    #[error("page {0} is out of range")]
    PageOutOfRange(usize),
    /// a cover page or a text-free copy needs a picture of that page (from sw-render)
    #[error("no picture of page {0} was given")]
    MissingRaster(usize),
    #[error("image: {0}")]
    Image(String),
    #[error("font: {0}")]
    Font(String),
    #[error("pdf: {0}")]
    Pdf(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

impl From<lopdf::Error> for Error {
    fn from(e: lopdf::Error) -> Self {
        Error::Pdf(e.to_string())
    }
}
impl From<image::ImageError> for Error {
    fn from(e: image::ImageError) -> Self {
        Error::Image(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// An opened PDF: the original bytes and the parsed objects.
#[derive(Clone)]
pub struct PdfDoc {
    bytes: Vec<u8>,
    pub(crate) doc: Document,
    pub(crate) page_ids: Vec<ObjectId>,
    pub(crate) geoms: Vec<geom::PageGeom>,
}

impl PdfDoc {
    /// Parses a PDF. Encrypted files are refused, as pdf-lib does in the current app.
    pub fn open(bytes: Vec<u8>) -> Result<Self> {
        let doc = Document::load_mem(&bytes).map_err(|e| match e {
            lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword | lopdf::Error::AlreadyEncrypted => {
                Error::Encrypted
            }
            other => Error::NotPdf(other.to_string()),
        })?;
        if doc.is_encrypted() || doc.was_encrypted() || doc.trailer.get(b"Encrypt").is_ok() {
            return Err(Error::Encrypted);
        }
        let page_ids: Vec<ObjectId> = doc.get_pages().values().copied().collect();
        let geoms = page_ids.iter().map(|&id| geom::PageGeom::of(&doc, id)).collect();
        Ok(PdfDoc { bytes, doc, page_ids, geoms })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn page_count(&self) -> usize {
        self.page_ids.len()
    }

    /// The page's size in points as displayed: pdf.js `getViewport({ scale: 1 })` `width`, `height`.
    pub fn page_size(&self, i: usize) -> (f32, f32) {
        let (w, h) = self.geoms[i].size();
        (w as f32, h as f32)
    }

    /// Same as [`page_size`](Self::page_size) in full precision.
    pub fn page_size_f64(&self, i: usize) -> (f64, f64) {
        self.geoms[i].size()
    }

    /// The page's geometry (view box, rotation, viewport transform).
    pub fn page_geom(&self, i: usize) -> &geom::PageGeom {
        &self.geoms[i]
    }

    /// The document's `/Info /Title`, decoded (pdf-lib `getTitle`).
    pub fn title(&self) -> Option<String> {
        let info = util::info_dict(&self.doc)?;
        let t = info.get(b"Title").ok()?;
        let t = util::deref(&self.doc, t);
        util::decode_text_string(t)
    }

    /// The raw XMP packet in the catalog's `/Metadata`, if any.
    pub fn xmp(&self) -> Option<String> {
        let cat = self.doc.catalog().ok()?;
        let id = cat.get(b"Metadata").ok()?.as_reference().ok()?;
        let s = self.doc.get_object(id).ok()?.as_stream().ok()?;
        let data = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
        Some(String::from_utf8_lossy(&data).into_owned())
    }
}
