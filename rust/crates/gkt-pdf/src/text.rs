//! Content-stream interpretation: text line assembly and drawn image detection.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::document::{Document, PageInfo};
use crate::error::{PdfError, Result};
use crate::filters::{MAX_STREAM_SIZE, decode_stream};
use crate::font::{Font, decode_winansi};
use crate::geometry::Rect;
use crate::object::Object;
use crate::parser::Parser;

/// Baseline distance threshold, in multiples of the previous font size, above
/// which a text fragment starts a new line.
const PARAGRAPH_DIST: f64 = 0.8;
/// Gap threshold below which no space is inserted between fragments.
const SPACE_DIST: f64 = 0.15;
/// Gap threshold above which a fragment starts a new line.
const SPACE_MAX_DIST: f64 = 0.8;
/// Maximum nesting depth for form XObjects.
const MAX_FORM_DEPTH: usize = 16;

/// A 2D affine matrix in PDF order `[a, b, c, d, e, f]`.
pub(crate) type Matrix = [f64; 6];
/// The identity matrix.
pub(crate) const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Approximate ascent of a text line in multiples of its font size. MuPDF
/// uses the font's own ascender/descender; the contrast check only needs a
/// region that encloses the glyphs and their background.
const LINE_ASCENT: f64 = 1.12;
/// Approximate descent of a text line in multiples of its font size.
const LINE_DESCENT: f64 = 0.32;

pub(crate) fn mat_mul(first: &Matrix, second: &Matrix) -> Matrix {
    let [a1, b1, c1, d1, e1, f1] = *first;
    let [a2, b2, c2, d2, e2, f2] = *second;
    [
        a1 * a2 + c1 * b2,
        b1 * a2 + d1 * b2,
        a1 * c2 + c1 * d2,
        b1 * c2 + d1 * d2,
        a1 * e2 + c1 * f2 + e1,
        b1 * e2 + d1 * f2 + f1,
    ]
}

pub(crate) fn mat_apply(matrix: &Matrix, x: f64, y: f64) -> (f64, f64) {
    let [a, b, c, d, e, f] = *matrix;
    (a * x + c * y + e, b * x + d * y + f)
}

pub(crate) fn translate(tx: f64, ty: f64) -> Matrix {
    [1.0, 0.0, 0.0, 1.0, tx, ty]
}

/// Inverts an affine matrix, returning `None` when it is singular.
pub(crate) fn mat_invert(matrix: &Matrix) -> Option<Matrix> {
    let [a, b, c, d, e, f] = *matrix;
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return None;
    }
    Some([
        d / det,
        -b / det,
        -c / det,
        a / det,
        (c * f - d * e) / det,
        (b * e - a * f) / det,
    ])
}

/// A run of text sharing a font, size and baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// The run's characters.
    pub text: String,
    /// X position of the first glyph in page space (points).
    pub x: f64,
    /// Y position of the first glyph in page space (points).
    pub y: f64,
    /// Effective font size in page space (points).
    pub font_size: f64,
    /// Resource name of the font (for example `F1`).
    pub font: String,
}

/// One extracted text line.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Text runs from left to right in content-stream order.
    pub runs: Vec<TextRun>,
    /// X position where the line starts (points).
    pub x: f64,
    /// Y position where the line starts (points).
    pub y: f64,
    /// Effective font size of the line's first fragment (points).
    pub font_size: f64,
    /// Approximate bounding box of the line in PDF user space (points,
    /// origin bottom left). It covers the glyph advances and a typical
    /// ascender/descender band and is used by the rendered contrast check.
    pub bbox: Rect,
}

impl Line {
    /// Concatenates all runs of the line.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for run in &self.runs {
            out.push_str(&run.text);
        }
        out
    }
}

/// An image XObject drawn on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageRef {
    /// Object number of the image XObject, or `0` for a direct object.
    pub xref: u32,
    /// Resource name used by the `Do` operator.
    pub name: String,
    /// `/Width` from the image dictionary, when present.
    pub width: Option<u32>,
    /// `/Height` from the image dictionary, when present.
    pub height: Option<u32>,
    /// Area covered by the unit image square in page space (points).
    pub bbox: Rect,
}

pub(crate) struct PageContent {
    pub(crate) lines: Vec<Line>,
    pub(crate) images: Vec<ImageRef>,
}

/// The graphics-state values the renderer needs from `/ExtGState`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExtGState {
    pub(crate) fill_alpha: f64,
    pub(crate) stroke_alpha: f64,
    pub(crate) line_width: Option<f64>,
}

#[derive(Clone)]
pub(crate) struct Resources {
    pub(crate) fonts: BTreeMap<String, Rc<Font>>,
    pub(crate) xobjects: BTreeMap<String, Object>,
    pub(crate) extgstates: BTreeMap<String, ExtGState>,
}

struct LineBuilder {
    lines: Vec<Line>,
    current: Option<Line>,
    pen_x: f64,
    pen_y: f64,
    prev_size: f64,
    last_char: char,
}

impl LineBuilder {
    fn new() -> Self {
        LineBuilder {
            lines: Vec::new(),
            current: None,
            pen_x: 0.0,
            pen_y: 0.0,
            prev_size: 10.0,
            last_char: ' ',
        }
    }

    fn finish(mut self) -> Vec<Line> {
        if let Some(line) = self.current.take() {
            self.lines.push(line);
        }
        self.lines
    }

    fn start_line(&mut self, x: f64, y: f64, font_size: f64) {
        if let Some(line) = self.current.take() {
            self.lines.push(line);
        }
        self.current = Some(Line {
            runs: Vec::new(),
            x,
            y,
            font_size,
            bbox: Rect::new(x, y, x, y),
        });
    }

    fn extend_bbox(&mut self, rect: Rect) {
        if let Some(line) = self.current.as_mut() {
            line.bbox = Rect::new(
                line.bbox.x0.min(rect.x0),
                line.bbox.y0.min(rect.y0),
                line.bbox.x1.max(rect.x1),
                line.bbox.y1.max(rect.y1),
            );
        }
    }

    fn push_space(&mut self) {
        if let Some(line) = self.current.as_mut() {
            if let Some(run) = line.runs.last_mut() {
                run.text.push(' ');
            } else {
                line.runs.push(TextRun {
                    text: " ".to_string(),
                    x: self.pen_x,
                    y: self.pen_y,
                    font_size: self.prev_size,
                    font: String::new(),
                });
            }
        }
    }

    fn push_text(&mut self, text: &str, x: f64, y: f64, font_size: f64, font_name: &str) {
        let Some(line) = self.current.as_mut() else {
            return;
        };
        let merge = match line.runs.last() {
            Some(last) => {
                last.font == font_name
                    && (last.font_size - font_size).abs() < 1e-6
                    && (last.y - y).abs() < 0.01
            }
            None => false,
        };
        if merge {
            if let Some(last) = line.runs.last_mut() {
                last.text.push_str(text);
            }
        } else {
            line.runs.push(TextRun {
                text: text.to_string(),
                x,
                y,
                font_size,
                font: font_name.to_string(),
            });
        }
        if let Some(ch) = text.chars().last() {
            self.last_char = ch;
        }
    }
}

#[derive(Clone)]
struct TextState {
    font: Option<Rc<Font>>,
    font_name: String,
    font_size: f64,
    char_spacing: f64,
    word_spacing: f64,
    h_scale: f64,
    leading: f64,
    rise: f64,
    tm: Matrix,
    tlm: Matrix,
}

impl TextState {
    fn new() -> Self {
        TextState {
            font: None,
            font_name: String::new(),
            font_size: 10.0,
            char_spacing: 0.0,
            word_spacing: 0.0,
            h_scale: 1.0,
            leading: 0.0,
            rise: 0.0,
            tm: IDENTITY,
            tlm: IDENTITY,
        }
    }
}

struct SavedState {
    ctm: Matrix,
    font: Option<Rc<Font>>,
    font_name: String,
    font_size: f64,
    char_spacing: f64,
    word_spacing: f64,
    h_scale: f64,
    leading: f64,
    rise: f64,
}

struct StreamState {
    ctm: Matrix,
    state: TextState,
    gs_stack: Vec<SavedState>,
    actual_stack: Vec<Option<String>>,
}

impl StreamState {
    fn new(ctm: Matrix) -> Self {
        StreamState {
            ctm,
            state: TextState::new(),
            gs_stack: Vec::new(),
            actual_stack: Vec::new(),
        }
    }

    fn save(&mut self) {
        self.gs_stack.push(SavedState {
            ctm: self.ctm,
            font: self.state.font.clone(),
            font_name: self.state.font_name.clone(),
            font_size: self.state.font_size,
            char_spacing: self.state.char_spacing,
            word_spacing: self.state.word_spacing,
            h_scale: self.state.h_scale,
            leading: self.state.leading,
            rise: self.state.rise,
        });
    }

    fn restore(&mut self) {
        if let Some(saved) = self.gs_stack.pop() {
            self.ctm = saved.ctm;
            self.state.font = saved.font;
            self.state.font_name = saved.font_name;
            self.state.font_size = saved.font_size;
            self.state.char_spacing = saved.char_spacing;
            self.state.word_spacing = saved.word_spacing;
            self.state.h_scale = saved.h_scale;
            self.state.leading = saved.leading;
            self.state.rise = saved.rise;
        }
    }
}

enum ShowItem<'a> {
    Str(&'a [u8]),
    Adjust(f64),
}

struct Interpreter<'a> {
    doc: &'a Document,
    builder: LineBuilder,
    images: Vec<ImageRef>,
}

/// Extracts text lines and drawn images from a page.
pub(crate) fn analyze_page(doc: &Document, info: &PageInfo) -> Result<PageContent> {
    let resources = load_resources(doc, info.resources.as_ref())?;
    let content = page_content(doc, info.contents.as_ref())?;
    let mut interpreter = Interpreter {
        doc,
        builder: LineBuilder::new(),
        images: Vec::new(),
    };
    interpreter.interpret(&content, IDENTITY, &resources, 0)?;
    Ok(PageContent {
        lines: interpreter.builder.finish(),
        images: interpreter.images,
    })
}

pub(crate) fn page_content(doc: &Document, contents: Option<&Object>) -> Result<Vec<u8>> {
    let Some(contents) = contents else {
        return Ok(Vec::new());
    };
    let resolved = doc.resolve(contents)?;
    match resolved {
        Object::Stream(stream) => decode_stream(&stream.dict, &stream.data),
        Object::Array(items) => {
            let mut out = Vec::new();
            for (index, item) in items.iter().enumerate() {
                let object = doc.resolve(item)?;
                let stream = object.as_stream().ok_or_else(|| {
                    PdfError::Parse("page /Contents array contains a non-stream".to_string())
                })?;
                let decoded = decode_stream(&stream.dict, &stream.data)?;
                if index > 0 {
                    out.push(b'\n');
                }
                if out.len().saturating_add(decoded.len()) > MAX_STREAM_SIZE {
                    return Err(PdfError::Filter(
                        "page content exceeds the configured size limit".to_string(),
                    ));
                }
                out.extend_from_slice(&decoded);
            }
            Ok(out)
        }
        _ => Err(PdfError::Parse(
            "page /Contents is not a stream or an array of streams".to_string(),
        )),
    }
}

pub(crate) fn load_resources(doc: &Document, resources: Option<&Object>) -> Result<Resources> {
    let mut loaded = Resources {
        fonts: BTreeMap::new(),
        xobjects: BTreeMap::new(),
        extgstates: BTreeMap::new(),
    };
    let Some(resources) = resources else {
        return Ok(loaded);
    };
    let resolved = doc.resolve(resources)?;
    let Some(dict) = resolved.as_dict() else {
        return Ok(loaded);
    };
    if let Some(fonts_obj) = dict.get("Font") {
        let fonts_resolved = doc.resolve(fonts_obj)?;
        if let Some(fonts_dict) = fonts_resolved.as_dict() {
            for (name, value) in fonts_dict {
                let cache_key = value.as_ref().map(|id| id.num);
                let font = doc.load_font_cached(cache_key, value)?;
                loaded.fonts.insert(name.clone(), font);
            }
        }
    }
    if let Some(xobjects_obj) = dict.get("XObject") {
        let xobjects_resolved = doc.resolve(xobjects_obj)?;
        if let Some(xobjects_dict) = xobjects_resolved.as_dict() {
            for (name, value) in xobjects_dict {
                loaded.xobjects.insert(name.clone(), value.clone());
            }
        }
    }
    if let Some(gs_obj) = dict.get("ExtGState") {
        let gs_resolved = doc.resolve(gs_obj)?;
        if let Some(gs_dict) = gs_resolved.as_dict() {
            for (name, value) in gs_dict {
                let resolved = doc.resolve(value)?;
                if let Some(state_dict) = resolved.as_dict() {
                    loaded.extgstates.insert(
                        name.clone(),
                        ExtGState {
                            fill_alpha: state_dict
                                .get("ca")
                                .and_then(|object| object.as_f64())
                                .unwrap_or(1.0)
                                .clamp(0.0, 1.0),
                            stroke_alpha: state_dict
                                .get("CA")
                                .and_then(|object| object.as_f64())
                                .unwrap_or(1.0)
                                .clamp(0.0, 1.0),
                            line_width: state_dict
                                .get("LW")
                                .and_then(|object| object.as_f64())
                                .filter(|value| *value >= 0.0),
                        },
                    );
                }
            }
        }
    }
    Ok(loaded)
}

fn decode_pdf_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        crate::cmap::decode_utf16be(bytes.get(2..).unwrap_or(&[]))
    } else {
        decode_winansi(bytes)
    }
}

fn last_number(operands: &[Object]) -> Option<f64> {
    operands.last().and_then(|object| object.as_f64())
}

fn trailing_translation(operands: &[Object]) -> Option<(f64, f64)> {
    if operands.len() < 2 {
        return None;
    }
    let tx = operands[operands.len() - 2].as_f64()?;
    let ty = operands[operands.len() - 1].as_f64()?;
    Some((tx, ty))
}

pub(crate) fn matrix_from_objects(items: &[Object]) -> Option<Matrix> {
    if items.len() < 6 {
        return None;
    }
    let mut matrix = [0.0f64; 6];
    for (slot, item) in matrix.iter_mut().zip(items.iter()) {
        *slot = item.as_f64()?;
    }
    Some(matrix)
}

pub(crate) fn trailing_matrix(operands: &[Object]) -> Option<Matrix> {
    if operands.len() < 6 {
        return None;
    }
    matrix_from_objects(&operands[operands.len() - 6..])
}

pub(crate) fn matrix_from_object(object: &Object) -> Option<Matrix> {
    matrix_from_objects(object.as_array()?)
}

pub(crate) fn image_bbox(ctm: &Matrix) -> Rect {
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (x, y) in corners {
        let (px, py) = mat_apply(ctm, x, y);
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }
    Rect::new(min_x, min_y, max_x, max_y)
}

impl Interpreter<'_> {
    fn interpret(
        &mut self,
        content: &[u8],
        ctm: Matrix,
        resources: &Resources,
        depth: usize,
    ) -> Result<()> {
        let mut stream_state = StreamState::new(ctm);
        let mut parser = Parser::new(content, 0);
        let mut operands: Vec<Object> = Vec::new();
        loop {
            parser.skip_ws();
            if parser.is_eof() {
                break;
            }
            let Some(byte) = parser.peek() else {
                break;
            };
            match byte {
                b'/' | b'(' | b'[' | b'<' => {
                    let object = parser.parse_object(false)?;
                    operands.push(object);
                }
                b'+' | b'-' | b'.' | b'0'..=b'9' => {
                    let number = parser.parse_number()?;
                    operands.push(number);
                }
                b']' | b'>' | b')' | b'{' | b'}' => {
                    parser.bump();
                }
                _ => {
                    let operator = parser.parse_keyword()?;
                    match operator.as_str() {
                        "true" => operands.push(Object::Bool(true)),
                        "false" => operands.push(Object::Bool(false)),
                        "null" => operands.push(Object::Null),
                        "BI" => {
                            parser.skip_inline_image()?;
                            operands.clear();
                        }
                        _ => {
                            self.execute(
                                &operator,
                                &operands,
                                &mut stream_state,
                                resources,
                                depth,
                            )?;
                            operands.clear();
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn execute(
        &mut self,
        operator: &str,
        operands: &[Object],
        stream: &mut StreamState,
        resources: &Resources,
        depth: usize,
    ) -> Result<()> {
        match operator {
            "q" => stream.save(),
            "Q" => stream.restore(),
            "cm" => {
                if let Some(matrix) = trailing_matrix(operands) {
                    stream.ctm = mat_mul(&stream.ctm, &matrix);
                }
            }
            "BT" => {
                stream.state.tm = IDENTITY;
                stream.state.tlm = IDENTITY;
            }
            "ET" => {}
            "Tf" => {
                if operands.len() >= 2 {
                    if let Some(name) = operands[operands.len() - 2].as_name() {
                        stream.state.font = resources.fonts.get(name).cloned();
                        stream.state.font_name = name.to_string();
                    }
                    if let Some(size) = operands.last().and_then(|object| object.as_f64()) {
                        stream.state.font_size = size;
                    }
                }
            }
            "Tm" => {
                if let Some(matrix) = trailing_matrix(operands) {
                    stream.state.tm = matrix;
                    stream.state.tlm = matrix;
                }
            }
            "Td" => {
                if let Some((tx, ty)) = trailing_translation(operands) {
                    stream.state.tlm = mat_mul(&translate(tx, ty), &stream.state.tlm);
                    stream.state.tm = stream.state.tlm;
                }
            }
            "TD" => {
                if let Some((tx, ty)) = trailing_translation(operands) {
                    stream.state.leading = -ty;
                    stream.state.tlm = mat_mul(&translate(tx, ty), &stream.state.tlm);
                    stream.state.tm = stream.state.tlm;
                }
            }
            "T*" => {
                let offset = translate(0.0, -stream.state.leading);
                stream.state.tlm = mat_mul(&offset, &stream.state.tlm);
                stream.state.tm = stream.state.tlm;
            }
            "TL" => {
                if let Some(value) = last_number(operands) {
                    stream.state.leading = value;
                }
            }
            "Tc" => {
                if let Some(value) = last_number(operands) {
                    stream.state.char_spacing = value;
                }
            }
            "Tw" => {
                if let Some(value) = last_number(operands) {
                    stream.state.word_spacing = value;
                }
            }
            "Tz" => {
                if let Some(value) = last_number(operands) {
                    stream.state.h_scale = value / 100.0;
                }
            }
            "Ts" => {
                if let Some(value) = last_number(operands) {
                    stream.state.rise = value;
                }
            }
            "Tj" => {
                if let Some(Object::String(bytes)) = operands.last() {
                    let items = [ShowItem::Str(bytes.as_slice())];
                    self.show(stream, &items);
                }
            }
            "TJ" => {
                if let Some(Object::Array(items)) = operands.last() {
                    let show_items: Vec<ShowItem<'_>> = items
                        .iter()
                        .filter_map(|item| match item {
                            Object::String(bytes) => Some(ShowItem::Str(bytes.as_slice())),
                            Object::Int(value) => Some(ShowItem::Adjust(*value as f64)),
                            Object::Real(value) => Some(ShowItem::Adjust(*value)),
                            _ => None,
                        })
                        .collect();
                    self.show(stream, &show_items);
                }
            }
            "'" => {
                let offset = translate(0.0, -stream.state.leading);
                stream.state.tlm = mat_mul(&offset, &stream.state.tlm);
                stream.state.tm = stream.state.tlm;
                if let Some(Object::String(bytes)) = operands.last() {
                    let items = [ShowItem::Str(bytes.as_slice())];
                    self.show(stream, &items);
                }
            }
            "\"" => {
                if operands.len() >= 3 {
                    if let Some(word) = operands[operands.len() - 3].as_f64() {
                        stream.state.word_spacing = word;
                    }
                    if let Some(character) = operands[operands.len() - 2].as_f64() {
                        stream.state.char_spacing = character;
                    }
                    let offset = translate(0.0, -stream.state.leading);
                    stream.state.tlm = mat_mul(&offset, &stream.state.tlm);
                    stream.state.tm = stream.state.tlm;
                    if let Some(Object::String(bytes)) = operands.last() {
                        let items = [ShowItem::Str(bytes.as_slice())];
                        self.show(stream, &items);
                    }
                }
            }
            "Do" => {
                if let Some(name) = operands.last().and_then(|object| object.as_name()) {
                    self.handle_do(stream, resources, name, depth)?;
                }
            }
            "BDC" => {
                let actual = match operands.last() {
                    Some(Object::Dict(dict)) => match dict.get("ActualText") {
                        Some(Object::String(bytes)) => Some(decode_pdf_text(bytes)),
                        _ => None,
                    },
                    _ => None,
                };
                stream.actual_stack.push(actual);
            }
            "BMC" => stream.actual_stack.push(None),
            "EMC" => {
                stream.actual_stack.pop();
            }
            _ => {}
        }
        Ok(())
    }

    fn show(&mut self, stream: &mut StreamState, items: &[ShowItem<'_>]) {
        let Some(font) = stream.state.font.clone() else {
            return;
        };
        let actual: Option<String> = stream
            .actual_stack
            .iter()
            .rev()
            .find_map(|entry| entry.clone());
        let font_size = stream.state.font_size;
        let char_spacing = stream.state.char_spacing;
        let word_spacing = stream.state.word_spacing;
        let h_scale = stream.state.h_scale;
        let rise = stream.state.rise;
        let mut actual_emitted = false;
        let mut last_eff_size: Option<f64> = None;
        let mut any_glyph = false;

        for item in items {
            match item {
                ShowItem::Adjust(adjust) => {
                    let shift = -adjust / 1000.0 * font_size * h_scale;
                    stream.state.tm = mat_mul(&translate(shift, 0.0), &stream.state.tm);
                    let combined = mat_mul(&stream.ctm, &stream.state.tm);
                    self.builder.pen_x = combined[4];
                    self.builder.pen_y = combined[5];
                }
                ShowItem::Str(raw) => {
                    let glyphs = font.decode(raw);
                    for glyph in glyphs {
                        any_glyph = true;
                        let (gx, gy) = (stream.state.tm[4], stream.state.tm[5]);
                        let (px, py) = mat_apply(&stream.ctm, gx, gy);
                        let combined = mat_mul(&stream.ctm, &stream.state.tm);
                        let (mut dir_x, mut dir_y) = (combined[0], combined[1]);
                        let direction_length = dir_x.hypot(dir_y);
                        if direction_length < 1e-9 {
                            continue;
                        }
                        dir_x /= direction_length;
                        dir_y /= direction_length;
                        let mut eff_size = font_size * combined[2].hypot(combined[3]);
                        if eff_size < 1e-9 {
                            eff_size = 1.0;
                        }

                        let text_to_emit: Option<&str> = if let Some(actual_text) = &actual {
                            if !actual_emitted {
                                actual_emitted = true;
                                if actual_text.is_empty() {
                                    None
                                } else {
                                    Some(actual_text.as_str())
                                }
                            } else {
                                None
                            }
                        } else if glyph.text.is_empty() {
                            None
                        } else {
                            Some(glyph.text.as_str())
                        };

                        let word_term = if glyph.text == " " { word_spacing } else { 0.0 };
                        let advance =
                            (glyph.width / 1000.0 * font_size + char_spacing + word_term) * h_scale;

                        if let Some(text) = text_to_emit {
                            if self.builder.current.is_none() {
                                self.builder.start_line(px, py, eff_size);
                            } else {
                                let dx = px - self.builder.pen_x;
                                let dy = py - self.builder.pen_y;
                                let base = (-dir_y * dx + dir_x * dy) / self.builder.prev_size;
                                let spacing = (dir_x * dx + dir_y * dy) / eff_size;
                                let starts_new_line = base.abs() >= PARAGRAPH_DIST
                                    || spacing > SPACE_MAX_DIST
                                    || spacing < -SPACE_MAX_DIST;
                                if starts_new_line {
                                    self.builder.start_line(px, py, eff_size);
                                } else if spacing > SPACE_DIST
                                    && spacing < SPACE_MAX_DIST
                                    && self.builder.last_char != ' '
                                {
                                    self.builder.push_space();
                                }
                            }
                            self.builder
                                .push_text(text, px, py, eff_size, &stream.state.font_name);
                            self.builder.prev_size = eff_size;
                        }

                        if self.builder.current.is_some() {
                            let xv = (combined[0] * advance, combined[1] * advance);
                            let yv = (combined[2] * font_size, combined[3] * font_size);
                            let bottom = (-LINE_DESCENT * yv.0, -LINE_DESCENT * yv.1);
                            let top = (LINE_ASCENT * yv.0, LINE_ASCENT * yv.1);
                            let corners = [
                                (px + bottom.0, py + bottom.1),
                                (px + top.0, py + top.1),
                                (px + xv.0 + bottom.0, py + xv.1 + bottom.1),
                                (px + xv.0 + top.0, py + xv.1 + top.1),
                            ];
                            let mut min_x = f64::INFINITY;
                            let mut min_y = f64::INFINITY;
                            let mut max_x = f64::NEG_INFINITY;
                            let mut max_y = f64::NEG_INFINITY;
                            for (cx, cy) in corners {
                                min_x = min_x.min(cx);
                                min_y = min_y.min(cy);
                                max_x = max_x.max(cx);
                                max_y = max_y.max(cy);
                            }
                            self.builder
                                .extend_bbox(Rect::new(min_x, min_y, max_x, max_y));
                        }

                        if actual.is_some() {
                            last_eff_size = Some(eff_size);
                        }

                        stream.state.tm = mat_mul(&translate(advance, rise), &stream.state.tm);
                        let combined_after = mat_mul(&stream.ctm, &stream.state.tm);
                        self.builder.pen_x = combined_after[4];
                        self.builder.pen_y = combined_after[5];
                    }
                }
            }
        }

        if let Some(actual_text) = &actual {
            if actual_text.is_empty() {
                if any_glyph {
                    self.builder.last_char = ' ';
                }
            } else if any_glyph {
                if let Some(ch) = actual_text.chars().last() {
                    self.builder.last_char = ch;
                }
                if let Some(eff_size) = last_eff_size {
                    self.builder.prev_size = eff_size;
                }
            }
        }
    }

    fn handle_do(
        &mut self,
        stream: &mut StreamState,
        resources: &Resources,
        name: &str,
        depth: usize,
    ) -> Result<()> {
        let Some(entry) = resources.xobjects.get(name) else {
            return Ok(());
        };
        let resolved = match entry {
            Object::Ref(id) => self.doc.get_object(*id)?,
            other => other.clone(),
        };
        let subtype = resolved
            .as_dict()
            .and_then(|dict| dict.get("Subtype"))
            .and_then(|object| object.as_name())
            .map(str::to_string);
        match subtype.as_deref() {
            Some("Image") => {
                let Some(dict) = resolved.as_dict() else {
                    return Ok(());
                };
                let width = dict
                    .get("Width")
                    .and_then(|object| object.as_i64())
                    .and_then(|value| u32::try_from(value).ok());
                let height = dict
                    .get("Height")
                    .and_then(|object| object.as_i64())
                    .and_then(|value| u32::try_from(value).ok());
                let xref = match entry {
                    Object::Ref(id) => id.num,
                    _ => 0,
                };
                self.images.push(ImageRef {
                    xref,
                    name: name.to_string(),
                    width,
                    height,
                    bbox: image_bbox(&stream.ctm),
                });
            }
            Some("Form") => {
                if depth >= MAX_FORM_DEPTH {
                    return Ok(());
                }
                let Object::Stream(form) = &resolved else {
                    return Ok(());
                };
                let form_ctm = match form.dict.get("Matrix").and_then(matrix_from_object) {
                    Some(matrix) => mat_mul(&stream.ctm, &matrix),
                    None => stream.ctm,
                };
                let mut form_resources = resources.clone();
                if let Some(resource_obj) = form.dict.get("Resources") {
                    let parsed = load_resources(self.doc, Some(resource_obj))?;
                    form_resources.fonts.extend(parsed.fonts);
                    form_resources.xobjects.extend(parsed.xobjects);
                }
                let decoded = decode_stream(&form.dict, &form.data)?;
                self.interpret(&decoded, form_ctm, &form_resources, depth + 1)?;
            }
            _ => {}
        }
        Ok(())
    }
}
