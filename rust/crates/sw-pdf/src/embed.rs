//! Image XObjects the way pdf-lib makes them: `embedPng` (8-bit DeviceRGB, Flate, plus a DeviceGray `/SMask` when
//! any pixel isn't opaque) and `embedJpg` (the JPEG bytes as they are, `/DCTDecode`).
use crate::util::{flate_stream, name};
use crate::{Error, Result};
use image::RgbaImage;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

/// Adds an RGBA picture as an image XObject (pdf-lib `embedPng` after decoding).
pub fn rgba(doc: &mut Document, img: &RgbaImage) -> ObjectId {
    let (w, h) = img.dimensions();
    let n = (w as usize) * (h as usize);
    let mut rgb = Vec::with_capacity(n * 3);
    let mut alpha = Vec::with_capacity(n);
    for p in img.pixels() {
        rgb.extend_from_slice(&p.0[..3]);
        alpha.push(p.0[3]);
    }
    let smask = if alpha.iter().any(|&a| a < 255) {
        let mut d = Dictionary::new();
        d.set("Type", name("XObject"));
        d.set("Subtype", name("Image"));
        d.set("Height", h as i64);
        d.set("Width", w as i64);
        d.set("BitsPerComponent", 8);
        d.set("ColorSpace", name("DeviceGray"));
        d.set("Decode", Object::Array(vec![0.into(), 1.into()]));
        Some(doc.add_object(flate_stream(d, &alpha)))
    } else {
        None
    };
    let mut d = Dictionary::new();
    d.set("Type", name("XObject"));
    d.set("Subtype", name("Image"));
    d.set("BitsPerComponent", 8);
    d.set("Width", w as i64);
    d.set("Height", h as i64);
    d.set("ColorSpace", name("DeviceRGB"));
    if let Some(s) = smask {
        d.set("SMask", Object::Reference(s));
    }
    doc.add_object(flate_stream(d, &rgb))
}

/// Decodes a PNG (any bit depth or colour type, as UPNG's `toRGBA8`).
pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage> {
    Ok(image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.to_rgba8())
}

/// Decodes any picture the Library holds (PNG or JPEG) to RGBA.
pub fn decode_any(bytes: &[u8]) -> Result<RgbaImage> {
    Ok(image::load_from_memory(bytes)?.to_rgba8())
}

/// Adds PNG bytes as an image XObject (pdf-lib `embedPng`).
pub fn png(doc: &mut Document, bytes: &[u8]) -> Result<ObjectId> {
    Ok(rgba(doc, &decode_png(bytes)?))
}

/// What pdf-lib's `JpegEmbedder` reads from the frame header.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JpegInfo {
    pub width: u32,
    pub height: u32,
    pub bits: u8,
    pub components: u8,
}

/// Reads the SOF marker of a JPEG.
pub fn jpeg_info(b: &[u8]) -> Result<JpegInfo> {
    if b.len() < 4 || b[0] != 0xFF || b[1] != 0xD8 {
        return Err(Error::Image("SOI not found in JPEG".into()));
    }
    let mut pos = 2;
    while pos + 4 <= b.len() {
        if b[pos] != 0xFF {
            pos += 1;
            continue;
        }
        let marker = b[pos + 1];
        if marker == 0xFF {
            pos += 1;
            continue;
        }
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            pos += 2;
            continue;
        }
        let len = u16::from_be_bytes([b[pos + 2], b[pos + 3]]) as usize;
        let is_sof = matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
        if is_sof {
            if pos + 9 >= b.len() {
                break;
            }
            return Ok(JpegInfo {
                bits: b[pos + 4],
                height: u16::from_be_bytes([b[pos + 5], b[pos + 6]]) as u32,
                width: u16::from_be_bytes([b[pos + 7], b[pos + 8]]) as u32,
                components: b[pos + 9],
            });
        }
        pos += 2 + len;
    }
    Err(Error::Image("no frame header in JPEG".into()))
}

/// Adds JPEG bytes as they are (pdf-lib `embedJpg`): `/DCTDecode`, colour space from the component count, CMYK
/// with the inverted `/Decode` pdf-lib writes.
pub fn jpeg(doc: &mut Document, bytes: &[u8]) -> Result<ObjectId> {
    let info = jpeg_info(bytes)?;
    let cs = match info.components {
        1 => "DeviceGray",
        3 => "DeviceRGB",
        4 => "DeviceCMYK",
        n => return Err(Error::Image(format!("JPEG with {n} components"))),
    };
    let mut d = Dictionary::new();
    d.set("Type", name("XObject"));
    d.set("Subtype", name("Image"));
    d.set("BitsPerComponent", info.bits as i64);
    d.set("Width", info.width as i64);
    d.set("Height", info.height as i64);
    d.set("ColorSpace", name(cs));
    d.set("Filter", name("DCTDecode"));
    if info.components == 4 {
        d.set("Decode", Object::Array([1, 0, 1, 0, 1, 0, 1, 0].iter().map(|&v| Object::Integer(v)).collect()));
    }
    let mut s = Stream::new(d, bytes.to_vec());
    s.allows_compression = false;
    Ok(doc.add_object(s))
}

/// A picture as the page's `canvas.toBlob("image/jpeg", q)` on an opaque white canvas: alpha flattened onto white.
pub fn jpeg_bytes(img: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    jpeg_bytes_with(img, quality, default_threads())
}

/// Threads for encoding one large picture: the cores but one, at most 8.
pub(crate) fn default_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).saturating_sub(1).clamp(1, 8)
}

/// [`jpeg_bytes`] on up to `threads` threads (a large picture is encoded in bands joined with restart markers;
/// the decoded pixels are the same). 4:2:0, as Chrome's canvas `toBlob("image/jpeg")`.
pub(crate) fn jpeg_bytes_with(img: &RgbaImage, quality: u8, threads: usize) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    let opaque = img.pixels().all(|p| p.0[3] == 255);
    if let (true, Ok(w16), Ok(h16)) = (opaque, u16::try_from(w), u16::try_from(h)) {
        // the alpha byte is ignored: no copy
        return crate::jpeg::encode(img.as_raw(), w16, h16, jpeg_encoder::ColorType::Rgba, quality, threads).map_err(Error::Image);
    }
    let mut rgb = image::RgbImage::new(w, h);
    for (s, d) in img.pixels().zip(rgb.pixels_mut()) {
        let a = s.0[3] as u32;
        for k in 0..3 {
            d.0[k] = ((s.0[k] as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        }
    }
    if let (Ok(w16), Ok(h16)) = (u16::try_from(w), u16::try_from(h)) {
        return crate::jpeg::encode(rgb.as_raw(), w16, h16, jpeg_encoder::ColorType::Rgb, quality, threads).map_err(Error::Image);
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&rgb)?;
    Ok(out)
}

/// PNG bytes of an RGBA picture (`canvas.toBlob("image/png")`).
pub fn png_bytes(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out).write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(out)
}

use image::ImageEncoder;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_header_and_passthrough() {
        let img = RgbaImage::from_pixel(37, 21, image::Rgba([10, 200, 30, 255]));
        let j = jpeg_bytes(&img, 90).unwrap();
        let info = jpeg_info(&j).unwrap();
        assert_eq!((info.width, info.height, info.components, info.bits), (37, 21, 3, 8));
        let mut doc = Document::with_version("1.7");
        let id = jpeg(&mut doc, &j).unwrap();
        let s = doc.get_object(id).unwrap().as_stream().unwrap();
        assert_eq!(s.content, j);
        assert_eq!(s.dict.get(b"Filter").unwrap().as_name().unwrap(), b"DCTDecode");
    }

    #[test]
    fn png_smask_only_with_transparency() {
        let mut doc = Document::with_version("1.7");
        let opaque = RgbaImage::from_pixel(3, 3, image::Rgba([1, 2, 3, 255]));
        let id = rgba(&mut doc, &opaque);
        assert!(doc.get_object(id).unwrap().as_stream().unwrap().dict.get(b"SMask").is_err());
        let mut clear = opaque.clone();
        clear.get_pixel_mut(1, 1).0[3] = 0;
        let id = rgba(&mut doc, &clear);
        let s = doc.get_object(id).unwrap().as_stream().unwrap();
        let sm = s.dict.get(b"SMask").unwrap().as_reference().unwrap();
        let alpha = doc.get_object(sm).unwrap().as_stream().unwrap().decompressed_content().unwrap();
        assert_eq!(alpha[4], 0);
        assert_eq!(s.decompressed_content().unwrap().len(), 27);
    }
}
