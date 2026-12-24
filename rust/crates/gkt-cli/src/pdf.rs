//! `gkt pdf` — the port of `tools/pdfchk.py`.
//!
//! Checks the reduced print PDF against the card data: page format, grouped
//! order, card number, footer, front and back content, option images of the
//! picture questions and a rendered contrast spot check. The report lines,
//! wording, exit code and empty stderr match the Python tool.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use gkt_pdf::{Document, GrayImage, RgbImage, decode_png};

/// Default print PDF, relative to the working directory.
pub const DEFAULT_PDF: &str = "print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf";
/// Default report folder when `TEMP` is not set.
pub const DEFAULT_REPORT_DIR: &str = "tools/.demo";

const EXPECT_W: f64 = 69.5;
const EXPECT_H: f64 = 94.9;
const TOL: f64 = 0.05;
const THUMB: usize = 96;
const BLOCKS: usize = 8;
/// Worst block difference (0..255) accepted for the expected image.
const IMAGE_TOL: f64 = 15.0;
/// Luminance range a text line needs to be visible.
const INK_TOL: u8 = 40;

/// Options of `gkt pdf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfOptions {
    /// Repository root that holds `src/data`, `src/explain.js` and the source
    /// images.
    pub root: std::path::PathBuf,
    /// The PDF to check, exactly as given on the command line.
    pub pdf: String,
    /// Where the report is written, exactly as given on the command line.
    pub report: String,
    /// Compare the option images of the picture questions.
    pub images: bool,
    /// Run the rendered contrast spot check.
    pub render: bool,
}

/// The result of one check run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfReport {
    report_text: String,
    problems: Vec<String>,
    report_path: String,
}

impl PdfReport {
    /// The text printed to stdout, with the platform line endings of Python's
    /// `print()`.
    pub fn stdout_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("written: {}\n", self.report_path));
        if self.problems.is_empty() {
            out.push_str("ok\n");
        } else {
            out.push_str(&format!(
                "PROBLEMS: {} (see {})\n",
                self.problems.len(),
                self.report_path
            ));
            for problem in self.problems.iter().take(25) {
                out.push_str(&format!(" - {problem}\n"));
            }
        }
        platform_newlines(&out)
    }

    /// The report text as written to the report file (before the platform
    /// line-ending translation).
    pub fn report_text(&self) -> &str {
        &self.report_text
    }

    /// The problems in report order.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// The exit code: 1 with problems, 0 without.
    pub fn exit_code(&self) -> i32 {
        if self.problems.is_empty() { 0 } else { 1 }
    }
}

fn platform_newlines(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

/// One card row of `src/data/*.js`.
struct Card {
    section: String,
    level: String,
    q: String,
    opts: [String; 4],
    key: i64,
    img: bool,
}

#[derive(Clone, Copy)]
enum Kind {
    Rules,
    Front,
    Back,
    RulesBack,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Rules => "rules",
            Kind::Front => "front",
            Kind::Back => "back",
            Kind::RulesBack => "rulesback",
        }
    }
}

/// Runs the print PDF check and writes the report file.
pub fn check(options: &PdfOptions) -> Result<PdfReport, String> {
    let deck = load_deck(&options.root)?;
    let (texts, mapping) = load_explain(&options.root)?;
    let total = deck.len();

    let mut report = String::new();
    let mut problems: Vec<String> = Vec::new();
    report.push_str(&format!("file: {}\n", options.pdf));
    report.push_str(&format!("cards in src/data: {total}\n"));
    if total != 350 {
        problems.push(format!("src/data has {total} cards instead of 350"));
    }
    if texts.is_empty() || mapping.is_empty() {
        problems.push("src/explain.js: background texts or mapping not readable".to_string());
    }

    let doc = Document::open(&options.pdf)
        .map_err(|error| format!("cannot open {}: {error}", options.pdf))?;
    let pages = doc.page_count();
    let expected_pages = 2 * total + 2;
    report.push_str(&format!("pages: {pages} (expected {expected_pages})\n"));
    if pages != expected_pages {
        problems.push(format!("Page count {pages} instead of {expected_pages}"));
    }

    // Expected order: instruction card, fronts, backs, back of the instruction card.
    let mut plan: Vec<(Kind, usize)> = Vec::with_capacity(expected_pages);
    plan.push((Kind::Rules, 0));
    for number in 1..=total {
        plan.push((Kind::Front, number));
    }
    for number in 1..=total {
        plan.push((Kind::Back, number));
    }
    plan.push((Kind::RulesBack, 0));

    let mut sizes: BTreeSet<(i64, i64)> = BTreeSet::new();
    let mut sources: BTreeMap<usize, Vec<(char, Vec<u8>)>> = BTreeMap::new();
    if options.images {
        for (number, card) in deck.iter().enumerate().map(|(i, c)| (i + 1, c)) {
            if !card.img {
                continue;
            }
            let mut entry: Vec<(char, Vec<u8>)> = Vec::new();
            for letter in ['a', 'b', 'c', 'd'] {
                let path = options
                    .root
                    .join("src")
                    .join("assets")
                    .join("source")
                    .join(format!("q{number:03}_{letter}.png"));
                if !path.exists() {
                    problems.push(format!(
                        "Card {number}: source image missing: {}",
                        path.display()
                    ));
                    continue;
                }
                let bytes = fs::read(&path)
                    .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
                let image = decode_png(&bytes)
                    .map_err(|error| format!("cannot decode {}: {error}", path.display()))?;
                entry.push((letter, thumbnail(&image)));
            }
            sources.insert(number, entry);
        }
    }

    let mut low_ink: Vec<(usize, u8)> = Vec::new();
    let checked = pages.min(plan.len());
    for (index, &(kind, number)) in plan.iter().take(checked).enumerate() {
        let page = doc
            .page(index)
            .map_err(|error| format!("cannot read page {}: {error}", index + 1))?;
        let label = format!("page {} ({} {})", index + 1, kind.name(), number);
        let rect = page.crop_box_pt();
        let w = rect.width() * 25.4 / 72.0;
        let h = rect.height() * 25.4 / 72.0;
        sizes.insert((round_to_cents(w), round_to_cents(h)));
        if (w - EXPECT_W).abs() > TOL || (h - EXPECT_H).abs() > TOL {
            problems.push(format!(
                "{label}: format {w:.2} x {h:.2} mm instead of {EXPECT_W:.1} x {EXPECT_H:.1} mm"
            ));
        }

        let page_lines = page
            .lines()
            .map_err(|error| format!("cannot extract the lines of {label}: {error}"))?;
        let lines = lines_of(&page_lines);
        let page_norm = norm(&lines.join(" "));
        let head = head_of(&lines);

        match kind {
            Kind::Rules => {
                if head.is_none() || head.map(|(number, _)| number) != Some(0) {
                    problems.push(format!("{label}: instruction card without the number 00"));
                }
                let wanted = [
                    "Spielanleitung",
                    "Kurz erklärt",
                    "Spielablauf",
                    "Karten mischen",
                    "Frage vorlesen",
                    "Umdrehen, prüfen",
                    "Richtig = 1 Punkt",
                    "Modi",
                    "Bereiche",
                ];
                for item in ordered(&page_norm, &wanted) {
                    problems.push(format!("{label}: instruction text missing: {item}"));
                }
            }
            Kind::RulesBack => {
                let questions = format!("{total} Fragen");
                let wanted = [
                    "Grundkenntnistest",
                    "Zürich",
                    "Kanton Zürich",
                    "Einbürgerungsverfahren",
                    questions.as_str(),
                ];
                for item in ordered(&page_norm, &wanted) {
                    problems.push(format!(
                        "{label}: back of the instruction card misses: {item}"
                    ));
                }
            }
            Kind::Front | Kind::Back => {
                let card = &deck[number - 1];
                if head.is_none() {
                    problems.push(format!("{label}: no card number in the first line"));
                } else if let Some((found_number, denominator)) = head {
                    if found_number != number as i64 {
                        problems.push(format!("{label}: card number {found_number}"));
                    }
                    if denominator != Some(total as i64) {
                        problems.push(format!(
                            "{label}: denominator {} instead of {total}",
                            python_repr_option_int(denominator)
                        ));
                    }
                }
                let marker = lines.last().cloned().unwrap_or_default();
                let tail_start = lines.len().saturating_sub(2);
                if !norm(&lines[tail_start..].join(" ")).contains("grundkenntnistest") {
                    problems.push(format!("{label}: footer GRUNDKENNTNISTEST missing"));
                }
                if matches!(kind, Kind::Front) {
                    if marker != "FRAGE" {
                        problems.push(format!(
                            "{label}: side marker {} instead of FRAGE",
                            python_repr_str(&marker)
                        ));
                    }
                    let items = [card.section.as_str(), card.level.as_str(), card.q.as_str()];
                    for item in ordered(&page_norm, &items) {
                        problems.push(format!(
                            "{label}: missing on the front: {}",
                            truncate60(&item)
                        ));
                    }
                    let letters: Vec<&str> = lines
                        .iter()
                        .filter(|line| matches!(line.as_str(), "a" | "b" | "c" | "d"))
                        .map(String::as_str)
                        .collect();
                    if letters != ["a", "b", "c", "d"] {
                        problems.push(format!(
                            "{label}: option letters {}",
                            python_repr_list(&letters)
                        ));
                    }
                    if card.img {
                        if options.images {
                            let empty: Vec<(char, Vec<u8>)> = Vec::new();
                            let card_sources = sources.get(&number).unwrap_or(&empty);
                            check_answer_images(&doc, &page, card_sources, &mut problems, &label)?;
                        }
                    } else {
                        let opts: [&str; 4] = [
                            card.opts[0].as_str(),
                            card.opts[1].as_str(),
                            card.opts[2].as_str(),
                            card.opts[3].as_str(),
                        ];
                        for item in ordered(&page_norm, &opts) {
                            problems
                                .push(format!("{label}: option missing: {}", truncate60(&item)));
                        }
                        if options.images {
                            let images = option_images(&page)?;
                            if !images.is_empty() {
                                problems.push(format!(
                                    "{label}: text card with {} images",
                                    images.len()
                                ));
                            }
                        }
                    }
                } else {
                    if marker != "ANTWORT" {
                        problems.push(format!(
                            "{label}: side marker {} instead of ANTWORT",
                            python_repr_str(&marker)
                        ));
                    }
                    let key = card.key;
                    let letter = if (0..4).contains(&key) {
                        ['a', 'b', 'c', 'd'][key as usize]
                    } else {
                        '?'
                    };
                    let letter_text = letter.to_string();
                    for item in ordered(&page_norm, &[card.section.as_str(), card.level.as_str()]) {
                        problems.push(format!(
                            "{label}: missing on the back: {}",
                            truncate60(&item)
                        ));
                    }
                    if !lines.contains(&letter_text) {
                        problems.push(format!("{label}: correct letter {letter} not found"));
                    }
                    for item in ordered(&page_norm, &["Richtige Antwort"]) {
                        problems.push(format!("{label}: label missing: {item}"));
                    }
                    if card.img {
                        if options.images {
                            let single: Vec<(char, Vec<u8>)> = sources
                                .get(&number)
                                .and_then(|entry| {
                                    entry.iter().find(|(slot, _)| *slot == letter).cloned()
                                })
                                .into_iter()
                                .collect();
                            check_answer_images(&doc, &page, &single, &mut problems, &label)?;
                        }
                    } else {
                        let option = if (0..4).contains(&key) {
                            card.opts[key as usize].as_str()
                        } else {
                            ""
                        };
                        for item in ordered(&page_norm, &[option]) {
                            problems.push(format!(
                                "{label}: correct answer missing: {}",
                                truncate60(&item)
                            ));
                        }
                        if options.images {
                            let images = option_images(&page)?;
                            if !images.is_empty() {
                                problems.push(format!(
                                    "{label}: text card with {} images",
                                    images.len()
                                ));
                            }
                        }
                    }
                    if let Some(Some(index_text)) = mapping.get(&(number as i64)) {
                        let index = *index_text;
                        if index >= 0 && (index as usize) < texts.len() {
                            let items = ["Hintergrund", texts[index as usize].as_str()];
                            for item in ordered(&page_norm, &items) {
                                problems.push(format!(
                                    "{label}: background text missing: {}",
                                    truncate60(&item)
                                ));
                            }
                        }
                    }
                }
            }
        }

        if options.render {
            let pix = page
                .render_gray_with_lines(2.0, &page_lines)
                .map_err(|error| format!("cannot render {label}: {error}"))?;
            let lowest = ink_range(&page_lines, &rect, &pix);
            if lowest < INK_TOL {
                low_ink.push((index + 1, lowest));
            }
        }
    }

    if !low_ink.is_empty() {
        for (number, lowest) in low_ink.iter().take(20) {
            problems.push(format!(
                "page {number}: text without contrast (luminance range {lowest})"
            ));
        }
        report.push_str(&format!("pages with invisible text: {}\n", low_ink.len()));
    }

    let formats: Vec<String> = sizes
        .iter()
        .map(|(w, h)| format!("{:.2} x {:.2} mm", *w as f64 / 100.0, *h as f64 / 100.0))
        .collect();
    report.push_str(&format!("page formats: {}\n", formats.join(", ")));
    report.push_str(&format!("pages checked: {checked}\n"));
    if problems.is_empty() {
        report.push_str("ok\n");
    } else {
        report.push_str("PROBLEMS:\n - ");
        report.push_str(&problems.join("\n - "));
        report.push('\n');
    }

    let report_path = Path::new(&options.report);
    let parent = report_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    fs::write(report_path, platform_newlines(&report).as_bytes())
        .map_err(|error| format!("cannot write {}: {error}", options.report))?;

    Ok(PdfReport {
        report_text: report,
        problems,
        report_path: options.report.clone(),
    })
}

// --------------------------------------------------------------------- data

fn load_deck(root: &Path) -> Result<Vec<Card>, String> {
    let data = root.join("src").join("data");
    let entries =
        fs::read_dir(&data).map_err(|error| format!("cannot read {}: {error}", data.display()))?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", data.display()))?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.ends_with(".js") {
            names.push(name);
        }
    }
    names.sort();

    let mut deck = Vec::new();
    for name in names {
        let path = data.join(&name);
        let source = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        for line in source.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            for literal in string_literals(line) {
                let decoded = decode_literal(&literal);
                let fields: Vec<&str> = decoded.split('|').collect();
                if fields.len() != 8 && fields.len() != 9 {
                    continue;
                }
                if fields[7].is_empty() || !fields[7].bytes().all(|byte| byte.is_ascii_digit()) {
                    continue;
                }
                let Ok(key) = fields[7].parse::<i64>() else {
                    continue;
                };
                deck.push(Card {
                    section: fields[0].to_string(),
                    level: fields[1].to_string(),
                    q: fields[2].to_string(),
                    opts: [
                        fields[3].to_string(),
                        fields[4].to_string(),
                        fields[5].to_string(),
                        fields[6].to_string(),
                    ],
                    key,
                    img: fields.len() > 8 && fields[8] == "img",
                });
            }
        }
    }
    Ok(deck)
}

fn json_string_decode(literal: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = literal.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return None,
            '\\' => {
                let next = chars.next()?;
                match next {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            let digit = chars.next()?;
                            code = code * 16 + digit.to_digit(16)?;
                        }
                        if (0xD800..=0xDBFF).contains(&code) {
                            if chars.next()? != '\\' || chars.next()? != 'u' {
                                return None;
                            }
                            let mut low = 0u32;
                            for _ in 0..4 {
                                let digit = chars.next()?;
                                low = low * 16 + digit.to_digit(16)?;
                            }
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return None;
                            }
                            let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            out.push(char::from_u32(combined)?);
                        } else if (0xDC00..=0xDFFF).contains(&code) {
                            return None;
                        } else {
                            out.push(char::from_u32(code)?);
                        }
                    }
                    _ => return None,
                }
            }
            c if (c as u32) < 0x20 => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// Decodes a JavaScript string literal the way `_text()` does: JSON first,
/// the simple backslash replacements as fallback.
fn decode_literal(literal: &str) -> String {
    if let Some(decoded) = json_string_decode(literal) {
        return decoded;
    }
    literal
        .replace("\\\"", "\"")
        .replace("\\n", "\n")
        .replace("\\t", "\t")
        .replace("\\\\", "\\")
}

/// Finds a `window.<name> = <open> ... \n<terminator>` block and returns the
/// text between the opening character and the terminator.
fn find_block<'a>(src: &'a str, name: &str, open: char, terminator: &str) -> Option<&'a str> {
    let keyword = format!("window.{name}");
    let mut search = 0usize;
    while let Some(found) = src[search..].find(&keyword) {
        let start = search + found;
        let mut pos = start + keyword.len();
        pos = skip_whitespace(src, pos);
        if !src[pos..].starts_with('=') {
            search = start + 1;
            continue;
        }
        pos += 1;
        pos = skip_whitespace(src, pos);
        if !src[pos..].starts_with(open) {
            search = start + 1;
            continue;
        }
        pos += open.len_utf8();
        if let Some(relative) = src[pos..].find(terminator) {
            return Some(&src[pos..pos + relative]);
        }
        search = start + 1;
    }
    None
}

fn is_python_space(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

fn skip_whitespace(src: &str, mut pos: usize) -> usize {
    while let Some(ch) = src[pos..].chars().next() {
        if is_python_space(ch) {
            pos += ch.len_utf8();
        } else {
            break;
        }
    }
    pos
}

/// Returns the bodies of all `"..."` string literals, mirroring Python's
/// `re.findall(r'"((?:[^"\\]|\\.)*)"', text)` (`.` does not cross a newline).
fn string_literals(src: &str) -> Vec<String> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        let start = index + 1;
        let mut cursor = start;
        let mut closed = false;
        while cursor < bytes.len() {
            match bytes[cursor] {
                b'"' => {
                    closed = true;
                    break;
                }
                b'\\' => {
                    if cursor + 1 >= bytes.len() {
                        break;
                    }
                    let Some(next) = src[cursor + 1..].chars().next() else {
                        break;
                    };
                    if next == '\n' {
                        break;
                    }
                    cursor += 1 + next.len_utf8();
                }
                _ => {
                    let Some(ch) = src[cursor..].chars().next() else {
                        break;
                    };
                    cursor += ch.len_utf8();
                }
            }
        }
        if closed {
            out.push(src[start..cursor].to_string());
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
    out
}

type ExplainData = (Vec<String>, BTreeMap<i64, Option<i64>>);

fn load_explain(root: &Path) -> Result<ExplainData, String> {
    let path = root.join("src").join("explain.js");
    let source = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut texts = Vec::new();
    if let Some(block) = find_block(&source, "EXPLAIN", '[', "\n];") {
        for literal in string_literals(block) {
            texts.push(decode_literal(&literal));
        }
    }
    let mut mapping = BTreeMap::new();
    if let Some(block) = find_block(&source, "EXPLAIN_CARD", '{', "\n};") {
        for (card, index) in card_mapping_entries(block) {
            mapping.insert(card, index);
        }
    }
    Ok((texts, mapping))
}

/// Mirrors `re.findall(r"(\d+)\s*:\s*(\d+|null)", block)`.
fn card_mapping_entries(block: &str) -> Vec<(i64, Option<i64>)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < block.len() {
        let Some(ch) = block[pos..].chars().next() else {
            break;
        };
        if !ch.is_ascii_digit() {
            pos += ch.len_utf8();
            continue;
        }
        match match_mapping_at(&block[pos..]) {
            Some((consumed, card, value)) => {
                out.push((card, value));
                pos += consumed;
            }
            None => pos += ch.len_utf8(),
        }
    }
    out
}

fn match_mapping_at(rest: &str) -> Option<(usize, i64, Option<i64>)> {
    let bytes = rest.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == 0 {
        return None;
    }
    let card: i64 = rest[..index].parse().ok()?;
    index = skip_whitespace(rest, index);
    if index >= bytes.len() || bytes[index] != b':' {
        return None;
    }
    index += 1;
    index = skip_whitespace(rest, index);
    if rest[index..].starts_with("null") {
        return Some((index + 4, card, None));
    }
    let start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == start {
        return None;
    }
    let value: i64 = rest[start..index].parse().ok()?;
    Some((index, card, Some(value)))
}

// ------------------------------------------------------------- text helpers

fn norm(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        push_norm_char(ch, &mut out);
    }
    out
}

/// NFKD-style decomposition plus case folding, keeping letters and digits.
fn push_norm_char(ch: char, out: &mut String) {
    let code = ch as u32;
    if code < 0x80 {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        }
        return;
    }
    match code {
        0x00AA => out.push('a'),
        0x00B2 => out.push('2'),
        0x00B3 => out.push('3'),
        0x00B9 => out.push('1'),
        0x00BA => out.push('o'),
        0x00C0..=0x00C5 | 0x00E0..=0x00E5 => out.push('a'),
        0x00C6 | 0x00E6 => out.push('æ'),
        0x00C7 | 0x00E7 => out.push('c'),
        0x00C8..=0x00CB | 0x00E8..=0x00EB => out.push('e'),
        0x00CC..=0x00CF | 0x00EC..=0x00EF => out.push('i'),
        0x00D0 | 0x00F0 => out.push('ð'),
        0x00D1 | 0x00F1 => out.push('n'),
        0x00D2..=0x00D6 | 0x00F2..=0x00F6 => out.push('o'),
        0x00D8 | 0x00F8 => out.push('ø'),
        0x00D9..=0x00DC | 0x00F9..=0x00FC => out.push('u'),
        0x00DD | 0x00FD | 0x00FF | 0x0178 => out.push('y'),
        0x00DE | 0x00FE => out.push('þ'),
        0x00DF => out.push_str("ss"),
        0x0100..=0x017F => push_latin_extended_a(code, out),
        _ => {
            if ch.is_alphanumeric() {
                for lower in ch.to_lowercase() {
                    out.push(lower);
                }
            }
        }
    }
}

fn push_latin_extended_a(code: u32, out: &mut String) {
    match code {
        0x0100..=0x0105 => out.push('a'),
        0x0106..=0x010D => out.push('c'),
        0x010E | 0x010F => out.push('d'),
        0x0110 | 0x0111 => out.push('đ'),
        0x0112..=0x011B => out.push('e'),
        0x011C..=0x0123 => out.push('g'),
        0x0124 | 0x0125 => out.push('h'),
        0x0126 | 0x0127 => out.push('ħ'),
        0x0128..=0x012F => out.push('i'),
        0x0130 => out.push('i'),
        0x0131 => out.push('ı'),
        0x0132 | 0x0133 => out.push_str("ij"),
        0x0134 | 0x0135 => out.push('j'),
        0x0136 | 0x0137 => out.push('k'),
        0x0138 => out.push('ĸ'),
        0x0139..=0x0142 => out.push('l'),
        0x0143..=0x0148 => out.push('n'),
        0x0149 => out.push('n'),
        0x014A | 0x014B => out.push('ŋ'),
        0x014C..=0x0151 => out.push('o'),
        0x0152 | 0x0153 => out.push('œ'),
        0x0154..=0x0159 => out.push('r'),
        0x015A..=0x0161 => out.push('s'),
        0x0162..=0x0165 => out.push('t'),
        0x0166 | 0x0167 => out.push('ŧ'),
        0x0168..=0x0173 => out.push('u'),
        0x0174 | 0x0175 => out.push('w'),
        0x0176 | 0x0177 => out.push('y'),
        0x0179..=0x017E => out.push('z'),
        0x017F => out.push('s'),
        _ => match char::from_u32(code) {
            Some(ch) if ch.is_alphanumeric() => out.push(ch),
            _ => {}
        },
    }
}

/// Returns the items that do not follow each other in the normalised text.
fn ordered(page_norm: &str, items: &[&str]) -> Vec<String> {
    let mut missing = Vec::new();
    let mut pos = 0usize;
    for item in items {
        let needle = norm(item);
        if needle.is_empty() {
            continue;
        }
        match page_norm
            .get(pos..)
            .and_then(|rest| rest.find(&needle).map(|offset| pos + offset))
        {
            Some(found) => pos = found + needle.len(),
            None => missing.push((*item).to_string()),
        }
    }
    missing
}

fn lines_of(lines: &[gkt_pdf::Line]) -> Vec<String> {
    let mut text = String::new();
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.push_str(&line.text());
    }
    text.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn head_of(lines: &[String]) -> Option<(i64, Option<i64>)> {
    let first = lines.first()?;
    let bytes = first.as_bytes();
    let leading = first.len() - first.trim_start().len();
    let mut index = leading;
    let mut count = 0usize;
    let mut number: i64 = 0;
    while count < 3 && index < bytes.len() && bytes[index].is_ascii_digit() {
        number = number * 10 + i64::from(bytes[index] - b'0');
        index += 1;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    index = skip_whitespace(first, index);
    if index == bytes.len() {
        return Some((number, None));
    }
    if bytes[index] != b'/' {
        return None;
    }
    index += 1;
    index = skip_whitespace(first, index);
    let mut dcount = 0usize;
    let mut denominator: i64 = 0;
    while dcount < 4 && index < bytes.len() && bytes[index].is_ascii_digit() {
        denominator = denominator * 10 + i64::from(bytes[index] - b'0');
        index += 1;
        dcount += 1;
    }
    if dcount == 0 {
        return None;
    }
    if !first[index..].chars().all(is_python_space) {
        return None;
    }
    Some((number, Some(denominator)))
}

// ------------------------------------------------------------------- images

#[derive(Clone, Copy)]
struct OptionImage {
    xref: u32,
    top: f64,
    x0: f64,
}

fn option_images(page: &gkt_pdf::Page<'_>) -> Result<Vec<OptionImage>, String> {
    let rect = page.crop_box_pt();
    let width = rect.width();
    let images = page
        .images()
        .map_err(|error| format!("cannot read the page images: {error}"))?;
    let mut infos: Vec<OptionImage> = Vec::new();
    for image in images {
        if image.bbox.width().partial_cmp(&(0.6 * width)) != Some(std::cmp::Ordering::Less) {
            continue;
        }
        infos.push(OptionImage {
            xref: image.xref,
            top: rect.y1 - image.bbox.y1,
            x0: image.bbox.x0 - rect.x0,
        });
    }
    infos.sort_by(|a, b| {
        let ka = (a.top / 10.0).round_ties_even() as i64;
        let kb = (b.top / 10.0).round_ties_even() as i64;
        ka.cmp(&kb)
            .then_with(|| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal))
    });
    Ok(infos)
}

fn check_answer_images(
    doc: &Document,
    page: &gkt_pdf::Page<'_>,
    sources: &[(char, Vec<u8>)],
    problems: &mut Vec<String>,
    label: &str,
) -> Result<(), String> {
    let infos = option_images(page)?;
    let letters: Vec<char> = sources.iter().map(|(letter, _)| *letter).collect();
    if letters.is_empty() {
        problems.push(format!("{label}: no source images to compare with"));
        return Ok(());
    }
    if infos.len() != letters.len() {
        problems.push(format!(
            "{label}: {} images instead of {}",
            infos.len(),
            letters.len()
        ));
        return Ok(());
    }
    for (slot, info) in infos.iter().enumerate() {
        let image = doc
            .image_rgb(info.xref)
            .map_err(|error| format!("cannot decode image {} ({label}): {error}", info.xref))?;
        let thumb = thumbnail(&image);
        let mut distances: Vec<(char, f64)> = Vec::with_capacity(letters.len());
        for (letter, source) in sources {
            let distance = if source.len() == THUMB * THUMB * 3 {
                worst_block(&thumb, source)
            } else {
                255.0
            };
            distances.push((*letter, distance));
        }
        let expected = letters[slot];
        let mut best = distances[0].0;
        let mut best_distance = distances[0].1;
        for &(letter, distance) in &distances[1..] {
            if distance < best_distance {
                best = letter;
                best_distance = distance;
            }
        }
        let expected_distance = distances
            .iter()
            .find(|(letter, _)| *letter == expected)
            .map(|(_, distance)| *distance)
            .unwrap_or(f64::INFINITY);
        if best != expected || expected_distance > IMAGE_TOL {
            problems.push(format!(
                "{label}: image {} is not option {} (distance {:.1}, best {} {:.1})",
                slot + 1,
                expected,
                expected_distance,
                best,
                best_distance
            ));
        }
    }
    Ok(())
}

/// Largest mean difference of an 8 x 8 block of the 96 x 96 thumbnail.
fn worst_block(a: &[u8], b: &[u8]) -> f64 {
    let step = THUMB / BLOCKS;
    let mut worst = 0.0f64;
    for by in 0..BLOCKS {
        for bx in 0..BLOCKS {
            let mut total: i64 = 0;
            let mut count: i64 = 0;
            for y in (by * step)..((by + 1) * step) {
                let i0 = (y * THUMB + bx * step) * 3;
                let i1 = (y * THUMB + (bx + 1) * step) * 3;
                for i in i0..i1 {
                    total += i64::from((i32::from(a[i]) - i32::from(b[i])).abs());
                    count += 1;
                }
            }
            let value = total as f64 / count as f64;
            if value > worst {
                worst = value;
            }
        }
    }
    worst
}

/// Builds the 96 x 96 RGB thumbnail of an image the way MuPDF's `_thumb()`
/// does: a one-shot block subsample (factor a power of two) followed by the
/// simple-filter box scaler with fixed-point weights.
fn thumbnail(image: &RgbImage) -> Vec<u8> {
    let min_dim = image.width.min(image.height);
    let mut factor = 1usize;
    while min_dim >= 98 * factor * 2 {
        factor *= 2;
    }
    let reduced = subsample(image, factor);
    scale_rgb(&reduced, THUMB, THUMB)
}

fn subsample(image: &RgbImage, factor: usize) -> RgbImage {
    if factor <= 1 {
        return image.clone();
    }
    let width = image.width;
    let height = image.height;
    let new_width = width.div_ceil(factor);
    let new_height = height.div_ceil(factor);
    let mut samples = vec![0u8; new_width * new_height * 3];
    for oy in 0..new_height {
        let y0 = oy * factor;
        let y1 = ((oy + 1) * factor).min(height);
        for ox in 0..new_width {
            let x0 = ox * factor;
            let x1 = ((ox + 1) * factor).min(width);
            let count = ((y1 - y0) * (x1 - x0)) as u32;
            for channel in 0..3 {
                let mut total: u32 = 0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        total += u32::from(image.samples[(y * width + x) * 3 + channel]);
                    }
                }
                samples[(oy * new_width + ox) * 3 + channel] = (total / count) as u8;
            }
        }
    }
    RgbImage {
        width: new_width,
        height: new_height,
        samples,
    }
}

fn simple_f32(x: f32) -> f32 {
    if x >= 1.0 {
        return 0.0;
    }
    1.0 + ((2.0 * x - 3.0) * x) * x
}

fn make_weights(
    src_w: usize,
    dst_w: usize,
    x: f32,
    patch_l: usize,
    patch_r: Option<usize>,
    dst_w_int: Option<usize>,
) -> Vec<Vec<(usize, i64)>> {
    let src_f = src_w as f32;
    let dst_f = dst_w as f32;
    let x_f = x;
    let patch_r = patch_r.unwrap_or_else(|| (x_f + dst_f).ceil() as usize);
    let dst_w_int = dst_w_int.unwrap_or(patch_r);
    let (big_f, small_g) = if dst_w < src_w {
        (dst_f / src_f, 1.0f32)
    } else {
        (1.0f32, src_f / dst_f)
    };
    let window = 1.0f32 / big_f;
    let mut rows = Vec::new();
    for j in patch_l..patch_r {
        let jf = j as f32;
        let centre = ((((jf - x_f) + 0.5) * src_f) / dst_f) - 0.5;
        let l = (centre - window).ceil() as i64;
        let r = (centre + window).floor() as i64;
        let mut weights: BTreeMap<usize, i64> = BTreeMap::new();
        for i in l..=r {
            if i < 0 || i >= src_w as i64 {
                continue;
            }
            let a = (jf - x_f) + 0.5;
            let b = ((i as f32 + 0.5) * dst_f) / src_f;
            let mut dist = a - b;
            dist *= small_g;
            if dist < 0.0 {
                dist = -dist;
            }
            let fv = simple_f32(dist) * big_f;
            let weight = (256.0f32 * fv + 0.5) as i64;
            if weight != 0 {
                *weights.entry(i as usize).or_insert(0) += weight;
            }
        }
        if weights.is_empty() {
            let sx = (centre.floor() as i64).clamp(0, src_w as i64 - 1) as usize;
            weights.insert(sx, 1);
        }
        let total: i64 = weights.values().sum();
        let adjust = ((j != 0 && j != dst_w_int - 1) || total > 256)
            || (j == 0 && x_f < 0.0001 && total != 256)
            || (j == dst_w_int - 1 && (dst_w_int as f32 - dst_f) < 0.0001 && total != 256);
        if adjust {
            if let Some((&key, _)) = weights.iter().fold(
                None,
                |best: Option<(&usize, &i64)>, (key, value)| match best {
                    Some((_, best_value)) if *best_value >= *value => best,
                    _ => Some((key, value)),
                },
            ) {
                if let Some(value) = weights.get_mut(&key) {
                    *value += 256 - total;
                }
            }
        }
        rows.push(weights.into_iter().collect());
    }
    rows
}

fn scale_rgb(image: &RgbImage, out_w: usize, out_h: usize) -> Vec<u8> {
    let src_h = image.height;
    let src_w = image.width;
    let cols = make_weights(src_w, out_w, 0.0, 0, Some(out_w), Some(out_w));
    let rows = make_weights(src_h, out_h, 0.0, 0, Some(out_h), Some(out_h));
    let mut tmp = vec![0i32; src_h * out_w * 3];
    for y in 0..src_h {
        for x in 0..out_w {
            for channel in 0..3 {
                let mut value: i32 = 128;
                for &(i, weight) in &cols[x] {
                    value +=
                        i32::from(image.samples[(y * src_w + i) * 3 + channel]) * (weight as i32);
                }
                tmp[(y * out_w + x) * 3 + channel] = value >> 8;
            }
        }
    }
    let mut out = vec![0u8; out_h * out_w * 3];
    for y in 0..out_h {
        for x in 0..out_w {
            for channel in 0..3 {
                let mut value: i32 = 128;
                for &(i, weight) in &rows[y] {
                    value += tmp[(i * out_w + x) * 3 + channel] * (weight as i32);
                }
                out[(y * out_w + x) * 3 + channel] = (value >> 8) as u8;
            }
        }
    }
    out
}

// ---------------------------------------------------------------- rendering

/// Smallest luminance range of the text lines of a rendered page, mirroring
/// `ink_range` in `tools/pdfchk.py` (MuPDF line boxes in top-down page space).
fn ink_range(lines: &[gkt_pdf::Line], rect: &gkt_pdf::Rect, pix: &GrayImage) -> u8 {
    let scale = pix.width as f64 / rect.width();
    let width = pix.width as i64;
    let height = pix.height as i64;
    let mut lowest: u8 = 255;
    for line in lines {
        let bbox = line.bbox;
        let x0f = (bbox.x0 - rect.x0) * scale;
        let y0f = (rect.y1 - bbox.y1) * scale;
        let x1f = (bbox.x1 - rect.x0) * scale;
        let y1f = (rect.y1 - bbox.y0) * scale;
        let px0 = (x0f as i64).max(0);
        let py0 = (y0f as i64).max(0);
        let px1 = ((x1f as i64) + 1).min(width);
        let py1 = ((y1f as i64) + 1).min(height);
        if px1 <= px0 || py1 <= py0 {
            continue;
        }
        let mut low: u8 = 255;
        let mut high: u8 = 0;
        for yy in py0 as usize..py1 as usize {
            let row = yy * pix.width;
            for xx in px0 as usize..px1 as usize {
                let value = pix.samples[row + xx];
                if value < low {
                    low = value;
                }
                if value > high {
                    high = value;
                }
            }
        }
        let range = high - low;
        if range < lowest {
            lowest = range;
        }
    }
    lowest
}

// ------------------------------------------------------------------ helpers

fn round_to_cents(value: f64) -> i64 {
    (value * 100.0).round_ties_even() as i64
}

fn truncate60(text: &str) -> String {
    text.chars().take(60).collect()
}

fn python_repr_option_int(value: Option<i64>) -> String {
    match value {
        None => "None".to_string(),
        Some(value) => value.to_string(),
    }
}

fn python_repr_str(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn python_repr_list(items: &[&str]) -> String {
    let parts: Vec<String> = items.iter().map(|item| python_repr_str(item)).collect();
    format!("[{}]", parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalisation_folds_case_accents_and_punctuation() {
        assert_eq!(norm("Zürich – «Ständemehr»!"), "zurichstandemehr");
        assert_eq!(
            norm("Die Schweiz ist neutral. Was heisst das?"),
            "dieschweizistneutralwasheisstdas"
        );
        assert_eq!(norm("é ö ü â ä ß"), "eouaass");
    }

    #[test]
    fn head_parser_mirrors_the_reference_regex() {
        assert_eq!(head_of(&["07 /350".to_string()]), Some((7, Some(350))));
        assert_eq!(head_of(&["00".to_string()]), Some((0, None)));
        assert_eq!(head_of(&["01/2".to_string()]), Some((1, Some(2))));
        assert_eq!(head_of(&["FRAGE".to_string()]), None);
        assert_eq!(head_of(&["1234".to_string()]), None);
        assert_eq!(head_of(&["1 / 12345".to_string()]), None);
        assert_eq!(
            head_of(&["  12  /  34  ".to_string()]),
            Some((12, Some(34)))
        );
    }

    #[test]
    fn string_literals_skip_escaped_quotes_and_multiline_spans() {
        let source = r#"window.DECK.push("1.1|BUND|Er sagte \"Ja\"|a|b|c|d|0");"#;
        let literals = string_literals(source);
        assert_eq!(literals, vec![r#"1.1|BUND|Er sagte \"Ja\"|a|b|c|d|0"#]);
        assert_eq!(
            decode_literal(&literals[0]),
            "1.1|BUND|Er sagte \"Ja\"|a|b|c|d|0"
        );
    }

    #[test]
    fn weights_are_exact_for_the_known_factor_cases() {
        let weights = make_weights(96, 96, 0.0, 0, Some(96), Some(96));
        assert_eq!(weights.len(), 96);
        assert_eq!(weights[0], vec![(0, 256)]);
        assert_eq!(weights[95], vec![(95, 256)]);
    }

    #[test]
    fn python_repr_matches_the_reference_wording() {
        assert_eq!(python_repr_str("FRAGE"), "'FRAGE'");
        assert_eq!(python_repr_str(""), "''");
        assert_eq!(python_repr_list(&["a", "b", "d"]), "['a', 'b', 'd']");
        assert_eq!(python_repr_option_int(None), "None");
        assert_eq!(python_repr_option_int(Some(5)), "5");
    }
}
