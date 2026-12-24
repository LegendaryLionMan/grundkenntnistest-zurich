//! Integration tests against the real catalogue and print PDFs.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use gkt_pdf::{Document, PdfError, extract_source};

const CATALOGUE: &str = "source/grundkenntnistest-fragen.pdf";
const PRINT: &str = "print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf";
const SOURCE_JSON: &str = "tools/.demo/source.json";

fn repo_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join(relative)
}

fn read_pdf(relative: &str) -> Vec<u8> {
    fs::read(repo_path(relative)).expect("read PDF")
}

fn line_texts(doc: &Document, index: usize) -> Vec<String> {
    let page = doc.page(index).expect("page");
    page.lines()
        .expect("lines")
        .into_iter()
        .map(|line| line.text())
        .collect()
}

// ---------------------------------------------------------------------------
// Tiny JSON parser (objects, arrays, strings incl. \uXXXX, numbers, bool, null)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(text: &'a str) -> Self {
        JsonParser {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn parse(&mut self) -> Json {
        let value = self.value();
        self.skip_ws();
        assert_eq!(
            self.pos,
            self.bytes.len(),
            "trailing bytes after JSON value"
        );
        value
    }

    fn skip_ws(&mut self) {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> u8 {
        let byte = self.bytes[self.pos];
        self.pos += 1;
        byte
    }

    fn expect(&mut self, expected: u8) {
        let actual = self.bump();
        assert_eq!(actual, expected, "unexpected JSON byte 0x{actual:02x}");
    }

    fn value(&mut self) -> Json {
        self.skip_ws();
        match self.peek().expect("unexpected end of JSON") {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Json::String(self.string()),
            b't' => {
                self.literal("true");
                Json::Bool(true)
            }
            b'f' => {
                self.literal("false");
                Json::Bool(false)
            }
            b'n' => {
                self.literal("null");
                Json::Null
            }
            b'-' | b'0'..=b'9' => self.number(),
            other => panic!("unexpected JSON byte 0x{other:02x}"),
        }
    }

    fn literal(&mut self, word: &str) {
        assert!(
            self.bytes[self.pos..].starts_with(word.as_bytes()),
            "invalid JSON literal, expected {word}"
        );
        self.pos += word.len();
    }

    fn object(&mut self) -> Json {
        self.expect(b'{');
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Json::Object(map);
        }
        loop {
            self.skip_ws();
            let key = self.string();
            self.skip_ws();
            self.expect(b':');
            let value = self.value();
            map.insert(key, value);
            self.skip_ws();
            match self.bump() {
                b',' => continue,
                b'}' => return Json::Object(map),
                other => panic!("expected ',' or '}}' in JSON object, got 0x{other:02x}"),
            }
        }
    }

    fn array(&mut self) -> Json {
        self.expect(b'[');
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Json::Array(items);
        }
        loop {
            items.push(self.value());
            self.skip_ws();
            match self.bump() {
                b',' => continue,
                b']' => return Json::Array(items),
                other => panic!("expected ',' or ']' in JSON array, got 0x{other:02x}"),
            }
        }
    }

    fn string(&mut self) -> String {
        self.expect(b'"');
        let mut out = String::new();
        loop {
            let byte = self.bump();
            match byte {
                b'"' => return out,
                b'\\' => {
                    let escape = self.bump();
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4();
                            if (0xD800..=0xDBFF).contains(&first) {
                                assert_eq!(self.bump(), b'\\');
                                assert_eq!(self.bump(), b'u');
                                let second = self.hex4();
                                assert!(
                                    (0xDC00..=0xDFFF).contains(&second),
                                    "invalid low surrogate in JSON escape"
                                );
                                let code = 0x1_0000
                                    + ((u32::from(first) - 0xD800) << 10)
                                    + (u32::from(second) - 0xDC00);
                                out.push(char::from_u32(code).expect("valid scalar value"));
                            } else {
                                out.push(
                                    char::from_u32(u32::from(first)).expect("valid scalar value"),
                                );
                            }
                        }
                        other => panic!("invalid JSON escape 0x{other:02x}"),
                    }
                }
                byte if byte < 0x80 => out.push(char::from(byte)),
                byte => {
                    let start = self.pos - 1;
                    let width = if byte >= 0xF0 {
                        4
                    } else if byte >= 0xE0 {
                        3
                    } else {
                        2
                    };
                    let end = start + width;
                    let text = std::str::from_utf8(&self.bytes[start..end])
                        .expect("valid UTF-8 inside JSON string");
                    out.push_str(text);
                    self.pos = end;
                }
            }
        }
    }

    fn hex4(&mut self) -> u16 {
        let mut value = 0u16;
        for _ in 0..4 {
            let byte = self.bump();
            let digit = (byte as char)
                .to_digit(16)
                .expect("hex digit in \\u escape") as u16;
            value = (value << 4) | digit;
        }
        value
    }

    fn number(&mut self) -> Json {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(byte) = self.peek() {
            match byte {
                b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-' => self.pos += 1,
                _ => break,
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).expect("number UTF-8");
        Json::Number(text.parse::<f64>().expect("valid JSON number"))
    }
}

fn json_object(value: &Json) -> &BTreeMap<String, Json> {
    match value {
        Json::Object(map) => map,
        other => panic!("expected JSON object, got {other:?}"),
    }
}

fn json_str(value: &Json) -> &str {
    match value {
        Json::String(text) => text,
        other => panic!("expected JSON string, got {other:?}"),
    }
}

fn json_usize(value: &Json) -> usize {
    match value {
        Json::Number(number) if *number >= 0.0 && number.fract() == 0.0 => *number as usize,
        other => panic!("expected non-negative JSON integer, got {other:?}"),
    }
}

fn json_bool(value: &Json) -> bool {
    match value {
        Json::Bool(flag) => *flag,
        other => panic!("expected JSON boolean, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Real PDF tests
// ---------------------------------------------------------------------------

#[test]
fn page_counts_and_versions_match() {
    let catalogue = Document::open(repo_path(CATALOGUE)).expect("open catalogue");
    assert_eq!(catalogue.version(), "1.7");
    assert_eq!(catalogue.page_count(), 78);
    assert!(matches!(
        catalogue.page(78),
        Err(PdfError::PageIndex {
            index: 78,
            count: 78
        })
    ));

    let print = Document::open(repo_path(PRINT)).expect("open print PDF");
    assert_eq!(print.version(), "1.4");
    assert_eq!(print.page_count(), 702);
    assert!(matches!(
        print.page(702),
        Err(PdfError::PageIndex {
            index: 702,
            count: 702
        })
    ));
}

#[test]
fn print_pdf_pages_are_69_5_by_94_9_mm() {
    let print = Document::open(repo_path(PRINT)).expect("open print PDF");
    for index in 0..print.page_count() {
        let page = print.page(index).expect("page");
        let (width, height) = page.size_mm();
        assert!(
            (width - 69.5).abs() <= 0.05,
            "page {} width {width} mm",
            index + 1
        );
        assert!(
            (height - 94.9).abs() <= 0.05,
            "page {} height {height} mm",
            index + 1
        );
        let media = page.media_box_pt();
        assert_eq!((media.x0, media.y0), (0.0, 0.0));
        assert!(
            (media.x1 - 197.04).abs() < 1e-9,
            "page {} media x1",
            index + 1
        );
        assert!(
            (media.y1 - 269.04).abs() < 1e-9,
            "page {} media y1",
            index + 1
        );
        assert_eq!(page.crop_box_pt(), media);
        assert_eq!(page.media_box_mm(), media.to_mm());
    }
}

#[test]
fn catalogue_first_page_contains_expected_german_text() {
    let catalogue = Document::open(repo_path(CATALOGUE)).expect("open catalogue");
    let page = catalogue.page(0).expect("page 1");
    let lines = page.lines().expect("lines");
    let texts: Vec<String> = lines.iter().map(|line| line.text()).collect();
    let joined = texts.join("\n");
    for expected in [
        "Kanton Zürich",
        "Direktion der Justiz und des Innern",
        "Gemeindeamt",
        "Abteilung Einbürgerungen",
        "Kantonaler Grundkenntnistest im",
        "Einbürgerungsverfahren",
        "Inhaltsverzeichnis",
        "Demokratie und Föderalismus",
        "Sozialstaat und Zivilgesellschaft",
        "Geschichte",
        "Geografie",
        "Kultur und Alltagskultur",
    ] {
        assert!(
            joined.contains(expected),
            "missing {expected:?} in catalogue page 1: {joined}"
        );
    }
    assert_eq!(page.text().expect("text"), joined);
    let line = lines
        .iter()
        .find(|line| line.text().contains("Kanton Zürich"))
        .expect("Kanton Zürich line");
    assert!(!line.runs.is_empty());
    assert!(line.font_size > 0.0);
    let run = &line.runs[0];
    assert!(run.font_size > 0.0);
    assert!(!run.font.is_empty());
}

#[test]
fn print_pages_extract_expected_text() {
    let print = Document::open(repo_path(PRINT)).expect("open print PDF");

    let page1 = line_texts(&print, 0);
    assert_eq!(page1.first().map(String::as_str), Some("00"));
    for expected in [
        "S P I E L A N L E I T U N G",
        "KURZ ERKLÄRT",
        "Karten mischen",
        "Frage vorlesen",
        "Umdrehen, prüfen",
        "Richtig = 1 Punkt.",
        "Geschichte",
        "Geografie",
        "Kultur & Alltagskultur",
    ] {
        assert!(
            page1.iter().any(|line| line == expected),
            "missing {expected:?} on print page 1"
        );
    }

    let page2 = line_texts(&print, 1);
    assert_eq!(page2.first().map(String::as_str), Some("01 /350"));
    assert!(
        page2
            .iter()
            .any(|line| line == "Die Schweiz ist neutral. Was heisst das?")
    );

    let page56 = line_texts(&print, 55);
    assert_eq!(page56.first().map(String::as_str), Some("55 /350"));
    assert_eq!(page56.last().map(String::as_str), Some("FRAGE"));
    assert!(page56.iter().any(|line| line == "Welche ist die Schweizer"));
    assert!(page56.iter().any(|line| line == "Nationalfahne?"));
    for marker in ["a", "b", "c", "d"] {
        assert!(page56.iter().any(|line| line == marker));
    }

    let page406 = line_texts(&print, 405);
    assert_eq!(page406.last().map(String::as_str), Some("ANTWORT"));
    for expected in [
        "R I C H T I G E  A N T W O R T",
        "H I N T E R G R U N D",
        "Die Schweizer Nationalflagge ist das weisse Kreuz auf rotem Grund.",
    ] {
        assert!(
            page406.iter().any(|line| line == expected),
            "missing {expected:?} on print page 406"
        );
    }

    let page702 = line_texts(&print, 701);
    assert_eq!(page702.first().map(String::as_str), Some("✚"));
    for expected in [
        "Grundkenntnistest",
        "Zürich",
        "KANTON ZÜRICH",
        "EINBÜRGERUNGSVERFAHREN · 350 FRAGEN",
    ] {
        assert!(
            page702.iter().any(|line| line == expected),
            "missing {expected:?} on print page 702"
        );
    }
}

#[test]
fn image_xobjects_report_dimensions_and_boxes() {
    let print = Document::open(repo_path(PRINT)).expect("open print PDF");

    let images1 = print.page(0).expect("page 1").images().expect("images");
    assert_eq!(images1.len(), 1);
    assert_eq!(images1[0].xref, 25408);
    assert_eq!(images1[0].width, Some(888));
    assert_eq!(images1[0].height, Some(296));
    assert!(images1[0].bbox.width() > 0.0);
    assert!(images1[0].bbox.height() > 0.0);

    let images56 = print.page(55).expect("page 56").images().expect("images");
    let dims56: Vec<(u32, Option<u32>, Option<u32>)> = images56
        .iter()
        .map(|image| (image.xref, image.width, image.height))
        .collect();
    assert_eq!(
        dims56,
        vec![
            (25520, Some(592), Some(190)),
            (25521, Some(133), Some(110)),
            (25522, Some(110), Some(110)),
            (25523, Some(111), Some(111)),
            (25524, Some(97), Some(110)),
        ]
    );

    let images406 = print.page(405).expect("page 406").images().expect("images");
    let dims406: Vec<(u32, Option<u32>, Option<u32>)> = images406
        .iter()
        .map(|image| (image.xref, image.width, image.height))
        .collect();
    assert_eq!(
        dims406,
        vec![(25520, Some(592), Some(190)), (25523, Some(111), Some(111)),]
    );

    let images702 = print.page(701).expect("page 702").images().expect("images");
    assert_eq!(images702.len(), 1);
    assert_eq!(images702[0].xref, 25408);
    assert_eq!(images702[0].width, Some(888));
    assert_eq!(images702[0].height, Some(296));
}

#[test]
fn extract_source_matches_reference_json_field_by_field() {
    // The reference JSON is generated and never committed (AGENTS.md). The CI
    // writes it in the step before `cargo test`, so a missing file is an error
    // there; locally the comparison is skipped with a note.
    let source_json = repo_path(SOURCE_JSON);
    if !source_json.is_file() {
        assert!(
            std::env::var_os("CI").is_none(),
            "{SOURCE_JSON} is missing; run extract_source.py before cargo test"
        );
        eprintln!("skipped: {SOURCE_JSON} is missing (run extract_source.py to compare)");
        return;
    }
    let catalogue = Document::open(repo_path(CATALOGUE)).expect("open catalogue");
    let records = extract_source(&catalogue).expect("extract source");
    let json_text = fs::read_to_string(&source_json).expect("read source.json");
    let parsed = JsonParser::new(&json_text).parse();
    let root = json_object(&parsed);
    let truth = match root.get("records").expect("records key") {
        Json::Array(items) => items,
        other => panic!("records is not an array: {other:?}"),
    };
    assert_eq!(truth.len(), 350);
    assert_eq!(records.len(), truth.len());

    for (index, (record, expected)) in records.iter().zip(truth.iter()).enumerate() {
        let number = index + 1;
        let map = json_object(expected);
        assert_eq!(
            record.n,
            json_usize(map.get("n").expect("n")),
            "record {number}: n"
        );
        assert_eq!(
            record.section,
            json_str(map.get("section").expect("section")),
            "record {number}: section"
        );
        assert_eq!(
            record.level,
            json_str(map.get("level").expect("level")),
            "record {number}: level"
        );
        assert_eq!(
            record.q,
            json_str(map.get("q").expect("q")),
            "record {number}: q"
        );
        let expected_opts = match map.get("opts").expect("opts") {
            Json::Array(items) => items,
            other => panic!("record {number}: opts is not an array: {other:?}"),
        };
        assert_eq!(expected_opts.len(), 4, "record {number}: opts length");
        for (opt_index, expected_opt) in expected_opts.iter().enumerate() {
            assert_eq!(
                record.opts[opt_index],
                json_str(expected_opt),
                "record {number}: opts[{opt_index}]"
            );
        }
        let expected_correct = match map.get("correct").expect("correct") {
            Json::Null => None,
            other => Some(json_usize(other)),
        };
        assert_eq!(record.correct, expected_correct, "record {number}: correct");
        assert_eq!(
            record.img,
            json_bool(map.get("img").expect("img")),
            "record {number}: img"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative tests: malformed input must return errors, never panic
// ---------------------------------------------------------------------------

fn find_last(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

fn startxref_offset_end(pdf: &[u8]) -> (usize, usize) {
    let keyword = find_last(pdf, b"startxref").expect("startxref keyword");
    let mut pos = keyword + b"startxref".len();
    while pdf[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let mut end = pos;
    while end < pdf.len() && pdf[end].is_ascii_digit() {
        end += 1;
    }
    (pos, end)
}

fn mutate_startxref_digit(pdf: &[u8]) -> Vec<u8> {
    let mut out = pdf.to_vec();
    let (start, _) = startxref_offset_end(pdf);
    out[start] = if out[start] == b'9' {
        b'0'
    } else {
        out[start] + 1
    };
    out
}

fn mutate_xref_entry_type(pdf: &[u8]) -> Vec<u8> {
    let mut out = pdf.to_vec();
    let (start, end) = startxref_offset_end(pdf);
    let offset: usize = std::str::from_utf8(&pdf[start..end])
        .expect("startxref digits are ASCII")
        .parse()
        .expect("startxref offset is a number");
    let window_end = (offset + 1024).min(out.len());
    let relative = out[offset..window_end]
        .iter()
        .position(|&byte| byte == b'n')
        .expect("an in-use xref entry");
    out[offset + relative] = b'X';
    out
}

#[test]
fn malformed_inputs_return_errors_without_panicking() {
    let catalogue = read_pdf(CATALOGUE);
    let print = read_pdf(PRINT);

    assert!(Document::from_bytes(&[]).is_err());
    assert!(Document::from_bytes(b"not a pdf at all").is_err());

    // Wrong header.
    let mut wrong_header = catalogue.clone();
    wrong_header[..5].copy_from_slice(b"%XYZ-");
    assert!(matches!(
        Document::from_bytes(&wrong_header),
        Err(PdfError::NotPdf(_))
    ));
    let mut wrong_print_header = print.clone();
    wrong_print_header[..5].copy_from_slice(b"%XYZ-");
    assert!(matches!(
        Document::from_bytes(&wrong_print_header),
        Err(PdfError::NotPdf(_))
    ));

    // Truncated documents.
    for (label, bytes) in [("catalogue", &catalogue), ("print", &print)] {
        for cut in [
            8usize,
            32,
            1024,
            bytes.len() / 3,
            bytes.len() / 2,
            bytes.len() - 64,
        ] {
            let result = Document::from_bytes(&bytes[..cut]);
            assert!(
                result.is_err(),
                "{label} truncated to {cut} bytes unexpectedly opened"
            );
        }
    }

    // Flipped byte in the `startxref` pointer.
    for (label, bytes) in [("catalogue", &catalogue), ("print", &print)] {
        let mutated = mutate_startxref_digit(bytes);
        assert_eq!(mutated.len(), bytes.len());
        assert!(
            Document::from_bytes(&mutated).is_err(),
            "{label}: flipped startxref digit unexpectedly opened"
        );
    }

    // Flipped byte in a classic xref entry type ('n' -> 'X').
    for (label, bytes) in [("catalogue", &catalogue), ("print", &print)] {
        let mutated = mutate_xref_entry_type(bytes);
        let result = Document::from_bytes(&mutated);
        assert!(
            matches!(result, Err(PdfError::Xref(_))),
            "{label}: flipped xref entry type did not return an Xref error"
        );
    }
}

// ---------------------------------------------------------------------------
// Synthetic PDF exercising cross-reference streams and object streams
// ---------------------------------------------------------------------------

fn encode_xref_entry(entry_type: u8, field1: u32, field2: u8) -> [u8; 6] {
    [
        entry_type,
        (field1 >> 24) as u8,
        (field1 >> 16) as u8,
        (field1 >> 8) as u8,
        field1 as u8,
        field2,
    ]
}

fn build_xref_stream_pdf() -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n");

    // Object 4: page content stream (uncompressed).
    let content = b"BT /F1 12 Tf 10 50 Td (Hello PDF) Tj ET";
    let obj4_offset = out.len();
    out.extend_from_slice(format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()).as_bytes());
    out.extend_from_slice(content);
    out.extend_from_slice(b"\nendstream\nendobj\n");

    // Objects stored inside object stream 6.
    let object1 = "<< /Type /Catalog /Pages 2 0 R >>";
    let object2 = "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 100] >>";
    let object3 =
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>";
    let widths = vec!["500"; 95].join(" ");
    let object5 = format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 32 /LastChar 126 /Widths [{widths}] >>"
    );
    let stored: [(u32, String); 4] = [
        (1, object1.to_string()),
        (2, object2.to_string()),
        (3, object3.to_string()),
        (5, object5),
    ];
    let mut header = String::new();
    let mut body = String::new();
    let mut rel_offset = 0usize;
    for (num, text) in &stored {
        header.push_str(&format!("{num} {rel_offset} "));
        body.push_str(text);
        body.push(' ');
        rel_offset = body.len();
    }
    let header = format!("{} ", header.trim_end());
    let first = header.len();
    let mut stream_data = header.into_bytes();
    stream_data.extend_from_slice(body.as_bytes());
    let obj6_offset = out.len();
    out.extend_from_slice(
        format!(
            "6 0 obj\n<< /Type /ObjStm /N 4 /First {first} /Length {} >>\nstream\n",
            stream_data.len()
        )
        .as_bytes(),
    );
    out.extend_from_slice(&stream_data);
    out.extend_from_slice(b"\nendstream\nendobj\n");

    // Object 7: cross-reference stream (/W [1 4 1], /Index [0 8]).
    let obj7_offset = out.len();
    let entries = [
        encode_xref_entry(0, 0, 255),
        encode_xref_entry(2, 6, 0),
        encode_xref_entry(2, 6, 1),
        encode_xref_entry(2, 6, 2),
        encode_xref_entry(1, u32::try_from(obj4_offset).expect("offset fits"), 0),
        encode_xref_entry(2, 6, 3),
        encode_xref_entry(1, u32::try_from(obj6_offset).expect("offset fits"), 0),
        encode_xref_entry(1, u32::try_from(obj7_offset).expect("offset fits"), 0),
    ];
    let mut xref_data = Vec::new();
    for entry in entries {
        xref_data.extend_from_slice(&entry);
    }
    out.extend_from_slice(
        format!(
            "7 0 obj\n<< /Type /XRef /Size 8 /W [1 4 1] /Index [0 8] /Root 1 0 R /Length {} >>\nstream\n",
            xref_data.len()
        )
        .as_bytes(),
    );
    out.extend_from_slice(&xref_data);
    out.extend_from_slice(
        format!("\nendstream\nendobj\nstartxref\n{obj7_offset}\n%%EOF\n").as_bytes(),
    );
    out
}

#[test]
fn reads_synthetic_xref_stream_and_object_stream_pdf() {
    let pdf = build_xref_stream_pdf();
    let doc = Document::from_bytes(&pdf).expect("open synthetic PDF");
    assert_eq!(doc.version(), "1.5");
    assert_eq!(doc.page_count(), 1);
    let page = doc.page(0).expect("page");
    let (width, height) = page.size_pt();
    assert!((width - 200.0).abs() < 1e-9);
    assert!((height - 100.0).abs() < 1e-9);
    let (width_mm, height_mm) = page.size_mm();
    assert!((width_mm - 200.0 * 25.4 / 72.0).abs() < 1e-6);
    assert!((height_mm - 100.0 * 25.4 / 72.0).abs() < 1e-6);
    assert_eq!(page.text().expect("text"), "Hello PDF");
    assert!(page.images().expect("images").is_empty());
}

// ---------------------------------------------------------------------------
// Timing for the full print document
// ---------------------------------------------------------------------------

#[test]
fn timing_open_and_extract_all_print_pages() {
    let start = Instant::now();
    let print = Document::open(repo_path(PRINT)).expect("open print PDF");
    let open_print = start.elapsed();

    let start = Instant::now();
    let mut total_lines = 0usize;
    let mut total_chars = 0usize;
    for index in 0..print.page_count() {
        let text = print.page(index).expect("page").text().expect("text");
        total_lines += text.lines().count();
        total_chars += text.chars().count();
    }
    let extract_print = start.elapsed();
    assert_eq!(print.page_count(), 702);
    assert!(total_lines > 0);
    assert!(total_chars > 0);

    let start = Instant::now();
    let catalogue = Document::open(repo_path(CATALOGUE)).expect("open catalogue");
    let open_catalogue = start.elapsed();
    let start = Instant::now();
    let records = extract_source(&catalogue).expect("extract source");
    let extract_catalogue = start.elapsed();
    assert_eq!(records.len(), 350);

    println!(
        "timing: open print PDF (702 pages) {:.1} ms; extract text of all 702 pages {:.1} ms ({} lines, {} chars); open catalogue (78 pages) {:.1} ms; extract 350 records {:.1} ms",
        open_print.as_secs_f64() * 1000.0,
        extract_print.as_secs_f64() * 1000.0,
        total_lines,
        total_chars,
        open_catalogue.as_secs_f64() * 1000.0,
        extract_catalogue.as_secs_f64() * 1000.0,
    );
}
