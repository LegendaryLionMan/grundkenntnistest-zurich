//! Reads the raw deck rows and parses them the way `verify_cards.py` does.
//!
//! The verification tool is deliberately independent of the application's
//! parser: it mirrors the Python loader (comments stripped, double-quoted
//! strings in delivery order, literal `|` split, at least eight fields).

use std::fs;
use std::path::Path;

/// One card row as read from `src/data/*.js`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckRow {
    pub section: String,
    pub level: String,
    pub question: String,
    pub options: [String; 4],
    /// Correct-answer index exactly as written (`0` to `3` in valid data).
    pub correct: i64,
    pub img: bool,
}

/// Reads all `.js` files of `deck_dir` in sorted name order and returns the
/// row strings in delivery order.
pub fn load_rows(deck_dir: &Path) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(deck_dir)
        .map_err(|error| format!("cannot read deck directory {}: {error}", deck_dir.display()))?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!("cannot read deck directory {}: {error}", deck_dir.display())
        })?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.ends_with(".js") {
            names.push(name);
        }
    }
    names.sort();

    let mut rows = Vec::new();
    for name in names {
        let path = deck_dir.join(&name);
        let source = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read deck file {}: {error}", path.display()))?;
        let cleaned = strip_comments(&source);
        rows.extend(extract_rows(&cleaned));
    }
    Ok(rows)
}

/// Parses one row, returning `None` when it has fewer than eight fields or the
/// correct-answer field is not an integer.
pub fn parse_row(row: &str) -> Option<DeckRow> {
    let fields: Vec<&str> = row.split('|').collect();
    if fields.len() < 8 {
        return None;
    }
    let correct = parse_python_int(fields[7])?;
    Some(DeckRow {
        section: fields[0].to_string(),
        level: fields[1].to_string(),
        question: fields[2].to_string(),
        options: [
            fields[3].to_string(),
            fields[4].to_string(),
            fields[5].to_string(),
            fields[6].to_string(),
        ],
        correct,
        img: fields.len() > 8 && fields[8] == "img",
    })
}

/// Loads all rows and parses them; unparsable rows stay in place as `None`.
pub fn load_deck(deck_dir: &Path) -> Result<Vec<Option<DeckRow>>, String> {
    let rows = load_rows(deck_dir)?;
    Ok(rows.iter().map(|row| parse_row(row)).collect())
}

fn strip_comments(source: &str) -> String {
    let without_blocks = strip_block_comments(source);
    strip_line_comments(&without_blocks)
}

/// Mirrors `re.sub(r"/\*.*?\*/", " ", src, flags=re.S)`.
fn strip_block_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("*/") {
            out.push(' ');
            rest = &after[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// Mirrors `re.sub(r"^\s*//.*$", " ", src, flags=re.M)`.
fn strip_line_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let (body, newline) = match line.strip_suffix('\n') {
            Some(body) => (body.strip_suffix('\r').unwrap_or(body), "\n"),
            None => (line, ""),
        };
        if body.trim_start().starts_with("//") {
            out.push(' ');
            out.push_str(newline);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Mirrors `re.finditer(r'"((?:[^"\\]|\\.)*)"\s*(?=,|\))', src)` plus the
/// `\"` and `\\` unescaping of `load_deck()`.
fn extract_rows(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut rows = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        let mut closed = false;
        let mut valid = true;
        while cursor < bytes.len() {
            match bytes[cursor] {
                b'"' => {
                    closed = true;
                    break;
                }
                b'\\' => {
                    let Some(next) = source
                        .get(cursor + 1..)
                        .and_then(|rest| rest.chars().next())
                    else {
                        valid = false;
                        break;
                    };
                    if next == '\n' {
                        valid = false;
                        break;
                    }
                    cursor += 1 + next.len_utf8();
                }
                _ => cursor += 1,
            }
        }
        if !valid || !closed {
            index += 1;
            continue;
        }

        let raw = &source[index + 1..cursor];
        let mut after = cursor + 1;
        while let Some(ch) = source.get(after..).and_then(|rest| rest.chars().next()) {
            if ch.is_whitespace() {
                after += ch.len_utf8();
            } else {
                break;
            }
        }
        let lookahead = source.get(after..).and_then(|rest| rest.chars().next());
        if matches!(lookahead, Some(',') | Some(')')) {
            rows.push(raw.replace("\\\"", "\"").replace("\\\\", "\\"));
            index = after;
        } else {
            index += 1;
        }
    }
    rows
}

fn parse_python_int(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    let (sign, digits) = match trimmed.as_bytes().first()? {
        b'+' => (1i64, &trimmed[1..]),
        b'-' => (-1i64, &trimmed[1..]),
        _ => (1i64, trimmed),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value: i64 = digits.parse().ok()?;
    Some(sign * value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_are_stripped_and_rows_are_kept_in_order() {
        let source = r#"
/* 01 — header with "a|b|c" */
// a comment line
window.DECK.push(
"1.1|BUND|Frage eins?|a|b|c|d|2",
"1.2|KANTON|Zweite|a|b|c|d|0"
);
"#;
        let cleaned = strip_comments(source);
        let rows = extract_rows(&cleaned);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].starts_with("1.1|BUND|Frage eins?"));
        assert!(rows[1].starts_with("1.2|KANTON|Zweite"));
    }

    #[test]
    fn doubled_quotes_are_unescaped() {
        let source = r#"window.DECK.push("1.1|BUND|Er sagte \"Ja\"|a|b|c|d|0");"#;
        let rows = extract_rows(source);
        assert_eq!(rows, vec!["1.1|BUND|Er sagte \"Ja\"|a|b|c|d|0"]);
    }

    #[test]
    fn parse_row_splits_literally_and_keeps_empty_options() {
        let row = parse_row("1.1|BUND|Frage?|a|b||d|3").expect("row");
        assert_eq!(row.section, "1.1");
        assert_eq!(row.level, "BUND");
        assert_eq!(row.question, "Frage?");
        assert_eq!(row.options, ["a", "b", "", "d"]);
        assert_eq!(row.correct, 3);
        assert!(!row.img);
    }

    #[test]
    fn parse_row_marks_image_questions() {
        let row = parse_row("1.2|KANTON|Welche Karte?|||||1|img").expect("row");
        assert!(row.img);
        assert_eq!(row.options, ["", "", "", ""]);
    }

    #[test]
    fn parse_row_rejects_short_rows_and_bad_indices() {
        assert!(parse_row("a|b|c").is_none());
        assert!(parse_row("1.1|BUND|Frage?|a|b|c|d|zwei").is_none());
    }
}
