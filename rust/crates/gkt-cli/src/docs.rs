//! `gkt docs` — the port of `tools/check_documentation.py`.
//!
//! The deterministic checks block CI on objective, repeatable failures:
//! missing local files and images, broken Markdown `#anchor` links, Mermaid
//! diagrams without a written text equivalent and external assets or missing
//! files in `site/*.html`. `--advisory` prints non-blocking readability hints
//! instead and always exits with 0, and `--json` writes the results as JSON.
//! The Python tool stays the reference.
//!
//! The patterns of the Python tool are regular expressions; here they are
//! written out with the semantics of Python's `re` kept: leftmost,
//! non-overlapping matches, the same whitespace classes, the leftmost-longest
//! backtracking of the Markdown and HTML patterns, and a tolerant port of
//! `html.parser.HTMLParser` and `urllib.parse.urlsplit`.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::audit::split_lines;

/// Directories that are never scanned, in the order of the Python tool.
pub const SKIP_DIRS: [&str; 9] = [
    ".git",
    ".pytest_cache",
    ".venv",
    "venv",
    "dist",
    "node_modules",
    ".tmp",
    "__pycache__",
    "qa_screenshots",
];

/// Files that the advisory review skips by name.
pub const ADVISORY_SKIP_FILES: [&str; 4] = [
    "CHANGELOG.md",
    "BUG_REPORT.md",
    "PROJECT-REVIEW.md",
    "PROJECTS.md",
];

const PASS_MESSAGE: &str = "DOCUMENTATION CHECK PASSED: 0 broken links/anchors, missing text equivalents, or external offline assets.";

/// Options of `gkt docs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocsOptions {
    pub root: PathBuf,
    pub advisory: bool,
    pub json: bool,
}

/// One advisory readability hint with its file, line and rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub path: String,
    pub line: usize,
    pub rule: &'static str,
    pub message: String,
}

/// What one documentation run printed and returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocsOutcome {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl DocsOutcome {
    /// The text printed to stdout, with the platform line endings of Python's
    /// `print()`.
    pub fn stdout_text(&self) -> String {
        platform_newlines(&self.stdout)
    }

    /// The text printed to stderr, empty when there is none.
    pub fn stderr_text(&self) -> String {
        platform_newlines(&self.stderr)
    }
}

fn platform_newlines(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

// ---------------------------------------------------------------------------
// Console output and option dispatch
// ---------------------------------------------------------------------------

/// Runs the documentation checks and returns the console output and exit code.
pub fn run(options: &DocsOptions) -> DocsOutcome {
    let root = resolve_path(&options.root);

    if options.advisory {
        let hints = advisory_suggestions(&root);
        if options.json {
            return DocsOutcome {
                stdout: format!("{}\n", json_advisory(&hints)),
                stderr: String::new(),
                exit_code: 0,
            };
        }
        let mut out = format!(
            "### Documentation Advisory Review ({} suggestion(s))\n",
            hints.len()
        );
        for item in hints.iter().take(60) {
            out.push_str(&format!(
                "- `{}:{}` (`{}`): {}\n",
                item.path, item.line, item.rule, item.message
            ));
        }
        if hints.len() > 60 {
            out.push_str(&format!(
                "- ... and {} more suggestion(s).\n",
                hints.len() - 60
            ));
        }
        return DocsOutcome {
            stdout: out,
            stderr: String::new(),
            exit_code: 0,
        };
    }

    let errors = check_repo(&root);
    let exit_code = if errors.is_empty() { 0 } else { 1 };
    if options.json {
        return DocsOutcome {
            stdout: format!("{}\n", json_errors(&errors)),
            stderr: String::new(),
            exit_code,
        };
    }
    if errors.is_empty() {
        return DocsOutcome {
            stdout: format!("{PASS_MESSAGE}\n"),
            stderr: String::new(),
            exit_code,
        };
    }
    let mut out = format!("DOCUMENTATION CHECK FAILED ({} error(s)):\n", errors.len());
    for error in &errors {
        out.push_str(&format!("  - {error}\n"));
    }
    DocsOutcome {
        stdout: String::new(),
        stderr: out,
        exit_code,
    }
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x80 => out.push(c),
            c => {
                let code = c as u32;
                if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    let rest = code - 0x10000;
                    let high = 0xd800 + (rest >> 10);
                    let low = 0xdc00 + (rest & 0x3ff);
                    out.push_str(&format!("\\u{high:04x}\\u{low:04x}"));
                }
            }
        }
    }
    out.push('"');
    out
}

fn json_errors(errors: &[String]) -> String {
    if errors.is_empty() {
        return "{\n  \"errors\": []\n}".to_string();
    }
    let items: Vec<String> = errors
        .iter()
        .map(|error| format!("    {}", json_string(error)))
        .collect();
    format!("{{\n  \"errors\": [\n{}\n  ]\n}}", items.join(",\n"))
}

fn json_advisory(hints: &[Suggestion]) -> String {
    if hints.is_empty() {
        return "{\n  \"advisory\": []\n}".to_string();
    }
    let items: Vec<String> = hints
        .iter()
        .map(|hint| {
            format!(
                "    {{\n      \"path\": {},\n      \"line\": {},\n      \"rule\": {},\n      \"message\": {}\n    }}",
                json_string(&hint.path),
                hint.line,
                json_string(hint.rule),
                json_string(&hint.message)
            )
        })
        .collect();
    format!("{{\n  \"advisory\": [\n{}\n  ]\n}}", items.join(",\n"))
}

// ---------------------------------------------------------------------------
// Paths, files and the Python string helpers
// ---------------------------------------------------------------------------

/// `\s` of Python's `re` and `str.strip()`: Unicode whitespace plus the four
/// separator characters.
fn is_py_space(character: char) -> bool {
    character.is_whitespace() || matches!(character, '\u{1c}'..='\u{1f}')
}

/// `\w` of Python's `re`: a letter, a digit or an underscore.
fn is_word_py(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn strip_py(text: &str) -> &str {
    text.trim_matches(is_py_space)
}

fn lstrip_py(text: &str) -> &str {
    text.trim_start_matches(is_py_space)
}

fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

#[cfg(windows)]
fn normalize_drive(path: &Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_lowercase() && bytes[1] == b':' {
        let mut out = String::new();
        out.push((bytes[0] as char).to_ascii_uppercase());
        out.push_str(&text[1..]);
        return PathBuf::from(out);
    }
    path.to_path_buf()
}

#[cfg(not(windows))]
fn normalize_drive(path: &Path) -> PathBuf {
    path.to_path_buf()
}

fn clean_lexical(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => result.push(prefix.as_os_str()),
            Component::RootDir => result.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            Component::Normal(part) => result.push(part),
        }
    }
    normalize_drive(&result)
}

/// `Path.resolve(strict=False)` of Python: an absolute path with symlinks and
/// existing components resolved, and the remaining tail normalised.
pub fn resolve_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let cleaned = clean_lexical(&absolute);
    if let Ok(canonical) = fs::canonicalize(&cleaned) {
        return strip_verbatim(&canonical);
    }
    let components: Vec<Component> = cleaned.components().collect();
    let mut tail: Vec<OsString> = Vec::new();
    let mut end = components.len();
    while end > 0 {
        end -= 1;
        match &components[end] {
            Component::Normal(part) => tail.push(part.to_os_string()),
            _ => break,
        }
        if end == 0 {
            break;
        }
        let mut prefix = PathBuf::new();
        for component in &components[..end] {
            prefix.push(component.as_os_str());
        }
        if prefix.as_os_str().is_empty() {
            continue;
        }
        if let Ok(canonical) = fs::canonicalize(&prefix) {
            let mut base = strip_verbatim(&canonical);
            for part in tail.iter().rev() {
                base.push(part);
            }
            return base;
        }
    }
    cleaned
}

fn read_text(path: &Path) -> String {
    fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

fn has_skipped_component(path: &Path) -> bool {
    path.components().any(|component| match component {
        Component::Normal(part) => SKIP_DIRS.contains(&part.to_string_lossy().as_ref()),
        _ => false,
    })
}

fn matches_extension(name: &str, extension: &str) -> bool {
    if cfg!(windows) {
        name.to_lowercase().ends_with(extension)
    } else {
        name.ends_with(extension)
    }
}

fn sort_key(relative: &str) -> String {
    if cfg!(windows) {
        relative.replace('/', "\\").to_lowercase()
    } else {
        relative.to_string()
    }
}

/// The files below `root` whose name ends with `extension`, as `(path,
/// relative)` pairs in the order of Python's `sorted(root.rglob(...))`.
fn collect_files(root: &Path, extension: &str) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    walk_directory(root, "", extension, &mut found);
    found.sort_by(|a, b| {
        sort_key(&a.1)
            .cmp(&sort_key(&b.1))
            .then_with(|| a.1.cmp(&b.1))
    });
    found
}

fn walk_directory(
    directory: &Path,
    relative: &str,
    extension: &str,
    found: &mut Vec<(PathBuf, String)>,
) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<(String, PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, entry.path())
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in entries {
        let child = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        if path.is_dir() {
            walk_directory(&path, &child, extension, found);
        } else if path.is_file() && matches_extension(&name, extension) {
            found.push((path, child));
        }
    }
}

fn unquote(text: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                out.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Python's `repr()` of a string, as used for the missing-alt-text message.
fn python_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    let escape_non_printable = |character: char, out: &mut String| {
        let code = character as u32;
        if code <= 0xff {
            out.push_str(&format!("\\x{code:02x}"));
        } else if code <= 0xffff {
            out.push_str(&format!("\\u{code:04x}"));
        } else {
            out.push_str(&format!("\\U{code:08x}"));
        }
    };
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c == '\u{7f}' => escape_non_printable(c, &mut out),
            c if (0x80..=0x9f).contains(&(c as u32)) => escape_non_printable(c, &mut out),
            c if c.is_control() || (c != ' ' && c.is_whitespace()) => {
                escape_non_printable(c, &mut out)
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn starts_with_chars(chars: &[char], start: usize, literal: &str) -> bool {
    literal
        .chars()
        .enumerate()
        .all(|(offset, wanted)| chars.get(start + offset) == Some(&wanted))
}

fn starts_with_ignore_case(chars: &[char], start: usize, literal: &str) -> bool {
    literal.chars().enumerate().all(|(offset, wanted)| {
        chars
            .get(start + offset)
            .is_some_and(|found| found.eq_ignore_ascii_case(&wanted))
    })
}

fn find_char_from(chars: &[char], from: usize, needle: char) -> Option<usize> {
    let mut index = from;
    while index < chars.len() {
        if chars[index] == needle {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn trim_angle(text: &str) -> String {
    text.trim_matches(|character| character == '<' || character == '>')
        .to_string()
}

// ---------------------------------------------------------------------------
// Deterministic checks
// ---------------------------------------------------------------------------

/// Runs all deterministic blocking documentation checks.
pub fn check_repo(root: &Path) -> Vec<String> {
    let root = resolve_path(root);
    let mut errors = Vec::new();
    errors.extend(check_markdown_links(&root));
    errors.extend(check_mermaid_equivalents(&root));
    errors.extend(check_html_surfaces(&root));
    errors
}

/// Replaces inline code spans (`` `[^`]+` ``) with a replacement text.
fn replace_code_spans(text: &str, replacement: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '`' {
            let mut close = index + 1;
            while close < chars.len() && chars[close] != '`' {
                close += 1;
            }
            if close < chars.len() && close > index + 1 {
                out.push_str(replacement);
                index = close + 1;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// The match of `\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)` at `[`.
fn match_md_target(chars: &[char], bracket: usize) -> Option<(String, String, usize)> {
    let mut close = bracket + 1;
    while close < chars.len() && chars[close] != ']' {
        close += 1;
    }
    if close >= chars.len() {
        return None;
    }
    if close + 1 >= chars.len() || chars[close + 1] != '(' {
        return None;
    }
    let href_start = close + 2;
    let mut href_end = href_start;
    while href_end < chars.len() && !is_py_space(chars[href_end]) && chars[href_end] != ')' {
        href_end += 1;
    }
    if href_end == href_start {
        return None;
    }
    let alt: String = chars[bracket + 1..close].iter().collect();
    let href: String = chars[href_start..href_end].iter().collect();
    let position = href_end;
    if position < chars.len() && chars[position] == ')' {
        return Some((alt, href, position + 1));
    }
    let mut quote_start = position;
    while quote_start < chars.len() && is_py_space(chars[quote_start]) {
        quote_start += 1;
    }
    if quote_start > position && quote_start < chars.len() && chars[quote_start] == '"' {
        let mut quote_end = quote_start + 1;
        while quote_end < chars.len() && chars[quote_end] != '"' {
            quote_end += 1;
        }
        if quote_end < chars.len() && quote_end + 1 < chars.len() && chars[quote_end + 1] == ')' {
            return Some((alt, href, quote_end + 2));
        }
    }
    None
}

fn find_md_images(line: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut matches = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '!' && index + 1 < chars.len() && chars[index + 1] == '[' {
            if let Some((alt, href, end)) = match_md_target(&chars, index + 1) {
                matches.push((alt, href));
                index = end;
                continue;
            }
        }
        index += 1;
    }
    matches
}

fn find_md_links(line: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut matches = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '['
            && (index == 0 || chars[index - 1] != '!')
            && let Some((label, href, end)) = match_md_target(&chars, index)
        {
            matches.push((label, href));
            index = end;
            continue;
        }
        index += 1;
    }
    matches
}

/// The attributes of `([A-Za-z_:][A-Za-z0-9_.:-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')`.
fn parse_html_attrs(tag: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = tag.chars().collect();
    let mut attrs = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        if character.is_ascii_alphabetic() || character == '_' || character == ':' {
            let mut name_end = index + 1;
            while name_end < chars.len()
                && (chars[name_end].is_ascii_alphanumeric()
                    || matches!(chars[name_end], '_' | '.' | ':' | '-'))
            {
                name_end += 1;
            }
            let mut equals = name_end;
            while equals < chars.len() && is_py_space(chars[equals]) {
                equals += 1;
            }
            if equals < chars.len() && chars[equals] == '=' {
                equals += 1;
                while equals < chars.len() && is_py_space(chars[equals]) {
                    equals += 1;
                }
                if equals < chars.len() && (chars[equals] == '"' || chars[equals] == '\'') {
                    let quote = chars[equals];
                    let mut close = equals + 1;
                    while close < chars.len() && chars[close] != quote {
                        close += 1;
                    }
                    if close < chars.len() {
                        let name: String = chars[index..name_end]
                            .iter()
                            .collect::<String>()
                            .to_lowercase();
                        let value: String = chars[equals + 1..close].iter().collect();
                        attrs.push((name, value));
                        index = close + 1;
                        continue;
                    }
                }
            }
        }
        index += 1;
    }
    attrs
}

fn attr_value<'a>(attrs: &'a [(String, String)], name: &str) -> &'a str {
    attrs
        .iter()
        .rev()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
        .unwrap_or("")
}

/// The `<img>` tags of `_HTML_IMG_TAG_RE` (`<img\b[^>]*>`, any case), with
/// the attributes of `_parse_html_attrs`.
fn find_html_img_tags(line: &str) -> Vec<Vec<(String, String)>> {
    let chars: Vec<char> = line.chars().collect();
    let mut tags = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '<'
            && starts_with_ignore_case(&chars, index + 1, "img")
            && index + 4 <= chars.len()
        {
            let boundary = index + 4 == chars.len() || !is_word_py(chars[index + 4]);
            if boundary {
                let mut end = index + 4;
                while end < chars.len() && chars[end] != '>' {
                    end += 1;
                }
                if end < chars.len() {
                    let tag: String = chars[index..=end].iter().collect();
                    tags.push(parse_html_attrs(&tag));
                    index = end + 1;
                    continue;
                }
            }
        }
        index += 1;
    }
    tags
}

/// Replaces Markdown links (`\[([^\]]+)\]\([^)]+\)`) with their label.
fn replace_md_links_with_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '[' {
            let mut close = index + 1;
            while close < chars.len() && chars[close] != ']' {
                close += 1;
            }
            if close > index + 1 && close + 1 < chars.len() && chars[close + 1] == '(' {
                let mut end = close + 2;
                while end < chars.len() && chars[end] != ')' {
                    end += 1;
                }
                if end > close + 2 && end < chars.len() {
                    out.extend(&chars[index + 1..close]);
                    index = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// Removes HTML tags (`<[^>]+>`).
fn remove_html_tags(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '<' {
            let mut end = index + 1;
            while end < chars.len() && chars[end] != '>' {
                end += 1;
            }
            if end > index + 1 && end < chars.len() {
                index = end + 1;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// The heading text captured by `^(#{1,6})\s+(.+?)\s*#*\s*$`. Trailing `#`
/// and whitespace never survive the slug sanitising, so only the part after
/// the opening hashes matters.
fn heading_text(raw_line: &str) -> Option<String> {
    let chars: Vec<char> = raw_line.chars().collect();
    let mut hashes = 0;
    while hashes < chars.len() && chars[hashes] == '#' {
        hashes += 1;
    }
    if hashes == 0 || hashes > 6 {
        return None;
    }
    if hashes >= chars.len() || !is_py_space(chars[hashes]) {
        return None;
    }
    let mut start = hashes;
    while start < chars.len() && is_py_space(chars[start]) {
        start += 1;
    }
    Some(chars[start..].iter().collect())
}

fn sanitize_slug(lowered: &str) -> String {
    let kept: String = lowered
        .chars()
        .filter(|character| is_word_py(*character) || is_py_space(*character) || *character == '-')
        .collect();
    strip_py(&kept).replace(' ', "-")
}

/// GitHub-compatible heading anchor slugs of a Markdown text.
pub fn github_anchor_slugs(text: &str) -> HashSet<String> {
    let mut slugs = HashSet::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut in_fence = false;
    for raw_line in split_lines(text) {
        let stripped = strip_py(raw_line);
        if stripped.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let Some(heading) = heading_text(raw_line) else {
            continue;
        };
        let text = replace_md_links_with_text(&heading);
        let text = remove_html_tags(&text).replace('`', "");
        let base = sanitize_slug(&text.to_lowercase());
        if base.is_empty() {
            continue;
        }
        let count = *counts.get(&base).unwrap_or(&0);
        counts.insert(base.clone(), count + 1);
        let slug = if count == 0 {
            base
        } else {
            format!("{base}-{count}")
        };
        slugs.insert(slug);
    }
    slugs
}

/// Returns blocking errors for broken internal Markdown links, images and
/// anchors.
pub fn check_markdown_links(root: &Path) -> Vec<String> {
    let root = resolve_path(root);
    let mut slug_cache: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut errors = Vec::new();

    for (md, rel_md) in collect_files(&root, ".md") {
        if has_skipped_component(&md) {
            continue;
        }
        let text = read_text(&md);
        let parent = md.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut in_fence = false;
        for (index, line) in split_lines(&text).into_iter().enumerate() {
            let lineno = index + 1;
            if strip_py(line).starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let line_no_code = replace_code_spans(line, "");

            for (alt_raw, href_raw) in find_md_images(&line_no_code) {
                let alt_text = strip_py(&alt_raw);
                let raw_href = trim_angle(&href_raw);
                if alt_text.is_empty() {
                    errors.push(format!(
                        "{rel_md}:{lineno}: image {} is missing alt text.",
                        python_repr(&raw_href)
                    ));
                }
                if !raw_href.starts_with("http://")
                    && !raw_href.starts_with("https://")
                    && !raw_href.starts_with("data:")
                {
                    let file_part = raw_href.split('#').next().unwrap_or("");
                    let target = resolve_path(&parent.join(unquote(file_part)));
                    if !target.exists() {
                        errors.push(format!("{rel_md}:{lineno}: missing local image {raw_href}"));
                    }
                }
            }

            for attrs in find_html_img_tags(&line_no_code) {
                let src = strip_py(attr_value(&attrs, "src")).to_string();
                let alt_text = strip_py(attr_value(&attrs, "alt"));
                if alt_text.is_empty() {
                    let shown = if src.is_empty() { "(no src)" } else { &src };
                    errors.push(format!(
                        "{rel_md}:{lineno}: HTML <img> {shown} is missing non-empty alt text."
                    ));
                }
                if !src.is_empty()
                    && !src.starts_with("http://")
                    && !src.starts_with("https://")
                    && !src.starts_with("data:")
                    && !src.starts_with("//")
                {
                    let file_part = src
                        .split('#')
                        .next()
                        .unwrap_or("")
                        .split('?')
                        .next()
                        .unwrap_or("");
                    let target = resolve_path(&parent.join(unquote(file_part)));
                    if !target.exists() {
                        errors.push(format!("{rel_md}:{lineno}: missing local HTML image {src}"));
                    }
                }
            }

            for (_label, href_raw) in find_md_links(&line_no_code) {
                let href = trim_angle(&href_raw);
                if href.starts_with("http://")
                    || href.starts_with("https://")
                    || href.starts_with("mailto:")
                    || href.starts_with("file://")
                {
                    continue;
                }
                let mut parts = href.splitn(2, '#');
                let file_part = parts.next().unwrap_or("");
                let anchor = parts.next().unwrap_or("");
                let target = if file_part.is_empty() {
                    md.clone()
                } else {
                    resolve_path(&parent.join(unquote(file_part)))
                };
                if !target.exists() {
                    let skipped = target
                        .strip_prefix(&root)
                        .ok()
                        .and_then(|relative| relative.components().next())
                        .is_some_and(|component| {
                            matches!(
                                component,
                                Component::Normal(part) if part == "dist" || part == ".tmp"
                            )
                        });
                    if skipped {
                        continue;
                    }
                    errors.push(format!("{rel_md}:{lineno} -> missing {href}"));
                    continue;
                }
                if !anchor.is_empty() && target.is_file() && is_markdown_path(&target) {
                    let slugs = slug_cache
                        .entry(target.clone())
                        .or_insert_with(|| github_anchor_slugs(&read_text(&target)));
                    if !slugs.contains(anchor) {
                        let name = target
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        errors.push(format!(
                            "{rel_md}:{lineno} -> missing anchor #{anchor} in {name}"
                        ));
                    }
                }
            }
        }
    }
    errors
}

fn is_markdown_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.to_string_lossy().to_lowercase() == "md")
}

fn is_table_separator(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| matches!(character, '-' | ':' | '|' | ' '))
}

/// Ensures every fenced Mermaid diagram has written text in its section.
pub fn check_mermaid_equivalents(root: &Path) -> Vec<String> {
    let root = resolve_path(root);
    let mut errors = Vec::new();
    for (md, rel) in collect_files(&root, ".md") {
        if has_skipped_component(&md) {
            continue;
        }
        let text = read_text(&md);
        let lines = split_lines(&text);
        let mut in_mermaid = false;
        let mut mermaid_start = 0usize;
        let mut blocks: Vec<(usize, usize)> = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            let stripped = strip_py(line);
            if !in_mermaid && stripped.starts_with("```mermaid") {
                in_mermaid = true;
                mermaid_start = number;
            } else if in_mermaid && stripped.starts_with("```") {
                blocks.push((mermaid_start, number));
                in_mermaid = false;
            }
        }
        for (start, end) in blocks {
            let mut sec_start = 0usize;
            let mut index = start as isize - 2;
            while index >= 0 {
                if lstrip_py(lines[index as usize]).starts_with('#') {
                    sec_start = index as usize + 1;
                    break;
                }
                index -= 1;
            }
            let mut sec_end = lines.len();
            for (index, line) in lines.iter().enumerate().skip(end) {
                if lstrip_py(line).starts_with('#') {
                    sec_end = index;
                    break;
                }
            }
            let mut neighbors: Vec<&str> = Vec::new();
            if sec_start < start - 1 {
                neighbors.extend_from_slice(&lines[sec_start..start - 1]);
            }
            if end < sec_end {
                neighbors.extend_from_slice(&lines[end..sec_end]);
            }
            let cleaned: Vec<&str> = neighbors
                .into_iter()
                .map(strip_py)
                .filter(|line| {
                    !line.is_empty()
                        && !line.starts_with("```")
                        && !line.starts_with("<!--")
                        && !is_table_separator(line)
                })
                .collect();
            if cleaned.is_empty() {
                errors.push(format!(
                    "{rel}:{start}: Mermaid block lacks a nearby written text equivalent."
                ));
            }
        }
    }
    errors
}

/// The scheme, netloc and path of Python's `urllib.parse.urlsplit`.
fn urlsplit_parts(url: &str) -> (String, String, String) {
    let url: String = url
        .trim_start_matches(|character: char| (character as u32) <= 0x20)
        .chars()
        .filter(|character| !matches!(character, '\t' | '\r' | '\n'))
        .collect();
    let mut scheme = String::new();
    let mut rest: &str = &url;
    if let Some(colon) = rest.find(':') {
        if colon > 0 && rest.as_bytes()[0].is_ascii_alphabetic() {
            let prefix = &rest[..colon];
            if prefix.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
            }) {
                scheme = prefix.to_ascii_lowercase();
                rest = &rest[colon + 1..];
            }
        }
    }
    let mut netloc = String::new();
    if rest.starts_with("//") {
        let after = &rest[2..];
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        netloc = after[..end].to_string();
        rest = &after[end..];
    }
    let rest = match rest.find('#') {
        Some(position) => &rest[..position],
        None => rest,
    };
    let rest = match rest.find('?') {
        Some(position) => &rest[..position],
        None => rest,
    };
    (scheme, netloc, rest.to_string())
}

// ---------------------------------------------------------------------------
// The offline HTML surfaces (`site/*.html`)
// ---------------------------------------------------------------------------

fn is_tag_space(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r' | '\u{c}' | ' ')
}

#[derive(Default)]
struct HtmlInspector {
    references: Vec<(String, String, usize)>,
    missing_img_alts: Vec<usize>,
    svg_errors: Vec<usize>,
    figure_has_caption: Vec<bool>,
    hidden_stack: Vec<bool>,
    in_svg: bool,
    svg_line: usize,
    svg_has_label: bool,
    svg_has_title: bool,
    in_svg_title: bool,
    title_buf: String,
}

impl HtmlInspector {
    fn handle_starttag(&mut self, tag: &str, attrs: &[(String, String)], line: usize) {
        let is_hidden = attr_value(attrs, "aria-hidden").to_lowercase() == "true"
            || attr_value(attrs, "role").to_lowercase() == "presentation";
        let parent_hidden = self.hidden_stack.last().copied().unwrap_or(false);
        self.hidden_stack.push(parent_hidden || is_hidden);

        if tag == "figure" {
            self.figure_has_caption.push(false);
        } else if tag == "figcaption" {
            if let Some(last) = self.figure_has_caption.last_mut() {
                *last = true;
            }
        } else if tag == "img" {
            let src = strip_py(attr_value(attrs, "src")).to_string();
            if !src.is_empty() {
                self.references.push(("img".to_string(), src, line));
            }
            if strip_py(attr_value(attrs, "alt")).is_empty() {
                self.missing_img_alts.push(line);
            }
        } else if tag == "a" || tag == "link" {
            let href = strip_py(attr_value(attrs, "href")).to_string();
            if !href.is_empty() {
                self.references.push((tag.to_string(), href, line));
            }
        } else if tag == "script" {
            let src = strip_py(attr_value(attrs, "src")).to_string();
            if !src.is_empty() {
                self.references.push(("script".to_string(), src, line));
            }
        } else if tag == "svg" {
            self.in_svg = true;
            self.svg_line = line;
            let has_aria = !strip_py(attr_value(attrs, "aria-label")).is_empty()
                || !strip_py(attr_value(attrs, "aria-labelledby")).is_empty();
            self.svg_has_label = has_aria || *self.hidden_stack.last().unwrap_or(&false);
            self.svg_has_title = false;
        } else if self.in_svg && tag == "title" {
            self.in_svg_title = true;
            self.title_buf.clear();
        }
    }

    fn handle_data(&mut self, data: &str) {
        if self.in_svg_title {
            self.title_buf.push_str(data);
        }
    }

    fn handle_endtag(&mut self, tag: &str) {
        if tag == "title" && self.in_svg_title {
            if !strip_py(&self.title_buf).is_empty() {
                self.svg_has_title = true;
            }
            self.in_svg_title = false;
        } else if tag == "svg" && self.in_svg {
            let in_captioned_fig = self.figure_has_caption.last().copied().unwrap_or(false);
            if !(self.svg_has_label || self.svg_has_title || in_captioned_fig) {
                self.svg_errors.push(self.svg_line);
            }
            self.in_svg = false;
        } else if tag == "figure" {
            self.figure_has_caption.pop();
        }
        self.hidden_stack.pop();
    }
}

/// `locatetagend` of `html.parser`: the position after the closing `>` of a
/// start or end tag, or `None` when the tag is incomplete.
fn locate_tag_end(chars: &[char], start: usize) -> Option<usize> {
    let n = chars.len();
    let mut pos = start;
    if pos >= n || !chars[pos].is_ascii_alphabetic() {
        return None;
    }
    pos += 1;
    while pos < n && !is_tag_space(chars[pos]) && chars[pos] != '/' && chars[pos] != '>' {
        pos += 1;
    }
    while pos < n && (is_tag_space(chars[pos]) || chars[pos] == '/') {
        pos += 1;
    }
    loop {
        if pos == 0 || pos >= n {
            break;
        }
        let previous = chars[pos - 1];
        if !(previous == '"' || previous == '\'' || is_tag_space(previous) || previous == '/') {
            break;
        }
        let first = chars[pos];
        if is_tag_space(first) || first == '/' || first == '>' {
            break;
        }
        pos += 1;
        while pos < n
            && !is_tag_space(chars[pos])
            && chars[pos] != '/'
            && chars[pos] != '='
            && chars[pos] != '>'
        {
            pos += 1;
        }
        let save = pos;
        let mut q = pos;
        while q < n && is_tag_space(chars[q]) {
            q += 1;
        }
        if q < n && chars[q] == '=' {
            q += 1;
            while q < n && is_tag_space(chars[q]) {
                q += 1;
            }
            if q < n && (chars[q] == '\'' || chars[q] == '"') {
                let quote = chars[q];
                let mut close = q + 1;
                while close < n && chars[close] != quote {
                    close += 1;
                }
                pos = if close < n { close + 1 } else { save };
            } else {
                while q < n && !is_tag_space(chars[q]) && chars[q] != '>' {
                    q += 1;
                }
                pos = q;
            }
        } else {
            pos = save;
        }
        while pos < n && (is_tag_space(chars[pos]) || chars[pos] == '/') {
            pos += 1;
        }
    }
    if pos < n && chars[pos] == '>' {
        Some(pos + 1)
    } else {
        None
    }
}

fn parse_start_tag(
    chars: &[char],
    start: usize,
    line: usize,
    inspector: &mut HtmlInspector,
) -> Option<(usize, String)> {
    let endpos = locate_tag_end(chars, start + 1)?;
    let mut pos = start + 2;
    while pos < endpos && !is_tag_space(chars[pos]) && chars[pos] != '/' && chars[pos] != '>' {
        pos += 1;
    }
    let tag: String = chars[start + 1..pos]
        .iter()
        .collect::<String>()
        .to_lowercase();
    while pos < endpos {
        if is_tag_space(chars[pos])
            || (chars[pos] == '/' && !(pos + 1 < endpos && chars[pos + 1] == '>'))
        {
            pos += 1;
        } else {
            break;
        }
    }
    let mut attrs: Vec<(String, String)> = Vec::new();
    while pos < endpos {
        if pos == 0 {
            break;
        }
        let previous = chars[pos - 1];
        if !(previous == '"' || previous == '\'' || is_tag_space(previous) || previous == '/') {
            break;
        }
        let first = chars[pos];
        if is_tag_space(first) || first == '/' || first == '>' {
            break;
        }
        let name_start = pos;
        pos += 1;
        while pos < endpos
            && !is_tag_space(chars[pos])
            && chars[pos] != '/'
            && chars[pos] != '='
            && chars[pos] != '>'
        {
            pos += 1;
        }
        let name: String = chars[name_start..pos]
            .iter()
            .collect::<String>()
            .to_lowercase();
        let save = pos;
        let mut value = String::new();
        let mut q = pos;
        while q < endpos && is_tag_space(chars[q]) {
            q += 1;
        }
        if q < endpos && chars[q] == '=' {
            q += 1;
            while q < endpos && is_tag_space(chars[q]) {
                q += 1;
            }
            if q < endpos && (chars[q] == '\'' || chars[q] == '"') {
                let quote = chars[q];
                let mut close = q + 1;
                while close < endpos && chars[close] != quote {
                    close += 1;
                }
                if close < endpos {
                    let raw: String = chars[q + 1..close].iter().collect();
                    value = if raw.is_empty() {
                        raw
                    } else {
                        html_unescape(&raw)
                    };
                    pos = close + 1;
                } else {
                    pos = save;
                }
            } else {
                let value_start = q;
                while q < endpos && !is_tag_space(chars[q]) && chars[q] != '>' {
                    q += 1;
                }
                let raw: String = chars[value_start..q].iter().collect();
                value = if raw.is_empty() {
                    raw
                } else {
                    html_unescape(&raw)
                };
                pos = q;
            }
        } else {
            pos = save;
        }
        attrs.push((name, value));
        while pos < endpos {
            if is_tag_space(chars[pos])
                || (chars[pos] == '/' && !(pos + 1 < endpos && chars[pos + 1] == '>'))
            {
                pos += 1;
            } else {
                break;
            }
        }
    }
    let remainder: String = chars[pos..endpos].iter().collect();
    let end = strip_py(&remainder).to_string();
    if end != ">" && end != "/>" {
        let data: String = chars[start..endpos].iter().collect();
        inspector.handle_data(&data);
        return Some((endpos, String::new()));
    }
    if end == "/>" {
        inspector.handle_starttag(&tag, &attrs, line);
        inspector.handle_endtag(&tag);
    } else {
        inspector.handle_starttag(&tag, &attrs, line);
    }
    Some((endpos, tag))
}

fn parse_end_tag(chars: &[char], inspector: &mut HtmlInspector, start: usize) -> Option<usize> {
    let n = chars.len();
    let gt = find_char_from(chars, start + 2, '>')?;
    if start + 2 >= n || !chars[start + 2].is_ascii_alphabetic() {
        if start + 2 < n && chars[start + 2] == '>' {
            return Some(start + 3);
        }
        return Some(gt + 1);
    }
    let endpos = locate_tag_end(chars, start + 2)?;
    let mut pos = start + 3;
    while pos < endpos && !is_tag_space(chars[pos]) && chars[pos] != '/' && chars[pos] != '>' {
        pos += 1;
    }
    let tag: String = chars[start + 2..pos]
        .iter()
        .collect::<String>()
        .to_lowercase();
    inspector.handle_endtag(&tag);
    Some(endpos)
}

fn parse_comment(chars: &[char], start: usize) -> Option<usize> {
    let n = chars.len();
    let mut position = start + 4;
    while position < n {
        if chars[position] == '-' && position + 2 < n && chars[position + 1] == '-' {
            let mut q = position + 2;
            if q < n && chars[q] == '!' {
                q += 1;
            }
            if q < n && chars[q] == '>' {
                return Some(q + 1);
            }
        }
        position += 1;
    }
    let mut position = start + 4;
    while position < n {
        if chars[position] == '-' && position + 1 < n && chars[position + 1] == '>' {
            return Some(position + 2);
        }
        if chars[position] == '>' {
            return Some(position + 1);
        }
        position += 1;
    }
    None
}

fn parse_html_declaration(chars: &[char], start: usize) -> Option<usize> {
    let n = chars.len();
    if starts_with_ignore_case(chars, start, "<![CDATA[") {
        let mut position = start + 9;
        while position + 2 < n {
            if chars[position] == ']' && chars[position + 1] == ']' && chars[position + 2] == '>' {
                return Some(position + 3);
            }
            position += 1;
        }
        return None;
    }
    if starts_with_ignore_case(chars, start, "<!doctype") {
        return find_char_from(chars, start + 9, '>').map(|position| position + 1);
    }
    if starts_with_chars(chars, start, "<![") {
        return find_char_from(chars, start + 3, '>').map(|position| position + 1);
    }
    find_char_from(chars, start + 2, '>').map(|position| position + 1)
}

fn find_closing_tag(chars: &[char], from: usize, name: &str) -> Option<usize> {
    let wanted: Vec<char> = name.chars().collect();
    let n = chars.len();
    let mut index = from;
    while index < n {
        if chars[index] == '<'
            && index + 2 + wanted.len() <= n
            && chars[index + 1] == '/'
            && wanted.iter().enumerate().all(|(offset, character)| {
                chars[index + 2 + offset].eq_ignore_ascii_case(character)
            })
        {
            let after = index + 2 + wanted.len();
            if after < n
                && (is_tag_space(chars[after]) || chars[after] == '/' || chars[after] == '>')
            {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn inspect_html(text: &str) -> HtmlInspector {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut newline_prefix = vec![0usize; n + 1];
    for (index, character) in chars.iter().enumerate() {
        newline_prefix[index + 1] = newline_prefix[index] + usize::from(*character == '\n');
    }
    let mut inspector = HtmlInspector::default();
    let mut index = 0usize;
    let mut cdata: Option<(String, bool)> = None;

    while index < n {
        if let Some((name, escapable)) = cdata.clone() {
            let found = if name == "plaintext" {
                None
            } else {
                find_closing_tag(&chars, index, &name)
            };
            let Some(position) = found else {
                break;
            };
            if index < position {
                let slice: String = chars[index..position].iter().collect();
                let data = if escapable {
                    html_unescape(&slice)
                } else {
                    slice
                };
                inspector.handle_data(&data);
            }
            index = position;
        }

        let mut next_tag = index;
        while next_tag < n && chars[next_tag] != '<' {
            next_tag += 1;
        }
        if next_tag >= n {
            if cdata.is_none() {
                let slice: String = chars[index..n].iter().collect();
                inspector.handle_data(&html_unescape(&slice));
            }
            break;
        }
        if index < next_tag {
            let slice: String = chars[index..next_tag].iter().collect();
            let data = match &cdata {
                Some((_, false)) => slice,
                _ => html_unescape(&slice),
            };
            inspector.handle_data(&data);
        }
        index = next_tag;

        if index + 1 < n && chars[index + 1].is_ascii_alphabetic() {
            let line = newline_prefix[index] + 1;
            match parse_start_tag(&chars, index, line, &mut inspector) {
                Some((next, tag)) => {
                    index = next;
                    if !tag.is_empty() {
                        if matches!(
                            tag.as_str(),
                            "script"
                                | "style"
                                | "xmp"
                                | "iframe"
                                | "noembed"
                                | "noframes"
                                | "plaintext"
                        ) {
                            cdata = Some((tag, false));
                        } else if matches!(tag.as_str(), "textarea" | "title") {
                            cdata = Some((tag, true));
                        }
                    }
                }
                None => break,
            }
        } else if starts_with_chars(&chars, index, "</") {
            match parse_end_tag(&chars, &mut inspector, index) {
                Some(next) => {
                    cdata = None;
                    index = next;
                }
                None => break,
            }
        } else if starts_with_chars(&chars, index, "<!--") {
            match parse_comment(&chars, index) {
                Some(next) => index = next,
                None => break,
            }
        } else if starts_with_chars(&chars, index, "<?") {
            match find_char_from(&chars, index + 2, '>') {
                Some(position) => index = position + 1,
                None => break,
            }
        } else if starts_with_chars(&chars, index, "<!") {
            match parse_html_declaration(&chars, index) {
                Some(next) => index = next,
                None => break,
            }
        } else {
            inspector.handle_data("<");
            index += 1;
        }
    }
    inspector
}

fn replace_charref(value: u32) -> String {
    const WINDOWS_1252: [u32; 32] = [
        0x20ac, 0x81, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160,
        0x2039, 0x0152, 0x8d, 0x017d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013,
        0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0x9d, 0x017e, 0x0178,
    ];
    if value == 0 {
        return "\u{fffd}".to_string();
    }
    if value == 0x0d {
        return "\r".to_string();
    }
    if (0x80..=0x9f).contains(&value) {
        return char::from_u32(WINDOWS_1252[(value - 0x80) as usize])
            .unwrap_or('\u{fffd}')
            .to_string();
    }
    if (0xd800..=0xdfff).contains(&value) || value > 0x10ffff {
        return "\u{fffd}".to_string();
    }
    if matches!(value, 0x01..=0x08 | 0x0b | 0x0e..=0x1f | 0x7f)
        || (0xfdd0..=0xfdef).contains(&value)
        || matches!(value, 0xfffe | 0xffff)
        || ((0x1fffe..=0x10ffff).contains(&value) && (value & 0xffff) >= 0xfffe)
    {
        return String::new();
    }
    char::from_u32(value).unwrap_or('\u{fffd}').to_string()
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp;" | "amp" => "&",
        "lt;" | "lt" => "<",
        "gt;" | "gt" => ">",
        "quot;" | "quot" => "\"",
        "apos;" => "'",
        "nbsp;" | "nbsp" => "\u{a0}",
        "copy;" | "copy" => "\u{a9}",
        "reg;" | "reg" => "\u{ae}",
        "hellip;" => "\u{2026}",
        "mdash;" => "\u{2014}",
        "ndash;" => "\u{2013}",
        "lsquo;" => "\u{2018}",
        "rsquo;" => "\u{2019}",
        "ldquo;" => "\u{201c}",
        "rdquo;" => "\u{201d}",
        "euro;" => "\u{20ac}",
        "trade;" => "\u{2122}",
        "szlig;" => "\u{df}",
        "auml;" => "\u{e4}",
        "ouml;" => "\u{f6}",
        "uuml;" => "\u{fc}",
        "Auml;" => "\u{c4}",
        "Ouml;" => "\u{d6}",
        "Uuml;" => "\u{dc}",
        "middot;" => "\u{b7}",
        "bull;" => "\u{2022}",
        "times;" => "\u{d7}",
        "deg;" => "\u{b0}",
        _ => return None,
    })
}

/// Python's `html.unescape`: numeric and named character references, with the
/// HTML5 rules for invalid references.
fn html_unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::new();
    let mut index = 0;
    while index < n {
        if chars[index] != '&' {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        if index + 1 < n && chars[index + 1] == '#' {
            let mut cursor = index + 2;
            let hex = cursor < n && (chars[cursor] == 'x' || chars[cursor] == 'X');
            if hex {
                cursor += 1;
            }
            let digits_start = cursor;
            while cursor < n
                && if hex {
                    chars[cursor].is_ascii_hexdigit()
                } else {
                    chars[cursor].is_ascii_digit()
                }
            {
                cursor += 1;
            }
            if cursor > digits_start {
                let digits: String = chars[digits_start..cursor].iter().collect();
                let value =
                    u32::from_str_radix(&digits, if hex { 16 } else { 10 }).unwrap_or(u32::MAX);
                out.push_str(&replace_charref(value));
                if cursor < n && chars[cursor] == ';' {
                    cursor += 1;
                }
                index = cursor;
                continue;
            }
        }
        let mut cursor = index + 1;
        while cursor < n
            && cursor - (index + 1) < 32
            && !matches!(
                chars[cursor],
                '\t' | '\n' | '\u{c}' | ' ' | '<' | '&' | '#' | ';'
            )
        {
            cursor += 1;
        }
        if cursor > index + 1 {
            let end = if cursor < n && chars[cursor] == ';' {
                cursor + 1
            } else {
                cursor
            };
            let candidate: String = chars[index + 1..end].iter().collect();
            if let Some(decoded) = named_entity(&candidate) {
                out.push_str(decoded);
                index = end;
                continue;
            }
            let mut matched = false;
            let mut length = candidate.chars().count().saturating_sub(1);
            while length >= 2 {
                let prefix: String = chars[index + 1..index + 1 + length].iter().collect();
                if let Some(decoded) = named_entity(&prefix) {
                    out.push_str(decoded);
                    out.push_str(&chars[index + 1 + length..end].iter().collect::<String>());
                    matched = true;
                    break;
                }
                length -= 1;
            }
            if !matched {
                out.push('&');
                out.push_str(&candidate);
            }
            index = end;
            continue;
        }
        out.push('&');
        index += 1;
    }
    out
}

/// Verifies local assets, zero external CDNs and text equivalents in
/// `site/*.html`.
pub fn check_html_surfaces(root: &Path) -> Vec<String> {
    let root = resolve_path(root);
    let site_dir = root.join("site");
    if !site_dir.is_dir() {
        return Vec::new();
    }
    let mut errors = Vec::new();
    for (html_path, relative) in collect_files(&site_dir, ".html") {
        if has_skipped_component(&html_path) {
            continue;
        }
        let rel = format!("site/{relative}");
        let inspector = inspect_html(&read_text(&html_path));
        for line in &inspector.missing_img_alts {
            errors.push(format!(
                "{rel}:{line}: <img> is missing non-empty alt text."
            ));
        }
        for line in &inspector.svg_errors {
            errors.push(format!(
                "{rel}:{line}: <svg> needs aria-label, aria-labelledby, <title>, aria-hidden, or <figcaption>."
            ));
        }
        let parent = html_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        for (tag, reference, line) in &inspector.references {
            let (scheme, netloc, path) = urlsplit_parts(reference);
            if matches!(scheme.as_str(), "data" | "mailto" | "javascript") {
                continue;
            }
            if !scheme.is_empty() || !netloc.is_empty() {
                if tag != "a" {
                    errors.push(format!(
                        "{rel}:{line}: external asset forbidden in offline HTML: {reference}"
                    ));
                }
                continue;
            }
            if !path.is_empty() {
                let target_rel = unquote(&path);
                let local = parent.join(&target_rel);
                let fallback = root.join(&target_rel);
                if !local.exists() && !fallback.exists() {
                    errors.push(format!(
                        "{rel}:{line}: missing referenced local file {reference}"
                    ));
                }
            }
        }
    }
    errors
}

// ---------------------------------------------------------------------------
// Advisory readability review
// ---------------------------------------------------------------------------

/// `re.sub(r"https?://\S+", replacement, text)`.
fn replace_urls(text: &str, replacement: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        let prefix_length = if starts_with_chars(&chars, index, "https://") {
            Some(8)
        } else if starts_with_chars(&chars, index, "http://") {
            Some(7)
        } else {
            None
        };
        if let Some(length) = prefix_length {
            let mut end = index + length;
            while end < chars.len() && !is_py_space(chars[end]) {
                end += 1;
            }
            if end > index + length {
                out.push_str(replacement);
                index = end;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// `re.sub(r"!\[([^\]]*)\]\([^)]+\)", r"\1", text)`.
fn replace_md_images_with_alt(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '!' && index + 1 < chars.len() && chars[index + 1] == '[' {
            let mut close = index + 2;
            while close < chars.len() && chars[close] != ']' {
                close += 1;
            }
            if close + 1 < chars.len() && chars[close] == ']' && chars[close + 1] == '(' {
                let mut end = close + 2;
                while end < chars.len() && chars[end] != ')' {
                    end += 1;
                }
                if end > close + 2 && end < chars.len() {
                    out.extend(&chars[index + 2..close]);
                    index = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// `re.sub(r"<[^>]+>", " ", text)`.
fn replace_html_tags_with_space(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '<' {
            let mut end = index + 1;
            while end < chars.len() && chars[end] != '>' {
                end += 1;
            }
            if end > index + 1 && end < chars.len() {
                out.push(' ');
                index = end + 1;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn collapse_whitespace(text: &str) -> String {
    let mut out = String::new();
    let mut in_space = false;
    for character in text.chars() {
        if is_py_space(character) {
            if !in_space {
                out.push(' ');
                in_space = true;
            }
        } else {
            out.push(character);
            in_space = false;
        }
    }
    strip_py(&out).to_string()
}

/// `_strip_inline_markup` of the Python tool.
fn strip_inline_markup(text: &str) -> String {
    let text = replace_code_spans(text, " token ");
    let text = replace_urls(&text, " url ");
    let text = replace_md_images_with_alt(&text);
    let text = replace_md_links_with_text(&text);
    let text = replace_html_tags_with_space(&text);
    let text: String = text
        .chars()
        .filter(|character| !matches!(character, '*' | '_' | '~'))
        .collect();
    collapse_whitespace(&text)
}

fn count_words(text: &str) -> usize {
    let mut count = 0usize;
    let mut in_word = false;
    for character in text.chars() {
        let is_word = character.is_ascii_alphanumeric() || matches!(character, '\'' | '-');
        if is_word && !in_word {
            count += 1;
        }
        in_word = is_word;
    }
    count
}

/// `re.split(r"(?<=[.!?])\s+(?=[A-Z0-9`\"'])", clean)` with empty pieces
/// dropped.
fn split_sentences(clean: &str) -> Vec<String> {
    let chars: Vec<char> = clean.chars().collect();
    let mut pieces = Vec::new();
    let mut start = 0usize;
    let mut index = 0usize;
    while index < chars.len() {
        if is_py_space(chars[index]) {
            let run_start = index;
            while index < chars.len() && is_py_space(chars[index]) {
                index += 1;
            }
            if run_start > 0
                && matches!(chars[run_start - 1], '.' | '!' | '?')
                && index < chars.len()
                && (chars[index].is_ascii_uppercase()
                    || chars[index].is_ascii_digit()
                    || matches!(chars[index], '`' | '"' | '\''))
            {
                pieces.push(chars[start..run_start].iter().collect::<String>());
                start = index;
            }
            continue;
        }
        index += 1;
    }
    pieces.push(chars[start..].iter().collect::<String>());
    pieces
        .into_iter()
        .filter(|piece| !strip_py(piece).is_empty())
        .collect()
}

fn passive_participle(chars: &[char], start: usize) -> bool {
    let mut run_end = start;
    while run_end < chars.len() && chars[run_end].is_ascii_alphabetic() {
        run_end += 1;
    }
    if run_end - start >= 3 {
        let mut end = run_end;
        while end >= start + 3 {
            if chars[end - 2].eq_ignore_ascii_case(&'e')
                && chars[end - 1].eq_ignore_ascii_case(&'d')
                && follows_with_by(chars, end)
            {
                return true;
            }
            end -= 1;
        }
    }
    for word in [
        "written", "shown", "kept", "cleared", "stored", "sent", "run",
    ] {
        if starts_with_ignore_case(chars, start, word) && follows_with_by(chars, start + word.len())
        {
            return true;
        }
    }
    false
}

fn follows_with_by(chars: &[char], mut position: usize) -> bool {
    let n = chars.len();
    if position >= n || !is_py_space(chars[position]) {
        return false;
    }
    while position < n && is_py_space(chars[position]) {
        position += 1;
    }
    if !starts_with_ignore_case(chars, position, "by") {
        return false;
    }
    let after = position + 2;
    after >= n || !is_word_py(chars[after])
}

/// `_PASSIVE_RE`: `\b(?:is|are|was|were|be|been)\s+(?:[a-z]+ed|written|
/// shown|kept|cleared|stored|sent|run)\s+by\b`, case-insensitive.
fn has_passive(text: &str) -> bool {
    const KEYWORDS: [&str; 6] = ["is", "are", "was", "were", "be", "been"];
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    for index in 0..n {
        if !is_word_py(chars[index]) || (index > 0 && is_word_py(chars[index - 1])) {
            continue;
        }
        for keyword in KEYWORDS {
            if !starts_with_ignore_case(&chars, index, keyword) {
                continue;
            }
            let after_keyword = index + keyword.len();
            if after_keyword >= n || !is_py_space(chars[after_keyword]) {
                continue;
            }
            let mut second = after_keyword;
            while second < n && is_py_space(chars[second]) {
                second += 1;
            }
            if second < n && passive_participle(&chars, second) {
                return true;
            }
        }
    }
    false
}

/// `_ORDERED_STEP_RE`: `^\s*\d+\.\s+(.+)$` on the raw line.
fn ordered_step_group(raw: &str) -> Option<String> {
    let chars: Vec<char> = raw.chars().collect();
    let n = chars.len();
    let mut index = 0;
    while index < n && is_py_space(chars[index]) {
        index += 1;
    }
    let digits_start = index;
    while index < n && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == digits_start || index >= n || chars[index] != '.' {
        return None;
    }
    index += 1;
    let whitespace_start = index;
    while index < n && is_py_space(chars[index]) {
        index += 1;
    }
    if index == whitespace_start {
        return None;
    }
    let group = if index < n {
        chars[index..].iter().collect()
    } else {
        chars[n - 1..].iter().collect()
    };
    Some(group)
}

fn flush_steps(
    rel: &str,
    step_streak: &mut usize,
    step_streak_start: &mut usize,
    suggestions: &mut Vec<Suggestion>,
) {
    if *step_streak > 6 {
        suggestions.push(Suggestion {
            path: rel.to_string(),
            line: *step_streak_start,
            rule: "advisory.procedure_too_long",
            message: format!(
                "Numbered procedure has {} consecutive steps (target <= 6).",
                *step_streak
            ),
        });
    }
    *step_streak = 0;
    *step_streak_start = 0;
}

fn flush_paragraph(
    rel: &str,
    para_lines: &mut Vec<(usize, String)>,
    suggestions: &mut Vec<Suggestion>,
) {
    if para_lines.is_empty() {
        return;
    }
    let start_line = para_lines[0].0;
    let joined = para_lines
        .iter()
        .map(|(_, text)| text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let clean = strip_inline_markup(&joined);
    if clean.is_empty() {
        para_lines.clear();
        return;
    }
    let sentences = split_sentences(&clean);
    let para_words = count_words(&clean);
    if sentences.len() > 6 || para_words > 90 {
        suggestions.push(Suggestion {
            path: rel.to_string(),
            line: start_line,
            rule: "advisory.paragraph_too_long",
            message: format!(
                "Paragraph has {} sentences / {} words (target <= 6 sentences, <= 90 words).",
                sentences.len(),
                para_words
            ),
        });
    }
    for sentence in &sentences {
        let words = count_words(sentence);
        if words > 25 {
            suggestions.push(Suggestion {
                path: rel.to_string(),
                line: start_line,
                rule: "advisory.sentence_too_long",
                message: format!("Descriptive sentence has {words} words (target <= 25)."),
            });
            break;
        }
    }
    para_lines.clear();
}

/// Returns non-blocking readability hints with file and line locations.
pub fn advisory_suggestions(root: &Path) -> Vec<Suggestion> {
    let root = resolve_path(root);
    let mut suggestions = Vec::new();

    for (md, rel) in collect_files(&root, ".md") {
        if has_skipped_component(&md) {
            continue;
        }
        let name = md
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if ADVISORY_SKIP_FILES.contains(&name.as_str()) {
            continue;
        }
        let text = read_text(&md);
        let lines = split_lines(&text);
        let mut in_fence = false;
        let mut in_frontmatter = lines.first().is_some_and(|line| strip_py(line) == "---");
        let mut para_lines: Vec<(usize, String)> = Vec::new();
        let mut step_streak = 0usize;
        let mut step_streak_start = 0usize;

        for (index, raw) in lines.iter().enumerate() {
            let lineno = index + 1;
            let stripped = strip_py(raw);
            if in_frontmatter {
                if lineno > 1 && stripped == "---" {
                    in_frontmatter = false;
                }
                continue;
            }
            if stripped.contains("<!-- project-bug-log -->") {
                flush_paragraph(&rel, &mut para_lines, &mut suggestions);
                flush_steps(
                    &rel,
                    &mut step_streak,
                    &mut step_streak_start,
                    &mut suggestions,
                );
                break;
            }
            if stripped.starts_with("```") {
                flush_paragraph(&rel, &mut para_lines, &mut suggestions);
                flush_steps(
                    &rel,
                    &mut step_streak,
                    &mut step_streak_start,
                    &mut suggestions,
                );
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            if stripped.is_empty()
                || stripped.starts_with('#')
                || stripped.starts_with('|')
                || stripped.starts_with('>')
                || stripped.starts_with("<!--")
                || stripped.starts_with("---")
                || stripped.starts_with("<details")
                || stripped.starts_with("</details")
                || stripped.starts_with("<summary")
            {
                flush_paragraph(&rel, &mut para_lines, &mut suggestions);
                if stripped.starts_with('#') {
                    flush_steps(
                        &rel,
                        &mut step_streak,
                        &mut step_streak_start,
                        &mut suggestions,
                    );
                }
                continue;
            }

            let clean_bullet: String;
            if let Some(group) = ordered_step_group(raw) {
                flush_paragraph(&rel, &mut para_lines, &mut suggestions);
                if step_streak == 0 {
                    step_streak_start = lineno;
                }
                step_streak += 1;
                clean_bullet = strip_inline_markup(&group);
                let words = count_words(&clean_bullet);
                if words > 20 {
                    suggestions.push(Suggestion {
                        path: rel.clone(),
                        line: lineno,
                        rule: "advisory.step_too_long",
                        message: format!("Instruction step has {words} words (target <= 20)."),
                    });
                }
            } else if stripped.starts_with("- ") || stripped.starts_with("* ") {
                flush_paragraph(&rel, &mut para_lines, &mut suggestions);
                flush_steps(
                    &rel,
                    &mut step_streak,
                    &mut step_streak_start,
                    &mut suggestions,
                );
                let rest: String = stripped.chars().skip(2).collect();
                clean_bullet = strip_inline_markup(&rest);
            } else {
                flush_steps(
                    &rel,
                    &mut step_streak,
                    &mut step_streak_start,
                    &mut suggestions,
                );
                clean_bullet = strip_inline_markup(stripped);
                para_lines.push((lineno, stripped.to_string()));
            }

            if has_passive(&clean_bullet) {
                suggestions.push(Suggestion {
                    path: rel.clone(),
                    line: lineno,
                    rule: "advisory.passive_voice",
                    message: "Consider active voice.".to_string(),
                });
            }
        }

        flush_paragraph(&rel, &mut para_lines, &mut suggestions);
        flush_steps(
            &rel,
            &mut step_streak,
            &mut step_streak_start,
            &mut suggestions,
        );
    }
    suggestions
}
