//! PDF document loading: cross-reference tables/streams, object resolution
//! and page tree traversal with inherited attributes.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::rc::Rc;

use crate::error::{PdfError, Result};
use crate::filters::decode_stream;
use crate::font::Font;
use crate::geometry::Rect;
use crate::object::{Dict, ObjId, Object, Stream};
use crate::parser::Parser;
use crate::text::{self, ImageRef, Line};

const MAX_XREF_SECTIONS: usize = 64;
const MAX_XREF_ENTRIES: u64 = 5_000_000;
const MAX_PAGE_TREE_DEPTH: usize = 64;
const MAX_RESOLVE_DEPTH: usize = 32;
const MAX_OBJSTM_COUNT: u64 = 1_000_000;
const MAX_WIDTH_RANGE_SPAN: i64 = 65_536;
const DEFAULT_MEDIA_BOX: Rect = Rect {
    x0: 0.0,
    y0: 0.0,
    x1: 612.0,
    y1: 792.0,
};

#[derive(Clone, Copy, Debug)]
enum XrefEntry {
    Free,
    InUse { offset: usize, generation: u16 },
    Compressed { stream: u32, index: u32 },
}

#[derive(Clone, Default)]
struct Inherited {
    media_box: Option<Rect>,
    crop_box: Option<Rect>,
    resources: Option<Object>,
}

pub(crate) struct PageInfo {
    pub(crate) media_box: Rect,
    pub(crate) crop_box: Option<Rect>,
    pub(crate) resources: Option<Object>,
    pub(crate) contents: Option<Object>,
}

/// An opened PDF document. Page data is decoded lazily per page.
pub struct Document {
    data: Vec<u8>,
    version: String,
    xref: BTreeMap<u32, XrefEntry>,
    pages: Vec<PageInfo>,
    fonts: RefCell<HashMap<u32, Rc<Font>>>,
}

/// A borrowed page of a [`Document`].
pub struct Page<'a> {
    doc: &'a Document,
    info: &'a PageInfo,
}

type LengthResolver<'a> = &'a dyn Fn(ObjId) -> Result<usize>;

fn find_bytes(data: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || data.len() < needle.len() {
        return None;
    }
    data.windows(needle.len())
        .position(|window| window == needle)
}

fn rfind_bytes(data: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || data.len() < needle.len() {
        return None;
    }
    data.windows(needle.len())
        .rposition(|window| window == needle)
}

fn parse_header(data: &[u8]) -> Result<String> {
    if data.len() < 8 || !data.starts_with(b"%PDF-") {
        return Err(PdfError::NotPdf(
            "input does not start with %PDF-".to_string(),
        ));
    }
    let rest = data.get(5..).unwrap_or(&[]);
    let end = rest
        .iter()
        .position(|&byte| matches!(byte, b'\r' | b'\n' | b' ' | b'\t' | 0))
        .unwrap_or(rest.len());
    let version_bytes = rest.get(..end).unwrap_or(&[]);
    if version_bytes.is_empty() || version_bytes.len() > 8 {
        return Err(PdfError::NotPdf(
            "missing or invalid PDF version in header".to_string(),
        ));
    }
    let version = std::str::from_utf8(version_bytes)
        .map_err(|_| PdfError::NotPdf("PDF version contains invalid UTF-8".to_string()))?;
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or("");
    let minor = parts.next().unwrap_or("");
    if parts.next().is_some()
        || major.is_empty()
        || minor.is_empty()
        || !major.bytes().all(|byte| byte.is_ascii_digit())
        || !minor.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(PdfError::NotPdf(format!("invalid PDF version '{version}'")));
    }
    Ok(version.to_string())
}

fn find_startxref(data: &[u8]) -> Result<usize> {
    let search_start = data.len().saturating_sub(4096);
    let tail = data.get(search_start..).unwrap_or(&[]);
    let rel = rfind_bytes(tail, b"startxref")
        .ok_or_else(|| PdfError::Xref("missing startxref keyword".to_string()))?;
    let position = search_start + rel + b"startxref".len();
    let mut parser = Parser::new(data, position);
    let offset = parser
        .parse_uint()
        .map_err(|_| PdfError::Xref("invalid startxref offset".to_string()))?;
    let offset = usize::try_from(offset)
        .map_err(|_| PdfError::Xref("startxref offset is too large".to_string()))?;
    if offset >= data.len() {
        return Err(PdfError::Xref(format!(
            "startxref offset {offset} is beyond the end of the file"
        )));
    }
    Ok(offset)
}

fn find_stream_end(data: &[u8], start: usize) -> Result<usize> {
    let tail = data
        .get(start..)
        .ok_or_else(|| PdfError::Parse("stream start is beyond the end of the file".to_string()))?;
    let rel = find_bytes(tail, b"endstream")
        .ok_or_else(|| PdfError::Parse("unterminated stream (missing 'endstream')".to_string()))?;
    let mut end = start + rel;
    if end > start && data.get(end - 1) == Some(&b'\n') {
        end -= 1;
        if end > start && data.get(end - 1) == Some(&b'\r') {
            end -= 1;
        }
    } else if end > start && data.get(end - 1) == Some(&b'\r') {
        end -= 1;
    }
    Ok(end)
}

fn parse_indirect_at(
    data: &[u8],
    offset: usize,
    resolver: Option<LengthResolver<'_>>,
) -> Result<(ObjId, Object)> {
    if offset >= data.len() {
        return Err(PdfError::Xref(format!(
            "object offset {offset} is beyond the end of the file"
        )));
    }
    let mut parser = Parser::new(data, offset);
    parser.skip_ws();
    let num = parser
        .parse_uint()
        .map_err(|_| PdfError::Xref(format!("no object header at byte {offset}")))?;
    let generation = parser
        .parse_uint()
        .map_err(|_| PdfError::Xref(format!("invalid object header at byte {offset}")))?;
    let num = u32::try_from(num)
        .map_err(|_| PdfError::Parse(format!("object number at byte {offset} is too large")))?;
    let generation = u16::try_from(generation)
        .map_err(|_| PdfError::Parse(format!("generation number at byte {offset} is too large")))?;
    parser.expect_keyword("obj")?;
    let object = parser.parse_object(true)?;
    parser.skip_ws();
    if !parser.keyword_ahead(b"stream") {
        return Ok((ObjId { num, generation }, object));
    }
    let dict = match &object {
        Object::Dict(dict) => dict.clone(),
        _ => {
            return Err(PdfError::Parse(format!(
                "'stream' keyword follows a non-dictionary object at byte {offset}"
            )));
        }
    };
    parser.consume_keyword(b"stream");
    let data_start = match parser.peek() {
        Some(b'\r') => {
            parser.bump();
            if parser.peek() == Some(b'\n') {
                parser.bump();
            }
            parser.pos()
        }
        Some(b'\n') => {
            parser.bump();
            parser.pos()
        }
        _ => parser.pos(),
    };

    let mut length: Option<usize> = None;
    match dict.get("Length") {
        Some(Object::Int(value)) if *value >= 0 => {
            length = usize::try_from(*value).ok();
        }
        Some(Object::Real(value)) if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 => {
            length = usize::try_from(*value as i64).ok();
        }
        Some(Object::Ref(id)) => {
            if let Some(resolver) = resolver {
                length = Some(resolver(*id)?);
            }
        }
        _ => {}
    }

    let stream_end = match length {
        Some(len) if len <= data.len().saturating_sub(data_start) => {
            let candidate = data_start + len;
            let mut probe = Parser::new(data, candidate);
            probe.skip_ws();
            if probe.keyword_ahead(b"endstream") {
                candidate
            } else {
                find_stream_end(data, data_start)?
            }
        }
        _ => find_stream_end(data, data_start)?,
    };
    let raw = data
        .get(data_start..stream_end)
        .ok_or_else(|| PdfError::Parse("stream data range is invalid".to_string()))?
        .to_vec();
    Ok((
        ObjId { num, generation },
        Object::Stream(Stream { dict, data: raw }),
    ))
}

fn parse_xref_stream(data: &[u8], offset: usize) -> Result<(Vec<(u32, XrefEntry)>, Dict)> {
    let (_, object) = parse_indirect_at(data, offset, None)?;
    let Object::Stream(stream) = object else {
        return Err(PdfError::Xref(format!(
            "startxref offset {offset} does not point to an xref table or stream"
        )));
    };
    if stream.dict.get("Type").and_then(|value| value.as_name()) != Some("XRef") {
        return Err(PdfError::Xref(
            "xref stream object does not have /Type /XRef".to_string(),
        ));
    }
    let decoded = decode_stream(&stream.dict, &stream.data)?;
    let widths_array = stream
        .dict
        .get("W")
        .and_then(|value| value.as_array())
        .ok_or_else(|| PdfError::Xref("xref stream has no valid /W array".to_string()))?;
    if widths_array.len() < 3 {
        return Err(PdfError::Xref(
            "xref stream /W must have three entries".to_string(),
        ));
    }
    let mut widths = [0usize; 3];
    for (slot, item) in widths.iter_mut().zip(widths_array.iter()) {
        let value = item
            .as_i64()
            .ok_or_else(|| PdfError::Xref("xref stream /W contains a non-integer".to_string()))?;
        if !(0..=8).contains(&value) {
            return Err(PdfError::Xref(
                "xref stream /W field width is out of range".to_string(),
            ));
        }
        *slot = value as usize;
    }
    let entry_width = widths[0] + widths[1] + widths[2];
    if entry_width == 0 {
        return Err(PdfError::Xref(
            "xref stream /W entry width is zero".to_string(),
        ));
    }

    let mut ranges: Vec<(u32, usize)> = Vec::new();
    match stream.dict.get("Index") {
        Some(index_value) => {
            let index_array = index_value
                .as_array()
                .ok_or_else(|| PdfError::Xref("xref stream /Index is not an array".to_string()))?;
            if index_array.len() % 2 != 0 {
                return Err(PdfError::Xref(
                    "xref stream /Index has an odd number of entries".to_string(),
                ));
            }
            for pair in index_array.chunks_exact(2) {
                let start = pair[0].as_i64().ok_or_else(|| {
                    PdfError::Xref("xref stream /Index has a non-integer".to_string())
                })?;
                let count = pair[1].as_i64().ok_or_else(|| {
                    PdfError::Xref("xref stream /Index has a non-integer".to_string())
                })?;
                if start < 0 || count < 0 {
                    return Err(PdfError::Xref(
                        "xref stream /Index has a negative value".to_string(),
                    ));
                }
                let start = u32::try_from(start).map_err(|_| {
                    PdfError::Xref("xref stream /Index start is too large".to_string())
                })?;
                let count = usize::try_from(count).map_err(|_| {
                    PdfError::Xref("xref stream /Index count is too large".to_string())
                })?;
                ranges.push((start, count));
            }
        }
        None => {
            let size = stream
                .dict
                .get("Size")
                .and_then(|value| value.as_i64())
                .ok_or_else(|| PdfError::Xref("xref stream has no /Size entry".to_string()))?;
            let size = usize::try_from(size)
                .map_err(|_| PdfError::Xref("xref stream /Size is out of range".to_string()))?;
            ranges.push((0, size));
        }
    }

    let mut entries = Vec::new();
    let mut cursor = 0usize;
    for (start, count) in ranges {
        let needed = count
            .checked_mul(entry_width)
            .ok_or_else(|| PdfError::Xref("xref stream entry count overflow".to_string()))?;
        if needed > decoded.len().saturating_sub(cursor) {
            return Err(PdfError::Xref("xref stream data is truncated".to_string()));
        }
        if count as u64 > MAX_XREF_ENTRIES {
            return Err(PdfError::Xref(
                "xref stream subsection is too large".to_string(),
            ));
        }
        for index in 0..count {
            let fields = &decoded[cursor..cursor + entry_width];
            cursor += entry_width;
            let mut field_cursor = 0usize;
            let field0 = read_be_field(&fields[field_cursor..field_cursor + widths[0]]);
            field_cursor += widths[0];
            let field1 = read_be_field(&fields[field_cursor..field_cursor + widths[1]]);
            field_cursor += widths[1];
            let field2 = read_be_field(&fields[field_cursor..field_cursor + widths[2]]);
            let entry_type = if widths[0] == 0 { 1 } else { field0 };
            let index_u32 = u32::try_from(index)
                .map_err(|_| PdfError::Xref("xref stream index overflow".to_string()))?;
            let num = start
                .checked_add(index_u32)
                .ok_or_else(|| PdfError::Xref("xref stream object number overflow".to_string()))?;
            match entry_type {
                0 => entries.push((num, XrefEntry::Free)),
                1 => {
                    let entry_offset = usize::try_from(field1).map_err(|_| {
                        PdfError::Xref("xref stream offset is too large".to_string())
                    })?;
                    let entry_gen = u16::try_from(field2).map_err(|_| {
                        PdfError::Xref("xref stream generation is too large".to_string())
                    })?;
                    entries.push((
                        num,
                        XrefEntry::InUse {
                            offset: entry_offset,
                            generation: entry_gen,
                        },
                    ));
                }
                2 => {
                    let stream_num = u32::try_from(field1).map_err(|_| {
                        PdfError::Xref("object stream number is too large".to_string())
                    })?;
                    let stream_index = u32::try_from(field2).map_err(|_| {
                        PdfError::Xref("object stream index is too large".to_string())
                    })?;
                    entries.push((
                        num,
                        XrefEntry::Compressed {
                            stream: stream_num,
                            index: stream_index,
                        },
                    ));
                }
                _ => {}
            }
        }
    }
    Ok((entries, stream.dict))
}

fn read_be_field(bytes: &[u8]) -> u64 {
    let mut value = 0u64;
    for &byte in bytes {
        value = (value << 8) | u64::from(byte);
    }
    value
}

fn parse_xref_section(data: &[u8], offset: usize) -> Result<(Vec<(u32, XrefEntry)>, Dict)> {
    if offset >= data.len() {
        return Err(PdfError::Xref(format!(
            "cross-reference offset {offset} is beyond the end of the file"
        )));
    }
    let mut parser = Parser::new(data, offset);
    parser.skip_ws();
    if !parser.keyword_ahead(b"xref") {
        return parse_xref_stream(data, offset);
    }
    parser.consume_keyword(b"xref");
    let mut entries = Vec::new();
    loop {
        parser.skip_ws();
        if parser.keyword_ahead(b"trailer") {
            break;
        }
        if parser.is_eof() {
            return Err(PdfError::Xref(
                "cross-reference table ends before 'trailer'".to_string(),
            ));
        }
        let start = parser
            .parse_uint()
            .map_err(|_| PdfError::Xref("invalid cross-reference subsection header".to_string()))?;
        let count = parser
            .parse_uint()
            .map_err(|_| PdfError::Xref("invalid cross-reference subsection size".to_string()))?;
        if count > MAX_XREF_ENTRIES {
            return Err(PdfError::Xref(
                "cross-reference subsection is too large".to_string(),
            ));
        }
        let start_num = u32::try_from(start).map_err(|_| {
            PdfError::Xref("cross-reference object number is too large".to_string())
        })?;
        for index in 0..count {
            let entry_offset = parser
                .parse_uint()
                .map_err(|_| PdfError::Xref("invalid cross-reference entry offset".to_string()))?;
            let generation = parser
                .parse_uint()
                .map_err(|_| PdfError::Xref("invalid cross-reference generation".to_string()))?;
            let kind = parser
                .parse_keyword()
                .map_err(|_| PdfError::Xref("invalid cross-reference entry type".to_string()))?;
            let index_u32 = u32::try_from(index).map_err(|_| {
                PdfError::Xref("cross-reference object number overflow".to_string())
            })?;
            let num = start_num.checked_add(index_u32).ok_or_else(|| {
                PdfError::Xref("cross-reference object number overflow".to_string())
            })?;
            let entry = match kind.as_str() {
                "n" => XrefEntry::InUse {
                    offset: usize::try_from(entry_offset).map_err(|_| {
                        PdfError::Xref("cross-reference entry offset is too large".to_string())
                    })?,
                    generation: u16::try_from(generation).map_err(|_| {
                        PdfError::Xref("cross-reference generation is too large".to_string())
                    })?,
                },
                "f" => XrefEntry::Free,
                other => {
                    return Err(PdfError::Xref(format!(
                        "invalid cross-reference entry type '{other}'"
                    )));
                }
            };
            entries.push((num, entry));
        }
    }
    parser.consume_keyword(b"trailer");
    let trailer = parser
        .parse_dict()
        .map_err(|_| PdfError::Xref("missing or invalid trailer dictionary".to_string()))?;
    // Hybrid-reference files: merge the supplementary cross-reference stream.
    if let Some(offset) = trailer.get("XRefStm").and_then(|value| value.as_i64()) {
        let offset = usize::try_from(offset)
            .map_err(|_| PdfError::Xref("invalid /XRefStm offset".to_string()))?;
        let (extra_entries, _) = parse_xref_stream(data, offset)?;
        entries.extend(extra_entries);
    }
    Ok((entries, trailer))
}

fn parse_cid_widths(items: &[Object], widths: &mut BTreeMap<u32, f64>) -> Result<()> {
    let mut index = 0usize;
    while index + 1 < items.len() {
        let first = items[index]
            .as_i64()
            .ok_or_else(|| PdfError::Parse("font /W array has a non-integer CID".to_string()))?;
        if first < 0 {
            return Err(PdfError::Parse(
                "font /W array has a negative CID".to_string(),
            ));
        }
        match &items[index + 1] {
            Object::Array(width_list) => {
                for (offset, width) in width_list.iter().enumerate() {
                    let value = width.as_f64().ok_or_else(|| {
                        PdfError::Parse("font /W array contains a non-number width".to_string())
                    })?;
                    let offset = i64::try_from(offset).unwrap_or(i64::MAX);
                    if let Some(cid) = first
                        .checked_add(offset)
                        .and_then(|cid| u32::try_from(cid).ok())
                    {
                        widths.insert(cid, value);
                    }
                }
                index += 2;
            }
            second => {
                let last = second
                    .as_i64()
                    .ok_or_else(|| PdfError::Parse("font /W array is malformed".to_string()))?;
                let width = items
                    .get(index + 2)
                    .and_then(|object| object.as_f64())
                    .ok_or_else(|| {
                        PdfError::Parse(
                            "font /W array is truncated or has a non-number width".to_string(),
                        )
                    })?;
                if last >= first && last - first < MAX_WIDTH_RANGE_SPAN {
                    for cid in first..=last {
                        if let Ok(cid) = u32::try_from(cid) {
                            widths.insert(cid, width);
                        }
                    }
                }
                index += 3;
            }
        }
    }
    Ok(())
}

impl Document {
    /// Opens a PDF file from disk.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Document> {
        let data = fs::read(path)?;
        Document::from_bytes(&data)
    }

    /// Parses a PDF held in memory. The bytes are copied into the document.
    pub fn from_bytes(input: &[u8]) -> Result<Document> {
        let data = input.to_vec();
        let version = parse_header(&data)?;
        let start = find_startxref(&data)?;
        let mut xref: BTreeMap<u32, XrefEntry> = BTreeMap::new();
        let mut trailer: Dict = Dict::new();
        let mut visited_offsets: HashSet<usize> = HashSet::new();
        let mut offset = start;
        let mut sections = 0usize;
        loop {
            if !visited_offsets.insert(offset) {
                return Err(PdfError::Xref(
                    "cycle in /Prev chain of cross-reference sections".to_string(),
                ));
            }
            sections += 1;
            if sections > MAX_XREF_SECTIONS {
                return Err(PdfError::Xref(
                    "too many cross-reference sections".to_string(),
                ));
            }
            let (entries, section_trailer) = parse_xref_section(&data, offset)?;
            for (num, entry) in entries {
                xref.entry(num).or_insert(entry);
            }
            for (key, value) in &section_trailer {
                if key != "Prev" && !trailer.contains_key(key) {
                    trailer.insert(key.clone(), value.clone());
                }
            }
            match section_trailer.get("Prev").and_then(|value| value.as_i64()) {
                Some(prev) => {
                    let prev = usize::try_from(prev)
                        .map_err(|_| PdfError::Xref("invalid /Prev offset".to_string()))?;
                    if prev >= data.len() {
                        return Err(PdfError::Xref(format!(
                            "/Prev offset {prev} is beyond the end of the file"
                        )));
                    }
                    offset = prev;
                }
                None => break,
            }
        }
        if trailer.contains_key("Encrypt") {
            return Err(PdfError::Unsupported(
                "encrypted PDF documents are not supported".to_string(),
            ));
        }
        let root_obj = trailer
            .get("Root")
            .cloned()
            .ok_or_else(|| PdfError::Xref("trailer dictionary has no /Root entry".to_string()))?;

        let mut doc = Document {
            data,
            version,
            xref,
            pages: Vec::new(),
            fonts: RefCell::new(HashMap::new()),
        };
        let root = doc.resolve(&root_obj)?;
        let root_dict = root
            .as_dict()
            .ok_or_else(|| PdfError::Parse("document catalog is not a dictionary".to_string()))?;
        let pages_obj = root_dict
            .get("Pages")
            .cloned()
            .ok_or_else(|| PdfError::Parse("document catalog has no /Pages entry".to_string()))?;
        let mut pages = Vec::new();
        let mut visited = HashSet::new();
        doc.walk_page_tree(
            &pages_obj,
            &Inherited::default(),
            0,
            &mut visited,
            &mut pages,
        )?;
        doc.pages = pages;
        Ok(doc)
    }

    /// PDF version from the file header (for example `1.7`).
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Number of pages in the document.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Returns the page at zero-based `index`.
    pub fn page(&self, index: usize) -> Result<Page<'_>> {
        match self.pages.get(index) {
            Some(info) => Ok(Page { doc: self, info }),
            None => Err(PdfError::PageIndex {
                index,
                count: self.pages.len(),
            }),
        }
    }

    /// Decodes an image XObject by object number to RGB samples.
    ///
    /// The print PDF stores its pictures as JPEG (`/DCTDecode`); Flate streams
    /// with a PNG signature or raw RGB samples are decoded as well.
    pub fn image_rgb(&self, xref: u32) -> Result<crate::image::RgbImage> {
        let entry = self.xref.get(&xref).copied().ok_or_else(|| {
            PdfError::Xref(format!(
                "image object {xref} is not in the cross-reference table"
            ))
        })?;
        let generation = match entry {
            XrefEntry::InUse { generation, .. } => generation,
            XrefEntry::Compressed { .. } => 0,
            XrefEntry::Free => return Err(PdfError::Xref(format!("image object {xref} is free"))),
        };
        let object = self.get_object(ObjId {
            num: xref,
            generation,
        })?;
        let stream = object
            .as_stream()
            .ok_or_else(|| PdfError::Parse(format!("image object {xref} is not a stream")))?;
        let filter = match stream.dict.get("Filter") {
            Some(Object::Name(name)) => name.as_str(),
            Some(Object::Array(items)) => items
                .iter()
                .rev()
                .find_map(|item| item.as_name())
                .unwrap_or(""),
            _ => "",
        };
        if filter == "DCTDecode" || filter == "DCT" {
            return crate::image::decode_jpeg(&stream.data);
        }
        let decoded = decode_stream(&stream.dict, &stream.data)?;
        if decoded.starts_with(b"\x89PNG\r\n\x1a\n") {
            return crate::image::decode_png(&decoded);
        }
        let width = stream
            .dict
            .get("Width")
            .and_then(|value| value.as_i64())
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let height = stream
            .dict
            .get("Height")
            .and_then(|value| value.as_i64())
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        crate::image::RgbImage::new(width, height, decoded)
    }

    fn walk_page_tree(
        &self,
        node: &Object,
        inherited: &Inherited,
        depth: usize,
        visited: &mut HashSet<ObjId>,
        pages: &mut Vec<PageInfo>,
    ) -> Result<()> {
        if depth > MAX_PAGE_TREE_DEPTH {
            return Err(PdfError::Parse("page tree is too deep".to_string()));
        }
        if let Object::Ref(id) = node {
            if !visited.insert(*id) {
                return Err(PdfError::Xref(format!(
                    "page tree references object {} more than once or contains a cycle",
                    id.num
                )));
            }
        }
        let resolved = self.resolve(node)?;
        let Some(dict) = resolved.as_dict() else {
            return Err(PdfError::Parse(
                "page tree node is not a dictionary".to_string(),
            ));
        };
        let mut child = inherited.clone();
        if let Some(media) = dict.get("MediaBox") {
            child.media_box = Some(self.rect_from_object(media)?);
        }
        if let Some(crop) = dict.get("CropBox") {
            child.crop_box = Some(self.rect_from_object(crop)?);
        }
        if let Some(resources) = dict.get("Resources") {
            child.resources = Some(resources.clone());
        }
        let node_type = dict.get("Type").and_then(|value| value.as_name());
        if let Some(kids_obj) = dict.get("Kids") {
            let kids_resolved = self.resolve(kids_obj)?;
            let kids = kids_resolved
                .as_array()
                .ok_or_else(|| PdfError::Parse("page tree /Kids is not an array".to_string()))?;
            for kid in kids {
                self.walk_page_tree(kid, &child, depth + 1, visited, pages)?;
            }
            return Ok(());
        }
        if let Some(node_type) = node_type {
            if node_type != "Page" {
                return Err(PdfError::Parse(format!(
                    "unexpected page tree node type '{node_type}'"
                )));
            }
        }
        pages.push(PageInfo {
            media_box: child.media_box.unwrap_or(DEFAULT_MEDIA_BOX),
            crop_box: child.crop_box,
            resources: child.resources,
            contents: dict.get("Contents").cloned(),
        });
        Ok(())
    }

    fn rect_from_object(&self, object: &Object) -> Result<Rect> {
        let resolved = self.resolve(object)?;
        let array = resolved
            .as_array()
            .ok_or_else(|| PdfError::Parse("page box is not an array".to_string()))?;
        if array.len() < 4 {
            return Err(PdfError::Parse(
                "page box array has fewer than four entries".to_string(),
            ));
        }
        let mut values = [0.0f64; 4];
        for (slot, item) in values.iter_mut().zip(array.iter()) {
            *slot = item
                .as_f64()
                .ok_or_else(|| PdfError::Parse("page box contains a non-number".to_string()))?;
        }
        Ok(Rect::new(values[0], values[1], values[2], values[3]))
    }

    pub(crate) fn get_object(&self, id: ObjId) -> Result<Object> {
        self.get_object_depth(id, 0)
    }

    fn get_object_depth(&self, id: ObjId, depth: usize) -> Result<Object> {
        if depth > MAX_RESOLVE_DEPTH {
            return Err(PdfError::Xref(
                "object reference nesting is too deep".to_string(),
            ));
        }
        let entry = self.xref.get(&id.num).copied().ok_or_else(|| {
            PdfError::Xref(format!(
                "object {} {} is not in the cross-reference table",
                id.num, id.generation
            ))
        })?;
        match entry {
            XrefEntry::Free => Err(PdfError::Xref(format!("object {} is free", id.num))),
            XrefEntry::InUse { offset, generation } => {
                if generation != id.generation {
                    return Err(PdfError::Xref(format!(
                        "generation mismatch for object {}: xref has {generation}, reference has {}",
                        id.num, id.generation
                    )));
                }
                let resolver = |length_id: ObjId| -> Result<usize> {
                    match self.get_object_depth(length_id, depth + 1)? {
                        Object::Int(value) if value >= 0 => usize::try_from(value)
                            .map_err(|_| PdfError::Xref("stream /Length is too large".to_string())),
                        Object::Real(value)
                            if value.is_finite() && value >= 0.0 && value.fract() == 0.0 =>
                        {
                            usize::try_from(value as i64).map_err(|_| {
                                PdfError::Xref("stream /Length is too large".to_string())
                            })
                        }
                        _ => Err(PdfError::Xref(
                            "stream /Length is not a non-negative integer".to_string(),
                        )),
                    }
                };
                let (parsed_id, object) = parse_indirect_at(&self.data, offset, Some(&resolver))?;
                if parsed_id.num != id.num || parsed_id.generation != id.generation {
                    return Err(PdfError::Xref(format!(
                        "cross-reference entry for object {} points to object {} {}",
                        id.num, parsed_id.num, parsed_id.generation
                    )));
                }
                Ok(object)
            }
            XrefEntry::Compressed { stream, index } => {
                self.get_compressed_object(id, stream, index, depth)
            }
        }
    }

    fn get_compressed_object(
        &self,
        id: ObjId,
        stream_num: u32,
        index: u32,
        depth: usize,
    ) -> Result<Object> {
        let stream_obj = self.get_object_depth(
            ObjId {
                num: stream_num,
                generation: 0,
            },
            depth + 1,
        )?;
        let Object::Stream(stream) = stream_obj else {
            return Err(PdfError::Xref(format!(
                "object stream {stream_num} is not a stream"
            )));
        };
        let decoded = decode_stream(&stream.dict, &stream.data)?;
        let count = stream
            .dict
            .get("N")
            .and_then(|value| value.as_i64())
            .ok_or_else(|| PdfError::Xref(format!("object stream {stream_num} has no /N entry")))?;
        let first = stream
            .dict
            .get("First")
            .and_then(|value| value.as_i64())
            .ok_or_else(|| {
                PdfError::Xref(format!("object stream {stream_num} has no /First entry"))
            })?;
        if count < 0 || first < 0 {
            return Err(PdfError::Xref(format!(
                "object stream {stream_num} has negative /N or /First"
            )));
        }
        let count = u64::try_from(count)
            .map_err(|_| PdfError::Xref("invalid object stream /N".to_string()))?;
        if count > MAX_OBJSTM_COUNT {
            return Err(PdfError::Xref("object stream /N is too large".to_string()));
        }
        let first = usize::try_from(first)
            .map_err(|_| PdfError::Xref("object stream /First is too large".to_string()))?;
        if first > decoded.len() {
            return Err(PdfError::Xref(
                "object stream /First is beyond the decoded data".to_string(),
            ));
        }
        let mut header = Parser::new(&decoded, 0);
        let mut target: Option<(u32, usize)> = None;
        for entry in 0..count {
            let num = header
                .parse_uint()
                .map_err(|_| PdfError::Xref("invalid object stream header".to_string()))?;
            let relative = header
                .parse_uint()
                .map_err(|_| PdfError::Xref("invalid object stream header".to_string()))?;
            if entry == u64::from(index) {
                let num = u32::try_from(num).map_err(|_| {
                    PdfError::Xref("object stream object number is too large".to_string())
                })?;
                let relative = usize::try_from(relative)
                    .map_err(|_| PdfError::Xref("object stream offset is too large".to_string()))?;
                target = Some((num, relative));
            }
        }
        let Some((num, relative)) = target else {
            return Err(PdfError::Xref(format!(
                "object stream index {index} is out of range"
            )));
        };
        if num != id.num {
            return Err(PdfError::Xref(format!(
                "object stream entry {index} holds object {num}, expected {}",
                id.num
            )));
        }
        let position = first
            .checked_add(relative)
            .ok_or_else(|| PdfError::Xref("object stream offset overflow".to_string()))?;
        if position > decoded.len() {
            return Err(PdfError::Xref(
                "object stream object offset is beyond the decoded data".to_string(),
            ));
        }
        let mut object_parser = Parser::new(&decoded, position);
        object_parser.parse_object(true)
    }

    pub(crate) fn resolve(&self, object: &Object) -> Result<Object> {
        let mut current = object.clone();
        let mut depth = 0usize;
        loop {
            let Object::Ref(id) = &current else {
                return Ok(current);
            };
            let id = *id;
            if depth >= MAX_RESOLVE_DEPTH {
                return Err(PdfError::Xref(
                    "object reference chain is too long".to_string(),
                ));
            }
            depth += 1;
            current = self.get_object(id)?;
        }
    }

    pub(crate) fn load_font_cached(
        &self,
        cache_key: Option<u32>,
        font_obj: &Object,
    ) -> Result<Rc<Font>> {
        if let Some(num) = cache_key {
            let cached = self.fonts.borrow().get(&num).cloned();
            if let Some(font) = cached {
                return Ok(font);
            }
            let font = Rc::new(self.build_font(font_obj)?);
            self.fonts.borrow_mut().insert(num, font.clone());
            return Ok(font);
        }
        Ok(Rc::new(self.build_font(font_obj)?))
    }

    fn build_font(&self, font_obj: &Object) -> Result<Font> {
        let resolved = self.resolve(font_obj)?;
        let dict = resolved
            .as_dict()
            .ok_or_else(|| PdfError::Parse("font object is not a dictionary".to_string()))?;
        let subtype = dict
            .get("Subtype")
            .and_then(|value| value.as_name())
            .unwrap_or("");
        let tounicode = match dict.get("ToUnicode") {
            Some(value) => {
                let resolved_stream = self.resolve(value)?;
                let stream = resolved_stream.as_stream().ok_or_else(|| {
                    PdfError::Parse("font /ToUnicode is not a stream".to_string())
                })?;
                let decoded = decode_stream(&stream.dict, &stream.data)?;
                let (_, map) = crate::cmap::parse_cmap(&decoded);
                Some(map)
            }
            None => None,
        };
        match subtype {
            "Type0" => {
                let descendant = dict.get("DescendantFonts").ok_or_else(|| {
                    PdfError::Parse("Type0 font has no /DescendantFonts entry".to_string())
                })?;
                let descendant = self.resolve(descendant)?;
                let descendants = descendant.as_array().ok_or_else(|| {
                    PdfError::Parse("Type0 /DescendantFonts is not an array".to_string())
                })?;
                let first = descendants.first().ok_or_else(|| {
                    PdfError::Parse("Type0 /DescendantFonts array is empty".to_string())
                })?;
                let first = self.resolve(first)?;
                let descendant_dict = first.as_dict().ok_or_else(|| {
                    PdfError::Parse("Type0 descendant font is not a dictionary".to_string())
                })?;
                let default_width = descendant_dict
                    .get("DW")
                    .and_then(|value| value.as_f64())
                    .unwrap_or(1000.0);
                let mut widths = BTreeMap::new();
                if let Some(widths_obj) = descendant_dict.get("W") {
                    let widths_resolved = self.resolve(widths_obj)?;
                    if let Some(items) = widths_resolved.as_array() {
                        parse_cid_widths(items, &mut widths)?;
                    }
                }
                Ok(Font::new_type0(tounicode, widths, default_width))
            }
            "Type3" => {
                let font_matrix_a = match dict.get("FontMatrix") {
                    Some(value) => {
                        let resolved = self.resolve(value)?;
                        let array = resolved.as_array().ok_or_else(|| {
                            PdfError::Parse("Type3 /FontMatrix is not an array".to_string())
                        })?;
                        array
                            .first()
                            .and_then(|entry| entry.as_f64())
                            .unwrap_or(1.0)
                    }
                    None => 1.0,
                };
                let first_char = dict
                    .get("FirstChar")
                    .and_then(|value| value.as_i64())
                    .and_then(|value| i32::try_from(value).ok())
                    .unwrap_or(0);
                let widths = self.number_array(dict.get("Widths"))?;
                Ok(Font::new_type3(
                    tounicode,
                    first_char,
                    widths,
                    font_matrix_a,
                ))
            }
            _ => {
                let first_char = dict
                    .get("FirstChar")
                    .and_then(|value| value.as_i64())
                    .and_then(|value| i32::try_from(value).ok())
                    .unwrap_or(0);
                let widths = self.number_array(dict.get("Widths"))?;
                Ok(Font::new_simple(tounicode, first_char, widths))
            }
        }
    }

    fn number_array(&self, value: Option<&Object>) -> Result<Vec<f64>> {
        let Some(value) = value else {
            return Ok(Vec::new());
        };
        let resolved = self.resolve(value)?;
        let Some(array) = resolved.as_array() else {
            return Err(PdfError::Parse("font /Widths is not an array".to_string()));
        };
        let mut out = Vec::with_capacity(array.len());
        for item in array {
            let number = item
                .as_f64()
                .ok_or_else(|| PdfError::Parse("font /Widths contains a non-number".to_string()))?;
            out.push(number);
        }
        Ok(out)
    }
}

impl Page<'_> {
    /// Media box in PDF points.
    pub fn media_box_pt(&self) -> Rect {
        self.info.media_box
    }

    /// Media box in millimetres.
    pub fn media_box_mm(&self) -> Rect {
        self.info.media_box.to_mm()
    }

    /// Crop box in PDF points (falls back to the media box).
    pub fn crop_box_pt(&self) -> Rect {
        self.info.crop_box.unwrap_or(self.info.media_box)
    }

    /// Crop box in millimetres (falls back to the media box).
    pub fn crop_box_mm(&self) -> Rect {
        self.crop_box_pt().to_mm()
    }

    /// Visible page size `(width, height)` in PDF points.
    pub fn size_pt(&self) -> (f64, f64) {
        let rect = self.crop_box_pt();
        (rect.width(), rect.height())
    }

    /// Visible page size `(width, height)` in millimetres.
    pub fn size_mm(&self) -> (f64, f64) {
        let rect = self.crop_box_pt().to_mm();
        (rect.width(), rect.height())
    }

    /// Extracts text lines in content-stream order.
    pub fn lines(&self) -> Result<Vec<Line>> {
        Ok(text::analyze_page(self.doc, self.info)?.lines)
    }

    /// Extracts the page text: lines joined with `\n`, without a trailing newline.
    pub fn text(&self) -> Result<String> {
        let lines = self.lines()?;
        let mut out = String::new();
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            out.push_str(&line.text());
        }
        Ok(out)
    }

    /// Lists image XObjects drawn on the page, including those in form XObjects.
    pub fn images(&self) -> Result<Vec<ImageRef>> {
        Ok(text::analyze_page(self.doc, self.info)?.images)
    }

    /// Renders the page at `scale` pixels per PDF point to 8-bit grayscale.
    pub fn render_gray(&self, scale: f64) -> Result<crate::render::GrayImage> {
        let lines = self.lines()?;
        self.render_gray_with_lines(scale, &lines)
    }

    /// Renders the page using lines that were already extracted from it.
    pub fn render_gray_with_lines(
        &self,
        scale: f64,
        lines: &[Line],
    ) -> Result<crate::render::GrayImage> {
        crate::render::render_page(self.doc, self.info, scale, lines)
    }
}
