//! Dependency-free PDF reader used by the verification tools.
//!
//! It reads the official question catalogue and the generated print PDF without
//! any external crate: object and cross-reference parsing (classic tables and
//! cross-reference streams, object streams), Flate decoding, page geometry,
//! text extraction with ToUnicode maps and drawn image detection.

mod cmap;
mod deflate;
mod document;
mod error;
mod extract;
mod filters;
mod font;
mod geometry;
mod image;
mod jpeg;
mod object;
mod parser;
mod render;
mod text;

pub use document::{Document, Page};
pub use error::{PdfError, Result};
pub use extract::{Record, extract_source, extract_source_pages, parse_source_lines};
pub use geometry::{POINTS_PER_MM, Rect};
pub use image::{RgbImage, decode_png};
pub use render::GrayImage;
pub use text::{ImageRef, Line, TextRun};
