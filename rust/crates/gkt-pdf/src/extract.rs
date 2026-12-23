//! Catalogue record extraction (port of the reference `extract_source.py`).

use crate::Document;
use crate::error::Result;

/// One question parsed from the catalogue pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// One-based record number.
    pub n: usize,
    /// Section number such as `1.1`.
    pub section: String,
    /// Level (`BUND`, `KANTON`, `GEMEINDE`).
    pub level: String,
    /// Question text.
    pub q: String,
    /// Four option texts (`a` to `d`).
    pub opts: [String; 4],
    /// Zero-based index of the correct option, when stated.
    pub correct: Option<usize>,
    /// True for image-only questions.
    pub img: bool,
}

/// Extracts the catalogue records from pages 2..=78 of `doc` (clamped to the
/// actual page count).
pub fn extract_source(doc: &Document) -> Result<Vec<Record>> {
    let last = doc.page_count().min(78);
    extract_source_pages(doc, 2, last)
}

/// Extracts records from the one-based inclusive page range `first_page..=last_page`.
pub fn extract_source_pages(
    doc: &Document,
    first_page: usize,
    last_page: usize,
) -> Result<Vec<Record>> {
    let count = doc.page_count();
    if count == 0 || first_page == 0 || last_page < first_page {
        return Ok(Vec::new());
    }
    let last = last_page.min(count);
    let mut lines: Vec<String> = Vec::new();
    for number in first_page..=last {
        let page = doc.page(number - 1)?;
        for line in page.lines()? {
            lines.push(line.text());
        }
    }
    Ok(parse_source_lines(&lines))
}

/// Parses already extracted lines into catalogue records.
pub fn parse_source_lines(lines: &[String]) -> Vec<Record> {
    let mut records = Vec::new();
    let mut state = ParserState::new();
    for raw in lines {
        let line = clean_line(raw);
        if line.is_empty() || is_chrome(&line) {
            continue;
        }

        // Structure on two lines: "1.1" / "Bund"
        if state.cur.is_none() && state.markers.is_empty() && is_section_number(&line) {
            state.pending = Some(line);
            continue;
        }
        if let Some(pending) = state.pending.take() {
            if matches!(line.as_str(), "Bund" | "Kanton" | "Gemeinde") {
                state.section = pending;
                state.level = line.to_uppercase();
                state.flush(&mut records);
            } else {
                state.flush(&mut records);
            }
            continue;
        }

        if markers_only(&line) {
            state.markers.push(line);
            continue;
        }
        if let Some(leftover) = state.resolve_markers(&mut records) {
            for marker_line in &leftover {
                if let Some((index, rest)) = parse_option_line(marker_line) {
                    state.ensure();
                    state.opt = Some(index);
                    state.opts[index] = if rest.trim().is_empty() {
                        Some(Vec::new())
                    } else {
                        Some(vec![rest.to_string()])
                    };
                }
            }
            continue;
        }

        if let Some(index) = parse_correct_line(&line) {
            if let Some(current) = state.cur.as_mut() {
                current.correct = Some(index);
            }
            state.flush(&mut records);
            continue;
        }

        if let Some((index, rest)) = parse_option_line(&line) {
            state.ensure();
            state.opt = Some(index);
            state.opts[index] = if rest.trim().is_empty() {
                Some(Vec::new())
            } else {
                Some(vec![rest.to_string()])
            };
            continue;
        }

        state.ensure();
        if let Some(option) = state.opt {
            if let Some(parts) = state.opts[option].as_mut() {
                parts.push(line);
            }
        } else {
            state.q.push(line);
        }
    }
    state.resolve_markers(&mut records);
    state.flush(&mut records);
    for (index, record) in records.iter_mut().enumerate() {
        record.n = index + 1;
    }
    records
}

struct CurrentRecord {
    section: String,
    level: String,
    correct: Option<usize>,
    img: bool,
}

struct ParserState {
    cur: Option<CurrentRecord>,
    q: Vec<String>,
    opts: [Option<Vec<String>>; 4],
    opt: Option<usize>,
    pending: Option<String>,
    markers: Vec<String>,
    section: String,
    level: String,
}

impl ParserState {
    fn new() -> Self {
        ParserState {
            cur: None,
            q: Vec::new(),
            opts: [None, None, None, None],
            opt: None,
            pending: None,
            markers: Vec::new(),
            section: "?".to_string(),
            level: "?".to_string(),
        }
    }

    fn reset(&mut self) {
        self.cur = None;
        self.q.clear();
        self.opts = [None, None, None, None];
        self.opt = None;
    }

    fn ensure(&mut self) {
        if self.cur.is_none() {
            self.cur = Some(CurrentRecord {
                section: self.section.clone(),
                level: self.level.clone(),
                correct: None,
                img: false,
            });
        }
    }

    fn flush(&mut self, records: &mut Vec<Record>) {
        if let Some(current) = self.cur.take() {
            if !self.q.is_empty() {
                let empty: &[String] = &[];
                let opts = [
                    join_parts(self.opts[0].as_deref().unwrap_or(empty)),
                    join_parts(self.opts[1].as_deref().unwrap_or(empty)),
                    join_parts(self.opts[2].as_deref().unwrap_or(empty)),
                    join_parts(self.opts[3].as_deref().unwrap_or(empty)),
                ];
                records.push(Record {
                    n: 0,
                    section: current.section,
                    level: current.level,
                    q: join_parts(&self.q),
                    opts,
                    correct: current.correct,
                    img: current.img,
                });
            }
        }
        self.reset();
    }

    fn resolve_markers(&mut self, records: &mut Vec<Record>) -> Option<Vec<String>> {
        if self.markers.is_empty() {
            return None;
        }
        let buffer = std::mem::take(&mut self.markers);
        let total: usize = buffer.iter().map(|line| count_markers(line)).sum();
        if total >= 3 {
            let has_option_text = self.opts.iter().flatten().any(|parts| !parts.is_empty());
            if self.cur.is_some() && !self.q.is_empty() && !has_option_text {
                if let Some(current) = self.cur.as_mut() {
                    current.img = true;
                }
            } else {
                self.flush(records);
                self.ensure();
                if let Some(current) = self.cur.as_mut() {
                    current.img = true;
                }
            }
            None
        } else {
            Some(buffer)
        }
    }
}

fn clean_line(line: &str) -> String {
    let replaced: String = line
        .chars()
        .map(|ch| match ch {
            '\u{2019}' | '\u{2018}' => '\'',
            '\u{201E}' | '\u{201C}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            other => other,
        })
        .collect();
    replaced.trim().to_string()
}

fn is_chrome(line: &str) -> bool {
    starts_page_number(line)
        || starts_kanton_zurich(line)
        || line.starts_with("Direktion der Justiz und des Innern")
        || is_office_line(line)
        || starts_karten(line)
        || is_title_line(line)
        || line == "Einbürgerungsverfahren"
}

fn skip_ws0(text: &str) -> &str {
    text.trim_start_matches(|ch: char| ch.is_whitespace())
}

fn skip_ws1(text: &str) -> Option<&str> {
    let skipped = skip_ws0(text);
    if skipped.len() < text.len() {
        Some(skipped)
    } else {
        None
    }
}

fn take_digits(text: &str) -> (&str, usize) {
    let count = text
        .bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    (&text[count..], count)
}

fn starts_page_number(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Seite") else {
        return false;
    };
    let Some(rest) = skip_ws1(rest) else {
        return false;
    };
    let (rest, digits) = take_digits(rest);
    if digits == 0 {
        return false;
    }
    let rest = skip_ws0(rest);
    let Some(rest) = rest.strip_prefix('/') else {
        return false;
    };
    let rest = skip_ws0(rest);
    let (_, digits) = take_digits(rest);
    digits > 0
}

fn starts_kanton_zurich(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Kanton") else {
        return false;
    };
    let Some(rest) = skip_ws1(rest) else {
        return false;
    };
    rest.starts_with("Zürich")
}

fn is_office_line(line: &str) -> bool {
    for alternative in [
        "Gemeindeamt",
        "Abteilung Einbürgerungen",
        "Inhaltsverzeichnis",
    ] {
        if let Some(rest) = line.strip_prefix(alternative) {
            let rest = skip_ws0(rest);
            let (rest, _) = take_digits(rest);
            if rest.is_empty() {
                return true;
            }
        }
    }
    false
}

fn starts_karten(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Karten:") else {
        return false;
    };
    skip_ws0(rest).starts_with('©')
}

fn is_title_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Kantonaler Grundkenntnistest i") else {
        return false;
    };
    rest.is_empty() || rest == "m"
}

fn count_markers(line: &str) -> usize {
    let bytes = line.as_bytes();
    let mut count = 0usize;
    let mut index = 0usize;
    while index + 1 < bytes.len() {
        if (b'a'..=b'd').contains(&bytes[index]) && bytes[index + 1] == b')' {
            count += 1;
            index += 2;
        } else {
            index += 1;
        }
    }
    count
}

fn markers_only(line: &str) -> bool {
    let mut count = 0usize;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ('a'..='d').contains(&ch) && chars.peek() == Some(&')') {
            chars.next();
            count += 1;
        } else if !ch.is_whitespace() {
            return false;
        }
    }
    count > 0
}

fn is_section_number(line: &str) -> bool {
    let (rest, digits) = take_digits(line);
    if digits == 0 {
        return false;
    }
    if rest.is_empty() {
        return true;
    }
    let Some(rest) = rest.strip_prefix('.') else {
        return false;
    };
    let (rest, digits) = take_digits(rest);
    digits > 0 && rest.is_empty()
}

fn parse_option_line(line: &str) -> Option<(usize, &str)> {
    let bytes = line.as_bytes();
    if bytes.len() < 2 || bytes[1] != b')' || !(b'a'..=b'd').contains(&bytes[0]) {
        return None;
    }
    let index = usize::from(bytes[0] - b'a');
    let rest = skip_ws0(&line[2..]);
    Some((index, rest))
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

fn parse_correct_line(line: &str) -> Option<usize> {
    let rest = strip_prefix_ci(line, "richtige")?;
    let rest = skip_ws1(rest)?;
    let rest = strip_prefix_ci(rest, "antwort")?;
    let rest = skip_ws0(rest);
    let rest = rest.strip_prefix(':')?;
    let rest = skip_ws0(rest);
    let mut chars = rest.chars();
    let letter = chars.next()?.to_ascii_lowercase();
    if !('a'..='d').contains(&letter) {
        return None;
    }
    let tail = chars.as_str();
    if tail.chars().all(|ch| ch.is_whitespace()) {
        Some((letter as u8 - b'a') as usize)
    } else {
        None
    }
}

fn join_parts(parts: &[String]) -> String {
    let mut out = String::new();
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push_str(part);
        } else if out.ends_with('\u{00AD}') {
            out.pop();
            out.push_str(part);
        } else {
            out.push(' ');
            out.push_str(part);
        }
    }
    collapse_spaces_and_trim(&out)
}

fn collapse_spaces_and_trim(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut in_spaces = false;
    for ch in text.chars() {
        if ch == ' ' || ch == '\t' {
            if !in_spaces {
                collapsed.push(' ');
                in_spaces = true;
            }
        } else {
            collapsed.push(ch);
            in_spaces = false;
        }
    }
    collapsed.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn parses_section_question_options_and_answer() {
        let input = lines(&[
            "Seite 2 / 78",
            "1.1",
            "Bund",
            "Die Schweiz ist neutral. Was heisst das?",
            "a) Erste Antwort",
            "b) Zweite",
            "Antwort",
            "c) Dritte",
            "d) Vierte",
            "Richtige Antwort: c",
        ]);
        let records = parse_source_lines(&input);
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.n, 1);
        assert_eq!(record.section, "1.1");
        assert_eq!(record.level, "BUND");
        assert_eq!(record.q, "Die Schweiz ist neutral. Was heisst das?");
        assert_eq!(
            record.opts,
            [
                "Erste Antwort".to_string(),
                "Zweite Antwort".to_string(),
                "Dritte".to_string(),
                "Vierte".to_string()
            ]
        );
        assert_eq!(record.correct, Some(2));
        assert!(!record.img);
    }

    #[test]
    fn joins_soft_hyphen_and_marks_marker_images() {
        let input = lines(&[
            "1.2",
            "Kanton",
            "Kollegialit\u{00E4}tsprin\u{00AD}",
            "zip",
            "Welche Karte?",
            "a) b) c) d)",
            "a) b) c)",
        ]);
        let records = parse_source_lines(&input);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].section, "1.2");
        assert_eq!(records[0].level, "KANTON");
        assert_eq!(records[0].q, "Kollegialitätsprinzip Welche Karte?");
        assert!(records[0].img);
        assert_eq!(
            records[0].opts,
            [
                "".to_string(),
                "".to_string(),
                "".to_string(),
                "".to_string()
            ]
        );
    }
}
