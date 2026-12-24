//! `gkt deps` — the port of `tools/deps_check.py`.
//!
//! The tool reports dependency health, licence policy violations and updates
//! that passed the cooldown. It reads the project-owned
//! `tools/deps-policy.json`, parses `pyproject.toml`, `platformio.ini`, every
//! `package.json` below the root and the GitHub workflows, looks the latest
//! versions up through the system `curl` (or skips the lookups with
//! `--offline`) and can rewrite safe minor and patch updates in place.
//! `tools/deps_check.py` stays the reference.
//!
//! The patterns of the Python tool are regular expressions; here they are
//! written out explicitly with the semantics of Python's `re` kept. The JSON
//! report is byte-comparable with `json.dumps(report, indent=2,
//! ensure_ascii=False)` plus a trailing newline.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use gkt_core::json::{self, Value};

use crate::gate::Profile;

/// Directories whose `package.json` files are skipped by `Path.rglob`.
const SKIP_PARTS: [&str; 6] = [".git", ".pio", "node_modules", ".tmp", ".venv", "venv"];

/// Options of `gkt deps`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepsOptions {
    pub root: PathBuf,
    pub profile: Profile,
    pub offline: bool,
    pub markdown: bool,
    pub json_out: Option<PathBuf>,
    pub check_policy: bool,
    pub should_open_pr: bool,
    pub apply_safe_updates: bool,
}

/// What one dependency run printed and returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepsOutcome {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl DepsOutcome {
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
// Policy
// ---------------------------------------------------------------------------

/// The dependency policy: the defaults in their order, overridden by keys from
/// `tools/deps-policy.json`, with unknown keys appended in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct Policy {
    entries: Vec<(String, Value)>,
}

impl Policy {
    /// The policy as a JSON object in report key order.
    pub fn to_value(&self) -> Value {
        Value::Object(self.entries.clone())
    }

    /// Looks up a key.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(entry_key, _)| entry_key == key)
            .map(|(_, value)| value)
    }

    /// The validated `auto_pr` switch.
    pub fn auto_pr(&self) -> bool {
        self.get("auto_pr")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// The validated `cooldown_days`.
    pub fn cooldown_days(&self) -> i64 {
        self.get("cooldown_days")
            .and_then(py_int_value)
            .unwrap_or(5)
    }
}

fn default_policy() -> Policy {
    Policy {
        entries: vec![
            ("schema_version".to_string(), Value::Number(1.0)),
            ("auto_pr".to_string(), Value::Bool(false)),
            ("cooldown_days".to_string(), Value::Number(5.0)),
            ("schedule".to_string(), Value::String("weekly".to_string())),
            (
                "disallowed_licenses".to_string(),
                Value::Array(
                    ["GPL-3.0-only", "AGPL-3.0-only", "SSPL-1.0"]
                        .iter()
                        .map(|license| Value::String((*license).to_string()))
                        .collect(),
                ),
            ),
            ("ignore_packages".to_string(), Value::Array(Vec::new())),
        ],
    }
}

/// Reads `tools/deps-policy.json` below `root` and merges it over the
/// defaults.
pub fn load_policy(root: &Path) -> Result<Policy, String> {
    let mut policy = default_policy();
    let path = root.join("tools").join("deps-policy.json");
    if !path.is_file() {
        return Ok(policy);
    }
    let text =
        fs::read_to_string(&path).map_err(|error| format!("tools/deps-policy.json: {error}"))?;
    let loaded = json::parse(&text).map_err(|error| format!("tools/deps-policy.json: {error}"))?;
    let Value::Object(entries) = loaded else {
        return Err("tools/deps-policy.json must be a JSON object.".to_string());
    };
    for (key, value) in entries {
        match policy
            .entries
            .iter_mut()
            .find(|(entry_key, _)| *entry_key == key)
        {
            Some(existing) => existing.1 = value,
            None => policy.entries.push((key, value)),
        }
    }
    if !matches!(policy.get("auto_pr"), Some(Value::Bool(_))) {
        return Err("tools/deps-policy.json `auto_pr` must be boolean.".to_string());
    }
    let cooldown = match policy.get("cooldown_days") {
        Some(value) => py_int_value(value),
        None => Some(0),
    };
    match cooldown {
        Some(days) if days >= 0 => {}
        _ => return Err("tools/deps-policy.json `cooldown_days` must be >= 0.".to_string()),
    }
    Ok(policy)
}

/// Whether automated dependency PRs are enabled.
pub fn should_open_pr(
    policy: &Policy,
    input_open_pr: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> bool {
    if input_open_pr {
        return true;
    }
    let env_true = |name: &str| {
        env(name)
            .map(|value| value.to_lowercase() == "true")
            .unwrap_or(false)
    };
    if env_true("INPUT_OPEN_PR") || env_true("VARS_DEPS_AUTO_PR") {
        return true;
    }
    policy.auto_pr()
}

// ---------------------------------------------------------------------------
// Parsing dependencies
// ---------------------------------------------------------------------------

/// One dependency as parsed from the project files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dep {
    pub ecosystem: String,
    pub name: String,
    pub spec: String,
    pub source: String,
}

/// Parses every dependency of `root` for `profile`, deduplicated by
/// `(ecosystem, name, source)`, first occurrence wins.
///
/// `platformio.ini` is only read when the file exists; the profile therefore
/// does not change which entries are parsed (matching the Python tool, where
/// the profile check is followed by the file check).
pub fn parse_dependencies(root: &Path, _profile: Profile) -> Result<Vec<Dep>, String> {
    let mut deps: Vec<Dep> = Vec::new();
    let mut seen: HashSet<(String, String, String)> = HashSet::new();

    let pyproject_path = root.join("pyproject.toml");
    if pyproject_path.is_file() {
        let text = read_text_universal(&pyproject_path)
            .map_err(|error| format!("pyproject.toml: {error}"))?;
        for (name, spec) in parse_pyproject(&text)? {
            add_dep(&mut deps, &mut seen, "pypi", name, spec, "pyproject.toml");
        }
    }

    let pio_path = root.join("platformio.ini");
    if pio_path.is_file() {
        let text = read_text_universal_lossy(&pio_path)
            .map_err(|error| format!("platformio.ini: {error}"))?;
        let chars: Vec<char> = text.chars().collect();
        for matched in pio_matches(&chars) {
            let name: String = chars[matched.name_start..matched.name_end].iter().collect();
            let spec: String = chars[matched.spec_start..matched.spec_end].iter().collect();
            add_dep(
                &mut deps,
                &mut seen,
                "platformio",
                name,
                spec,
                "platformio.ini",
            );
        }
    }

    let mut package_files: Vec<PathBuf> = Vec::new();
    collect_named_files(root, "package.json", &mut package_files);
    package_files.sort_by_key(|path| path_sort_key(path));
    for package in package_files {
        if has_skipped_component(&package) {
            continue;
        }
        let Ok(text) = read_text_universal(&package) else {
            continue;
        };
        let Ok(data) = json::parse(&text) else {
            continue;
        };
        let Value::Object(entries) = &data else {
            continue;
        };
        let Some(relative) = relative_posix(root, &package) else {
            continue;
        };
        let document = dict_entries(entries);
        for section in ["dependencies", "devDependencies"] {
            let Some(value) = dict_get(&document, section) else {
                continue;
            };
            if !py_truthy(value) {
                continue;
            }
            let Value::Object(section_entries) = value else {
                continue;
            };
            for (name, version) in dict_entries(section_entries) {
                add_dep(
                    &mut deps,
                    &mut seen,
                    "npm",
                    name,
                    py_str(&version),
                    &relative,
                );
            }
        }
    }

    let workflows_dir = root.join(".github").join("workflows");
    if workflows_dir.is_dir() {
        let mut workflows: Vec<PathBuf> = Vec::new();
        if let Ok(read_dir) = fs::read_dir(&workflows_dir) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                if path.is_file() && glob_y_ml(name) {
                    workflows.push(path);
                }
            }
        }
        workflows.sort_by_key(|path| path_sort_key(path));
        for workflow in workflows {
            let Some(relative) = relative_posix(root, &workflow) else {
                continue;
            };
            let Ok(text) = read_text_universal_lossy(&workflow) else {
                continue;
            };
            let chars: Vec<char> = text.chars().collect();
            for (start, end) in pio_cli_versions(&chars) {
                let version: String = chars[start..end].iter().collect();
                add_dep(
                    &mut deps,
                    &mut seen,
                    "pypi",
                    "platformio".to_string(),
                    format!("=={version}"),
                    &relative,
                );
            }
            for matched in action_matches(&chars) {
                add_dep(
                    &mut deps,
                    &mut seen,
                    "github-actions",
                    matched.name,
                    matched.reference,
                    &relative,
                );
            }
        }
    }

    Ok(deps)
}

fn add_dep(
    deps: &mut Vec<Dep>,
    seen: &mut HashSet<(String, String, String)>,
    ecosystem: &str,
    name: String,
    spec: String,
    source: &str,
) {
    let key = (ecosystem.to_string(), name.clone(), source.to_string());
    if !seen.insert(key) {
        return;
    }
    deps.push(Dep {
        ecosystem: ecosystem.to_string(),
        name,
        spec,
        source: source.to_string(),
    });
}

fn path_sort_key(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

fn relative_posix(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let mut parts: Vec<String> = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

fn has_skipped_component(path: &Path) -> bool {
    path.components().any(|component| match component {
        Component::Normal(name) => name.to_str().is_some_and(|name| SKIP_PARTS.contains(&name)),
        _ => false,
    })
}

fn collect_named_files(directory: &Path, name: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            let skip = entry
                .file_name()
                .to_str()
                .is_some_and(|entry_name| SKIP_PARTS.contains(&entry_name));
            if !skip {
                collect_named_files(&path, name, out);
            }
        } else if entry.file_name().to_str() == Some(name) && path.is_file() {
            out.push(path);
        }
    }
}

/// The glob `*.y*ml` of the Python tool (case-insensitive on Windows).
fn glob_y_ml(name: &str) -> bool {
    let folded = if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.to_string()
    };
    if !folded.ends_with("ml") {
        return false;
    }
    let bytes = folded.as_bytes();
    if bytes.len() < 4 {
        return false;
    }
    (0..=bytes.len() - 4).any(|index| bytes[index] == b'.' && bytes[index + 1] == b'y')
}

fn dict_entries(entries: &[(String, Value)]) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = Vec::new();
    for (key, value) in entries {
        match out.iter_mut().find(|(existing, _)| existing == key) {
            Some(existing) => existing.1 = value.clone(),
            None => out.push((key.clone(), value.clone())),
        }
    }
    out
}

fn dict_get<'a>(entries: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    entries
        .iter()
        .find(|(entry_key, _)| entry_key == key)
        .map(|(_, value)| value)
}

// ---------------------------------------------------------------------------
// Python `re` helpers
// ---------------------------------------------------------------------------

fn is_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-')
}

/// `\s` of Python's `re` and `str.strip()`: Unicode whitespace plus the four
/// separator characters.
fn is_py_space(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{1c}'..='\u{1f}')
}

fn py_strip(text: &str) -> &str {
    text.trim_matches(is_py_space)
}

/// `re.match(r"^([A-Za-z0-9_.-]+)(?:\[[^\]]+\])?\s*(.*)$", raw.strip())`.
fn parse_py_spec(raw: &str) -> Option<(String, String)> {
    let chars: Vec<char> = py_strip(raw).chars().collect();
    let len = chars.len();
    let mut index = 0usize;
    while index < len && is_name_char(chars[index]) {
        index += 1;
    }
    if index == 0 {
        return None;
    }
    let name: String = chars[..index].iter().collect();
    if index < len && chars[index] == '[' {
        if let Some(relative) = chars[index + 1..].iter().position(|&ch| ch == ']') {
            if relative >= 1 {
                index = index + 1 + relative + 1;
            }
        }
    }
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    let mut end = index;
    while end < len && chars[end] != '\n' {
        end += 1;
    }
    let rest: String = chars[index..end].iter().collect();
    let spec = py_strip(&rest);
    let spec = if spec.is_empty() {
        "*".to_string()
    } else {
        spec.to_string()
    };
    Some((name, spec))
}

// ---------------------------------------------------------------------------
// Small TOML reader
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum TomlValue {
    String(String),
    Bool(bool),
    /// Numbers and dates: kept as text, only converted through Python `str()`.
    Scalar(String),
    Array(Vec<TomlValue>),
    Table(Vec<(String, TomlValue)>),
}

impl TomlValue {
    fn get(&self, key: &str) -> Option<&TomlValue> {
        match self {
            TomlValue::Table(entries) => entries
                .iter()
                .find(|(entry_key, _)| entry_key == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn py_str(&self) -> Option<String> {
        match self {
            TomlValue::String(text) => Some(text.clone()),
            TomlValue::Bool(value) => Some(if *value { "True" } else { "False" }.to_string()),
            TomlValue::Scalar(text) => Some(text.clone()),
            TomlValue::Array(_) | TomlValue::Table(_) => None,
        }
    }

    fn truthy(&self) -> bool {
        match self {
            TomlValue::String(text) => !text.is_empty(),
            TomlValue::Bool(value) => *value,
            TomlValue::Scalar(_) => true,
            TomlValue::Array(items) => !items.is_empty(),
            TomlValue::Table(entries) => !entries.is_empty(),
        }
    }
}

struct TomlParser {
    chars: Vec<char>,
    pos: usize,
}

impl TomlParser {
    fn new(text: &str) -> Self {
        TomlParser {
            chars: text.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn error<T>(&self, message: &str) -> Result<T, String> {
        Err(format!("{message} (character {})", self.pos + 1))
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
    }

    fn skip_comment(&mut self) {
        if self.peek() == Some('#') {
            while let Some(ch) = self.peek() {
                if ch == '\n' {
                    break;
                }
                self.pos += 1;
            }
        }
    }

    fn skip_ws_comments_newlines(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r' | '\n') => self.pos += 1,
                Some('#') => self.skip_comment(),
                _ => break,
            }
        }
    }

    fn expect_line_end(&mut self) -> Result<(), String> {
        self.skip_inline_ws();
        self.skip_comment();
        match self.peek() {
            None => Ok(()),
            Some('\n') => {
                self.pos += 1;
                Ok(())
            }
            Some('\r') if self.peek_at(1) == Some('\n') => {
                self.pos += 2;
                Ok(())
            }
            _ => self.error("expected end of line"),
        }
    }

    fn parse_document(&mut self) -> Result<TomlValue, String> {
        let mut root: Vec<(String, TomlValue)> = Vec::new();
        let mut current_path: Vec<String> = Vec::new();
        let mut defined_tables: HashSet<Vec<String>> = HashSet::new();
        loop {
            self.skip_ws_comments_newlines();
            let Some(ch) = self.peek() else {
                break;
            };
            if ch == '[' {
                if self.peek_at(1) == Some('[') {
                    return self.error("arrays of tables are not supported");
                }
                self.pos += 1;
                self.skip_inline_ws();
                let path = self.parse_dotted_key()?;
                self.skip_inline_ws();
                if self.bump() != Some(']') {
                    return self.error("expected ']'");
                }
                self.expect_line_end()?;
                if !defined_tables.insert(path.clone()) {
                    return self.error("duplicate table");
                }
                ensure_table(&mut root, &path)?;
                current_path = path;
            } else {
                let key = self.parse_dotted_key()?;
                self.skip_inline_ws();
                if self.bump() != Some('=') {
                    return self.error("expected '='");
                }
                self.skip_inline_ws();
                let value = self.parse_value()?;
                self.expect_line_end()?;
                let mut full = current_path.clone();
                full.extend(key);
                insert_value(&mut root, &full, value)?;
            }
        }
        Ok(TomlValue::Table(root))
    }

    fn parse_dotted_key(&mut self) -> Result<Vec<String>, String> {
        let mut parts = Vec::new();
        loop {
            self.skip_inline_ws();
            parts.push(self.parse_key_segment()?);
            self.skip_inline_ws();
            if self.peek() == Some('.') {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(parts)
    }

    fn parse_key_segment(&mut self) -> Result<String, String> {
        match self.peek() {
            Some('"') => self.parse_basic_string(false),
            Some('\'') => self.parse_literal_string(false),
            Some(ch) if is_toml_bare_key(ch) => {
                let start = self.pos;
                while self.peek().is_some_and(is_toml_bare_key) {
                    self.pos += 1;
                }
                Ok(self.chars[start..self.pos].iter().collect())
            }
            _ => self.error("expected a key"),
        }
    }

    fn parse_value(&mut self) -> Result<TomlValue, String> {
        match self.peek() {
            Some('"') => {
                let multiline = self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"');
                self.parse_basic_string(multiline).map(TomlValue::String)
            }
            Some('\'') => {
                let multiline = self.peek_at(1) == Some('\'') && self.peek_at(2) == Some('\'');
                self.parse_literal_string(multiline).map(TomlValue::String)
            }
            Some('[') => self.parse_array(),
            Some('{') => self.parse_inline_table(),
            Some(_) => self.parse_bare_value(),
            None => self.error("expected a value"),
        }
    }

    fn parse_basic_string(&mut self, multiline: bool) -> Result<String, String> {
        if multiline {
            self.pos += 3;
            if self.peek() == Some('\n') {
                self.pos += 1;
            } else if self.peek() == Some('\r') && self.peek_at(1) == Some('\n') {
                self.pos += 2;
            }
        } else {
            self.pos += 1;
        }
        let mut out = String::new();
        loop {
            if multiline && self.peek() == Some('"') {
                let mut count = 0usize;
                while self.peek_at(count) == Some('"') {
                    count += 1;
                }
                if count >= 3 {
                    if count > 5 {
                        return self.error("too many quotes");
                    }
                    for _ in 0..count - 3 {
                        out.push('"');
                    }
                    self.pos += count;
                    return Ok(out);
                }
                for _ in 0..count {
                    out.push('"');
                }
                self.pos += count;
                continue;
            }
            let Some(ch) = self.bump() else {
                return self.error("unterminated string");
            };
            match ch {
                '"' if !multiline => return Ok(out),
                '\n' if !multiline => return self.error("newline in a basic string"),
                '\r' if !multiline => return self.error("carriage return in a basic string"),
                '\\' => {
                    if multiline && matches!(self.peek(), Some(' ' | '\t' | '\r' | '\n')) {
                        while matches!(self.peek(), Some(' ' | '\t' | '\r' | '\n')) {
                            self.pos += 1;
                        }
                        continue;
                    }
                    let Some(escaped) = self.bump() else {
                        return self.error("unterminated escape sequence");
                    };
                    match escaped {
                        'b' => out.push('\u{08}'),
                        't' => out.push('\t'),
                        'n' => out.push('\n'),
                        'f' => out.push('\u{0c}'),
                        'r' => out.push('\r'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'u' => out.push(self.parse_unicode_escape(4)?),
                        'U' => out.push(self.parse_unicode_escape(8)?),
                        _ => return self.error("unsupported escape sequence"),
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn parse_unicode_escape(&mut self, count: usize) -> Result<char, String> {
        let mut value = 0u32;
        for _ in 0..count {
            let Some(ch) = self.bump() else {
                return self.error("unterminated unicode escape");
            };
            let Some(digit) = ch.to_digit(16) else {
                return self.error("invalid unicode escape");
            };
            value = value * 16 + digit;
        }
        char::from_u32(value)
            .ok_or_else(|| format!("invalid unicode scalar (character {})", self.pos))
    }

    fn parse_literal_string(&mut self, multiline: bool) -> Result<String, String> {
        if multiline {
            self.pos += 3;
            if self.peek() == Some('\n') {
                self.pos += 1;
            } else if self.peek() == Some('\r') && self.peek_at(1) == Some('\n') {
                self.pos += 2;
            }
        } else {
            self.pos += 1;
        }
        let mut out = String::new();
        loop {
            if multiline && self.peek() == Some('\'') {
                let mut count = 0usize;
                while self.peek_at(count) == Some('\'') {
                    count += 1;
                }
                if count >= 3 {
                    if count > 5 {
                        return self.error("too many quotes");
                    }
                    for _ in 0..count - 3 {
                        out.push('\'');
                    }
                    self.pos += count;
                    return Ok(out);
                }
                for _ in 0..count {
                    out.push('\'');
                }
                self.pos += count;
                continue;
            }
            let Some(ch) = self.bump() else {
                return self.error("unterminated string");
            };
            match ch {
                '\'' if !multiline => return Ok(out),
                '\n' if !multiline => return self.error("newline in a literal string"),
                '\r' if !multiline => return self.error("carriage return in a literal string"),
                other => out.push(other),
            }
        }
    }

    fn parse_array(&mut self) -> Result<TomlValue, String> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws_comments_newlines();
            match self.peek() {
                Some(']') => {
                    self.pos += 1;
                    return Ok(TomlValue::Array(items));
                }
                None => return self.error("unterminated array"),
                _ => {}
            }
            items.push(self.parse_value()?);
            self.skip_ws_comments_newlines();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some(']') => {
                    self.pos += 1;
                    return Ok(TomlValue::Array(items));
                }
                _ => return self.error("expected ',' or ']'"),
            }
        }
    }

    fn parse_inline_table(&mut self) -> Result<TomlValue, String> {
        self.pos += 1;
        let mut entries: Vec<(String, TomlValue)> = Vec::new();
        self.skip_inline_ws();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(TomlValue::Table(entries));
        }
        loop {
            self.skip_inline_ws();
            let key = self.parse_dotted_key()?;
            self.skip_inline_ws();
            if self.bump() != Some('=') {
                return self.error("expected '='");
            }
            self.skip_inline_ws();
            let value = self.parse_value()?;
            insert_value(&mut entries, &key, value)?;
            self.skip_inline_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_inline_ws();
                    if self.peek() == Some('}') {
                        return self.error("trailing comma in an inline table");
                    }
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(TomlValue::Table(entries));
                }
                _ => return self.error("expected ',' or '}'"),
            }
        }
    }

    fn parse_bare_value(&mut self) -> Result<TomlValue, String> {
        let start = self.pos;
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() || matches!(ch, ',' | ']' | '}' | '#') {
                break;
            }
            self.pos += 1;
        }
        if self.pos == start {
            return self.error("expected a value");
        }
        let token: String = self.chars[start..self.pos].iter().collect();
        match token.as_str() {
            "true" => Ok(TomlValue::Bool(true)),
            "false" => Ok(TomlValue::Bool(false)),
            _ => {
                if is_number_token(&token) || is_datetime_token(&token) {
                    Ok(TomlValue::Scalar(token))
                } else {
                    self.error("unsupported value")
                }
            }
        }
    }
}

fn is_toml_bare_key(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-')
}

fn is_number_token(token: &str) -> bool {
    let body = token.strip_prefix(['+', '-']).unwrap_or(token);
    if matches!(body, "inf" | "nan") {
        return true;
    }
    if let Some(hex) = body.strip_prefix("0x") {
        return !hex.is_empty() && hex.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '_');
    }
    if let Some(oct) = body.strip_prefix("0o") {
        return !oct.is_empty() && oct.chars().all(|ch| matches!(ch, '0'..='7' | '_'));
    }
    if let Some(bin) = body.strip_prefix("0b") {
        return !bin.is_empty() && bin.chars().all(|ch| matches!(ch, '0' | '1' | '_'));
    }
    let chars: Vec<char> = body.chars().collect();
    let mut index = 0usize;
    let mut digits = 0usize;
    while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '_') {
        if chars[index].is_ascii_digit() {
            digits += 1;
        }
        index += 1;
    }
    if digits == 0 {
        return false;
    }
    if chars.get(index) == Some(&'.') {
        index += 1;
        let mut fraction = 0usize;
        while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '_') {
            if chars[index].is_ascii_digit() {
                fraction += 1;
            }
            index += 1;
        }
        if fraction == 0 {
            return false;
        }
    }
    if matches!(chars.get(index), Some('e' | 'E')) {
        index += 1;
        if matches!(chars.get(index), Some('+' | '-')) {
            index += 1;
        }
        let mut exponent = 0usize;
        while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '_') {
            if chars[index].is_ascii_digit() {
                exponent += 1;
            }
            index += 1;
        }
        if exponent == 0 {
            return false;
        }
    }
    index == chars.len()
}

fn is_datetime_token(token: &str) -> bool {
    let chars: Vec<char> = token.chars().collect();
    let date_like = chars.len() >= 10
        && chars[..4].iter().all(char::is_ascii_digit)
        && chars[4] == '-'
        && chars[5..7].iter().all(char::is_ascii_digit)
        && chars[7] == '-'
        && chars[8..10].iter().all(char::is_ascii_digit);
    let time_like = chars.len() >= 5
        && chars[..2].iter().all(char::is_ascii_digit)
        && chars[2] == ':'
        && chars[3..5].iter().all(char::is_ascii_digit);
    if !date_like && !time_like {
        return false;
    }
    chars.iter().all(|ch| {
        ch.is_ascii_digit() || matches!(ch, '-' | ':' | '.' | '+' | 'T' | 't' | 'Z' | 'z')
    })
}

fn insert_value(
    table: &mut Vec<(String, TomlValue)>,
    path: &[String],
    value: TomlValue,
) -> Result<(), String> {
    let Some((first, rest)) = path.split_first() else {
        return Err("empty key".to_string());
    };
    if rest.is_empty() {
        if table.iter().any(|(key, _)| key == first) {
            return Err(format!("duplicate key '{first}'"));
        }
        table.push((first.clone(), value));
        return Ok(());
    }
    if let Some((_, entry)) = table.iter_mut().find(|(key, _)| key == first) {
        return match entry {
            TomlValue::Table(entries) => insert_value(entries, rest, value),
            _ => Err(format!("key '{first}' is not a table")),
        };
    }
    let mut entries = Vec::new();
    insert_value(&mut entries, rest, value)?;
    table.push((first.clone(), TomlValue::Table(entries)));
    Ok(())
}

fn ensure_table(table: &mut Vec<(String, TomlValue)>, path: &[String]) -> Result<(), String> {
    let Some((first, rest)) = path.split_first() else {
        return Ok(());
    };
    if rest.is_empty() {
        if let Some((_, entry)) = table.iter_mut().find(|(key, _)| key == first) {
            return match entry {
                TomlValue::Table(_) => Ok(()),
                _ => Err(format!("key '{first}' is not a table")),
            };
        }
        table.push((first.clone(), TomlValue::Table(Vec::new())));
        return Ok(());
    }
    if let Some((_, entry)) = table.iter_mut().find(|(key, _)| key == first) {
        return match entry {
            TomlValue::Table(entries) => ensure_table(entries, rest),
            _ => Err(format!("key '{first}' is not a table")),
        };
    }
    let mut entries = Vec::new();
    ensure_table(&mut entries, rest)?;
    table.push((first.clone(), TomlValue::Table(entries)));
    Ok(())
}

fn parse_pyproject(text: &str) -> Result<Vec<(String, String)>, String> {
    let document = TomlParser::new(text)
        .parse_document()
        .map_err(|error| format!("pyproject.toml: {error}"))?;
    let Some(project) = document.get("project") else {
        return Ok(Vec::new());
    };
    if !matches!(project, TomlValue::Table(_)) {
        return Err("pyproject.toml: `project` must be a table.".to_string());
    }
    let mut raw_specs: Vec<String> = Vec::new();
    if let Some(dependencies) = project.get("dependencies") {
        collect_toml_strings(dependencies, "project.dependencies", &mut raw_specs)?;
    }
    if let Some(groups) = project.get("optional-dependencies") {
        match groups {
            TomlValue::Table(entries) => {
                for (group, value) in entries {
                    collect_toml_strings(
                        value,
                        &format!("project.optional-dependencies.{group}"),
                        &mut raw_specs,
                    )?;
                }
            }
            other if !other.truthy() => {}
            _ => {
                return Err(
                    "pyproject.toml: `project.optional-dependencies` must be a table.".to_string(),
                );
            }
        }
    }
    let mut out = Vec::new();
    for raw in raw_specs {
        if let Some((name, spec)) = parse_py_spec(&raw) {
            out.push((name, spec));
        }
    }
    Ok(out)
}

fn collect_toml_strings(
    value: &TomlValue,
    label: &str,
    out: &mut Vec<String>,
) -> Result<(), String> {
    match value {
        TomlValue::Array(items) => {
            for item in items {
                let text = item
                    .py_str()
                    .ok_or_else(|| format!("pyproject.toml: `{label}` must contain strings."))?;
                out.push(text);
            }
            Ok(())
        }
        other if !other.truthy() => Ok(()),
        _ => Err(format!("pyproject.toml: `{label}` must be an array.")),
    }
}

// ---------------------------------------------------------------------------
// Version classification
// ---------------------------------------------------------------------------

/// Whether a version looks like a pre-release (`-alpha`, `-beta`, `-rc`,
/// `-dev`, `-pre`, or suffixes like `1.0.0a1`).
pub fn is_prerelease(version: Option<&str>) -> bool {
    let Some(version) = version else {
        return false;
    };
    let text = py_strip(version);
    if text.is_empty() {
        return false;
    }
    let lower = text.to_lowercase();
    for marker in ["-alpha", "-beta", "-rc", "-dev", "-pre"] {
        if lower.contains(marker) {
            return true;
        }
    }
    let chars: Vec<char> = lower.chars().collect();
    let mut rest = chars.len();
    while rest > 0 && chars[rest - 1].is_ascii_digit() {
        rest -= 1;
    }
    for suffix in ["dev", "rc", "b", "a"] {
        let suffix_chars: Vec<char> = suffix.chars().collect();
        if rest >= suffix_chars.len()
            && chars[rest - suffix_chars.len()..rest] == suffix_chars[..]
            && rest > suffix_chars.len()
            && chars[rest - suffix_chars.len() - 1].is_ascii_digit()
        {
            return true;
        }
    }

    false
}

fn parse_digits_u128(chars: &[char]) -> Option<u128> {
    if chars.is_empty() {
        return None;
    }
    let mut value = 0u128;
    for &ch in chars {
        let digit = ch.to_digit(10)?;
        value = value.checked_mul(10)?.checked_add(u128::from(digit))?;
    }
    Some(value)
}

fn parse_ver_tuple(text: &str) -> Option<(u128, u128, u128)> {
    let chars: Vec<char> = py_strip(text).chars().collect();
    let len = chars.len();
    for start in 0..len {
        let mut index = start;
        if chars[index] == 'v' {
            index += 1;
        }
        let major_start = index;
        while index < len && chars[index].is_ascii_digit() {
            index += 1;
        }
        if index == major_start {
            continue;
        }
        let major = parse_digits_u128(&chars[major_start..index])?;
        if chars.get(index) != Some(&'.') {
            continue;
        }
        index += 1;
        let minor_start = index;
        while index < len && chars[index].is_ascii_digit() {
            index += 1;
        }
        if index == minor_start {
            continue;
        }
        let minor = parse_digits_u128(&chars[minor_start..index])?;
        let mut patch = 0u128;
        if chars.get(index) == Some(&'.') {
            let patch_start = index + 1;
            let mut end = patch_start;
            while end < len && chars[end].is_ascii_digit() {
                end += 1;
            }
            if end > patch_start {
                patch = parse_digits_u128(&chars[patch_start..end])?;
            }
        }
        return Some((major, minor, patch));
    }
    None
}

/// The bump class of `latest` relative to `current`: `unknown`, `up-to-date`,
/// `major`, `minor` or `patch`.
pub fn classify_bump(current: &str, latest: Option<&str>) -> &'static str {
    let Some(latest) = latest else {
        return "unknown";
    };
    if latest.is_empty() {
        return "unknown";
    }
    let Some(current_tuple) = parse_ver_tuple(current) else {
        return "unknown";
    };
    let Some(latest_tuple) = parse_ver_tuple(latest) else {
        return "unknown";
    };
    if latest_tuple <= current_tuple {
        return "up-to-date";
    }
    if latest_tuple.0 > current_tuple.0 {
        return "major";
    }
    if latest_tuple.1 > current_tuple.1 {
        return "minor";
    }
    "patch"
}

/// Whether `spec` is an exact PyPI pin (`==1.2.3`, `== 1.2`, `==v1.2.3`).
pub fn is_exact_pin(spec: &str) -> bool {
    let chars: Vec<char> = py_strip(spec).chars().collect();
    let len = chars.len();
    if chars.len() < 3 || chars[0] != '=' || chars[1] != '=' {
        return false;
    }
    let mut index = 2usize;
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    if chars.get(index) == Some(&'v') {
        index += 1;
    }
    let digits_start = index;
    while index < len && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == digits_start {
        return false;
    }
    loop {
        if chars.get(index) == Some(&'.') {
            let mut end = index + 1;
            let segment_start = end;
            while end < len && chars[end].is_ascii_digit() {
                end += 1;
            }
            if end > segment_start {
                index = end;
                continue;
            }
        }
        break;
    }
    index == len
}

// ---------------------------------------------------------------------------
// Dates and the registry lookups
// ---------------------------------------------------------------------------

/// A calendar date in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn new(year: i64, month: u32, day: u32) -> Date {
        Date { year, month, day }
    }

    fn days_since_epoch(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }
}

/// Today's date in UTC, like `datetime.now(timezone.utc).date()`.
pub fn today_utc() -> Date {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days(seconds.div_euclid(86_400))
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let month_prime = (i64::from(month) + 9) % 12;
    let doy = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> Date {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let doe = shifted - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let month_prime = (5 * doy + 2) / 153;
    let day = doy - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    Date::new(year, month as u32, day as u32)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn parse_iso_date(text: &str) -> Option<Date> {
    let chars: Vec<char> = text.chars().collect();
    let parse_part = |slice: &[char]| -> Option<i64> {
        if slice.is_empty() || !slice.iter().all(char::is_ascii_digit) {
            return None;
        }
        let text: String = slice.iter().collect();
        text.parse::<i64>().ok()
    };
    let (year, month, day) = if chars.len() == 10 && chars[4] == '-' && chars[7] == '-' {
        (
            parse_part(&chars[0..4])?,
            parse_part(&chars[5..7])? as u32,
            parse_part(&chars[8..10])? as u32,
        )
    } else if chars.len() == 8 && chars.iter().all(char::is_ascii_digit) {
        (
            parse_part(&chars[0..4])?,
            parse_part(&chars[4..6])? as u32,
            parse_part(&chars[6..8])? as u32,
        )
    } else {
        return None;
    };
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    if day == 0 || day > days_in_month(year, month) {
        return None;
    }
    Some(Date::new(year, month, day))
}

fn age_days(timestamp: Option<&Value>, today: Date) -> Option<i64> {
    let value = timestamp?;
    if !py_truthy(value) {
        return None;
    }
    let text = py_str(value);
    let prefix: String = text.chars().take(10).collect();
    let day = parse_iso_date(&prefix)?;
    Some(today.days_since_epoch() - day.days_since_epoch())
}

/// What a registry lookup returned; `unknown` has no latest version, no age
/// and no licence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    pub latest: Option<String>,
    pub age_days: Option<i64>,
    pub license: String,
}

impl Lookup {
    pub fn unknown() -> Lookup {
        Lookup {
            latest: None,
            age_days: None,
            license: String::new(),
        }
    }
}

/// `urllib.parse.quote` with the unreserved set of Python 3: ASCII letters,
/// digits and `_.-~` stay, everything else is `%XX` of its UTF-8 bytes.
/// `safe_slash` is `true` for the default `safe="/"` and `false` for npm.
pub fn percent_encode(text: &str, safe_slash: bool) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::new();
    for &byte in text.as_bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'_' | b'.' | b'-' | b'~')
            || (safe_slash && byte == b'/');
        if keep {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    out
}

fn py_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => *number != 0.0,
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
    }
}

fn py_number_str(number: f64) -> String {
    if number.is_nan() {
        return "nan".to_string();
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if number == 0.0 {
        return if number.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .to_string();
    }
    if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        return (number as i64).to_string();
    }
    number.to_string()
}

fn py_repr(value: &Value) -> String {
    match value {
        Value::String(text) => {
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
                    other if other == quote => {
                        out.push('\\');
                        out.push(other);
                    }
                    other => out.push(other),
                }
            }
            out.push(quote);
            out
        }
        other => py_str(other),
    }
}

fn py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => py_number_str(*number),
        Value::String(text) => text.clone(),
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(py_repr).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(entries) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, item)| format!(
                    "{}: {}",
                    py_repr(&Value::String(key.clone())),
                    py_repr(item)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn py_int_value(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(flag) => Some(i64::from(*flag)),
        Value::Number(number) if number.is_finite() => {
            let truncated = number.trunc();
            if truncated >= i64::MIN as f64 && truncated <= i64::MAX as f64 {
                Some(truncated as i64)
            } else {
                None
            }
        }
        Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn latest_from_value(value: Option<&Value>) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(other) => Some(py_str(other)),
    }
}

fn is_line_break(ch: char) -> bool {
    matches!(
        ch,
        '\n' | '\r'
            | '\u{0b}'
            | '\u{0c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// The first line of `text` with the semantics of `str.splitlines()[0]`.
fn splitlines_first(text: &str) -> &str {
    if text.is_empty() {
        return "";
    }
    for (index, ch) in text.char_indices() {
        if is_line_break(ch) {
            return &text[..index];
        }
    }
    text
}

fn take_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

fn license_expression_or_license(info: &Value) -> String {
    let expression = info
        .get("license_expression")
        .filter(|value| py_truthy(value));
    let chosen = expression.or_else(|| info.get("license").filter(|value| py_truthy(value)));
    chosen.map(py_str).unwrap_or_default()
}

fn truncated_license(data: &Value) -> String {
    match data.get("license") {
        Some(value) if py_truthy(value) => take_chars(&py_str(value), 60),
        _ => String::new(),
    }
}

/// Parses a PyPI registry payload (`/pypi/<name>/json`).
pub fn parse_pypi_payload(payload: &str, today: Date) -> Lookup {
    let Ok(data) = json::parse(payload) else {
        return Lookup::unknown();
    };
    if !py_truthy(&data) {
        return Lookup::unknown();
    }
    let Some(info) = data.get("info") else {
        return Lookup::unknown();
    };
    if !matches!(info, Value::Object(_)) {
        return Lookup::unknown();
    }
    let latest = latest_from_value(info.get("version"));
    let timestamp = data
        .get("releases")
        .filter(|value| py_truthy(value))
        .and_then(|releases| releases.get(latest.as_deref().unwrap_or("")))
        .and_then(Value::as_array)
        .and_then(|files| files.first())
        .and_then(|file| file.get("upload_time_iso_8601"));
    let license = take_chars(splitlines_first(&license_expression_or_license(info)), 60);
    Lookup {
        latest,
        age_days: age_days(timestamp, today),
        license,
    }
}

/// Parses an npm registry payload (`/<name>`).
pub fn parse_npm_payload(payload: &str, today: Date) -> Lookup {
    let Ok(data) = json::parse(payload) else {
        return Lookup::unknown();
    };
    if !py_truthy(&data) {
        return Lookup::unknown();
    }
    let latest = data
        .get("dist-tags")
        .filter(|value| py_truthy(value))
        .and_then(|tags| latest_from_value(tags.get("latest")));
    let timestamp = data
        .get("time")
        .filter(|value| py_truthy(value))
        .and_then(|time| time.get(latest.as_deref().unwrap_or("")));
    Lookup {
        latest,
        age_days: age_days(timestamp, today),
        license: truncated_license(&data),
    }
}

/// Parses a PlatformIO registry payload (`/v3/packages/platformio/library/<owner>/<pkg>`).
pub fn parse_platformio_payload(payload: &str, today: Date) -> Lookup {
    let Ok(data) = json::parse(payload) else {
        return Lookup::unknown();
    };
    if !py_truthy(&data) {
        return Lookup::unknown();
    }
    let version = data.get("version").filter(|value| py_truthy(value));
    let (latest, released) = match version {
        Some(version) if matches!(version, Value::Object(_)) => (
            latest_from_value(version.get("name")),
            version.get("released"),
        ),
        _ => (None, None),
    };
    Lookup {
        latest,
        age_days: age_days(released, today),
        license: truncated_license(&data),
    }
}

fn fetch_text(url: &str) -> Option<String> {
    let output = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "12",
            "--header",
            "Accept: application/json",
            "--header",
            "User-Agent: legendarylionman-deps-check/1.0",
            url,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

/// Looks the latest version of `dep` up in its registry through `curl`.
pub fn lookup_latest_network(dep: &Dep, today: Date) -> Lookup {
    match dep.ecosystem.as_str() {
        "pypi" => {
            let url = format!(
                "https://pypi.org/pypi/{}/json",
                percent_encode(&dep.name, true)
            );
            fetch_text(&url)
                .map(|payload| parse_pypi_payload(&payload, today))
                .unwrap_or_else(Lookup::unknown)
        }
        "npm" => {
            let url = format!(
                "https://registry.npmjs.org/{}",
                percent_encode(&dep.name, false)
            );
            fetch_text(&url)
                .map(|payload| parse_npm_payload(&payload, today))
                .unwrap_or_else(Lookup::unknown)
        }
        "platformio" if dep.name.contains('/') => {
            let (owner, package) = dep.name.split_once('/').unwrap_or((dep.name.as_str(), ""));
            let url = format!(
                "https://api.registry.platformio.org/v3/packages/platformio/library/{}/{}",
                percent_encode(owner, true),
                percent_encode(package, true)
            );
            fetch_text(&url)
                .map(|payload| parse_platformio_payload(&payload, today))
                .unwrap_or_else(Lookup::unknown)
        }
        _ => Lookup::unknown(),
    }
}

// ---------------------------------------------------------------------------
// Evaluation, JSON and Markdown
// ---------------------------------------------------------------------------

/// One evaluated dependency row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub ecosystem: String,
    pub name: String,
    pub spec: String,
    pub source: String,
    pub latest: Option<String>,
    pub bump: &'static str,
    pub age_days: Option<i64>,
    pub cooldown_ok: bool,
    pub license: String,
    pub license_ok: bool,
    pub ignored: bool,
    pub safe_update: bool,
}

impl Row {
    fn to_value(&self) -> Value {
        Value::Object(vec![
            (
                "ecosystem".to_string(),
                Value::String(self.ecosystem.clone()),
            ),
            ("name".to_string(), Value::String(self.name.clone())),
            ("spec".to_string(), Value::String(self.spec.clone())),
            ("source".to_string(), Value::String(self.source.clone())),
            (
                "latest".to_string(),
                match &self.latest {
                    Some(latest) => Value::String(latest.clone()),
                    None => Value::Null,
                },
            ),
            ("bump".to_string(), Value::String(self.bump.to_string())),
            (
                "age_days".to_string(),
                match self.age_days {
                    Some(days) => Value::Number(days as f64),
                    None => Value::Null,
                },
            ),
            ("cooldown_ok".to_string(), Value::Bool(self.cooldown_ok)),
            ("license".to_string(), Value::String(self.license.clone())),
            ("license_ok".to_string(), Value::Bool(self.license_ok)),
            ("ignored".to_string(), Value::Bool(self.ignored)),
            ("safe_update".to_string(), Value::Bool(self.safe_update)),
        ])
    }
}

/// The evaluated dependency report.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub profile: Profile,
    pub offline: bool,
    pub policy: Policy,
    pub auto_pr_enabled: bool,
    pub dependencies: Vec<Row>,
    pub updates_available: usize,
    pub safe_candidates: Vec<Row>,
    pub license_violations: Vec<Row>,
    pub applied_files: Option<Vec<String>>,
}

fn policy_string_list(policy: &Policy, key: &str) -> Result<Vec<String>, String> {
    match policy.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items.iter().map(py_str).collect()),
        Some(other) if !py_truthy(other) => Ok(Vec::new()),
        Some(_) => Err(format!("tools/deps-policy.json `{key}` must be a list.")),
    }
}

/// Evaluates the dependencies with an injected lookup and environment.
pub fn evaluate_dependencies_with(
    root: &Path,
    profile: Profile,
    offline: bool,
    today: Date,
    lookup: &dyn Fn(&Dep, Date) -> Lookup,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Report, String> {
    let resolved = resolve_root(root);
    let policy = load_policy(&resolved)?;
    let disallowed: HashSet<String> = policy_string_list(&policy, "disallowed_licenses")?
        .into_iter()
        .map(|license| license.to_lowercase())
        .collect();
    let ignored: HashSet<String> = policy_string_list(&policy, "ignore_packages")?
        .into_iter()
        .map(|package| package.to_lowercase())
        .collect();
    let cooldown = policy.cooldown_days();

    let mut items: Vec<Row> = Vec::new();
    let mut safe_candidates: Vec<Row> = Vec::new();
    let mut license_violations: Vec<Row> = Vec::new();

    for dep in parse_dependencies(&resolved, profile)? {
        let meta = if offline {
            Lookup::unknown()
        } else {
            lookup(&dep, today)
        };
        let latest = meta.latest;
        let bump = if offline {
            "offline"
        } else if is_prerelease(latest.as_deref()) {
            "prerelease"
        } else {
            classify_bump(&dep.spec, latest.as_deref())
        };
        let license = meta.license;
        let license_ok = !(!license.is_empty() && disallowed.contains(&license.to_lowercase()));
        let age = meta.age_days;
        let cooldown_ok = age.is_some_and(|days| days >= cooldown);
        let is_ignored = ignored.contains(&dep.name.to_lowercase());
        let exact_pypi_pin =
            dep.ecosystem == "pypi" && dep.source == "pyproject.toml" && is_exact_pin(&dep.spec);
        let supported_edit_ecosystem = exact_pypi_pin
            || (dep.ecosystem == "platformio" && dep.source == "platformio.ini")
            || (dep.ecosystem == "pypi"
                && dep.name == "platformio"
                && dep.source.starts_with(".github/workflows/"));
        let safe_update = !offline
            && !is_ignored
            && license_ok
            && cooldown_ok
            && matches!(bump, "patch" | "minor")
            && supported_edit_ecosystem;
        let row = Row {
            ecosystem: dep.ecosystem,
            name: dep.name,
            spec: dep.spec,
            source: dep.source,
            latest,
            bump,
            age_days: age,
            cooldown_ok,
            license,
            license_ok,
            ignored: is_ignored,
            safe_update,
        };
        if !row.license_ok {
            license_violations.push(row.clone());
        }
        if row.safe_update {
            safe_candidates.push(row.clone());
        }
        items.push(row);
    }

    let updates_available = items
        .iter()
        .filter(|row| matches!(row.bump, "major" | "minor" | "patch"))
        .count();
    Ok(Report {
        profile,
        offline,
        auto_pr_enabled: should_open_pr(&policy, false, env),
        policy,
        dependencies: items,
        updates_available,
        safe_candidates,
        license_violations,
        applied_files: None,
    })
}

/// The JSON report, formatted like `json.dumps(report, indent=2,
/// ensure_ascii=False) + "\n"`.
pub fn report_json(report: &Report) -> String {
    let mut entries = vec![
        (
            "profile".to_string(),
            Value::String(report.profile.as_str().to_string()),
        ),
        ("offline".to_string(), Value::Bool(report.offline)),
        ("policy".to_string(), report.policy.to_value()),
        (
            "auto_pr_enabled".to_string(),
            Value::Bool(report.auto_pr_enabled),
        ),
        (
            "dependencies".to_string(),
            Value::Array(report.dependencies.iter().map(Row::to_value).collect()),
        ),
        (
            "updates_available".to_string(),
            Value::Number(report.updates_available as f64),
        ),
        (
            "safe_candidates".to_string(),
            Value::Array(report.safe_candidates.iter().map(Row::to_value).collect()),
        ),
        (
            "license_violations".to_string(),
            Value::Array(
                report
                    .license_violations
                    .iter()
                    .map(Row::to_value)
                    .collect(),
            ),
        ),
    ];
    if let Some(files) = &report.applied_files {
        entries.push((
            "applied_files".to_string(),
            Value::Array(
                files
                    .iter()
                    .map(|file| Value::String(file.clone()))
                    .collect(),
            ),
        ));
    }
    format!("{}\n", json::to_string_pretty(&Value::Object(entries), 2))
}

fn py_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// The Markdown table of `format_markdown` (ends with a newline).
pub fn format_markdown(report: &Report) -> String {
    let cooldown = report
        .policy
        .get("cooldown_days")
        .map(py_str)
        .unwrap_or_else(|| "None".to_string());
    let auto_pr = if report.auto_pr_enabled {
        "enabled (opt-in)"
    } else {
        "disabled (report-only default)"
    };
    let mut out = String::new();
    out.push_str(&format!(
        "# Dependency Health Report (`{}`)\n\n",
        report.profile.as_str()
    ));
    out.push_str(&format!(
        "- **Automated PR mode (`auto_pr`)**: `{auto_pr}`\n"
    ));
    out.push_str(&format!(
        "- **Cooldown**: `{cooldown}` day(s) | **Tracked items**: `{}` | **Updates available**: `{}` | **Safe update candidates**: `{}`\n\n",
        report.dependencies.len(),
        report.updates_available,
        report.safe_candidates.len()
    ));
    out.push_str(
        "| Ecosystem | Package | Current Spec | Latest | Bump | Age (d) | License | Source |\n",
    );
    out.push_str("| :--- | :--- | :--- | :--- | :--- | :---: | :--- | :--- |\n");
    for row in &report.dependencies {
        let latest = match &row.latest {
            Some(latest) if !latest.is_empty() => latest.clone(),
            _ if report.offline => "-".to_string(),
            _ => "unknown".to_string(),
        };
        let age = row
            .age_days
            .map(|days| days.to_string())
            .unwrap_or_else(|| "-".to_string());
        let mut license = if row.license.is_empty() {
            "-".to_string()
        } else {
            row.license.clone()
        };
        if !row.license_ok {
            license = format!("**BLOCKED ({license})**");
        }
        let license = license.replace('|', "/");
        out.push_str(&format!(
            "| `{}` | `{}` | `{}` | `{}` | `{}` | {} | {} | `{}` |\n",
            row.ecosystem, row.name, row.spec, latest, row.bump, age, license, row.source
        ));
    }
    out
}

/// The single summary line of a report.
pub fn summary_line(report: &Report) -> String {
    format!(
        "DEPS CHECK [{}]: items={} updates={} safe={} license_violations={} auto_pr={}",
        report.profile.as_str(),
        report.dependencies.len(),
        report.updates_available,
        report.safe_candidates.len(),
        report.license_violations.len(),
        py_bool(report.auto_pr_enabled)
    )
}

/// The exit code: 1 with licence violations, 0 without.
pub fn exit_code(report: &Report) -> i32 {
    if report.license_violations.is_empty() {
        0
    } else {
        1
    }
}

// ---------------------------------------------------------------------------
// Applying safe updates
// ---------------------------------------------------------------------------

struct Candidates {
    entries: Vec<((String, String, String), String)>,
}

impl Candidates {
    fn from_report(report: &Report) -> Candidates {
        let mut candidates = Candidates {
            entries: Vec::new(),
        };
        for row in &report.safe_candidates {
            let Some(latest) = &row.latest else {
                continue;
            };
            if latest.is_empty() {
                continue;
            }
            let key = (row.ecosystem.clone(), row.name.clone(), row.source.clone());
            match candidates
                .entries
                .iter_mut()
                .find(|(existing, _)| *existing == key)
            {
                Some(existing) => existing.1 = latest.clone(),
                None => candidates.entries.push((key, latest.clone())),
            }
        }
        candidates
    }

    fn get(&self, ecosystem: &str, name: &str, source: &str) -> Option<&str> {
        self.entries
            .iter()
            .find_map(|((eco, entry_name, entry_source), latest)| {
                if eco == ecosystem && entry_name == name && entry_source == source {
                    Some(latest.as_str())
                } else {
                    None
                }
            })
    }
}

/// Applies safe minor/patch updates to `platformio.ini`, exact PyPI pins in
/// `pyproject.toml` and the `platformio==` version in workflows. Returns the
/// changed relative POSIX paths in the order of the Python tool.
pub fn apply_safe_updates(root: &Path, report: &Report) -> Result<Vec<String>, String> {
    let root = resolve_root(root);
    let mut changed: Vec<String> = Vec::new();
    let candidates = Candidates::from_report(report);
    if candidates.entries.is_empty() {
        return Ok(changed);
    }

    let pio_path = root.join("platformio.ini");
    if pio_path.is_file() {
        let text =
            read_text_universal(&pio_path).map_err(|error| format!("platformio.ini: {error}"))?;
        let updated = apply_pio_text(&text, &candidates);
        if updated != text {
            write_lf_file(&pio_path, &updated)?;
            changed.push("platformio.ini".to_string());
        }
    }

    let pyproject_path = root.join("pyproject.toml");
    if pyproject_path.is_file() {
        let text = read_text_universal(&pyproject_path)
            .map_err(|error| format!("pyproject.toml: {error}"))?;
        let mut updated = text.clone();
        for ((ecosystem, name, source), new_version) in &candidates.entries {
            if ecosystem != "pypi" || source != "pyproject.toml" {
                continue;
            }
            updated = replace_pypi_pin(&updated, name, new_version);
        }
        if updated != text {
            write_lf_file(&pyproject_path, &updated)?;
            changed.push("pyproject.toml".to_string());
        }
    }

    let workflows_dir = root.join(".github").join("workflows");
    if workflows_dir.is_dir() {
        let mut workflows: Vec<PathBuf> = Vec::new();
        if let Ok(read_dir) = fs::read_dir(&workflows_dir) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                if path.is_file() && glob_y_ml(name) {
                    workflows.push(path);
                }
            }
        }
        workflows.sort_by_key(|path| path_sort_key(path));
        for workflow in workflows {
            let Some(relative) = relative_posix(&root, &workflow) else {
                continue;
            };
            let Some(new_version) = candidates.get("pypi", "platformio", &relative) else {
                continue;
            };
            let new_version = new_version.to_string();
            let text =
                read_text_universal(&workflow).map_err(|error| format!("{relative}: {error}"))?;
            let updated = replace_pio_cli(&text, &new_version);
            if updated != text {
                write_lf_file(&workflow, &updated)?;
                changed.push(relative);
            }
        }
    }

    Ok(changed)
}

fn resolve_root(root: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(root) {
        return canonical;
    }
    if root.is_absolute() {
        return root.to_path_buf();
    }
    std::env::current_dir()
        .map(|current| current.join(root))
        .unwrap_or_else(|_| root.to_path_buf())
}

fn universal_newlines(text: &str) -> String {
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

fn read_text_universal(path: &Path) -> Result<String, std::io::Error> {
    let bytes = fs::read(path)?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    Ok(universal_newlines(text))
}

fn decode_utf8_ignore(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                out.push_str(valid);
                break;
            }
            Err(error) => {
                let valid_up_to = error.valid_up_to();
                if let Ok(valid) = std::str::from_utf8(&rest[..valid_up_to]) {
                    out.push_str(valid);
                }
                let skip = error
                    .error_len()
                    .unwrap_or_else(|| rest.len() - valid_up_to);
                rest = &rest[valid_up_to + skip..];
                if rest.is_empty() {
                    break;
                }
            }
        }
    }
    out
}

fn read_text_universal_lossy(path: &Path) -> Result<String, std::io::Error> {
    let bytes = fs::read(path)?;
    Ok(universal_newlines(&decode_utf8_ignore(&bytes)))
}

fn write_lf_file(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

// `platformio.ini`: `^(\s*)([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)\s*@\s*([^\s;#]+)(.*)$`
// with MULTILINE. The "blank lines before the entry" quirk of `^(\s*)` is kept.
struct PioMatch {
    start: usize,
    end: usize,
    name_start: usize,
    name_end: usize,
    spec_start: usize,
    spec_end: usize,
}

fn pio_matches(chars: &[char]) -> Vec<PioMatch> {
    let len = chars.len();
    let mut matches = Vec::new();
    let mut index = 0usize;
    while index <= len {
        let line_start = if index == 0 {
            true
        } else {
            chars.get(index - 1) == Some(&'\n')
        };
        if line_start {
            if let Some(matched) = pio_match_at(chars, index) {
                let end = matched.end;
                matches.push(matched);
                index = if end > index { end } else { index + 1 };
                continue;
            }
        }
        if index >= len {
            break;
        }
        index += 1;
    }
    matches
}

fn pio_match_at(chars: &[char], start: usize) -> Option<PioMatch> {
    let len = chars.len();
    let mut index = start;
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    let name_start = index;
    let first_start = index;
    while index < len && is_name_char(chars[index]) {
        index += 1;
    }
    if index == first_start || chars.get(index) != Some(&'/') {
        return None;
    }
    index += 1;
    let second_start = index;
    while index < len && is_name_char(chars[index]) {
        index += 1;
    }
    if index == second_start {
        return None;
    }
    let name_end = index;
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    if chars.get(index) != Some(&'@') {
        return None;
    }
    index += 1;
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    let spec_start = index;
    while index < len && !is_py_space(chars[index]) && chars[index] != ';' && chars[index] != '#' {
        index += 1;
    }
    if index == spec_start {
        return None;
    }
    let spec_end = index;
    while index < len && chars[index] != '\n' {
        index += 1;
    }
    Some(PioMatch {
        start,
        end: index,
        name_start,
        name_end,
        spec_start,
        spec_end,
    })
}

fn apply_pio_text(text: &str, candidates: &Candidates) -> String {
    let chars: Vec<char> = text.chars().collect();
    let matches = pio_matches(&chars);
    if matches.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut last = 0usize;
    for matched in matches {
        out.extend(chars[last..matched.start].iter());
        let name: String = chars[matched.name_start..matched.name_end].iter().collect();
        let spec: String = chars[matched.spec_start..matched.spec_end].iter().collect();
        match candidates.get("platformio", &name, "platformio.ini") {
            Some(new_version) if spec != new_version => {
                out.extend(chars[matched.start..matched.name_start].iter());
                out.push_str(&name);
                out.push_str(" @ ");
                out.push_str(new_version);
                out.extend(chars[matched.spec_end..matched.end].iter());
            }
            _ => out.extend(chars[matched.start..matched.end].iter()),
        }
        last = matched.end;
    }
    out.extend(chars[last..].iter());
    out
}

// `platformio==(\d+\.\d+\.\d+)`: returns the version spans.
fn pio_cli_versions(chars: &[char]) -> Vec<(usize, usize)> {
    let needle: Vec<char> = "platformio==".chars().collect();
    let len = chars.len();
    let mut versions = Vec::new();
    let mut index = 0usize;
    while index + needle.len() <= len {
        if chars[index..index + needle.len()] == needle[..] {
            let version_start = index + needle.len();
            if let Some(version_end) = version_end_at(chars, version_start) {
                versions.push((version_start, version_end));
                index = version_end;
                continue;
            }
        }
        index += 1;
    }
    versions
}

fn version_end_at(chars: &[char], start: usize) -> Option<usize> {
    let len = chars.len();
    let mut index = start;
    for part in 0..3 {
        let digits_start = index;
        while index < len && chars[index].is_ascii_digit() {
            index += 1;
        }
        if index == digits_start {
            return None;
        }
        if part < 2 {
            if chars.get(index) != Some(&'.') {
                return None;
            }
            index += 1;
        }
    }
    Some(index)
}

fn replace_pio_cli(text: &str, new_version: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let versions = pio_cli_versions(&chars);
    if versions.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut last = 0usize;
    for (start, end) in versions {
        out.extend(chars[last..start].iter());
        out.push_str(new_version);
        last = end;
    }
    out.extend(chars[last..].iter());
    out
}

// `uses:\s*([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?)@([^\s#]+)`
struct ActionMatch {
    name: String,
    reference: String,
}

fn action_matches(chars: &[char]) -> Vec<ActionMatch> {
    let needle: Vec<char> = "uses:".chars().collect();
    let len = chars.len();
    let mut matches = Vec::new();
    let mut index = 0usize;
    while index + needle.len() <= len {
        if chars[index..index + needle.len()] == needle[..] {
            if let Some((matched, end)) = action_match_at(chars, index + needle.len()) {
                matches.push(matched);
                index = end;
                continue;
            }
        }
        index += 1;
    }
    matches
}

fn consume_name_chars(chars: &[char], start: usize) -> usize {
    let mut index = start;
    while index < chars.len() && is_name_char(chars[index]) {
        index += 1;
    }
    index
}

fn action_match_at(chars: &[char], start: usize) -> Option<(ActionMatch, usize)> {
    let len = chars.len();
    let mut index = start;
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    let name_start = index;
    let after_owner = consume_name_chars(chars, index);
    if after_owner == index || chars.get(after_owner) != Some(&'/') {
        return None;
    }
    let after_repo = consume_name_chars(chars, after_owner + 1);
    if after_repo == after_owner + 1 {
        return None;
    }
    index = after_repo;
    if chars.get(index) == Some(&'/') {
        let after_path = consume_name_chars(chars, index + 1);
        if after_path > index + 1 {
            index = after_path;
        }
    }
    let name_end = index;
    if chars.get(index) != Some(&'@') {
        return None;
    }
    index += 1;
    let reference_start = index;
    while index < len && !is_py_space(chars[index]) && chars[index] != '#' {
        index += 1;
    }
    if index == reference_start {
        return None;
    }
    let name: String = chars[name_start..name_end].iter().collect();
    let reference: String = chars[reference_start..index].iter().collect();
    Some((ActionMatch { name, reference }, index))
}

// `(["\']NAME(?:\[[^\]]+\])?\s*==\s*)v?\d+(?:\.\d+)*(?=["\'])`
fn replace_pypi_pin(text: &str, name: &str, new_version: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let name_chars: Vec<char> = name.chars().collect();
    let len = chars.len();
    let mut out = String::new();
    let mut index = 0usize;
    while index < len {
        if chars[index] == '"' || chars[index] == '\'' {
            if let Some((group1_end, version_end)) = pypi_pin_at(&chars, index, &name_chars) {
                out.extend(chars[index..group1_end].iter());
                out.push_str(new_version);
                index = version_end;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn pypi_pin_at(chars: &[char], start: usize, name: &[char]) -> Option<(usize, usize)> {
    let len = chars.len();
    let mut index = start + 1;
    if index + name.len() > len {
        return None;
    }
    if chars[index..index + name.len()] != name[..] {
        return None;
    }
    index += name.len();
    if chars.get(index) == Some(&'[') {
        if let Some(relative) = chars[index + 1..].iter().position(|&ch| ch == ']') {
            if relative >= 1 {
                index = index + 1 + relative + 1;
            }
        }
    }
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    if chars.get(index) != Some(&'=') || chars.get(index + 1) != Some(&'=') {
        return None;
    }
    index += 2;
    while index < len && is_py_space(chars[index]) {
        index += 1;
    }
    let group1_end = index;
    if chars.get(index) == Some(&'v') {
        index += 1;
    }
    let digits_start = index;
    while index < len && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == digits_start {
        return None;
    }
    loop {
        if chars.get(index) == Some(&'.') {
            let mut end = index + 1;
            let segment_start = end;
            while end < len && chars[end].is_ascii_digit() {
                end += 1;
            }
            if end > segment_start {
                index = end;
                continue;
            }
        }
        break;
    }
    if matches!(chars.get(index), Some('"' | '\'')) {
        Some((group1_end, index))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Console entry point
// ---------------------------------------------------------------------------

fn run_inner(options: &DepsOptions) -> Result<(String, i32), String> {
    let policy = load_policy(&options.root)?;
    if options.check_policy
        && !options.markdown
        && !options.should_open_pr
        && options.json_out.is_none()
    {
        let cooldown = policy
            .get("cooldown_days")
            .map(py_str)
            .unwrap_or_else(|| "None".to_string());
        return Ok((
            format!(
                "Policy OK (auto_pr={}, cooldown_days={cooldown})\n",
                py_bool(policy.auto_pr())
            ),
            0,
        ));
    }
    if options.should_open_pr {
        let open = should_open_pr(&policy, false, &|name| std::env::var(name).ok());
        return Ok((format!("{open}\n"), 0));
    }

    let today = today_utc();
    let env = |name: &str| std::env::var(name).ok();
    let mut report = evaluate_dependencies_with(
        &options.root,
        options.profile,
        options.offline,
        today,
        &lookup_latest_network,
        &env,
    )?;
    if options.apply_safe_updates {
        let changed = apply_safe_updates(&options.root, &report)?;
        report.applied_files = Some(changed);
    }
    if let Some(path) = &options.json_out {
        write_report_json(path, &report)?;
    }
    let exit = exit_code(&report);
    let output = if options.markdown {
        format_markdown(&report)
    } else {
        summary_line(&report)
    };
    Ok((format!("{output}\n"), exit))
}

fn write_report_json(path: &Path, report: &Report) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    fs::write(path, report_json(report).as_bytes())
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Runs `gkt deps` and returns its console output and exit code.
pub fn run(options: &DepsOptions) -> DepsOutcome {
    match run_inner(options) {
        Ok((stdout, exit_code)) => DepsOutcome {
            stdout,
            stderr: String::new(),
            exit_code,
        },
        Err(message) => DepsOutcome {
            stdout: String::new(),
            stderr: format!("gkt deps: {message}\n"),
            exit_code: 1,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_bumps_are_classified_like_the_python_regex() {
        assert_eq!(classify_bump("1.2.3", Some("1.2.4")), "patch");
        assert_eq!(classify_bump("1.2.3", Some("1.3.0")), "minor");
        assert_eq!(classify_bump("1.2.3", Some("2.0.0")), "major");
        assert_eq!(classify_bump("1.2.3", Some("1.2.3")), "up-to-date");
        assert_eq!(classify_bump("1.2.3", Some("1.2.2")), "up-to-date");
        assert_eq!(classify_bump("1.2.3", Some("0.9.0")), "up-to-date");
        assert_eq!(classify_bump("1.2.3", Some("v2.0.0")), "major");
        assert_eq!(classify_bump("==1.2", Some("1.2.5")), "patch");
        assert_eq!(classify_bump("^1.2.3", Some("2.0.0")), "major");
        assert_eq!(classify_bump("1.2.3", None), "unknown");
        assert_eq!(classify_bump("1.2.3", Some("")), "unknown");
        assert_eq!(classify_bump("no-version", Some("1.2.3")), "unknown");
        assert_eq!(classify_bump("1.2.3", Some("nightly")), "unknown");
    }

    #[test]
    fn pre_release_detection_matches_the_python_regexes() {
        assert!(is_prerelease(Some("1.0.0-alpha.1")));
        assert!(is_prerelease(Some("1.0.0-BETA2")));
        assert!(is_prerelease(Some("2.0.0-rc1")));
        assert!(is_prerelease(Some("2.0.0-dev")));
        assert!(is_prerelease(Some("2.0.0-pre")));
        assert!(is_prerelease(Some("1.0.0a1")));
        assert!(is_prerelease(Some("1.0.0b")));
        assert!(is_prerelease(Some("1.0.0rc2")));
        assert!(is_prerelease(Some("1.0.0dev")));
        assert!(is_prerelease(Some("1.0a1 ")));
        assert!(!is_prerelease(Some("1.0.0")));
        assert!(is_prerelease(Some("1.0.0-preview")));
        assert!(!is_prerelease(Some("1.0.0-post1")));
        assert!(!is_prerelease(Some("1.0.0-ab")));
        assert!(!is_prerelease(None));
    }

    #[test]
    fn exact_pins_match_the_fullmatch_rule() {
        assert!(is_exact_pin("==1.2.3"));
        assert!(is_exact_pin("== 1.2"));
        assert!(is_exact_pin("==v1.2.3"));
        assert!(is_exact_pin(" ==v1 "));
        assert!(is_exact_pin("==1"));
        assert!(!is_exact_pin("==1.2.*"));
        assert!(!is_exact_pin(">=1.2.3"));
        assert!(!is_exact_pin("==1.2."));
        assert!(!is_exact_pin("==1.2.3.post1"));
        assert!(!is_exact_pin("==1.2,<3"));
        assert!(!is_exact_pin("==v"));
        assert!(!is_exact_pin("== x1.2"));
    }

    #[test]
    fn dates_round_trip_and_age_is_measured_in_days() {
        let today = Date::new(2026, 1, 15);
        let value = Value::String("2024-12-20T12:34:56Z".to_string());
        assert_eq!(age_days(Some(&value), today), Some(391));
        let empty = Value::String(String::new());
        assert_eq!(age_days(Some(&empty), today), None);
        let invalid = Value::String("2024-02-30T00:00:00Z".to_string());
        assert_eq!(age_days(Some(&invalid), today), None);
        let leap = Value::String("2024-02-29T00:00:00Z".to_string());
        assert!(age_days(Some(&leap), today).is_some());
        assert_eq!(parse_iso_date("20240115"), Some(Date::new(2024, 1, 15)));
        assert_eq!(parse_iso_date("2024-1-15"), None);
        assert_eq!(civil_from_days(0), Date::new(1970, 1, 1));
        assert_eq!(civil_from_days(days_from_civil(2026, 1, 15)), today);
    }

    #[test]
    fn toml_reader_handles_the_project_sections_and_fails_loudly() {
        let text = r#"
# comment
[project]
dependencies = [
  "one>=1", # inline comment
  "two[extra]==2.0",
]
[project.optional-dependencies]
"ui test" = ['three>=3']
[project.urls]
Homepage = "https://example.com"
[build-system]
requires = ["setuptools>=61"]
build-backend = "setuptools.build_meta"
[tool.demo]
enabled = true
count = 1_000
ratio = 1.5e-3
stamp = 2026-01-15T10:00:00Z
inline = { key = "value", flag = false }
"#;
        assert_eq!(
            parse_pyproject(text).expect("pyproject"),
            vec![
                ("one".to_string(), ">=1".to_string()),
                ("two".to_string(), "==2.0".to_string()),
                ("three".to_string(), ">=3".to_string()),
            ]
        );
        assert!(parse_pyproject("[project]\ndependencies = [\"unclosed\"\n").is_err());
        assert!(parse_pyproject("[[tool.array]]\nname = \"x\"\n").is_err());
        assert!(parse_pyproject("[project]\ndependencies = [\"a\"]\n[project]\n").is_err());
        assert!(parse_pyproject("not a toml line\n").is_err());
        assert_eq!(
            parse_pyproject("[project]\ndependencies = [123]\n").expect("numeric spec"),
            vec![("123".to_string(), "*".to_string())]
        );
    }

    #[test]
    fn markdown_truncates_licenses_with_pipes_and_marks_blocked_rows() {
        let report = Report {
            profile: Profile::Webapp,
            offline: false,
            policy: default_policy(),
            auto_pr_enabled: false,
            dependencies: vec![Row {
                ecosystem: "pypi".to_string(),
                name: "x".to_string(),
                spec: "==1.0".to_string(),
                source: "pyproject.toml".to_string(),
                latest: Some("1.0".to_string()),
                bump: "up-to-date",
                age_days: None,
                cooldown_ok: false,
                license: "BAD | LICENSE".to_string(),
                license_ok: false,
                ignored: false,
                safe_update: false,
            }],
            updates_available: 0,
            safe_candidates: Vec::new(),
            license_violations: Vec::new(),
            applied_files: None,
        };
        let markdown = format_markdown(&report);
        assert!(markdown.contains("**BLOCKED (BAD / LICENSE)**"));
        assert!(markdown.ends_with("\n"));
        assert!(!markdown.contains("| BAD |"));
    }
}
