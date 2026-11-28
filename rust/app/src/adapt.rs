//! Small adapters between the shared crates (sw-model's JSON types and sw-pdf's own item type).

/// sw-model's `Item` (documents.json) as sw-pdf's `build` takes it. Same coordinates (points, displayed page
/// space, top left origin), page index 0-based.
pub fn to_pdf_item(it: &sw_model::Item) -> sw_pdf::Item {
    sw_pdf::Item {
        id: it.id.clone(),
        asset_id: it.asset_id.clone(),
        page: it.page as usize,
        x: it.x,
        y: it.y,
        w: it.w,
        h: it.h,
        rot: it.rot,
        opacity: it.opacity,
        fx: sw_pdf::Fx { remove_bg: it.fx.remove_bg(), ink: it.fx.ink().map(str::to_string) },
        gan: it.gan.as_ref().map(|g| sw_pdf::Gan { g: g.g.clone(), side: if g.side == "R" { sw_pdf::GanSide::R } else { sw_pdf::GanSide::L } }),
        cover: it.cover.as_deref().map(|c| if c == "white" { sw_pdf::CoverFill::White } else { sw_pdf::CoverFill::Black }),
        slot: it.is_slot(),
    }
}
