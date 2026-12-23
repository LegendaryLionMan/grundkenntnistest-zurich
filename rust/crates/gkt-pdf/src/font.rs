//! PDF font handling: glyph decoding, widths and ToUnicode maps.

use std::collections::BTreeMap;

/// A decoded glyph with its advance width in 1000-unit glyph space.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub(crate) text: String,
    pub(crate) width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FontKind {
    Type0,
    Type3,
    Simple,
}

/// A font prepared for text extraction.
pub(crate) struct Font {
    kind: FontKind,
    tounicode: Option<BTreeMap<u32, String>>,
    cid_widths: BTreeMap<u32, f64>,
    default_width: f64,
    first_char: i32,
    widths: Vec<f64>,
    font_matrix_a: f64,
}

impl Font {
    pub(crate) fn new_type0(
        tounicode: Option<BTreeMap<u32, String>>,
        cid_widths: BTreeMap<u32, f64>,
        default_width: f64,
    ) -> Self {
        Font {
            kind: FontKind::Type0,
            tounicode,
            cid_widths,
            default_width,
            first_char: 0,
            widths: Vec::new(),
            font_matrix_a: 1.0,
        }
    }

    pub(crate) fn new_type3(
        tounicode: Option<BTreeMap<u32, String>>,
        first_char: i32,
        widths: Vec<f64>,
        font_matrix_a: f64,
    ) -> Self {
        Font {
            kind: FontKind::Type3,
            tounicode,
            cid_widths: BTreeMap::new(),
            default_width: 0.0,
            first_char,
            widths,
            font_matrix_a,
        }
    }

    pub(crate) fn new_simple(
        tounicode: Option<BTreeMap<u32, String>>,
        first_char: i32,
        widths: Vec<f64>,
    ) -> Self {
        Font {
            kind: FontKind::Simple,
            tounicode,
            cid_widths: BTreeMap::new(),
            default_width: 0.0,
            first_char,
            widths,
            font_matrix_a: 1.0,
        }
    }

    /// Decodes raw string bytes into glyphs.
    pub(crate) fn decode(&self, raw: &[u8]) -> Vec<Glyph> {
        let code_len = match self.kind {
            FontKind::Type0 => 2,
            FontKind::Type3 | FontKind::Simple => 1,
        };
        let mut glyphs = Vec::with_capacity(raw.len().div_ceil(code_len));
        let mut index = 0usize;
        while index + code_len <= raw.len() {
            let code: u32 = if code_len == 2 {
                (u32::from(raw[index]) << 8) | u32::from(raw[index + 1])
            } else {
                u32::from(raw[index])
            };
            index += code_len;

            let text = match self.tounicode.as_ref().and_then(|map| map.get(&code)) {
                Some(text) => text.clone(),
                None => match self.kind {
                    FontKind::Type0 => "\u{FFFD}".to_string(),
                    FontKind::Type3 | FontKind::Simple => {
                        winansi_char(u8::try_from(code).unwrap_or(0)).to_string()
                    }
                },
            };

            let width = match self.kind {
                FontKind::Type0 => self
                    .cid_widths
                    .get(&code)
                    .copied()
                    .unwrap_or(self.default_width),
                FontKind::Type3 => {
                    let offset = i64::from(code) - i64::from(self.first_char);
                    let width = usize::try_from(offset)
                        .ok()
                        .and_then(|slot| self.widths.get(slot).copied())
                        .unwrap_or(0.0);
                    width * self.font_matrix_a * 1000.0
                }
                FontKind::Simple => {
                    let offset = i64::from(code) - i64::from(self.first_char);
                    usize::try_from(offset)
                        .ok()
                        .and_then(|slot| self.widths.get(slot).copied())
                        .unwrap_or(0.0)
                }
            };

            glyphs.push(Glyph { text, width });
        }
        glyphs
    }
}

/// Maps a byte through the Windows-1252 (WinAnsi) code page. Undefined C1
/// bytes map to their control code point, mirroring Python's cp1252 fallback.
pub(crate) fn winansi_char(code: u8) -> char {
    const C1: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    if (0x80..=0x9F).contains(&code) {
        C1[usize::from(code - 0x80)]
    } else {
        char::from(code)
    }
}

/// Decodes bytes through the Windows-1252 code page.
pub(crate) fn decode_winansi(bytes: &[u8]) -> String {
    bytes.iter().copied().map(winansi_char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_simple_font_with_winansi_and_widths() {
        let font = Font::new_simple(None, 32, vec![278.0, 278.0, 355.0, 556.0]);
        let glyphs = font.decode(&[b' ', b'!', b'"', b'#', 0xE4, 0x93]);
        let texts: String = glyphs.iter().map(|glyph| glyph.text.as_str()).collect();
        assert_eq!(texts, " !\"#\u{00E4}\u{201C}");
        assert_eq!(
            glyphs.iter().map(|glyph| glyph.width).collect::<Vec<_>>(),
            vec![278.0, 278.0, 355.0, 556.0, 0.0, 0.0]
        );
    }

    #[test]
    fn decodes_type0_font_with_cmap_and_cid_widths() {
        let mut map = BTreeMap::new();
        map.insert(0x0041u32, "A".to_string());
        let mut widths = BTreeMap::new();
        widths.insert(0x0041u32, 600.0);
        let font = Font::new_type0(Some(map), widths, 1000.0);
        let glyphs = font.decode(&[0x00, 0x41, 0x00, 0x42, 0x99]);
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[0].text, "A");
        assert_eq!(glyphs[0].width, 600.0);
        assert_eq!(glyphs[1].text, "\u{FFFD}");
        assert_eq!(glyphs[1].width, 1000.0);
    }

    #[test]
    fn decodes_type3_font_with_font_matrix() {
        let mut map = BTreeMap::new();
        map.insert(0x43u32, "\u{271A}".to_string());
        let mut widths = vec![500.0; 68];
        widths[0x43] = 1000.0;
        let font = Font::new_type3(Some(map), 0, widths, 0.001);
        let glyphs = font.decode(&[0x43]);
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].text, "\u{271A}");
        assert!((glyphs[0].width - 1000.0).abs() < 1e-9);
    }
}
