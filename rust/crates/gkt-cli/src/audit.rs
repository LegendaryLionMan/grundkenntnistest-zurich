//! `gkt audit` — the port of `tools/security_audit.py`.
//!
//! The scanner reports secrets, private keys and hardcoded personal user paths
//! in the files of a repository. Findings name the rule, the relative file and
//! the line only: the matched text is never stored or printed, so CI logs and
//! chat transcripts stay clean.
//!
//! The patterns of the Python tool are regular expressions; here they are
//! written out, with the semantics of Python's `re` kept: `\b` at both ends of
//! a token with a backtracking repetition behind it, `\s` including the four
//! separator characters, `re.IGNORECASE` for the Windows rule, the negative
//! lookbehinds of the path rules and the non-overlapping order of `finditer`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Options of `gkt audit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditOptions {
    pub root: PathBuf,
    pub quiet: bool,
}

/// The rules of the scanner, in the order in which they are applied per line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    ApiKeyOrToken,
    PrivateKeyBlock,
    CredentialedDbUri,
    WindowsUserPath,
    MacosUserPath,
    LinuxUserPath,
}

impl Rule {
    /// The identifier of the rule, as `tools/security_audit.py` uses it.
    pub fn id(self) -> &'static str {
        match self {
            Rule::ApiKeyOrToken => "api_key_or_token",
            Rule::PrivateKeyBlock => "private_key_block",
            Rule::CredentialedDbUri => "credentialed_db_uri",
            Rule::WindowsUserPath => "hardcoded_windows_user_path",
            Rule::MacosUserPath => "hardcoded_macos_user_path",
            Rule::LinuxUserPath => "hardcoded_linux_user_path",
        }
    }

    /// The label of the rule in a report line.
    pub fn label(self) -> &'static str {
        match self {
            Rule::ApiKeyOrToken => "api_key_or_token (API key or access token)",
            Rule::PrivateKeyBlock => "private_key_block (PEM private key)",
            Rule::CredentialedDbUri => "credentialed_db_uri (database URL with a password)",
            Rule::WindowsUserPath => "hardcoded_windows_user_path",
            Rule::MacosUserPath => "hardcoded_macos_user_path",
            Rule::LinuxUserPath => "hardcoded_linux_user_path",
        }
    }
}

/// One finding: the rule, the relative file and the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub rule: Rule,
}

/// Directories that are never scanned.
pub const SKIP_DIRS: [&str; 11] = [
    ".git",
    "__pycache__",
    ".pytest_cache",
    ".venv",
    "venv",
    "dist",
    "build",
    "qa_screenshots",
    "node_modules",
    ".meta",
    ".tmp",
];

/// File types that are never scanned.
pub const SKIP_EXTENSIONS: [&str; 19] = [
    ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".bmp", ".mp3", ".wav", ".flac", ".mp4",
    ".mov", ".webm", ".db", ".db-wal", ".db-shm", ".pyc", ".woff", ".woff2",
];

/// User names that are placeholders, not personal paths.
pub const ALLOWED_PLACEHOLDER_USERS: [&str; 13] = [
    "<user>",
    "<username>",
    "user",
    "username",
    "yourname",
    "your-user",
    "alice",
    "bob",
    "runner",
    "vscode",
    "codespace",
    "developer",
    "...",
];

/// The three content rules, in the order of the Python patterns.
const CONTENT_RULES: [Rule; 3] = [
    Rule::ApiKeyOrToken,
    Rule::PrivateKeyBlock,
    Rule::CredentialedDbUri,
];

/// The three path rules, in the order of the Python patterns.
const PATH_RULES: [Rule; 3] = [
    Rule::WindowsUserPath,
    Rule::MacosUserPath,
    Rule::LinuxUserPath,
];

/// The body of a token alternative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyClass {
    /// `[A-Za-z0-9_-]`
    Token,
    /// `[A-Za-z0-9_]`
    Underscore,
    /// `[A-Z0-9]`
    Aws,
}

impl BodyClass {
    fn contains(self, character: char) -> bool {
        match self {
            BodyClass::Token => {
                character.is_ascii_alphanumeric() || character == '_' || character == '-'
            }
            BodyClass::Underscore => character.is_ascii_alphanumeric() || character == '_',
            BodyClass::Aws => character.is_ascii_uppercase() || character.is_ascii_digit(),
        }
    }
}

/// The alternatives of the token pattern: prefix, body class, number of body
/// characters and whether that number is exact.
const TOKEN_SHAPES: [(&str, BodyClass, usize, bool); 13] = [
    ("sk-", BodyClass::Token, 20, false),
    ("sk-or-", BodyClass::Token, 20, false),
    ("sk-proj-", BodyClass::Token, 20, false),
    ("ghp_", BodyClass::Underscore, 20, false),
    ("gho_", BodyClass::Underscore, 20, false),
    ("ghu_", BodyClass::Underscore, 20, false),
    ("ghs_", BodyClass::Underscore, 20, false),
    ("ghr_", BodyClass::Underscore, 20, false),
    ("github_pat_", BodyClass::Underscore, 20, false),
    ("AIzaSy", BodyClass::Token, 20, false),
    ("xai-", BodyClass::Token, 20, false),
    ("AKIA", BodyClass::Aws, 16, true),
    ("ASIA", BodyClass::Aws, 16, true),
];

/// The optional kind of a PEM private key header.
const KEY_KINDS: [&str; 6] = ["", "RSA ", "EC ", "OPENSSH ", "DSA ", "PGP "];

/// The schemes of a database URL with a password.
const DB_SCHEMES: [&str; 5] = ["postgres", "postgresql", "mongodb", "redis", "mysql"];

/// `\w` of Python: a letter, a digit or an underscore.
fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// `\s` of Python: the Unicode whitespace plus the four separator characters.
fn is_space(character: char) -> bool {
    character.is_whitespace() || matches!(character, '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{1f}')
}

/// The lowercase of a character, the way `re` compares it with `re.IGNORECASE`.
fn simple_lower(character: char) -> char {
    match character {
        '\u{0130}' => 'i',
        '\u{212a}' => 'k',
        _ => {
            let mut lower = character.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(first), None) => first,
                _ => character,
            }
        }
    }
}

/// The character in front of a byte position.
fn char_before(line: &str, index: usize) -> Option<char> {
    line[..index].chars().next_back()
}

/// `\b` at a byte position: exactly one of the two neighbours is a word
/// character.
fn is_boundary_at(line: &str, index: usize) -> bool {
    let before = char_before(line, index).is_some_and(is_word);
    let after = line[index..].chars().next().is_some_and(is_word);
    before != after
}

/// Whether the text starts at the position.
fn starts_with_at(chars: &[char], start: usize, text: &str) -> bool {
    text.chars()
        .enumerate()
        .all(|(offset, wanted)| chars.get(start + offset) == Some(&wanted))
}

/// Whether the text starts at the position, ignoring the case the way
/// `re.IGNORECASE` does.
fn starts_with_ignoring_case(chars: &[char], start: usize, text: &str) -> bool {
    text.chars().enumerate().all(|(offset, wanted)| {
        chars
            .get(start + offset)
            .is_some_and(|found| simple_lower(*found) == simple_lower(wanted))
    })
}

/// The lines of a text, the way `str.splitlines()` cuts them: on `\n`, `\r`,
/// `\r\n`, `\v`, `\f`, the three separators, `\u{85}`, `\u{2028}` and
/// `\u{2029}`, without a trailing empty line for a trailing separator.
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut characters = text.char_indices().peekable();
    while let Some((position, character)) = characters.next() {
        if !matches!(
            character,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            continue;
        }
        lines.push(&text[start..position]);
        let mut next = position + character.len_utf8();
        if character == '\r' && characters.peek().map(|(_, next)| *next) == Some('\n') {
            if let Some((following, _)) = characters.next() {
                next = following + 1;
            }
        }
        start = next;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// The text of a file read as UTF-8 with invalid bytes dropped.
pub fn decode_utf8_ignore(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                if valid > 0 {
                    if let Ok(prefix) = std::str::from_utf8(&rest[..valid]) {
                        text.push_str(prefix);
                    }
                }
                let skipped = error.error_len().unwrap_or(rest.len() - valid);
                rest = &rest[(valid + skipped).min(rest.len())..];
            }
        }
    }
    text
}

/// Whether the run behind a prefix ends in a word boundary at a length the
/// rule accepts: the minimum length for the two identifiers with an exact
/// length, any length from the minimum up to the end of the run otherwise.
///
/// The run is walked once and the walk stops at the first boundary that
/// counts, so a long run behind a false alarm costs a few characters instead
/// of the whole line.
fn token_run_hit(
    line: &str,
    body_start: usize,
    class: BodyClass,
    minimum: usize,
    exact: bool,
) -> bool {
    let mut before = char_before(line, body_start);
    let mut length = 0usize;
    let mut rest = &line[body_start..];
    loop {
        let mut characters = rest.chars();
        let after = characters.next();
        if length >= minimum {
            if before.is_some_and(is_word) != after.is_some_and(is_word) {
                return true;
            }
            if exact {
                /* Only the minimum length counts, and it has been checked. */
                return false;
            }
        }
        match after {
            Some(character) if class.contains(character) => {
                before = Some(character);
                length += 1;
                rest = characters.as_str();
            }
            _ => return false,
        }
    }
}

/// Whether a line contains an API key or an access token.
///
/// The prefixes are looked up with the substring search of the standard
/// library and only their occurrences are inspected, so a line of many
/// megabytes costs a few passes instead of one per position.
pub fn has_api_key_or_token(line: &str) -> bool {
    for (prefix, class, minimum, exact) in TOKEN_SHAPES {
        for (start, _) in line.match_indices(prefix) {
            if !is_boundary_at(line, start) {
                continue;
            }
            if token_run_hit(line, start + prefix.len(), class, minimum, exact) {
                return true;
            }
        }
    }
    false
}

/// Whether a line contains the header of a PEM private key.
pub fn has_private_key_block(line: &str) -> bool {
    if !line.contains("PRIVATE KEY-----") {
        return false;
    }
    let chars: Vec<char> = line.chars().collect();
    let head = "-----BEGIN ";
    for start in 0..chars.len() {
        if !starts_with_at(&chars, start, head) {
            continue;
        }
        let after = start + head.chars().count();
        for kind in KEY_KINDS {
            if starts_with_at(&chars, after, kind)
                && starts_with_at(&chars, after + kind.chars().count(), "PRIVATE KEY-----")
            {
                return true;
            }
        }
    }
    false
}

/// The characters that end the user part of a database URL.
fn is_user_delimiter(character: char) -> bool {
    character == '"' || character == '\'' || is_space(character)
}

/// Whether a line contains a database URL with a password.
pub fn has_credentialed_db_uri(line: &str) -> bool {
    if !line.contains("://") || !DB_SCHEMES.iter().any(|scheme| line.contains(scheme)) {
        return false;
    }
    let chars: Vec<char> = line.chars().collect();
    for scheme in DB_SCHEMES {
        for start in 0..chars.len() {
            if !starts_with_at(&chars, start, scheme) {
                continue;
            }
            let after = start + scheme.chars().count();
            if !starts_with_at(&chars, after, "://") {
                continue;
            }
            /* The user: everything up to a quote or a space. */
            let run_start = after + 3;
            let mut run_end = run_start;
            while run_end < chars.len() && !is_user_delimiter(chars[run_end]) {
                run_end += 1;
            }
            /* The colon needs at least one character of the user in front. */
            for colon in (run_start + 1)..run_end {
                if chars[colon] != ':' {
                    continue;
                }
                /* The password: at least one character, then the host marker. */
                let mut index = colon + 1;
                while index < chars.len() && chars[index] != '@' && !is_space(chars[index]) {
                    index += 1;
                }
                if index < chars.len() && chars[index] == '@' && index >= colon + 2 {
                    return true;
                }
            }
        }
    }
    false
}

/// `\\{1,2}|/` — two backslashes when there are two, otherwise one, or a slash.
fn separator_len(chars: &[char], index: usize) -> Option<usize> {
    match chars.get(index) {
        Some('\\') => {
            if chars.get(index + 1) == Some(&'\\') {
                Some(2)
            } else {
                Some(1)
            }
        }
        Some('/') => Some(1),
        _ => None,
    }
}

/// The user segment: everything up to a slash, a space or a closing mark.
fn take_segment(chars: &[char], start: usize, stop_at_backslash: bool) -> usize {
    let mut end = start;
    while end < chars.len() {
        let character = chars[end];
        if character == '/' || is_space(character) {
            break;
        }
        if matches!(character, '"' | '\'' | '`' | '<' | '>' | ')' | ']') {
            break;
        }
        if stop_at_backslash && character == '\\' {
            break;
        }
        end += 1;
    }
    end
}

/// The match of the Windows rule at a position: the drive letter, the colon,
/// one or two backslashes or a slash, `Users` in any case, again a separator
/// and the user segment.
fn match_windows(chars: &[char], index: usize) -> Option<(usize, usize)> {
    if !simple_lower(chars[index]).is_ascii_alphabetic() {
        return None;
    }
    if chars.get(index + 1) != Some(&':') {
        return None;
    }
    let users_start = index + 2 + separator_len(chars, index + 2)?;
    if !starts_with_ignoring_case(chars, users_start, "users") {
        return None;
    }
    let segment_start = users_start + 5 + separator_len(chars, users_start + 5)?;
    let end = take_segment(chars, segment_start, true);
    if end == segment_start {
        return None;
    }
    Some((segment_start, end))
}

/// The match of the macOS rule: `/Users/` with no letter, digit, underscore or
/// colon in front of it.
fn match_macos(chars: &[char], index: usize) -> Option<(usize, usize)> {
    if !starts_with_at(chars, index, "/Users/") {
        return None;
    }
    if index > 0 {
        let before = chars[index - 1];
        if before.is_ascii_alphanumeric() || before == '_' || before == ':' {
            return None;
        }
    }
    let segment_start = index + 7;
    let end = take_segment(chars, segment_start, false);
    if end == segment_start {
        return None;
    }
    Some((segment_start, end))
}

/// The match of the Linux rule: `/home/` with no letter, digit or underscore
/// in front of it — a colon in front of it is allowed.
fn match_linux(chars: &[char], index: usize) -> Option<(usize, usize)> {
    if !starts_with_at(chars, index, "/home/") {
        return None;
    }
    if index > 0 {
        let before = chars[index - 1];
        if before.is_ascii_alphanumeric() || before == '_' {
            return None;
        }
    }
    let segment_start = index + 6;
    let end = take_segment(chars, segment_start, false);
    if end == segment_start {
        return None;
    }
    Some((segment_start, end))
}

/// Whether a line can hold a match of a path rule at all. Every rule needs
/// its literal marker, so a line without it is skipped before its characters
/// are collected — that is what the scan spends its time on otherwise.
fn may_contain_path_rule(line: &str, rule: Rule) -> bool {
    match rule {
        Rule::MacosUserPath => line.contains("/Users/"),
        Rule::LinuxUserPath => line.contains("/home/"),
        _ => {
            /* The Windows rule compares `users` without case; a line that is
            not ASCII is left to the exact matcher. */
            if !line.is_ascii() {
                return true;
            }
            let bytes = line.as_bytes();
            bytes.contains(&b':')
                && bytes
                    .windows(5)
                    .any(|window| window.eq_ignore_ascii_case(b"users"))
        }
    }
}

/// The user segments of every match of a path rule, in order and without
/// overlaps, the way `finditer` walks a line.
pub fn user_segments(line: &str, rule: Rule) -> Vec<String> {
    if !PATH_RULES.contains(&rule) || !may_contain_path_rule(line, rule) {
        return Vec::new();
    }
    let chars: Vec<char> = line.chars().collect();
    let mut segments = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let found = match rule {
            Rule::WindowsUserPath => match_windows(&chars, index),
            Rule::MacosUserPath => match_macos(&chars, index),
            _ => match_linux(&chars, index),
        };
        match found {
            Some((segment_start, end)) => {
                segments.push(chars[segment_start..end].iter().collect());
                index = end;
            }
            None => index += 1,
        }
    }
    segments
}

/// Whether a user segment is an accepted placeholder.
pub fn is_allowed_user(segment: &str) -> bool {
    let trimmed = segment.trim_matches(is_space);
    let stripped = trimmed.trim_matches(|character| matches!(character, '.' | ',' | ';' | ':'));
    if stripped.starts_with('<') {
        return true;
    }
    let lower = stripped.to_lowercase();
    ALLOWED_PLACEHOLDER_USERS.contains(&lower.as_str())
}

/// The findings of one text.
pub fn scan_text(text: &str, file: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, line) in split_lines(text).into_iter().enumerate() {
        let number = index + 1;
        for rule in CONTENT_RULES {
            let hit = match rule {
                Rule::ApiKeyOrToken => has_api_key_or_token(line),
                Rule::PrivateKeyBlock => has_private_key_block(line),
                _ => has_credentialed_db_uri(line),
            };
            if hit {
                findings.push(Finding {
                    file: file.to_string(),
                    line: number,
                    rule,
                });
            }
        }
        for rule in PATH_RULES {
            for segment in user_segments(line, rule) {
                if is_allowed_user(&segment) {
                    continue;
                }
                findings.push(Finding {
                    file: file.to_string(),
                    line: number,
                    rule,
                });
                break;
            }
        }
    }
    findings
}

/// The suffix of a file name, lowercased, the way `PurePath.suffix` reads it.
fn suffix_of(name: &str) -> String {
    match name.rfind('.') {
        Some(position) if position > 0 && position + 1 < name.len() => {
            name[position..].to_lowercase()
        }
        _ => String::new(),
    }
}

/// Whether a file is never scanned.
fn is_skipped_name(name: &str) -> bool {
    let suffix = suffix_of(name);
    SKIP_EXTENSIONS.contains(&suffix.as_str())
}

/// The findings of a repository, with an explicit list of candidate files.
pub fn scan_with(root: &Path, list: &dyn Fn(&Path) -> Vec<PathBuf>) -> Vec<Finding> {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut findings = Vec::new();
    for path in list(&root) {
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        if is_skipped_name(&name.to_string_lossy()) {
            continue;
        }
        let resolved = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let Ok(relative) = resolved.strip_prefix(&root) else {
            continue;
        };
        let parts: Vec<String> = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().to_string())
            .collect();
        if parts.iter().any(|part| SKIP_DIRS.contains(&part.as_str())) {
            continue;
        }
        let relative_path = parts.join("/");
        /* The Python tool skips its own file: its patterns look like findings. */
        if relative_path == "tools/security_audit.py" {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        findings.extend(scan_text(&decode_utf8_ignore(&bytes), &relative_path));
    }
    findings
}

/// The tracked and untracked files of the repository, as Git lists them.
fn git_files(root: &Path) -> Option<Vec<PathBuf>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let files: Vec<PathBuf> = split_lines(&text)
        .into_iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| root.join(line))
        .collect();
    if files.is_empty() {
        return None;
    }
    Some(files)
}

/// Every file of the tree, in a stable order.
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        for path in paths {
            match fs::metadata(&path) {
                Ok(metadata) if metadata.is_dir() => directories.push(path),
                Ok(metadata) if metadata.is_file() => files.push(path),
                _ => {}
            }
        }
    }
    files.sort();
    files
}

/// The findings of a repository: the tracked and untracked files of Git, or
/// every file of the tree when there is no repository.
pub fn scan(root: &Path) -> Vec<Finding> {
    scan_with(root, &|root| {
        if root.join(".git").exists() {
            if let Some(files) = git_files(root) {
                return files;
            }
        }
        walk(root)
    })
}

/// One report line: the rule label, the relative path and the line number.
pub fn format_finding(finding: &Finding) -> String {
    format!(
        "  [{}] {}:{}",
        finding.rule.label(),
        finding.file,
        finding.line
    )
}

/// The complete output of the audit.
pub fn render(findings: &[Finding], quiet: bool) -> String {
    if findings.is_empty() {
        if quiet {
            return String::new();
        }
        return "SECURITY AUDIT PASSED: 0 secrets, private keys, or hardcoded user paths found.\n"
            .to_string();
    }
    let mut report = format!("SECURITY AUDIT FAILED ({} finding(s)):\n", findings.len());
    for finding in findings {
        report.push_str(&format_finding(finding));
        report.push('\n');
    }
    report.push_str("The matched text is not shown: open each file at that line to review it.\n");
    report
}

/// The console text of the audit, with the platform line endings of Python's
/// `print()`.
pub fn render_text(findings: &[Finding], quiet: bool) -> String {
    platform_newlines(&render(findings, quiet))
}

fn platform_newlines(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

/// The exit code: 1 with findings, 0 without.
pub fn exit_code(findings: &[Finding]) -> i32 {
    if findings.is_empty() { 0 } else { 1 }
}

/// The repository root used when no `--root` is given: the nearest directory
/// with a `.git` entry above the working directory, or the working directory.
pub fn default_root() -> PathBuf {
    let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut directory = current.as_path();
    loop {
        if directory.join(".git").exists() {
            return directory.to_path_buf();
        }
        match directory.parent() {
            Some(parent) => directory = parent,
            None => return current.clone(),
        }
    }
}
