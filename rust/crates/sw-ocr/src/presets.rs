//! What the app knows per document kind, copied from `KIT_SPEC` in web/pdf-editor.html (copy for one use):
//! the expected aspect ratio, where the number sits on a flat document (fractions x, y, w, h), and which
//! field specs to read there (names resolved through `field::specs()`).

use crate::rectify::CARD_ASPECT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocKind {
    Id,
    License,
    Bank,
    Biz,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub aspect: Option<f32>,
    pub field: Option<[f32; 4]>,
    pub specs: Vec<&'static str>,
}

pub fn preset(kind: DocKind) -> Preset {
    match kind {
        DocKind::Id => Preset { aspect: Some(CARD_ASPECT), field: Some([0.4, 0.32, 0.34, 0.1]), specs: vec!["rrn"] },
        DocKind::License => Preset { aspect: Some(CARD_ASPECT), field: Some([0.4, 0.38, 0.34, 0.1]), specs: vec!["rrn"] },
        DocKind::Bank => Preset { aspect: None, field: Some([0.06, 0.62, 0.88, 0.3]), specs: vec!["rrn"] },
        DocKind::Biz => Preset { aspect: None, field: None, specs: vec!["rrn"] },
        DocKind::Other => Preset { aspect: None, field: None, specs: vec!["rrn", "card", "phone", "account", "bizno"] },
    }
}
