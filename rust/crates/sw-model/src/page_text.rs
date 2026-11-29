//! One page's text with where each character is, the shape the find code matches against.
//!
//! It mirrors `pageText()` in `web/pdf-editor.html`: the text, with `\n` between lines and `\t` between
//! columns, and one entry per character saying where it sits (separators sit nowhere). Both a PDF's real text
//! (`sw-render` text runs) and OCR output (`sw-ocr`) are turned into this, so one matcher serves both.
//!
//! Invariant: `boxes.len() == text.chars().count()`; [`PageText::push_char`] keeps it. Indices are `char`
//! positions, not bytes or UTF-16 units; [`PageText::char_index`] maps a regex byte offset to one.

/// A character's outline: four corners in view space (points at scale 1, origin top-left, y down),
/// clockwise from the top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct CharQuad {
    pub quad: [[f32; 2]; 4],
    /// The position was worked out from a larger box (a word split into characters), not measured.
    pub estimated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct PageText {
    pub text: String,
    /// `boxes[i]` belongs to the `i`-th char of `text`; `None` for separators.
    pub boxes: Vec<Option<CharQuad>>,
}

impl PageText {
    pub fn push_char(&mut self, c: char, q: Option<CharQuad>) {
        self.text.push(c);
        self.boxes.push(q);
    }

    /// The char index of a byte offset into `text` (a char boundary, or `text.len()`).
    pub fn char_index(&self, byte: usize) -> usize {
        self.text[..byte.min(self.text.len())].chars().count()
    }

    /// The boxes of the chars in `chars` (char indices), skipping chars that have none.
    pub fn quads(&self, chars: std::ops::Range<usize>) -> Vec<CharQuad> {
        let end = chars.end.min(self.boxes.len());
        self.boxes[chars.start.min(end)..end].iter().flatten().copied().collect()
    }
}
