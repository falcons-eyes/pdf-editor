//! Apple Vision (`VNRecognizeTextRequest`, accurate level, Korean then English). macOS 13+ / iOS 16+.
//!
//! Vision gives line observations and, per range of a line, a box; words are measured that way and split
//! into characters by advance width ([`crate::split`]), so char boxes are `estimated`. Vision coordinates are
//! normalised with the origin bottom-left (relative to the region of interest when one is set); they are
//! turned into the image's pixels, origin top-left.

use crate::split::split_word;
use crate::{CharBox, Error, FieldRead, FieldRequest, OcrEngine, OcrLine, OcrPage, OcrRequest, Quad, Result};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{msg_send, AllocAnyThread};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSRange, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRectangleObservation, VNRequest, VNRequestTextRecognitionLevel,
};

const LANGS: [&str; 2] = ["ko-KR", "en-US"];
/// Images are scaled down so their long side is at most this before they go to Vision (a 48 MP photo would
/// otherwise be encoded and handed over at full size); boxes are scaled back up.
pub const MAX_SIDE: u32 = 4096;

pub struct VisionEngine;

impl VisionEngine {
    /// `EngineUnavailable` unless accurate-level recognition supports Korean here.
    pub fn new() -> Result<Self> {
        autoreleasepool(|_| {
            let r = VNRecognizeTextRequest::new();
            r.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            let langs = unsafe { r.supportedRecognitionLanguagesAndReturnError() }.map_err(|e| unavailable(&e))?;
            if !langs.to_vec().iter().any(|l| l.to_string() == "ko-KR") {
                return Err(Error::EngineUnavailable("Vision has no Korean on this system".into()));
            }
            Ok(VisionEngine)
        })
    }

    /// Run one text request on `img` (optionally a region); lines in image pixels. Images larger than
    /// `MAX_SIDE` are read scaled down.
    fn recognise(&self, img: &image::RgbaImage, roi: Option<[u32; 4]>, words: &[String], correct: bool) -> Result<Vec<OcrLine>> {
        let (w, h) = img.dimensions();
        if w.max(h) <= MAX_SIDE {
            return self.recognise_raw(img, roi, words, correct);
        }
        let k = MAX_SIDE as f32 / w.max(h) as f32;
        let (sw, sh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        let small = image::imageops::resize(img, sw, sh, image::imageops::FilterType::Triangle);
        let roi = roi.map(|r| r.map(|v| (v as f32 * k).round() as u32));
        let mut lines = self.recognise_raw(&small, roi, words, correct)?;
        let up = |q: &mut Quad| q.iter_mut().for_each(|p| { p[0] /= k; p[1] /= k; });
        for l in &mut lines {
            up(&mut l.quad);
            l.chars.iter_mut().for_each(|c| up(&mut c.quad));
        }
        Ok(lines)
    }

    fn recognise_raw(&self, img: &image::RgbaImage, roi: Option<[u32; 4]>, words: &[String], correct: bool) -> Result<Vec<OcrLine>> {
        use image::ImageEncoder;
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Ok(vec![]);
        }
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Sub)
            .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
            .map_err(|e| Error::Image(e.to_string()))?;
        autoreleasepool(|_| {
            let data = NSData::with_bytes(&png);
            let opts = NSDictionary::<NSString, AnyObject>::new();
            let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &opts);
            let req = VNRecognizeTextRequest::new();
            req.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            let langs: Vec<Retained<NSString>> = LANGS.iter().map(|l| NSString::from_str(l)).collect();
            req.setRecognitionLanguages(&NSArray::from_retained_slice(&langs));
            req.setUsesLanguageCorrection(correct);
            if !words.is_empty() {
                let ws: Vec<Retained<NSString>> = words.iter().map(|s| NSString::from_str(s)).collect();
                req.setCustomWords(&NSArray::from_retained_slice(&ws));
            }
            let [rx, ry, rw, rh] = roi.unwrap_or([0, 0, w, h]).map(|v| v as f64);
            let (rw, rh) = (rw.min(w as f64 - rx).max(1.0), rh.min(h as f64 - ry).max(1.0));
            if roi.is_some() {
                // normalised, origin bottom-left
                let r = CGRect { origin: CGPoint { x: rx / w as f64, y: 1.0 - (ry + rh) / h as f64 }, size: CGSize { width: rw / w as f64, height: rh / h as f64 } };
                unsafe { req.setRegionOfInterest(r) };
            }
            let base: Retained<VNRequest> = Retained::into_super(Retained::into_super(req.clone()));
            handler.performRequests_error(&NSArray::from_retained_slice(&[base])).map_err(|e| unavailable(&e))?;
            let to_px = |p: CGPoint| [(rx + p.x * rw) as f32, (ry + (1.0 - p.y) * rh) as f32];
            let quad_of = |o: &VNRectangleObservation| unsafe { [to_px(o.topLeft()), to_px(o.topRight()), to_px(o.bottomRight()), to_px(o.bottomLeft())] };
            let mut lines = Vec::new();
            for obs in req.results().map(|r| r.to_vec()).unwrap_or_default() {
                let cands = obs.topCandidates(3).to_vec();
                let Some(top) = cands.first() else { continue };
                let text = top.string().to_string();
                if text.trim().is_empty() {
                    continue;
                }
                let line_quad = quad_of(&obs);
                let chars = char_boxes(top, &text, &line_quad, &quad_of);
                let alternatives = cands.iter().skip(1).map(|c| (c.string().to_string(), c.confidence())).collect();
                lines.push(OcrLine { text, quad: line_quad, conf: top.confidence(), chars, alternatives });
            }
            Ok(lines)
        })
    }
}

fn unavailable(e: &NSError) -> Error {
    Error::EngineUnavailable(format!("Vision: {}", e.localizedDescription()))
}

/// Measure each whitespace-separated word with `boundingBoxForRange:error:` and split it; spaces get the gap
/// between their neighbours. Falls back to splitting the line box when a range cannot be measured.
fn char_boxes(t: &VNRecognizedText, text: &str, line: &Quad, quad_of: &dyn Fn(&VNRectangleObservation) -> Quad) -> Vec<CharBox> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Option<CharBox>> = vec![None; chars.len()];
    let (mut i, mut utf16) = (0usize, 0usize);
    while i < chars.len() {
        if chars[i].is_whitespace() {
            utf16 += chars[i].len_utf16();
            i += 1;
            continue;
        }
        let start = i;
        let u0 = utf16;
        while i < chars.len() && !chars[i].is_whitespace() {
            utf16 += chars[i].len_utf16();
            i += 1;
        }
        let range = NSRange::new(u0, utf16 - u0);
        let r: std::result::Result<Retained<VNRectangleObservation>, Retained<NSError>> = unsafe { msg_send![t, boundingBoxForRange: range, error: _] };
        let word: String = chars[start..i].iter().collect();
        let q = match r {
            Ok(o) => quad_of(&o),
            Err(_) => return split_word(line, text),
        };
        for (k, b) in split_word(&q, &word).into_iter().enumerate() {
            out[start + k] = Some(b);
        }
    }
    // spaces: from the previous char's right edge to the next char's left edge
    for k in 0..chars.len() {
        if out[k].is_none() {
            let prev = (0..k).rev().find_map(|j| out[j]);
            let next = (k + 1..chars.len()).find_map(|j| out[j]);
            let q = match (prev, next) {
                (Some(p), Some(n)) => [p.quad[1], n.quad[0], n.quad[3], p.quad[2]],
                (Some(p), None) => [p.quad[1], p.quad[1], p.quad[2], p.quad[2]],
                (None, Some(n)) => [n.quad[0], n.quad[0], n.quad[3], n.quad[3]],
                (None, None) => *line,
            };
            out[k] = Some(CharBox { quad: q, estimated: true });
        }
    }
    out.into_iter().map(|b| b.unwrap()).collect()
}

impl OcrEngine for VisionEngine {
    fn read(&self, req: &OcrRequest) -> Result<OcrPage> {
        let lines = self.recognise(req.image, req.roi, req.words, true)?;
        Ok(OcrPage { width: req.image.width(), height: req.image.height(), lines, engine: "vision" })
    }

    /// The region's bounding box plus a margin is cropped and read with language correction off; the first
    /// candidate (top first, then the alternatives) holding a match of the pattern wins, its confidence as the
    /// margin.
    fn read_field(&self, req: &FieldRequest) -> Result<FieldRead> {
        let (w, h) = req.image.dimensions();
        let xs = req.region.iter().map(|p| p[0]);
        let ys = req.region.iter().map(|p| p[1]);
        let (x0, x1) = xs.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (y0, y1) = ys.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let m = (0.25 * (y1 - y0)).max(8.0);
        let (cx0, cy0) = ((x0 - m).max(0.0) as u32, (y0 - m).max(0.0) as u32);
        let (cx1, cy1) = (((x1 + m).max(0.0) as u32).min(w), ((y1 + m).max(0.0) as u32).min(h));
        if cx1 <= cx0 || cy1 <= cy0 {
            return Ok(FieldRead::default());
        }
        let crop = image::imageops::crop_imm(req.image, cx0, cy0, cx1 - cx0, cy1 - cy0).to_image();
        let shift = |q: &Quad| q.map(|p| [p[0] + cx0 as f32, p[1] + cy0 as f32]);
        for line in self.recognise(&crop, None, &[], false)? {
            let quad = shift(&line.quad);
            let cands = std::iter::once((line.text.clone(), line.conf, true)).chain(line.alternatives.iter().map(|(t, c)| (t.clone(), *c, false)));
            for (text, conf, top) in cands {
                for t in [text.clone(), text.split_whitespace().collect::<String>()] {
                    let Some(r) = req.spec.find_in(&t) else { continue };
                    let found: String = t.chars().skip(r.start).take(r.len()).collect();
                    let chars: Vec<CharBox> = if top && t == line.text {
                        line.chars[r.clone()].iter().map(|c| CharBox { quad: shift(&c.quad), ..*c }).collect()
                    } else {
                        split_word(&quad, &t)[r.clone()].to_vec()
                    };
                    let read = FieldRead::from_text(req.spec, found, conf, chars);
                    if read.text.is_some() {
                        return Ok(read);
                    }
                }
            }
        }
        Ok(FieldRead::default())
    }

    fn name(&self) -> &'static str {
        "vision"
    }
}
