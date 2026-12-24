//! Small page rasterizer used by the rendered contrast spot check.
//!
//! It paints the graphics state needed by the print PDF and by the damaged
//! fixtures of the check: solid fills and strokes, clipping paths, image
//! XObjects and the glyph cells of the text lines, at page resolution. Text
//! is painted as filled glyph cells in its fill colour so that covered or
//! background-coloured text loses its contrast exactly like in a full
//! renderer. Glyph outlines are not needed for the luminance range check.

use std::rc::Rc;

use crate::document::{Document, PageInfo};
use crate::error::{PdfError, Result};
use crate::filters::decode_stream;
use crate::font::Font;
use crate::geometry::Rect;
use crate::object::Object;
use crate::parser::Parser;
use crate::text::{
    self, IDENTITY, Line, Matrix, Resources, image_bbox, mat_apply, mat_invert, mat_mul,
    matrix_from_object, trailing_matrix, translate,
};

const MAX_RENDER_DIMENSION: usize = 16_384;
const MAX_RENDER_PIXELS: usize = 16_000_000;
const MAX_FORM_DEPTH: usize = 16;
const CURVE_STEPS: usize = 12;

/// An 8-bit grayscale image, rows from top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrayImage {
    /// Image width in pixels.
    pub width: usize,
    /// Image height in pixels.
    pub height: usize,
    /// `width * height` luminance samples.
    pub samples: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
struct PixelRect {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

impl PixelRect {
    fn intersect(&self, other: &PixelRect) -> Option<PixelRect> {
        let x0 = self.x0.max(other.x0);
        let y0 = self.y0.max(other.y0);
        let x1 = self.x1.min(other.x1);
        let y1 = self.y1.min(other.y1);
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(PixelRect { x0, y0, x1, y1 })
        }
    }
}

fn rect_from_bbox(bbox: Rect) -> Rect {
    Rect::new(bbox.x0, bbox.y0, bbox.x1, bbox.y1)
}

fn rects_intersect(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// The pixel rectangle MuPDF's `get_text` bbox covers at the rendered scale.
/// Mirrors `ink_range` in `tools/pdfchk.py` exactly: the same `scale` is used
/// for both axes and the lower bounds are truncated, the upper bounds +1.
fn line_pixel_rect(
    line: &Rect,
    page: &Rect,
    pix_w: usize,
    pix_h: usize,
    scale: f64,
) -> Option<PixelRect> {
    let x0 = (line.x0 - page.x0) * scale;
    let y0 = (page.y1 - line.y1) * scale;
    let x1 = (line.x1 - page.x0) * scale;
    let y1 = (page.y1 - line.y0) * scale;
    let px0 = ((x0 as i64).max(0)).min(pix_w as i64);
    let py0 = ((y0 as i64).max(0)).min(pix_h as i64);
    let px1 = (((x1 as i64) + 1).max(0)).min(pix_w as i64);
    let py1 = (((y1 as i64) + 1).max(0)).min(pix_h as i64);
    if px1 <= px0 || py1 <= py0 {
        None
    } else {
        Some(PixelRect {
            x0: px0,
            y0: py0,
            x1: px1,
            y1: py1,
        })
    }
}

type Subpaths = Vec<Vec<(f64, f64)>>;

#[derive(Clone)]
struct Clip {
    subpaths: Subpaths,
    evenodd: bool,
    bbox: Rect,
    roi_intersects: Vec<bool>,
    roi_contains: Vec<bool>,
}

impl Clip {
    fn new(subpaths: Vec<Vec<(f64, f64)>>, evenodd: bool) -> Self {
        let mut bbox: Option<Rect> = None;
        for points in &subpaths {
            for &(x, y) in points {
                bbox = Some(match bbox {
                    Some(rect) => Rect::new(
                        rect.x0.min(x),
                        rect.y0.min(y),
                        rect.x1.max(x),
                        rect.y1.max(y),
                    ),
                    None => Rect::new(x, y, x, y),
                });
            }
        }
        let bbox = bbox.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        Clip {
            subpaths,
            evenodd,
            bbox,
            roi_intersects: Vec::new(),
            roi_contains: Vec::new(),
        }
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        inside_subpaths(&self.subpaths, self.evenodd, x, y)
    }

    fn contains_rect(&self, rect: &Rect) -> bool {
        if rect.x0 < self.bbox.x0
            || rect.y0 < self.bbox.y0
            || rect.x1 > self.bbox.x1
            || rect.y1 > self.bbox.y1
        {
            return false;
        }
        subpaths_cover_rect(&self.subpaths, self.evenodd, rect)
    }
}

fn point_in_rect(x: f64, y: f64, rect: &Rect) -> bool {
    x >= rect.x0 && x <= rect.x1 && y >= rect.y0 && y <= rect.y1
}

fn segment_intersects_rect(a: (f64, f64), b: (f64, f64), rect: &Rect) -> bool {
    if a.0.max(b.0) < rect.x0
        || a.0.min(b.0) > rect.x1
        || a.1.max(b.1) < rect.y0
        || a.1.min(b.1) > rect.y1
    {
        return false;
    }
    if point_in_rect(a.0, a.1, rect) || point_in_rect(b.0, b.1, rect) {
        return true;
    }
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for (p, q) in [
        (-dx, a.0 - rect.x0),
        (dx, rect.x1 - a.0),
        (-dy, a.1 - rect.y0),
        (dy, rect.y1 - a.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                if t > t0 {
                    t0 = t;
                }
            } else {
                if t < t0 {
                    return false;
                }
                if t < t1 {
                    t1 = t;
                }
            }
        }
    }
    t0 <= t1
}

/// True when the closed region of `subpaths` contains the whole rectangle:
/// no polygon edge may touch the rectangle and the rectangle's centre must be
/// inside. This also holds for non-convex outlines, holes and slight polyline
/// noise from flattened curves.
fn subpaths_cover_rect(subpaths: &[Vec<(f64, f64)>], evenodd: bool, rect: &Rect) -> bool {
    for points in subpaths {
        if points.len() < 2 {
            continue;
        }
        for index in 0..points.len() {
            let a = points[index];
            let b = points[(index + 1) % points.len()];
            if segment_intersects_rect(a, b, rect) {
                return false;
            }
        }
    }
    inside_subpaths(
        subpaths,
        evenodd,
        (rect.x0 + rect.x1) / 2.0,
        (rect.y0 + rect.y1) / 2.0,
    )
}

fn inside_subpaths(subpaths: &[Vec<(f64, f64)>], evenodd: bool, x: f64, y: f64) -> bool {
    if evenodd {
        let mut crossings = 0i32;
        for points in subpaths {
            if points.len() < 3 {
                continue;
            }
            for index in 0..points.len() {
                let (x0, y0) = points[index];
                let (x1, y1) = points[(index + 1) % points.len()];
                if (y0 > y) != (y1 > y) {
                    let x_cross = x0 + (y - y0) * (x1 - x0) / (y1 - y0);
                    if x < x_cross {
                        crossings += 1;
                    }
                }
            }
        }
        crossings % 2 != 0
    } else {
        let mut winding = 0i32;
        for points in subpaths {
            if points.len() < 3 {
                continue;
            }
            for index in 0..points.len() {
                let (x0, y0) = points[index];
                let (x1, y1) = points[(index + 1) % points.len()];
                if y0 <= y {
                    if y1 > y && (x1 - x0) * (y - y0) - (x - x0) * (y1 - y0) > 0.0 {
                        winding += 1;
                    }
                } else if y1 <= y && (x1 - x0) * (y - y0) - (x - x0) * (y1 - y0) < 0.0 {
                    winding -= 1;
                }
            }
        }
        winding != 0
    }
}

fn gray_value(r: f64, g: f64, b: f64) -> u8 {
    let value = (0.299 * r + 0.587 * g + 0.114 * b) * 255.0;
    value.round().clamp(0.0, 255.0) as u8
}

fn gray_from_bytes(r: u8, g: u8, b: u8) -> u8 {
    let value = 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
    value.round().clamp(0.0, 255.0) as u8
}

#[derive(Default)]
struct Path {
    subpaths: Vec<Vec<(f64, f64)>>,
    current: Option<usize>,
    current_point: Option<(f64, f64)>,
    start_point: Option<(f64, f64)>,
}

impl Path {
    fn move_to(&mut self, point: (f64, f64)) {
        self.subpaths.push(vec![point]);
        self.current = Some(self.subpaths.len() - 1);
        self.current_point = Some(point);
        self.start_point = Some(point);
    }

    fn line_to(&mut self, point: (f64, f64)) {
        if self.current.is_none() {
            let start = self.current_point.unwrap_or(point);
            self.move_to(start);
        }
        if let Some(index) = self.current {
            self.subpaths[index].push(point);
        }
        self.current_point = Some(point);
    }

    fn curve_to(&mut self, c1: (f64, f64), c2: (f64, f64), point: (f64, f64)) {
        if self.current.is_none() {
            let start = self.current_point.unwrap_or(c1);
            self.move_to(start);
        }
        let Some(p0) = self.current_point else {
            return;
        };
        let Some(index) = self.current else {
            return;
        };
        for step in 1..=CURVE_STEPS {
            let t = step as f64 / CURVE_STEPS as f64;
            let u = 1.0 - t;
            let x = u * u * u * p0.0
                + 3.0 * u * u * t * c1.0
                + 3.0 * u * t * t * c2.0
                + t * t * t * point.0;
            let y = u * u * u * p0.1
                + 3.0 * u * u * t * c1.1
                + 3.0 * u * t * t * c2.1
                + t * t * t * point.1;
            self.subpaths[index].push((x, y));
        }
        self.current_point = Some(point);
    }

    fn close(&mut self) {
        if let Some(index) = self.current {
            if let Some(start) = self.start_point {
                let should_push = self.subpaths[index].last().copied() != Some(start);
                if should_push {
                    self.subpaths[index].push(start);
                }
            }
            self.current_point = self.start_point;
        }
    }

    fn rect(&mut self, x: f64, y: f64, width: f64, height: f64) {
        let points = vec![
            (x, y),
            (x + width, y),
            (x + width, y + height),
            (x, y + height),
            (x, y),
        ];
        self.subpaths.push(points);
        self.current = None;
        self.current_point = Some((x, y));
        self.start_point = Some((x, y));
    }
}

fn axis_aligned_rect(path: &Path) -> Option<Rect> {
    if path.subpaths.len() != 1 {
        return None;
    }
    let points = &path.subpaths[0];
    if points.len() < 4 || points.len() > 5 {
        return None;
    }
    let mut rect: Option<Rect> = None;
    for &(x, y) in points {
        rect = Some(match rect {
            Some(r) => Rect::new(r.x0.min(x), r.y0.min(y), r.x1.max(x), r.y1.max(y)),
            None => Rect::new(x, y, x, y),
        });
    }
    let r = rect?;
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return Some(r);
    }
    let corners = [(r.x0, r.y0), (r.x0, r.y1), (r.x1, r.y0), (r.x1, r.y1)];
    let all_corners = corners.iter().all(|corner| {
        points
            .iter()
            .any(|point| (point.0 - corner.0).abs() < 1e-6 && (point.1 - corner.1).abs() < 1e-6)
    });
    let all_on_edges = points.iter().all(|&(x, y)| {
        (x - r.x0).abs() < 1e-6
            || (x - r.x1).abs() < 1e-6
            || (y - r.y0).abs() < 1e-6
            || (y - r.y1).abs() < 1e-6
    });
    if all_corners && all_on_edges {
        Some(r)
    } else {
        None
    }
}

#[derive(Clone)]
struct State {
    ctm: Matrix,
    fill: [f64; 3],
    stroke: [f64; 3],
    fill_alpha: f64,
    stroke_alpha: f64,
    line_width: f64,
    clip: Vec<Rc<Clip>>,
    font: Option<Rc<Font>>,
    font_name: String,
    font_size: f64,
    char_spacing: f64,
    word_spacing: f64,
    h_scale: f64,
    leading: f64,
    rise: f64,
    render_mode: i64,
    tm: Matrix,
    tlm: Matrix,
}

impl State {
    fn new() -> Self {
        State {
            ctm: IDENTITY,
            fill: [0.0, 0.0, 0.0],
            stroke: [0.0, 0.0, 0.0],
            fill_alpha: 1.0,
            stroke_alpha: 1.0,
            line_width: 1.0,
            clip: Vec::new(),
            font: None,
            font_name: String::new(),
            font_size: 10.0,
            char_spacing: 0.0,
            word_spacing: 0.0,
            h_scale: 1.0,
            leading: 0.0,
            rise: 0.0,
            render_mode: 0,
            tm: IDENTITY,
            tlm: IDENTITY,
        }
    }
}

struct Renderer<'a> {
    doc: &'a Document,
    page: Rect,
    scale: f64,
    pix_w: usize,
    pix_h: usize,
    rois: Vec<PixelRect>,
    buffer: Vec<u8>,
    state: State,
    saved: Vec<State>,
    path: Path,
    pending_clip: Option<(Subpaths, bool)>,
}

enum ShowItem<'a> {
    Str(&'a [u8]),
    Adjust(f64),
}

/// Renders a page at `scale` pixels per PDF point to 8-bit grayscale. The
/// caller passes the extracted lines so the page content is not parsed twice.
pub(crate) fn render_page(
    doc: &Document,
    info: &PageInfo,
    scale: f64,
    lines: &[Line],
) -> Result<GrayImage> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(PdfError::Parse(format!("invalid render scale {scale}")));
    }
    let page = rect_from_bbox(info.crop_box.unwrap_or(info.media_box));
    let width = page.width();
    let height = page.height();
    if width <= 0.0 || height <= 0.0 {
        return Err(PdfError::Parse(
            "page has an empty visible area".to_string(),
        ));
    }
    let pix_w = (width * scale).ceil() as usize;
    let pix_h = (height * scale).ceil() as usize;
    if pix_w == 0
        || pix_h == 0
        || pix_w > MAX_RENDER_DIMENSION
        || pix_h > MAX_RENDER_DIMENSION
        || pix_w.saturating_mul(pix_h) > MAX_RENDER_PIXELS
    {
        return Err(PdfError::Unsupported(format!(
            "render size {pix_w} x {pix_h} is too large"
        )));
    }
    let mut rois = Vec::new();
    let ink_scale = pix_w as f64 / width;
    for line in lines {
        if let Some(rect) = line_pixel_rect(&line.bbox, &page, pix_w, pix_h, ink_scale) {
            rois.push(rect);
        }
    }
    let buffer = vec![255u8; pix_w * pix_h];
    if rois.is_empty() {
        return Ok(GrayImage {
            width: pix_w,
            height: pix_h,
            samples: buffer,
        });
    }
    let content = text::page_content(doc, info.contents.as_ref())?;
    let resources = text::load_resources(doc, info.resources.as_ref())?;
    let mut renderer = Renderer {
        doc,
        page,
        scale,
        pix_w,
        pix_h,
        rois,
        buffer,
        state: State::new(),
        saved: Vec::new(),
        path: Path::default(),
        pending_clip: None,
    };
    renderer.interpret(&content, &resources, 0)?;
    let buffer = std::mem::take(&mut renderer.buffer);
    Ok(GrayImage {
        width: pix_w,
        height: pix_h,
        samples: buffer,
    })
}

impl Renderer<'_> {
    fn user_coords(&self, px: usize, py: usize) -> (f64, f64) {
        (
            self.page.x0 + (px as f64 + 0.5) / self.scale,
            self.page.y1 - (py as f64 + 0.5) / self.scale,
        )
    }

    fn pixel_bounds(&self, bbox: &Rect) -> Option<PixelRect> {
        let x0 = ((bbox.x0 - self.page.x0) * self.scale).floor() as i64;
        let x1 = ((bbox.x1 - self.page.x0) * self.scale).ceil() as i64;
        let y0 = ((self.page.y1 - bbox.y1) * self.scale).floor() as i64;
        let y1 = ((self.page.y1 - bbox.y0) * self.scale).ceil() as i64;
        let x0 = x0.clamp(0, self.pix_w as i64);
        let x1 = x1.clamp(0, self.pix_w as i64);
        let y0 = y0.clamp(0, self.pix_h as i64);
        let y1 = y1.clamp(0, self.pix_h as i64);
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(PixelRect { x0, y0, x1, y1 })
        }
    }

    fn roi_user_bbox(&self, roi: &PixelRect) -> Rect {
        let x0 = self.page.x0 + roi.x0 as f64 / self.scale;
        let x1 = self.page.x0 + roi.x1 as f64 / self.scale;
        let y1 = self.page.y1 - roi.y0 as f64 / self.scale;
        let y0 = self.page.y1 - roi.y1 as f64 / self.scale;
        Rect::new(x0, y0, x1, y1)
    }

    fn set_pixel(&mut self, px: usize, py: usize, color: u8, alpha: f64) {
        let index = py * self.pix_w + px;
        if alpha >= 1.0 {
            self.buffer[index] = color;
        } else if alpha > 0.0 {
            let old = f64::from(self.buffer[index]);
            let value = alpha * f64::from(color) + (1.0 - alpha) * old;
            self.buffer[index] = value.round().clamp(0.0, 255.0) as u8;
        }
    }

    fn make_clip(&self, subpaths: Subpaths, evenodd: bool) -> Clip {
        let mut clip = Clip::new(subpaths, evenodd);
        clip.roi_intersects = Vec::with_capacity(self.rois.len());
        clip.roi_contains = Vec::with_capacity(self.rois.len());
        for roi in &self.rois {
            let user_bbox = self.roi_user_bbox(roi);
            clip.roi_intersects
                .push(rects_intersect(&clip.bbox, &user_bbox));
            clip.roi_contains.push(clip.contains_rect(&user_bbox));
        }
        clip
    }

    fn clips_for_roi(&self, clips: &[Rc<Clip>], roi_index: usize) -> Option<(bool, Vec<Rc<Clip>>)> {
        let mut partial = Vec::new();
        for clip in clips {
            if !clip.roi_intersects[roi_index] {
                return None;
            }
            if clip.roi_contains[roi_index] {
                continue;
            }
            partial.push(clip.clone());
        }
        Some((partial.is_empty(), partial))
    }

    fn fill_subpaths(
        &mut self,
        subpaths: &[Vec<(f64, f64)>],
        evenodd: bool,
        color: u8,
        alpha: f64,
        clips: &[Rc<Clip>],
    ) {
        if subpaths.is_empty() {
            return;
        }
        let mut bbox: Option<Rect> = None;
        for points in subpaths {
            for &(x, y) in points {
                bbox = Some(match bbox {
                    Some(r) => Rect::new(r.x0.min(x), r.y0.min(y), r.x1.max(x), r.y1.max(y)),
                    None => Rect::new(x, y, x, y),
                });
            }
        }
        let Some(bbox) = bbox else {
            return;
        };
        let Some(pixel_bounds) = self.pixel_bounds(&bbox) else {
            return;
        };
        for roi_index in 0..self.rois.len() {
            let roi = self.rois[roi_index];
            let Some(area) = pixel_bounds.intersect(&roi) else {
                continue;
            };
            let Some((all_allowed, partial)) = self.clips_for_roi(clips, roi_index) else {
                continue;
            };
            let roi_bbox = self.roi_user_bbox(&roi);
            let covers_roi = subpaths_cover_rect(subpaths, evenodd, &roi_bbox);
            if covers_roi && all_allowed {
                self.fill_area(area, color, alpha);
                continue;
            }
            for py in area.y0 as usize..area.y1 as usize {
                for px in area.x0 as usize..area.x1 as usize {
                    let (ux, uy) = self.user_coords(px, py);
                    if !covers_roi && !inside_subpaths(subpaths, evenodd, ux, uy) {
                        continue;
                    }
                    if !all_allowed && !partial.iter().all(|clip| clip.contains(ux, uy)) {
                        continue;
                    }
                    self.set_pixel(px, py, color, alpha);
                }
            }
        }
    }

    fn fill_area(&mut self, area: PixelRect, color: u8, alpha: f64) {
        if alpha >= 1.0 {
            for py in area.y0 as usize..area.y1 as usize {
                let row = py * self.pix_w;
                self.buffer[row + area.x0 as usize..row + area.x1 as usize].fill(color);
            }
        } else if alpha > 0.0 {
            for py in area.y0 as usize..area.y1 as usize {
                let row = py * self.pix_w;
                for px in area.x0 as usize..area.x1 as usize {
                    let index = row + px;
                    let old = f64::from(self.buffer[index]);
                    let value = alpha * f64::from(color) + (1.0 - alpha) * old;
                    self.buffer[index] = value.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    fn fill_rect(&mut self, rect: &Rect, color: u8, alpha: f64, clips: &[Rc<Clip>]) {
        let Some(pixel_bounds) = self.pixel_bounds(rect) else {
            return;
        };
        for roi_index in 0..self.rois.len() {
            let roi = self.rois[roi_index];
            let Some(area) = pixel_bounds.intersect(&roi) else {
                continue;
            };
            let Some((all_allowed, partial)) = self.clips_for_roi(clips, roi_index) else {
                continue;
            };
            if all_allowed {
                self.fill_area(area, color, alpha);
            } else {
                for py in area.y0 as usize..area.y1 as usize {
                    for px in area.x0 as usize..area.x1 as usize {
                        let (ux, uy) = self.user_coords(px, py);
                        if partial.iter().all(|clip| clip.contains(ux, uy)) {
                            self.set_pixel(px, py, color, alpha);
                        }
                    }
                }
            }
        }
    }

    fn fill_quad(&mut self, points: [(f64, f64); 4], color: u8, alpha: f64) {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (x, y) in points {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let bbox = Rect::new(min_x, min_y, max_x, max_y);
        let Some(pixel_bounds) = self.pixel_bounds(&bbox) else {
            return;
        };
        let clips = self.state.clip.clone();
        for roi_index in 0..self.rois.len() {
            let roi = self.rois[roi_index];
            let Some(area) = pixel_bounds.intersect(&roi) else {
                continue;
            };
            let Some((all_allowed, partial)) = self.clips_for_roi(&clips, roi_index) else {
                continue;
            };
            for py in area.y0 as usize..area.y1 as usize {
                for px in area.x0 as usize..area.x1 as usize {
                    let (ux, uy) = self.user_coords(px, py);
                    if !inside_quad(&points, ux, uy) {
                        continue;
                    }
                    if !all_allowed && !partial.iter().all(|clip| clip.contains(ux, uy)) {
                        continue;
                    }
                    self.set_pixel(px, py, color, alpha);
                }
            }
        }
    }

    fn stroke_subpaths(
        &mut self,
        subpaths: &[Vec<(f64, f64)>],
        close: bool,
        color: u8,
        alpha: f64,
        clips: &[Rc<Clip>],
    ) {
        let ctm_scale = (self.state.ctm[0] * self.state.ctm[3]
            - self.state.ctm[1] * self.state.ctm[2])
            .abs()
            .sqrt();
        let half_width = (self.state.line_width * ctm_scale / 2.0).max(0.5 / self.scale);
        for points in subpaths {
            if points.len() < 2 {
                continue;
            }
            let segment_count = points.len() - 1 + usize::from(close);
            for index in 0..segment_count {
                let (x0, y0) = points[index % points.len()];
                let (x1, y1) = points[(index + 1) % points.len()];
                self.stroke_segment((x0, y0), (x1, y1), half_width, color, alpha, clips);
            }
        }
    }

    fn stroke_segment(
        &mut self,
        start: (f64, f64),
        end: (f64, f64),
        half_width: f64,
        color: u8,
        alpha: f64,
        clips: &[Rc<Clip>],
    ) {
        let bbox = Rect::new(
            start.0.min(end.0) - half_width,
            start.1.min(end.1) - half_width,
            start.0.max(end.0) + half_width,
            start.1.max(end.1) + half_width,
        );
        let Some(pixel_bounds) = self.pixel_bounds(&bbox) else {
            return;
        };
        let dx = end.0 - start.0;
        let dy = end.1 - start.1;
        let length_sq = dx * dx + dy * dy;
        for roi_index in 0..self.rois.len() {
            let roi = self.rois[roi_index];
            let Some(area) = pixel_bounds.intersect(&roi) else {
                continue;
            };
            let Some((all_allowed, partial)) = self.clips_for_roi(clips, roi_index) else {
                continue;
            };
            for py in area.y0 as usize..area.y1 as usize {
                for px in area.x0 as usize..area.x1 as usize {
                    let (ux, uy) = self.user_coords(px, py);
                    let t = if length_sq > 1e-12 {
                        (((ux - start.0) * dx + (uy - start.1) * dy) / length_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let cx = start.0 + t * dx;
                    let cy = start.1 + t * dy;
                    if (ux - cx).hypot(uy - cy) > half_width {
                        continue;
                    }
                    if !all_allowed && !partial.iter().all(|clip| clip.contains(ux, uy)) {
                        continue;
                    }
                    self.set_pixel(px, py, color, alpha);
                }
            }
        }
    }

    fn paint_path(&mut self, fill: Option<bool>, stroke: bool, close: bool) -> Result<()> {
        if close {
            self.path.close();
        }
        if let Some((subpaths, evenodd)) = self.pending_clip.take() {
            let clip = self.make_clip(subpaths, evenodd);
            self.state.clip.push(Rc::new(clip));
        }
        let subpaths = std::mem::take(&mut self.path.subpaths);
        if fill.is_some() || stroke {
            let clips = self.state.clip.clone();
            if let Some(evenodd) = fill {
                let fill_color =
                    gray_value(self.state.fill[0], self.state.fill[1], self.state.fill[2]);
                let alpha = self.state.fill_alpha;
                if let Some(rect) = axis_aligned_rect(&Path {
                    subpaths: subpaths.clone(),
                    ..Path::default()
                }) {
                    self.fill_rect(&rect, fill_color, alpha, &clips);
                } else {
                    self.fill_subpaths(&subpaths, evenodd, fill_color, alpha, &clips);
                }
            }
            if stroke {
                let stroke_color = gray_value(
                    self.state.stroke[0],
                    self.state.stroke[1],
                    self.state.stroke[2],
                );
                let alpha = self.state.stroke_alpha;
                self.stroke_subpaths(&subpaths, close, stroke_color, alpha, &clips);
            }
        }
        self.path = Path::default();
        Ok(())
    }

    fn interpret(&mut self, content: &[u8], resources: &Resources, depth: usize) -> Result<()> {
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
                    operands.push(parser.parse_object(false)?);
                }
                b'+' | b'-' | b'.' | b'0'..=b'9' => {
                    operands.push(parser.parse_number()?);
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
                            self.execute(&operator, &operands, resources, depth)?;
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
        resources: &Resources,
        depth: usize,
    ) -> Result<()> {
        match operator {
            "q" => self.saved.push(self.state.clone()),
            "Q" => {
                if let Some(state) = self.saved.pop() {
                    self.state = state;
                }
            }
            "cm" => {
                if let Some(matrix) = trailing_matrix(operands) {
                    self.state.ctm = mat_mul(&self.state.ctm, &matrix);
                }
            }
            "w" => {
                if let Some(value) = last_number(operands) {
                    self.state.line_width = value.max(0.0);
                }
            }
            "gs" => {
                if let Some(name) = operands.last().and_then(|object| object.as_name()) {
                    if let Some(ext) = resources.extgstates.get(name) {
                        self.state.fill_alpha = ext.fill_alpha;
                        self.state.stroke_alpha = ext.stroke_alpha;
                        if let Some(width) = ext.line_width {
                            self.state.line_width = width;
                        }
                    }
                }
            }
            "g" => {
                if let Some(value) = last_number(operands) {
                    self.state.fill = [value, value, value];
                }
            }
            "G" => {
                if let Some(value) = last_number(operands) {
                    self.state.stroke = [value, value, value];
                }
            }
            "rg" => {
                if let Some(color) = color3(operands) {
                    self.state.fill = color;
                }
            }
            "RG" => {
                if let Some(color) = color3(operands) {
                    self.state.stroke = color;
                }
            }
            "k" => {
                if let Some(color) = cmyk(operands) {
                    self.state.fill = color;
                }
            }
            "K" => {
                if let Some(color) = cmyk(operands) {
                    self.state.stroke = color;
                }
            }
            "sc" | "scn" => {
                if let Some(color) = any_color(operands) {
                    self.state.fill = color;
                }
            }
            "SC" | "SCN" => {
                if let Some(color) = any_color(operands) {
                    self.state.stroke = color;
                }
            }
            "m" => {
                if let Some((x, y)) = trailing_pair(operands) {
                    let point = mat_apply(&self.state.ctm, x, y);
                    self.path.move_to(point);
                }
            }
            "l" => {
                if let Some((x, y)) = trailing_pair(operands) {
                    let point = mat_apply(&self.state.ctm, x, y);
                    self.path.line_to(point);
                }
            }
            "c" => {
                if operands.len() >= 6 {
                    let values: Vec<f64> = operands[operands.len() - 6..]
                        .iter()
                        .filter_map(|object| object.as_f64())
                        .collect();
                    if values.len() == 6 {
                        let c1 = mat_apply(&self.state.ctm, values[0], values[1]);
                        let c2 = mat_apply(&self.state.ctm, values[2], values[3]);
                        let end = mat_apply(&self.state.ctm, values[4], values[5]);
                        self.path.curve_to(c1, c2, end);
                    }
                }
            }
            "v" => {
                if operands.len() >= 4 {
                    let values: Vec<f64> = operands[operands.len() - 4..]
                        .iter()
                        .filter_map(|object| object.as_f64())
                        .collect();
                    if values.len() == 4 {
                        let start = self.path.current_point.unwrap_or((0.0, 0.0));
                        let c2 = mat_apply(&self.state.ctm, values[0], values[1]);
                        let end = mat_apply(&self.state.ctm, values[2], values[3]);
                        self.path.curve_to(start, c2, end);
                    }
                }
            }
            "y" => {
                if operands.len() >= 4 {
                    let values: Vec<f64> = operands[operands.len() - 4..]
                        .iter()
                        .filter_map(|object| object.as_f64())
                        .collect();
                    if values.len() == 4 {
                        let c1 = mat_apply(&self.state.ctm, values[0], values[1]);
                        let end = mat_apply(&self.state.ctm, values[2], values[3]);
                        self.path.curve_to(c1, end, end);
                    }
                }
            }
            "h" => self.path.close(),
            "re" => {
                if operands.len() >= 4 {
                    let values: Vec<f64> = operands[operands.len() - 4..]
                        .iter()
                        .filter_map(|object| object.as_f64())
                        .collect();
                    if values.len() == 4 {
                        let before = self.path.subpaths.len();
                        self.path.rect(values[0], values[1], values[2], values[3]);
                        if self.path.subpaths.len() > before {
                            let ctm = self.state.ctm;
                            if let Some(points) = self.path.subpaths.last_mut() {
                                for point in points.iter_mut() {
                                    *point = mat_apply(&ctm, point.0, point.1);
                                }
                            }
                        }
                    }
                }
            }
            "W" => self.set_pending_clip(false),
            "W*" => self.set_pending_clip(true),
            "f" | "F" => self.paint_path(Some(false), false, false)?,
            "f*" => self.paint_path(Some(true), false, false)?,
            "B" => self.paint_path(Some(false), true, false)?,
            "B*" => self.paint_path(Some(true), true, false)?,
            "b" => self.paint_path(Some(false), true, true)?,
            "b*" => self.paint_path(Some(true), true, true)?,
            "S" => self.paint_path(None, true, false)?,
            "s" => self.paint_path(None, true, true)?,
            "n" => self.paint_path(None, false, false)?,
            "Do" => {
                if let Some(name) = operands.last().and_then(|object| object.as_name()) {
                    self.handle_do(name, resources, depth)?;
                }
            }
            "BT" => {
                self.state.tm = IDENTITY;
                self.state.tlm = IDENTITY;
            }
            "ET" => {}
            "Tf" => {
                if operands.len() >= 2 {
                    if let Some(name) = operands[operands.len() - 2].as_name() {
                        self.state.font = resources.fonts.get(name).cloned();
                        self.state.font_name = name.to_string();
                    }
                    if let Some(size) = operands.last().and_then(|object| object.as_f64()) {
                        self.state.font_size = size;
                    }
                }
            }
            "Tm" => {
                if let Some(matrix) = trailing_matrix(operands) {
                    self.state.tm = matrix;
                    self.state.tlm = matrix;
                }
            }
            "Td" => {
                if let Some((tx, ty)) = trailing_pair(operands) {
                    self.state.tlm = mat_mul(&translate(tx, ty), &self.state.tlm);
                    self.state.tm = self.state.tlm;
                }
            }
            "TD" => {
                if let Some((tx, ty)) = trailing_pair(operands) {
                    self.state.leading = -ty;
                    self.state.tlm = mat_mul(&translate(tx, ty), &self.state.tlm);
                    self.state.tm = self.state.tlm;
                }
            }
            "T*" => {
                let offset = translate(0.0, -self.state.leading);
                self.state.tlm = mat_mul(&offset, &self.state.tlm);
                self.state.tm = self.state.tlm;
            }
            "TL" => {
                if let Some(value) = last_number(operands) {
                    self.state.leading = value;
                }
            }
            "Tc" => {
                if let Some(value) = last_number(operands) {
                    self.state.char_spacing = value;
                }
            }
            "Tw" => {
                if let Some(value) = last_number(operands) {
                    self.state.word_spacing = value;
                }
            }
            "Tz" => {
                if let Some(value) = last_number(operands) {
                    self.state.h_scale = value / 100.0;
                }
            }
            "Ts" => {
                if let Some(value) = last_number(operands) {
                    self.state.rise = value;
                }
            }
            "Tr" => {
                if let Some(value) = last_number(operands) {
                    self.state.render_mode = value as i64;
                }
            }
            "Tj" => {
                if let Some(Object::String(bytes)) = operands.last() {
                    self.show(&[ShowItem::Str(bytes.as_slice())]);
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
                    self.show(&show_items);
                }
            }
            "'" => {
                let offset = translate(0.0, -self.state.leading);
                self.state.tlm = mat_mul(&offset, &self.state.tlm);
                self.state.tm = self.state.tlm;
                if let Some(Object::String(bytes)) = operands.last() {
                    self.show(&[ShowItem::Str(bytes.as_slice())]);
                }
            }
            "\"" if operands.len() >= 3 => {
                if let Some(word) = operands[operands.len() - 3].as_f64() {
                    self.state.word_spacing = word;
                }
                if let Some(character) = operands[operands.len() - 2].as_f64() {
                    self.state.char_spacing = character;
                }
                let offset = translate(0.0, -self.state.leading);
                self.state.tlm = mat_mul(&offset, &self.state.tlm);
                self.state.tm = self.state.tlm;
                if let Some(Object::String(bytes)) = operands.last() {
                    self.show(&[ShowItem::Str(bytes.as_slice())]);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn set_pending_clip(&mut self, evenodd: bool) {
        let subpaths: Vec<Vec<(f64, f64)>> = self
            .path
            .subpaths
            .iter()
            .filter(|points| points.len() >= 3)
            .cloned()
            .collect();
        if !subpaths.is_empty() {
            self.pending_clip = Some((subpaths, evenodd));
        }
    }

    fn show(&mut self, items: &[ShowItem<'_>]) {
        let Some(font) = self.state.font.clone() else {
            return;
        };
        let font_size = self.state.font_size;
        let char_spacing = self.state.char_spacing;
        let word_spacing = self.state.word_spacing;
        let h_scale = self.state.h_scale;
        let rise = self.state.rise;
        let render_mode = self.state.render_mode;
        let fill_color = gray_value(self.state.fill[0], self.state.fill[1], self.state.fill[2]);
        let stroke_color = gray_value(
            self.state.stroke[0],
            self.state.stroke[1],
            self.state.stroke[2],
        );
        let fill_alpha = self.state.fill_alpha;
        let stroke_alpha = self.state.stroke_alpha;
        for item in items {
            match item {
                ShowItem::Adjust(adjust) => {
                    let shift = -adjust / 1000.0 * font_size * h_scale;
                    self.state.tm = mat_mul(&translate(shift, 0.0), &self.state.tm);
                }
                ShowItem::Str(raw) => {
                    for glyph in font.decode(raw) {
                        let combined = mat_mul(&self.state.ctm, &self.state.tm);
                        let word_term = if glyph.text == " " { word_spacing } else { 0.0 };
                        let advance =
                            (glyph.width / 1000.0 * font_size + char_spacing + word_term) * h_scale;
                        if advance > 1e-9 && render_mode != 3 && render_mode != 7 {
                            let origin = (combined[4], combined[5]);
                            let xv = (combined[0] * advance, combined[1] * advance);
                            let yv = (combined[2] * font_size, combined[3] * font_size);
                            let bottom = (-0.20 * yv.0, -0.20 * yv.1);
                            let top = (0.78 * yv.0, 0.78 * yv.1);
                            let points = [
                                (origin.0 + bottom.0, origin.1 + bottom.1),
                                (origin.0 + top.0, origin.1 + top.1),
                                (origin.0 + xv.0 + top.0, origin.1 + xv.1 + top.1),
                                (origin.0 + xv.0 + bottom.0, origin.1 + xv.1 + bottom.1),
                            ];
                            match render_mode {
                                1 | 5 => self.fill_quad(points, stroke_color, stroke_alpha),
                                2 | 6 => {
                                    self.fill_quad(points, fill_color, fill_alpha);
                                    self.fill_quad(points, stroke_color, stroke_alpha);
                                }
                                _ => self.fill_quad(points, fill_color, fill_alpha),
                            }
                        }
                        self.state.tm = mat_mul(&translate(advance, rise), &self.state.tm);
                    }
                }
            }
        }
    }

    fn handle_do(&mut self, name: &str, resources: &Resources, depth: usize) -> Result<()> {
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
                let xref = match entry {
                    Object::Ref(id) => id.num,
                    _ => return Ok(()),
                };
                let bbox = image_bbox(&self.state.ctm);
                let mut relevant = false;
                for roi_index in 0..self.rois.len() {
                    let roi_bbox = self.roi_user_bbox(&self.rois[roi_index]);
                    if rects_intersect(&bbox, &roi_bbox) {
                        relevant = true;
                        break;
                    }
                }
                if !relevant {
                    return Ok(());
                }
                let image = self.doc.image_rgb(xref)?;
                let Some(inverse) = mat_invert(&self.state.ctm) else {
                    return Ok(());
                };
                let Some(pixel_bounds) = self.pixel_bounds(&bbox) else {
                    return Ok(());
                };
                let clips = self.state.clip.clone();
                for roi_index in 0..self.rois.len() {
                    let roi = self.rois[roi_index];
                    let Some(area) = pixel_bounds.intersect(&roi) else {
                        continue;
                    };
                    let Some((all_allowed, partial)) = self.clips_for_roi(&clips, roi_index) else {
                        continue;
                    };
                    for py in area.y0 as usize..area.y1 as usize {
                        for px in area.x0 as usize..area.x1 as usize {
                            let (ux, uy) = self.user_coords(px, py);
                            if !all_allowed && !partial.iter().all(|clip| clip.contains(ux, uy)) {
                                continue;
                            }
                            let unit = mat_apply(&inverse, ux, uy);
                            if unit.0 < 0.0 || unit.0 >= 1.0 || unit.1 < 0.0 || unit.1 >= 1.0 {
                                continue;
                            }
                            let sx = ((unit.0 * image.width as f64) as usize).min(image.width - 1);
                            let sy = (((1.0 - unit.1) * image.height as f64) as usize)
                                .min(image.height - 1);
                            let offset = (sy * image.width + sx) * 3;
                            let color = gray_from_bytes(
                                image.samples[offset],
                                image.samples[offset + 1],
                                image.samples[offset + 2],
                            );
                            self.set_pixel(px, py, color, 1.0);
                        }
                    }
                }
            }
            Some("Form") => {
                if depth >= MAX_FORM_DEPTH {
                    return Ok(());
                }
                let Object::Stream(form) = &resolved else {
                    return Ok(());
                };
                let form_ctm = match form.dict.get("Matrix").and_then(matrix_from_object) {
                    Some(matrix) => mat_mul(&self.state.ctm, &matrix),
                    None => self.state.ctm,
                };
                let mut form_resources = resources.clone();
                if let Some(resource_obj) = form.dict.get("Resources") {
                    let parsed = text::load_resources(self.doc, Some(resource_obj))?;
                    form_resources.fonts.extend(parsed.fonts);
                    form_resources.xobjects.extend(parsed.xobjects);
                    form_resources.extgstates.extend(parsed.extgstates);
                }
                let decoded = decode_stream(&form.dict, &form.data)?;
                let saved = self.state.clone();
                self.state.ctm = form_ctm;
                self.interpret(&decoded, &form_resources, depth + 1)?;
                self.state = saved;
                self.path = Path::default();
                self.pending_clip = None;
            }
            _ => {}
        }
        Ok(())
    }
}

fn inside_quad(points: &[(f64, f64); 4], x: f64, y: f64) -> bool {
    let mut positive = false;
    let mut negative = false;
    for index in 0..4 {
        let (x0, y0) = points[index];
        let (x1, y1) = points[(index + 1) % 4];
        let cross = (x1 - x0) * (y - y0) - (y1 - y0) * (x - x0);
        if cross > 0.0 {
            positive = true;
        } else if cross < 0.0 {
            negative = true;
        }
        if positive && negative {
            return false;
        }
    }
    true
}

fn last_number(operands: &[Object]) -> Option<f64> {
    operands.last().and_then(|object| object.as_f64())
}

fn trailing_pair(operands: &[Object]) -> Option<(f64, f64)> {
    if operands.len() < 2 {
        return None;
    }
    let x = operands[operands.len() - 2].as_f64()?;
    let y = operands[operands.len() - 1].as_f64()?;
    Some((x, y))
}

fn color3(operands: &[Object]) -> Option<[f64; 3]> {
    if operands.len() < 3 {
        return None;
    }
    let r = operands[operands.len() - 3].as_f64()?;
    let g = operands[operands.len() - 2].as_f64()?;
    let b = operands[operands.len() - 1].as_f64()?;
    Some([r, g, b])
}

fn cmyk(operands: &[Object]) -> Option<[f64; 3]> {
    if operands.len() < 4 {
        return None;
    }
    let c = operands[operands.len() - 4].as_f64()?;
    let m = operands[operands.len() - 3].as_f64()?;
    let y = operands[operands.len() - 2].as_f64()?;
    let k = operands[operands.len() - 1].as_f64()?;
    Some([
        (1.0 - c) * (1.0 - k),
        (1.0 - m) * (1.0 - k),
        (1.0 - y) * (1.0 - k),
    ])
}

fn any_color(operands: &[Object]) -> Option<[f64; 3]> {
    let values: Vec<f64> = operands
        .iter()
        .rev()
        .take_while(|object| object.as_f64().is_some())
        .filter_map(|object| object.as_f64())
        .collect();
    match values.len() {
        1 => Some([values[0], values[0], values[0]]),
        3 => Some([values[2], values[1], values[0]]),
        4 => Some([
            (1.0 - values[3]) * (1.0 - values[0]),
            (1.0 - values[2]) * (1.0 - values[0]),
            (1.0 - values[1]) * (1.0 - values[0]),
        ]),
        _ => None,
    }
}
