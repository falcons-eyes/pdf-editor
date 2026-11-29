//! The raster images a page draws, decoded at their own resolution, with where each sits on the page — so OCR
//! can read a scanned photo from its original pixels instead of a page render.

use crate::{fonts, RenderDoc, Result};
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageData, ImageDrawProps, InterpreterCache, SoftMask,
};
use hayro::kurbo::{Affine, BezPath, Point, Rect};

/// A decoded page image (RGBA, row-major) and its corners in view space (points at scale 1, origin top-left,
/// y down), clockwise from the image's top-left pixel.
#[derive(Clone, Debug)]
pub struct PageImage {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub view_quad: [[f32; 2]; 4],
}

struct Grabber {
    view: Affine,
    out: Vec<PageImage>,
}

impl<'a> Device<'a> for Grabber {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_rect(&mut self, _: &Rect, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let Image::Raster(r) = image else { return };
        let (w, h) = (r.width() as f64, r.height() as f64);
        let t = self.view * props.transform;
        let corner = |x: f64, y: f64| {
            let p = t * Point::new(x, y);
            [p.x as f32, p.y as f32]
        };
        let view_quad = [corner(0.0, 0.0), corner(w, 0.0), corner(w, h), corner(0.0, h)];
        let mut grabbed = None;
        r.with_rgba(
            |data, alpha| {
                let (iw, ih, rgba) = match data {
                    ImageData::Rgb(d) => (d.width, d.height, d.data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect::<Vec<u8>>()),
                    ImageData::Luma(d) => (d.width, d.height, d.data.iter().flat_map(|&v| [v, v, v, 255]).collect()),
                };
                let mut rgba = rgba;
                if let Some(a) = alpha.filter(|a| a.width == iw && a.height == ih) {
                    for (i, v) in a.data.iter().enumerate() {
                        rgba[i * 4 + 3] = *v;
                    }
                }
                grabbed = Some((iw, ih, rgba));
            },
            None,
        );
        if let Some((width, height, bytes)) = grabbed {
            self.out.push(PageImage { bytes, width, height, view_quad });
        }
    }
}

impl RenderDoc {
    /// The raster images page `i` draws, in content order (stencil masks are skipped).
    pub fn page_images(&self, i: usize) -> Result<Vec<PageImage>> {
        let page = self.page(i)?;
        let cache = InterpreterCache::new();
        let huge = Rect::new(-1e7, -1e7, 1e7, 1e7);
        let mut ctx = Context::new(Affine::IDENTITY, huge, &cache, page.xref(), fonts::settings(false));
        let mut dev = Grabber { view: page.initial_transform(true).to_kurbo(), out: Vec::new() };
        interpret_page(page, &mut ctx, &mut dev);
        Ok(dev.out)
    }
}
