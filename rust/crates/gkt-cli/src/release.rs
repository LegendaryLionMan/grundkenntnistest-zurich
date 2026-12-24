//! `gkt release` — the port of `tools/auto_release.py`.
//!
//! The tool bumps the project version from the pull requests merged since the
//! last release tag, rewrites the version fields, rolls the CHANGELOG and
//! runs the project's `after_bump` commands. It also guards against version
//! changes from other pull requests, reads one value of `tools/release.json`,
//! checks a release tag against every version field and prints the CHANGELOG
//! section of a version. `tools/auto_release.py` stays the reference.
//!
//! The JSON plan printed by `prepare` is byte-comparable with Python's
//! `json.dumps(plan, ensure_ascii=False)`: keys keep their order, entries are
//! separated by `", "` and `": "`, and non-ASCII text stays unescaped.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use gkt_core::json::{self, Value};

use crate::regex;

/// Accepted values of `--bump`.
pub const BUMPS: [&str; 4] = ["auto", "patch", "minor", "major"];

const SEMVER: &str = r"(\d+\.\d+\.\d+)";

const MONTHS_PT: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

/// The sub-commands of `gkt release`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseCommand {
    Prepare {
        repo: String,
        bump: String,
        root: PathBuf,
    },
    Guard {
        base: String,
        root: PathBuf,
    },
    Get {
        key: String,
        root: PathBuf,
    },
    CheckTag {
        tag: String,
        root: PathBuf,
    },
    Notes {
        version: String,
        root: PathBuf,
    },
}

/// What one release run printed and returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseOutcome {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl ReleaseOutcome {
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
    if !cfg!(windows) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
                out.push_str("\r\n");
            } else {
                out.push('\r');
            }
        } else if ch == '\n' {
            out.push_str("\r\n");
        } else {
            out.push(ch);
        }
    }
    out
}

/// A pull request number and title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pr {
    pub number: i64,
    pub title: String,
}

/// The date fields (`date`, `date_de`, `date_pt`) of one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateFields {
    pub date: String,
    pub date_de: String,
    pub date_pt: String,
}

/// The `changelog` block of `tools/release.json` with the defaults merged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changelog {
    pub path: String,
    pub unreleased: String,
    pub heading: String,
    pub changes_heading: String,
    pub pr_heading: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct VersionFile {
    path: String,
    pattern: String,
}

/// The merged configuration: the defaults in their order, overridden by
/// `tools/release.json`, with unknown keys kept in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    entries: Vec<(String, Value)>,
    changelog: Changelog,
    version_file: VersionFile,
}

#[derive(Debug, Clone)]
struct FileEntry {
    path: String,
    regex: Option<String>,
    pattern: Option<String>,
    replace: Option<String>,
}

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------

fn default_changelog_entries() -> Vec<(String, Value)> {
    vec![
        (
            "path".to_string(),
            Value::String("CHANGELOG.md".to_string()),
        ),
        (
            "unreleased".to_string(),
            Value::String("## [Unreleased]".to_string()),
        ),
        (
            "heading".to_string(),
            Value::String("## [v{version}] - {date}".to_string()),
        ),
        (
            "changes_heading".to_string(),
            Value::String("### Changed".to_string()),
        ),
        (
            "pr_heading".to_string(),
            Value::String("### Pull requests".to_string()),
        ),
    ]
}

fn default_entries() -> Vec<(String, Value)> {
    vec![
        ("branch".to_string(), Value::String("main".to_string())),
        ("tag_prefix".to_string(), Value::String("v".to_string())),
        ("minor_threshold".to_string(), Value::Number(5.0)),
        ("first_release_scan".to_string(), Value::Number(500.0)),
        ("files".to_string(), Value::Array(Vec::new())),
        ("after_bump".to_string(), Value::Array(Vec::new())),
        ("setup".to_string(), Value::String(String::new())),
        ("verify".to_string(), Value::String(String::new())),
        ("check_workflows".to_string(), Value::Array(Vec::new())),
        ("publish".to_string(), Value::Array(Vec::new())),
        (
            "changelog".to_string(),
            Value::Object(default_changelog_entries()),
        ),
    ]
}

fn merge_entries(defaults: Vec<(String, Value)>, raw: &[(String, Value)]) -> Vec<(String, Value)> {
    let mut merged = defaults;
    for (key, value) in raw {
        if let Some(entry) = merged.iter_mut().find(|(known, _)| known == key) {
            entry.1 = value.clone();
        } else {
            merged.push((key.clone(), value.clone()));
        }
    }
    merged
}

fn string_field(entries: &[(String, Value)], key: &str, default: &str) -> String {
    match entries.iter().rev().find(|(known, _)| known == key) {
        Some((_, Value::String(text))) => text.clone(),
        Some((_, Value::Null)) if key == "unreleased" => String::new(),
        _ => default.to_string(),
    }
}

fn parse_changelog(raw: &Value) -> Result<Changelog, String> {
    let entries = merge_entries(default_changelog_entries(), raw.as_object().unwrap_or(&[]));
    Ok(Changelog {
        path: string_field(&entries, "path", "CHANGELOG.md"),
        unreleased: string_field(&entries, "unreleased", ""),
        heading: string_field(&entries, "heading", "## [v{version}] - {date}"),
        changes_heading: string_field(&entries, "changes_heading", "### Changed"),
        pr_heading: string_field(&entries, "pr_heading", "### Pull requests"),
    })
}

/// Loads `root/tools/release.json` merged over the defaults.
pub fn load_config(root: &Path) -> Result<Config, String> {
    let path = root.join("tools").join("release.json");
    let text =
        read_text_universal(&path).map_err(|error| format!("tools/release.json: {error}"))?;
    let raw = json::parse(&text).map_err(|error| format!("tools/release.json: {error}"))?;
    let Some(raw_entries) = raw.as_object() else {
        return Err("tools/release.json must contain a JSON object".to_string());
    };

    let changelog_raw = raw.get("changelog");
    let changelog = match changelog_raw {
        Some(Value::Object(_)) => parse_changelog(changelog_raw.unwrap())?,
        Some(Value::Null) | None => parse_changelog(&Value::Object(Vec::new()))?,
        Some(_) => return Err("tools/release.json: changelog must be an object".to_string()),
    };

    let mut raw_without_changelog: Vec<(String, Value)> = Vec::new();
    for (key, value) in raw_entries {
        if key != "changelog" {
            raw_without_changelog.push((key.clone(), value.clone()));
        }
    }
    let mut merged = merge_entries(default_entries(), &raw_without_changelog);
    if let Some(slot) = merged.iter_mut().find(|(key, _)| key == "changelog") {
        slot.1 = Value::Object(changelog_entries_from(&changelog));
    }
    if !merged.iter().any(|(key, _)| key == "version_file") {
        return Err("tools/release.json needs a version_file {path, pattern}".to_string());
    }
    let version_file_value = merged
        .iter()
        .find(|(key, _)| key == "version_file")
        .map(|(_, value)| value)
        .unwrap_or(&Value::Null);
    let Some(version_file) = version_file_value.as_object() else {
        return Err("tools/release.json needs a version_file {path, pattern}".to_string());
    };
    let path = version_file
        .iter()
        .rev()
        .find(|(key, _)| key == "path")
        .and_then(|(_, value)| value.as_str())
        .ok_or_else(|| "tools/release.json needs a version_file {path, pattern}".to_string())?
        .to_string();
    let pattern = version_file
        .iter()
        .rev()
        .find(|(key, _)| key == "pattern")
        .and_then(|(_, value)| value.as_str())
        .ok_or_else(|| "tools/release.json needs a version_file {path, pattern}".to_string())?
        .to_string();

    Ok(Config {
        entries: merged,
        changelog,
        version_file: VersionFile { path, pattern },
    })
}

fn changelog_entries_from(changelog: &Changelog) -> Vec<(String, Value)> {
    vec![
        ("path".to_string(), Value::String(changelog.path.clone())),
        (
            "unreleased".to_string(),
            Value::String(changelog.unreleased.clone()),
        ),
        (
            "heading".to_string(),
            Value::String(changelog.heading.clone()),
        ),
        (
            "changes_heading".to_string(),
            Value::String(changelog.changes_heading.clone()),
        ),
        (
            "pr_heading".to_string(),
            Value::String(changelog.pr_heading.clone()),
        ),
    ]
}

impl Config {
    /// Looks up a top-level key of the merged configuration.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, value)| value)
    }

    /// The parsed `changelog` block.
    pub fn changelog(&self) -> &Changelog {
        &self.changelog
    }

    /// Walks a dotted key, like the `get` sub-command.
    pub fn lookup(&self, key: &str) -> Result<&Value, String> {
        let mut current: Option<&Value> = None;
        for part in key.split('.') {
            let next = match current {
                None => self.get(part),
                Some(value) => value.get(part),
            };
            current = match next {
                Some(value) => Some(value),
                None => return Err(format!("key not found: {key}")),
            };
        }
        current.ok_or_else(|| format!("key not found: {key}"))
    }

    fn string(&self, key: &str, default: &str) -> String {
        self.get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| default.to_string())
    }

    fn tag_prefix(&self) -> String {
        self.string("tag_prefix", "v")
    }

    fn branch(&self) -> String {
        self.string("branch", "main")
    }

    fn int(&self, key: &str, default: i64) -> i64 {
        match self.get(key) {
            Some(Value::Number(number)) => *number as i64,
            Some(Value::String(text)) => text.trim().parse::<i64>().unwrap_or(default),
            Some(Value::Bool(value)) => {
                if *value {
                    1
                } else {
                    0
                }
            }
            _ => default,
        }
    }

    fn minor_threshold(&self) -> i64 {
        self.int("minor_threshold", 5)
    }

    fn first_release_scan(&self) -> usize {
        self.int("first_release_scan", 500).max(0) as usize
    }

    fn entries_array(&self, key: &str) -> Vec<&Value> {
        self.get(key)
            .and_then(Value::as_array)
            .map(|items| items.iter().collect())
            .unwrap_or_default()
    }

    fn after_bump(&self) -> Result<Vec<String>, String> {
        let mut commands = Vec::new();
        for item in self.entries_array("after_bump") {
            match item {
                Value::String(command) => commands.push(command.clone()),
                _ => return Err("tools/release.json: after_bump must contain strings".to_string()),
            }
        }
        Ok(commands)
    }

    fn file_entries(&self) -> Result<Vec<FileEntry>, String> {
        let mut entries = Vec::new();
        for item in self.entries_array("files") {
            let Some(object) = item.as_object() else {
                return Err("tools/release.json: files entries must be objects".to_string());
            };
            let get = |key: &str| -> Option<&Value> {
                object
                    .iter()
                    .rev()
                    .find(|(known, _)| known == key)
                    .map(|(_, value)| value)
            };
            let path = get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| "tools/release.json: files entry without path".to_string())?
                .to_string();
            let read_optional = |key: &str| -> Result<Option<String>, String> {
                match get(key) {
                    None | Some(Value::Null) => Ok(None),
                    Some(Value::String(text)) => Ok(Some(text.clone())),
                    Some(_) => Err(format!(
                        "tools/release.json: {key} of {path} must be a string"
                    )),
                }
            };
            let regex = read_optional("regex")?;
            let pattern = read_optional("pattern")?;
            let replace = read_optional("replace")?;
            entries.push(FileEntry {
                path,
                regex,
                pattern,
                replace,
            });
        }
        Ok(entries)
    }
}

// ---------------------------------------------------------------------------
// Dates and text helpers
// ---------------------------------------------------------------------------

/// The date fields of one day: ISO, German and Portuguese.
pub fn date_fields(year: i32, month: u32, day: u32) -> DateFields {
    let month_name = MONTHS_PT
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    DateFields {
        date: format!("{year:04}-{month:02}-{day:02}"),
        date_de: format!("{day:02}.{month:02}.{year:04}"),
        date_pt: format!("{day} de {month_name} de {year:04}"),
    }
}

/// The UTC date of today as the Python tool computes it.
pub fn today_fields() -> DateFields {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    date_fields(year, month, day)
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year as i32, month as u32, day as u32)
}

fn universal_newlines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn read_text_universal(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map(|text| universal_newlines(&text))
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn write_lf(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

/// Python's `repr()` for a string (single quotes unless the text contains a
/// single quote and no double quote).
pub fn py_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_repr_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => format_number(*number),
        Value::String(text) => py_repr(text),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(py_repr_value).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(entries) => {
            let inner: Vec<String> = entries
                .iter()
                .map(|(key, item)| format!("{}: {}", py_repr(key), py_repr_value(item)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

fn py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => format_number(*number),
        Value::String(text) => text.clone(),
        other => py_repr_value(other),
    }
}

fn format_number(number: f64) -> String {
    if number.is_finite() && number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        (number as i64).to_string()
    } else if number.is_finite() {
        number.to_string()
    } else {
        "nan".to_string()
    }
}

/// Python's `re.escape()` for the characters it escapes since Python 3.7.
fn regex_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let special = matches!(
            ch,
            '(' | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '?'
                | '*'
                | '+'
                | '-'
                | '|'
                | '^'
                | '$'
                | '\\'
                | '.'
                | '&'
                | '~'
                | '#'
                | ' '
                | '\t'
                | '\n'
                | '\r'
                | '\x0b'
                | '\x0c'
        );
        if special {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn compile_regex(pattern: &str, multiline: bool) -> Result<regex::Regex, String> {
    let result = if multiline {
        regex::Regex::new_multiline(pattern)
    } else {
        regex::Regex::new(pattern)
    };
    result.map_err(|error| format!("invalid regex {}: {error}", py_repr(pattern)))
}

fn format_fields(template: &str, fields: &[(&str, &str)]) -> Result<String, String> {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        match chars[index] {
            '{' => {
                if chars.get(index + 1) == Some(&'{') {
                    out.push('{');
                    index += 2;
                    continue;
                }
                let start = index + 1;
                let mut end = start;
                while end < chars.len() && chars[end] != '}' {
                    end += 1;
                }
                if end >= chars.len() {
                    return Err(format!(
                        "unmatched '{{' in format string {}",
                        py_repr(template)
                    ));
                }
                let name: String = chars[start..end].iter().collect();
                let value = fields
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| *value)
                    .ok_or_else(|| {
                        format!("unknown placeholder '{{{name}}}' in {}", py_repr(template))
                    })?;
                out.push_str(value);
                index = end + 1;
            }
            '}' => {
                if chars.get(index + 1) == Some(&'}') {
                    out.push('}');
                    index += 2;
                } else {
                    return Err(format!(
                        "single '}}' in format string {}",
                        py_repr(template)
                    ));
                }
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    Ok(out)
}

fn field_map<'a>(version: &'a str, day: &'a DateFields) -> [(&'a str, &'a str); 4] {
    [
        ("version", version),
        ("date", &day.date),
        ("date_de", &day.date_de),
        ("date_pt", &day.date_pt),
    ]
}

// ---------------------------------------------------------------------------
// The rule
// ---------------------------------------------------------------------------

/// The next version after `current` for the given bump part.
pub fn next_version(current: &str, part: &str) -> Result<String, String> {
    let parts: Vec<&str> = current.split('.').collect();
    if parts.len() != 3 {
        return Err(format!("invalid version {}", py_repr(current)));
    }
    let major: u64 = parts[0]
        .parse()
        .map_err(|_| format!("invalid version {}", py_repr(current)))?;
    let minor: u64 = parts[1]
        .parse()
        .map_err(|_| format!("invalid version {}", py_repr(current)))?;
    let patch: u64 = parts[2]
        .parse()
        .map_err(|_| format!("invalid version {}", py_repr(current)))?;
    match part {
        "major" => Ok(format!("{}.0.0", major + 1)),
        "minor" => Ok(format!("{}.{}.0", major, minor + 1)),
        "patch" => Ok(format!("{}.{}.{}", major, minor, patch + 1)),
        other => Err(format!("Unknown bump {}", py_repr(other))),
    }
}

/// The bump to apply, or `None` when there is nothing to release.
pub fn decide_bump(
    pr_count: usize,
    requested: &str,
    threshold: i64,
) -> Result<Option<String>, String> {
    if !BUMPS.contains(&requested) {
        return Err(format!("Unknown bump {}", py_repr(requested)));
    }
    if requested != "auto" {
        return Ok(Some(requested.to_string()));
    }
    if pr_count == 0 {
        return Ok(None);
    }
    if (pr_count as i64) >= threshold {
        Ok(Some("minor".to_string()))
    } else {
        Ok(Some("patch".to_string()))
    }
}

/// Whether the pull request is the workflow's own `release: vX.Y.Z` request.
pub fn is_release_pr(pr: &Pr) -> bool {
    let regex = regex::Regex::new(r"^release: v?\d+\.\d+\.\d+$");
    regex
        .map(|rx| rx.r#match(&pr.title).is_some())
        .unwrap_or(false)
}

/// The version of the first release pull request in the list.
pub fn release_version_of(prs: &[Pr]) -> Option<String> {
    let regex = regex::Regex::new(r"^release: v?(\d+\.\d+\.\d+)$").ok()?;
    for pr in prs {
        if let Some(found) = regex.r#match(&pr.title) {
            if let Some(version) = found.group(1) {
                return Some(version.to_string());
            }
        }
    }
    None
}

/// Merged pull requests of first-parent commits (newest first) up to a release
/// merge, which ends the range.
pub fn prs_until_release(commits: &[Vec<Pr>]) -> Vec<Pr> {
    let mut prs: Vec<Pr> = Vec::new();
    for found in commits {
        if found.iter().any(is_release_pr) {
            break;
        }
        for pr in found {
            if !prs.iter().any(|known| known.number == pr.number) {
                prs.push(pr.clone());
            }
        }
    }
    prs.sort_by_key(|pr| pr.number);
    prs
}

fn version_key(version: &str) -> Option<Vec<u64>> {
    version
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect()
}

/// Newest `<prefix>X.Y.Z` tag that is not newer than `current`.
pub fn last_release_tag(tags: &[String], current: &str, prefix: &str) -> Option<String> {
    let pattern = format!(r"{}{}", regex_escape(prefix), r"(\d+\.\d+\.\d+)");
    let regex = regex::Regex::new(&pattern).ok()?;
    let current_key = version_key(current)?;
    let mut best: Option<(Vec<u64>, String)> = None;
    for tag in tags {
        let trimmed = tag.trim();
        let Some(found) = regex.fullmatch(trimmed) else {
            continue;
        };
        let Some(version) = found.group(1) else {
            continue;
        };
        let Some(key) = version_key(version) else {
            continue;
        };
        if key <= current_key && best.as_ref().is_none_or(|(best_key, _)| key > *best_key) {
            best = Some((key, trimmed.to_string()));
        }
    }
    best.map(|(_, tag)| tag)
}

// ---------------------------------------------------------------------------
// Version fields
// ---------------------------------------------------------------------------

/// The regular expression of a `{version}` pattern: the concrete version with
/// a lookahead, or any SemVer when `version` is `None`.
pub fn pattern_regex(pattern: &str, version: Option<&str>) -> Result<String, String> {
    let Some((before, after)) = pattern.split_once("{version}") else {
        return Err(format!("Pattern without {{version}}: {}", py_repr(pattern)));
    };
    let middle = match version {
        Some(version) => format!("{}(?![0-9])", regex_escape(version)),
        None => SEMVER.to_string(),
    };
    Ok(format!(
        "{}{}{}",
        regex_escape(before),
        middle,
        regex_escape(after)
    ))
}

/// Reads the project version from `root/version_file`, or from `text`.
pub fn read_version(cfg: &Config, root: &Path, text: Option<&str>) -> Result<String, String> {
    let source = match text {
        Some(text) => text.to_string(),
        None => read_text_universal(&root.join(&cfg.version_file.path))?,
    };
    let pattern = pattern_regex(&cfg.version_file.pattern, None)?;
    let regex = compile_regex(&pattern, false)?;
    let Some(found) = regex.search(&source) else {
        return Err(format!(
            "No version matching {} in {}",
            py_repr(&cfg.version_file.pattern),
            cfg.version_file.path
        ));
    };
    found
        .group(1)
        .map(str::to_string)
        .ok_or_else(|| format!("No version group in {}", cfg.version_file.path))
}

/// Rewrites the version file and every `files` entry, returning the paths
/// whose content changed (LF line endings).
pub fn apply_version(
    cfg: &Config,
    root: &Path,
    old: &str,
    new: &str,
    day: &DateFields,
) -> Result<Vec<String>, String> {
    let mut entries = vec![FileEntry {
        path: cfg.version_file.path.clone(),
        regex: None,
        pattern: Some(cfg.version_file.pattern.clone()),
        replace: None,
    }];
    entries.extend(cfg.file_entries()?);

    let fields = field_map(new, day);
    let mut changed = Vec::new();
    for entry in &entries {
        let path = root.join(&entry.path);
        let text = read_text_universal(&path)?;
        let (updated, count) = if let Some(regex_pattern) = &entry.regex {
            let replacement = entry.replace.as_deref().ok_or_else(|| {
                format!(
                    "tools/release.json: regex entry {} needs replace",
                    entry.path
                )
            })?;
            let formatted = format_fields(replacement, &fields)?;
            let regex = compile_regex(regex_pattern, false)?;
            regex.subn(&formatted, &text)?
        } else {
            let pattern = entry.pattern.as_deref().ok_or_else(|| {
                format!(
                    "tools/release.json: entry {} needs pattern or regex",
                    entry.path
                )
            })?;
            let replacement = pattern.replace("{version}", new);
            let regex_pattern = pattern_regex(pattern, Some(old))?;
            let regex = compile_regex(&regex_pattern, false)?;
            regex.subn_literal(&replacement, &text)
        };
        if count == 0 {
            let shown = entry
                .pattern
                .as_deref()
                .filter(|value| !value.is_empty())
                .or(entry.regex.as_deref())
                .unwrap_or("");
            return Err(format!(
                "tools/release.json: {} not found in {}",
                py_repr(shown),
                entry.path
            ));
        }
        if updated != text {
            write_lf(&path, &updated)?;
            changed.push(entry.path.clone());
        }
    }
    Ok(changed)
}

// ---------------------------------------------------------------------------
// CHANGELOG
// ---------------------------------------------------------------------------

/// Regex matching any version heading written with the configured template.
fn heading_regex(heading: &str) -> String {
    let mut out = String::from("^");
    let mut last = 0usize;
    let mut index = 0usize;
    while index < heading.len() {
        let rest = &heading[index..];
        let placeholder = ["{version}", "{date}", "{date_de}", "{date_pt}"]
            .iter()
            .find(|candidate| rest.starts_with(**candidate));
        if let Some(placeholder) = placeholder {
            out.push_str(&regex_escape(&heading[last..index]));
            if *placeholder == "{version}" {
                out.push_str(SEMVER);
            } else {
                out.push_str(".+?");
            }
            index += placeholder.len();
            last = index;
        } else {
            let ch = rest.chars().next().unwrap_or('\0');
            index += ch.len_utf8();
        }
    }
    out.push_str(&regex_escape(&heading[last..]));
    out.push('$');
    out
}

/// Moves the `unreleased` notes (if any) under a new dated heading and lists
/// the pull requests.
pub fn roll_changelog(
    text: &str,
    cl: &Changelog,
    version: &str,
    day: &DateFields,
    prs: &[Pr],
) -> Result<String, String> {
    let heading = format_fields(&cl.heading, &field_map(version, day))?;
    let pr_lines = prs
        .iter()
        .map(|pr| format!("- {} (#{})", pr.title, pr.number))
        .collect::<Vec<_>>()
        .join("\n");
    let version_heading = compile_regex(&heading_regex(&cl.heading), true)?;

    let (body, prefix, tail) = if cl.unreleased.is_empty() {
        let next = version_heading.search(text);
        let insert_at = next.map(|found| found.start()).unwrap_or(text.len());
        let mut prefix = text[..insert_at].to_string();
        let tail = text[insert_at..].to_string();
        if !prefix.is_empty() && !prefix.ends_with("\n\n") {
            let trimmed = prefix.trim_end_matches('\n').to_string();
            prefix = format!("{trimmed}\n\n");
        }
        (String::new(), prefix, tail)
    } else {
        let marker = format!("{}\n", cl.unreleased);
        match text.find(&marker) {
            Some(start) => {
                let body_start = start + cl.unreleased.len() + 1;
                let next = version_heading.search_from(text, body_start);
                let body_end = next.map(|found| found.start()).unwrap_or(text.len());
                let body = text[body_start..body_end].trim_matches('\n').to_string();
                let prefix = format!("{}\n", &text[..body_start]);
                let tail = text[body_end..].to_string();
                (body, prefix, tail)
            }
            None => {
                let next = version_heading.search(text);
                let insert_at = next.map(|found| found.start()).unwrap_or(text.len());
                let mut prefix = text[..insert_at].to_string();
                let tail = text[insert_at..].to_string();
                if !prefix.is_empty() && !prefix.ends_with("\n\n") {
                    let trimmed = prefix.trim_end_matches('\n').to_string();
                    prefix = format!("{trimmed}\n\n");
                }
                (String::new(), prefix, tail)
            }
        }
    };

    let mut body = body;
    if body.is_empty() {
        let lines = if pr_lines.is_empty() {
            "- Maintenance release.".to_string()
        } else {
            pr_lines.clone()
        };
        body = format!("{}\n{}", cl.changes_heading, lines);
    } else if !pr_lines.is_empty() {
        body.push_str(&format!("\n\n{}\n{}", cl.pr_heading, pr_lines));
    }

    let tail = tail.trim_start_matches('\n');
    Ok(format!("{prefix}{heading}\n\n{body}\n\n{tail}"))
}

/// The CHANGELOG section of one version, without the heading.
pub fn changelog_section(text: &str, cl: &Changelog, version: &str) -> Result<String, String> {
    let regex = compile_regex(&heading_regex(&cl.heading), true)?;
    for found in regex.finditer(text) {
        if found.group(1) == Some(version) {
            let next = regex.search_from(text, found.end());
            let end = next.map(|found| found.start()).unwrap_or(text.len());
            let section = text[found.end()..end].trim_matches('\n');
            return Ok(format!("{section}\n"));
        }
    }
    Err(format!("No CHANGELOG section for {version}"))
}

// ---------------------------------------------------------------------------
// git / GitHub
// ---------------------------------------------------------------------------

fn run_checked(root: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "{program} {} failed (exit {}): {}",
            args.join(" "),
            output.status.code().unwrap_or(-1),
            stderr.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn list_tags(root: &Path, cfg: &Config) -> Result<Vec<String>, String> {
    let prefix = format!("{}*", cfg.tag_prefix());
    let out = run_checked(root, "git", &["tag", "--merged", "HEAD", "--list", &prefix])?;
    if out.is_empty() {
        Ok(Vec::new())
    } else {
        Ok(out.lines().map(str::to_string).collect())
    }
}

fn git_hashes(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = run_checked(root, "git", args)?;
    Ok(out.split_whitespace().map(str::to_string).collect())
}

fn pulls_of(root: &Path, repo: &str, sha: &str, branch: &str) -> Result<Vec<Pr>, String> {
    let jq = format!(
        "[.[] | select(.merged_at != null and .base.ref == \"{branch}\") | {{number, title}}]"
    );
    let endpoint = format!("repos/{repo}/commits/{sha}/pulls");
    let out = run_checked(root, "gh", &["api", &endpoint, "--jq", &jq])?;
    let text = if out.is_empty() { "[]" } else { out.as_str() };
    let value =
        json::parse(text).map_err(|error| format!("gh api returned invalid JSON: {error}"))?;
    let items = value
        .as_array()
        .ok_or_else(|| "gh api did not return a JSON array".to_string())?;
    let mut prs = Vec::new();
    for item in items {
        let number = item
            .get("number")
            .and_then(Value::as_f64)
            .ok_or_else(|| "gh api returned a pull request without number".to_string())?;
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        prs.push(Pr {
            number: number as i64,
            title,
        });
    }
    Ok(prs)
}

fn tag_exists(root: &Path, tag: &str) -> bool {
    Command::new("git")
        .args(["rev-parse", "-q", "--verify", &format!("refs/tags/{tag}")])
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn merged_prs_since_last_tag(
    root: &Path,
    repo: &str,
    cfg: &Config,
    current: Option<&str>,
    stderr: &mut String,
) -> Result<(Option<String>, Vec<Pr>), String> {
    let current = match current {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => read_version(cfg, root, None)?,
    };
    let tags = list_tags(root, cfg)?;
    let prefix = cfg.tag_prefix();
    let tag = last_release_tag(&tags, &current, &prefix);
    let shas = match &tag {
        Some(tag) => git_hashes(
            root,
            &["rev-list", "--first-parent", &format!("{tag}..HEAD")],
        )?,
        None => {
            let limit = cfg.first_release_scan();
            let max_count = format!("--max-count={}", limit + 1);
            let mut shas = git_hashes(root, &["rev-list", "--first-parent", &max_count, "HEAD"])?;
            if shas.len() > limit {
                shas.truncate(limit);
                stderr.push_str(&format!(
                    "Note: first release; only the newest {limit} commits were checked for merged pull requests (raise \"first_release_scan\" in tools/release.json to count more).\n"
                ));
            }
            shas
        }
    };
    let branch = cfg.branch();
    let mut commits = Vec::new();
    for sha in &shas {
        commits.push(pulls_of(root, repo, sha, &branch)?);
    }
    Ok((tag, prs_until_release(&commits)))
}

fn pending_release_info(
    root: &Path,
    repo: &str,
    cfg: &Config,
) -> Result<(Option<String>, Option<String>), String> {
    let tags = list_tags(root, cfg)?;
    let current = read_version(cfg, root, None)?;
    let prefix = cfg.tag_prefix();
    let last_tag = last_release_tag(&tags, &current, &prefix);
    let shas = match &last_tag {
        Some(tag) => git_hashes(
            root,
            &["rev-list", "--first-parent", &format!("{tag}..HEAD")],
        )?,
        None => {
            let limit = cfg.first_release_scan().min(50);
            let max_count = format!("--max-count={limit}");
            git_hashes(root, &["rev-list", "--first-parent", &max_count, "HEAD"])?
        }
    };
    let branch = cfg.branch();
    for sha in shas {
        let version = release_version_of(&pulls_of(root, repo, &sha, &branch)?);
        let Some(version) = version else {
            continue;
        };
        if !tag_exists(root, &format!("{prefix}{version}")) {
            return Ok((Some(version), Some(sha)));
        }
        return Ok((None, None));
    }
    Ok((None, None))
}

// ---------------------------------------------------------------------------
// guard
// ---------------------------------------------------------------------------

fn opt_string_at(value: &Value, path: &[&str]) -> Option<String> {
    let mut current = value;
    for key in path {
        current = current.get(key)?;
    }
    current.as_str().map(str::to_string)
}

fn release_pr_of(event: &Value, cfg: &Config, base: &str, head: &str) -> bool {
    let Some(pr) = event.get("pull_request") else {
        return false;
    };
    if !pr_is_truthy(pr) {
        return false;
    }
    let tag = format!("{}{}", cfg.tag_prefix(), head);
    let same_repo = opt_string_at(pr, &["head", "repo", "full_name"])
        == opt_string_at(pr, &["base", "repo", "full_name"]);
    let head_ref = opt_string_at(pr, &["head", "ref"]);
    let title = opt_string_at(pr, &["title"]);
    let newer = match (version_key(head), version_key(base)) {
        (Some(head_key), Some(base_key)) => head_key > base_key,
        _ => false,
    };
    let release_branch = format!("release/{tag}");
    let release_title = format!("release: {tag}");
    same_repo
        && head_ref.as_deref() == Some(release_branch.as_str())
        && title.as_deref() == Some(release_title.as_str())
        && newer
}

fn pr_is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => *number != 0.0,
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
    }
}

fn github_event() -> Result<Value, String> {
    let Some(path) = env::var_os("GITHUB_EVENT_PATH") else {
        return Ok(Value::Object(Vec::new()));
    };
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Ok(Value::Object(Vec::new()));
    }
    let text = read_text_universal(&path)?;
    json::parse(&text).map_err(|error| format!("{}: {error}", path.display()))
}

// ---------------------------------------------------------------------------
// check-tag
// ---------------------------------------------------------------------------

/// Why `tag` cannot be published from the checkout at `root` (empty when it
/// can).
pub fn tag_mismatches(cfg: &Config, root: &Path, tag: &str) -> Result<Vec<String>, String> {
    let prefix = cfg.tag_prefix();
    let tag_pattern = format!(r"{}\d+\.\d+\.\d+", regex_escape(&prefix));
    let tag_regex = compile_regex(&tag_pattern, false)?;
    if tag_regex.fullmatch(tag).is_none() {
        return Ok(vec![format!(
            "{} is not a release tag ({prefix}MAJOR.MINOR.PATCH)",
            py_repr(tag)
        )]);
    }
    let version = tag.strip_prefix(&prefix).unwrap_or(tag);
    let mut problems = Vec::new();
    let current = read_version(cfg, root, None)?;
    if current != version {
        problems.push(format!(
            "{} has {current}, the tag says {version}",
            cfg.version_file.path
        ));
    }
    for entry in cfg.file_entries()? {
        let path = root.join(&entry.path);
        let text = read_text_universal(&path)?;
        if let Some(regex_pattern) = &entry.regex {
            if !entry.replace.as_deref().unwrap_or("").contains("{version}") {
                continue;
            }
            let regex = compile_regex(regex_pattern, false)?;
            let matches = regex.finditer(&text);
            if matches.is_empty() {
                problems.push(format!(
                    "{}: regex {} not found",
                    entry.path,
                    py_repr(regex_pattern)
                ));
            } else if matches
                .iter()
                .any(|found| !found.group(0).unwrap_or("").contains(version))
            {
                problems.push(format!(
                    "{}: regex {} matches text without {version}",
                    entry.path,
                    py_repr(regex_pattern)
                ));
            }
        } else if let Some(pattern) = &entry.pattern {
            let regex_pattern = pattern_regex(pattern, Some(version))?;
            let regex = compile_regex(&regex_pattern, false)?;
            if !regex.is_match(&text) {
                problems.push(format!(
                    "{}: {} not found",
                    entry.path,
                    py_repr(&pattern.replace("{version}", version))
                ));
            }
        }
    }
    let changelog_path = root.join(&cfg.changelog.path);
    let changelog = read_text_universal(&changelog_path)?;
    let has_section = changelog_section(&changelog, cfg.changelog(), version)
        .map(|section| !section.trim().is_empty())
        .unwrap_or(false);
    if !has_section {
        problems.push(format!(
            "{} has no section for {version}",
            cfg.changelog.path
        ));
    }
    Ok(problems)
}

// ---------------------------------------------------------------------------
// prepare
// ---------------------------------------------------------------------------

struct Plan {
    last_tag: Option<String>,
    prs: Vec<Pr>,
    bump: Option<String>,
    from: String,
    pending_tag: Option<String>,
    pending_commit: Option<String>,
    version: Option<String>,
    files: Option<Vec<String>>,
}

fn pr_value(pr: &Pr) -> Value {
    Value::Object(vec![
        ("number".to_string(), Value::Number(pr.number as f64)),
        ("title".to_string(), Value::String(pr.title.clone())),
    ])
}

fn string_or_null(value: &Option<String>) -> Value {
    match value {
        Some(text) => Value::String(text.clone()),
        None => Value::Null,
    }
}

fn plan_value(plan: &Plan) -> Value {
    let mut entries = vec![
        ("last_tag".to_string(), string_or_null(&plan.last_tag)),
        (
            "prs".to_string(),
            Value::Array(plan.prs.iter().map(pr_value).collect()),
        ),
        ("bump".to_string(), string_or_null(&plan.bump)),
        ("from".to_string(), Value::String(plan.from.clone())),
        ("pending_tag".to_string(), string_or_null(&plan.pending_tag)),
        (
            "pending_commit".to_string(),
            string_or_null(&plan.pending_commit),
        ),
        ("version".to_string(), string_or_null(&plan.version)),
    ];
    if let Some(files) = &plan.files {
        entries.push((
            "files".to_string(),
            Value::Array(
                files
                    .iter()
                    .map(|path| Value::String(path.clone()))
                    .collect(),
            ),
        ));
    }
    Value::Object(entries)
}

/// Builds a JSON document the way `json.dumps(value, ensure_ascii=False)`
/// formats it: `", "` between entries, `": "` after keys, non-ASCII text
/// unescaped.
fn python_json_dumps(value: &Value) -> String {
    let mut out = String::new();
    write_python_json(value, &mut out);
    out
}

fn write_python_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => out.push_str(&format_number(*number)),
        Value::String(text) => write_python_json_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_python_json(item, out);
            }
            out.push(']');
        }
        Value::Object(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_python_json_string(key, out);
                out.push_str(": ");
                write_python_json(item, out);
            }
            out.push('}');
        }
    }
}

fn write_python_json_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn shell_command(
    root: &Path,
    command: &str,
    version: &str,
) -> Result<std::process::Output, String> {
    let mut process = if cfg!(windows) {
        let mut process = Command::new("cmd");
        process.args(["/C", command]);
        process
    } else {
        let mut process = Command::new("bash");
        process.args(["-c", command]);
        process
    };
    process
        .current_dir(root)
        .env("RELEASE_VERSION", version)
        .output()
        .map_err(|error| format!("cannot run after_bump command {command}: {error}"))
}

// ---------------------------------------------------------------------------
// Console entry point
// ---------------------------------------------------------------------------

fn run_inner(
    command: &ReleaseCommand,
    stdout: &mut String,
    stderr: &mut String,
) -> Result<i32, String> {
    match command {
        ReleaseCommand::Prepare { repo, bump, root } => {
            let cfg = load_config(root)?;
            let old = read_version(&cfg, root, None)?;
            let (tag, prs) = merged_prs_since_last_tag(root, repo, &cfg, Some(&old), stderr)?;
            let mut chosen = decide_bump(prs.len(), bump, cfg.minor_threshold())?;
            let (pending, pending_commit) = pending_release_info(root, repo, &cfg)?;
            if pending.is_some() {
                chosen = None;
            }
            let mut plan = Plan {
                last_tag: tag,
                prs: prs.clone(),
                bump: chosen,
                from: old.clone(),
                pending_tag: pending,
                pending_commit,
                version: None,
                files: None,
            };
            if let Some(bump_part) = plan.bump.clone() {
                let new_version = next_version(&old, &bump_part)?;
                let tag_name = format!("{}{}", cfg.tag_prefix(), new_version);
                if tag_exists(root, &tag_name) {
                    return Err(format!(
                        "Tag {tag_name} already exists but the version is {old}: it was probably inherited from the boilerplate when this repository was cloned. Delete it (git push origin :refs/tags/{tag_name} and git tag -d {tag_name}) and run the workflow again."
                    ));
                }
                let today = today_fields();
                plan.version = Some(new_version.clone());
                let files = apply_version(&cfg, root, &old, &new_version, &today)?;
                plan.files = Some(files);
                let cl = cfg.changelog();
                let changelog_path = root.join(&cl.path);
                let changelog_text = read_text_universal(&changelog_path)?;
                let rolled = roll_changelog(&changelog_text, cl, &new_version, &today, &prs)?;
                write_lf(&changelog_path, &rolled)?;
                for after in cfg.after_bump()? {
                    stderr.push_str(&format!("$ {after}\n"));
                    let output = shell_command(root, &after, &new_version)?;
                    stderr.push_str(&String::from_utf8_lossy(&output.stdout));
                    stderr.push_str(&String::from_utf8_lossy(&output.stderr));
                    if !output.status.success() {
                        return Err(format!(
                            "after_bump command failed (exit {}): {after}",
                            output.status.code().unwrap_or(-1)
                        ));
                    }
                }
            }
            stdout.push_str(&python_json_dumps(&plan_value(&plan)));
            stdout.push('\n');
            Ok(0)
        }
        ReleaseCommand::Guard { base, root } => {
            let cfg = load_config(root)?;
            let path = &cfg.version_file.path;
            let base_text = run_checked(root, "git", &["show", &format!("{base}:{path}")])?;
            let base_version = read_version(&cfg, root, Some(&base_text))?;
            let head_version = read_version(&cfg, root, None)?;
            let event = github_event()?;
            if base_version != head_version
                && release_pr_of(&event, &cfg, &base_version, &head_version)
            {
                stdout.push_str(&format!(
                    "Release pull request: version {base_version} -> {head_version} by the release workflow.\n"
                ));
                return Ok(0);
            }
            if base_version != head_version {
                stdout.push_str(&format!(
                    "::error::This pull request changes the version ({base_version} -> {head_version}). Versions are bumped only by the release workflow after the merge (HARNESS-RULES.md rule 7, Release on merge). Describe the change under the CHANGELOG's Unreleased section instead.\n"
                ));
                return Ok(1);
            }
            stdout.push_str(&format!("Version unchanged ({head_version}).\n"));
            Ok(0)
        }
        ReleaseCommand::Get { key, root } => {
            let cfg = load_config(root)?;
            let value = cfg.lookup(key)?;
            if let Some(items) = value.as_array() {
                for item in items {
                    if let Some(entries) = item.as_object() {
                        let line = entries
                            .iter()
                            .map(|(_, value)| py_str(value))
                            .collect::<Vec<_>>()
                            .join(" ");
                        stdout.push_str(&line);
                        stdout.push('\n');
                    } else {
                        stdout.push_str(&py_str(item));
                        stdout.push('\n');
                    }
                }
            } else {
                stdout.push_str(&py_str(value));
                stdout.push('\n');
            }
            Ok(0)
        }
        ReleaseCommand::CheckTag { tag, root } => {
            let cfg = load_config(root)?;
            let problems = tag_mismatches(&cfg, root, tag)?;
            if problems.is_empty() {
                stdout.push_str(&format!("{tag} matches every version field.\n"));
                Ok(0)
            } else {
                for problem in problems {
                    stderr.push_str(&format!("::error::{problem}\n"));
                }
                Ok(1)
            }
        }
        ReleaseCommand::Notes { version, root } => {
            let cfg = load_config(root)?;
            let version = version.strip_prefix(&cfg.tag_prefix()).unwrap_or(version);
            let changelog_path = root.join(&cfg.changelog.path);
            let text = read_text_universal(&changelog_path)?;
            let section = changelog_section(&text, cfg.changelog(), version)?;
            stdout.push_str(&section);
            Ok(0)
        }
    }
}

/// Runs `gkt release` and returns its console output and exit code.
pub fn run(command: &ReleaseCommand) -> ReleaseOutcome {
    let mut stdout = String::new();
    let mut stderr = String::new();
    match run_inner(command, &mut stdout, &mut stderr) {
        Ok(exit_code) => ReleaseOutcome {
            stdout,
            stderr,
            exit_code,
        },
        Err(message) => ReleaseOutcome {
            stdout,
            stderr: format!("{stderr}gkt release: {message}\n"),
            exit_code: 1,
        },
    }
}
