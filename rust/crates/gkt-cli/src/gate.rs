//! `gkt gate` — the port of `tools/security_gate.py`.
//!
//! The gate collects blocking findings from the audit scanner, the credential
//! scan, the `.gitignore` probes, optional dependency audits, the static
//! WebApp/StopWatch checks, the workflow checks and the time-boxed waivers of
//! `.security-ignore.json`. It prints the same console lines, writes the same
//! Markdown/JSON reports and the same CycloneDX 1.5 SBOM as the Python tool and
//! exits with the same code.
//!
//! The Python reference is the specification for the small language helpers
//! below: Python's `fnmatch.fnmatchcase`, `json.dumps(..., indent=2,
//! ensure_ascii=False)`, `datetime.date.fromisoformat`, the `re` patterns of the
//! tool and the breadth-first order of `ast.walk`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use gkt_core::json::{Value, to_string_pretty};

use crate::audit;
use crate::sha1;

const SEVERITY_COUNT: usize = 4;

/// Options of `gkt gate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateOptions {
    pub root: PathBuf,
    pub profile: Profile,
    pub fail_on: Severity,
    pub offline: bool,
    pub out: Option<PathBuf>,
    pub json_out: Option<PathBuf>,
    pub sbom_out: Option<PathBuf>,
    pub release_version: Option<String>,
    pub commit: Option<String>,
    pub validate_sbom: bool,
}

/// The repository profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Webapp,
    Stopwatch,
}

impl Profile {
    pub fn as_str(self) -> &'static str {
        match self {
            Profile::Webapp => "webapp",
            Profile::Stopwatch => "stopwatch",
        }
    }

    pub fn parse(value: &str) -> Option<Profile> {
        match value {
            "webapp" => Some(Profile::Webapp),
            "stopwatch" => Some(Profile::Stopwatch),
            _ => None,
        }
    }
}

/// The severity levels, ordered from most to least severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
}

impl Severity {
    pub const ALL: [Severity; SEVERITY_COUNT] = [
        Severity::Critical,
        Severity::High,
        Severity::Medium,
        Severity::Low,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Critical => "critical",
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
        }
    }

    pub fn upper(self) -> &'static str {
        match self {
            Severity::Critical => "CRITICAL",
            Severity::High => "HIGH",
            Severity::Medium => "MEDIUM",
            Severity::Low => "LOW",
        }
    }

    pub fn rank(self) -> usize {
        Severity::ALL
            .iter()
            .position(|candidate| *candidate == self)
            .unwrap_or(SEVERITY_COUNT - 1)
    }

    pub fn parse(value: &str) -> Option<Severity> {
        Severity::ALL
            .into_iter()
            .find(|candidate| candidate.as_str() == value)
    }

    fn from_external(value: &str, default: Severity) -> Severity {
        Severity::parse(&value.to_lowercase()).unwrap_or(default)
    }
}

/// What one gate run printed, wrote and returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateOutcome {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl GateOutcome {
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
// Constants of the Python reference
// ---------------------------------------------------------------------------

const SKIP_DIRS: [&str; 14] = [
    ".git",
    ".pio",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".venv",
    "venv",
    "node_modules",
    "qa_screenshots",
    ".meta",
    ".tmp",
    "dist",
    "build",
];

const TEXT_SKIP_EXTS: [&str; 34] = [
    ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".bmp", ".svg", ".mp3", ".wav", ".flac",
    ".ogg", ".mp4", ".mov", ".webm", ".db", ".db-wal", ".db-shm", ".sqlite", ".sqlite3", ".pyc",
    ".pyo", ".woff", ".woff2", ".ttf", ".otf", ".eot", ".bin", ".elf", ".uf2", ".zip", ".gz",
    ".tar", ".pdf",
];

const FORBIDDEN_SECRET_EXACT: [&str; 12] = [
    ".env",
    "id_rsa",
    "id_ed25519",
    "credentials.json",
    "secrets.json",
    "secrets.yaml",
    "secrets.yml",
    "secrets.h",
    "watch_config.h",
    ".pypirc",
    ".npmrc",
    "token.json",
];

const FORBIDDEN_SECRET_GLOBS: [&str; 11] = [
    ".env.*",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.jks",
    "*.kdbx",
    "id_rsa.*",
    "id_ed25519.*",
    "credentials.*.json",
    "*service-account*.json",
];

const ALLOWED_ENV_EXAMPLES: [&str; 3] = [".env.example", ".env.sample", ".env.template"];

const COMMON_REQUIRED_IGNORES: [(&str, &str); 13] = [
    (".env", ".env"),
    (".env.*", ".env.local"),
    ("*.pem", "cert.pem"),
    ("*.key", "private.key"),
    ("*.p12", "keystore.p12"),
    ("*.pfx", "cert.pfx"),
    ("credentials*.json", "credentials.json"),
    ("*service-account*.json", "gcp-service-account.json"),
    ("secrets.json", "secrets.json"),
    (".pypirc", ".pypirc"),
    (".npmrc", ".npmrc"),
    ("id_rsa", "id_rsa"),
    ("id_ed25519", "id_ed25519"),
];

const COMMON_RUNTIME_GITIGNORE: [(&str, &str); 4] = [
    (".tmp/", ".tmp/scratch.txt"),
    ("__pycache__/", "__pycache__/mod.pyc"),
    ("*.log", "app.log"),
    (".venv/", ".venv/pyvenv.cfg"),
];

const WEBAPP_REQUIRED_IGNORES: [(&str, &str); 0] = [];

const WEBAPP_RUNTIME_GITIGNORE: [(&str, &str); 6] = [
    ("dist/", "dist/bundle.html"),
    ("*.db", "local.db"),
    ("*.sqlite", "local.sqlite"),
    ("*.sqlite3", "local.sqlite3"),
    (".meta/", ".meta/cache.json"),
    ("node_modules/", "node_modules/pkg/index.js"),
];

const STOPWATCH_REQUIRED_IGNORES: [(&str, &str); 2] = [
    (
        "watch_config.h",
        "02. Implementation/firmware/include/watch_config.h",
    ),
    ("secrets.h", "secrets.h"),
];

const STOPWATCH_RUNTIME_GITIGNORE: [(&str, &str); 5] = [
    (".pio/", ".pio/build/env/firmware.bin"),
    ("*.bin", "firmware.bin"),
    ("*.elf", "firmware.elf"),
    ("*.uf2", "firmware.uf2"),
    ("node_modules/", "node_modules/pkg/index.js"),
];

const SUSPICIOUS_UNIGNORED_GLOBS: [&str; 11] = [
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.sqlite",
    "*.sqlite3",
    "*.bak",
    "*.orig",
    "*.swp",
];

const PLACEHOLDER_VALUES: [&str; 10] = [
    "changeme",
    "change-me",
    "placeholder",
    "example",
    "your-token",
    "your_token",
    "your-api-key",
    "your_api_key",
    "dummy",
    "redacted",
];

const CREDENTIAL_KEYS: [&str; 10] = [
    "RELEASE_TOKEN",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "API_KEY",
    "SECRET_KEY",
    "AWS_SECRET_ACCESS_KEY",
    "MINIMAX_API_KEY",
    "PASSWORD",
    "PASSWD",
    "PRIVATE_KEY",
];

const AUDIT_SECRET_RULES: [&str; 4] = [
    "api_key_or_token",
    "private_key_block",
    "credentialed_db_uri",
    "tracked_local_secret_file",
];

const SECRET_REMEDIATION: &str = "Remove secret/key immediately, rotate the exposed credential, and ignore its filename in .gitignore.";
const HOME_PATH_REMEDIATION: &str =
    "Replace hardcoded user home path with Path(__file__), Path.home(), or tempfile.gettempdir().";

// ---------------------------------------------------------------------------
// Findings and results
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Finding {
    id: String,
    rule: String,
    severity: Severity,
    path: String,
    line: Option<usize>,
    message: String,
    remediation: String,
}

impl Finding {
    fn new(
        rule: &str,
        severity: Severity,
        path: &str,
        message: String,
        line: Option<usize>,
        remediation: &str,
    ) -> Finding {
        let location = location_text(path, line);
        Finding {
            id: format!("{rule}:{location}"),
            rule: rule.to_string(),
            severity,
            path: path.to_string(),
            line,
            message,
            remediation: remediation.to_string(),
        }
    }

    fn to_json(&self) -> Value {
        json_object(vec![
            ("id", Value::String(self.id.clone())),
            ("rule", Value::String(self.rule.clone())),
            (
                "severity",
                Value::String(self.severity.as_str().to_string()),
            ),
            ("path", Value::String(self.path.clone())),
            (
                "line",
                match self.line {
                    Some(line) => Value::Number(line as f64),
                    None => Value::Null,
                },
            ),
            ("message", Value::String(self.message.clone())),
            ("remediation", Value::String(self.remediation.clone())),
        ])
    }
}

fn location_text(path: &str, line: Option<usize>) -> String {
    match line {
        Some(value) if value > 0 => format!("{path}:{value}"),
        _ => path.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct WaivedFinding {
    finding: Finding,
    reason: Value,
    expires_at: Value,
}

impl WaivedFinding {
    fn to_json(&self) -> Value {
        let mut entries = vec![
            ("id".to_string(), Value::String(self.finding.id.clone())),
            ("rule".to_string(), Value::String(self.finding.rule.clone())),
            (
                "severity".to_string(),
                Value::String(self.finding.severity.as_str().to_string()),
            ),
            ("path".to_string(), Value::String(self.finding.path.clone())),
            (
                "line".to_string(),
                match self.finding.line {
                    Some(line) => Value::Number(line as f64),
                    None => Value::Null,
                },
            ),
            (
                "message".to_string(),
                Value::String(self.finding.message.clone()),
            ),
            (
                "remediation".to_string(),
                Value::String(self.finding.remediation.clone()),
            ),
            ("waiver_reason".to_string(), self.reason.clone()),
            ("expires_at".to_string(), self.expires_at.clone()),
        ];
        entries.retain(|(_, _)| true);
        Value::Object(entries)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct GitignoreSummary {
    exists: bool,
    missing_secret_patterns: Vec<String>,
    missing_runtime_patterns: Vec<String>,
    tracked_ignored_files: Vec<String>,
}

impl GitignoreSummary {
    fn to_json(&self) -> Value {
        json_object(vec![
            ("exists", Value::Bool(self.exists)),
            (
                "missing_secret_patterns",
                json_string_array(&self.missing_secret_patterns),
            ),
            (
                "missing_runtime_patterns",
                json_string_array(&self.missing_runtime_patterns),
            ),
            (
                "tracked_ignored_files",
                json_string_array(&self.tracked_ignored_files),
            ),
        ])
    }
}

#[derive(Debug, Clone)]
struct GateResult {
    profile: Profile,
    fail_on: Severity,
    offline: bool,
    passed: bool,
    counts: [usize; SEVERITY_COUNT],
    blocking_count: usize,
    waived_count: usize,
    gitignore: GitignoreSummary,
    findings: Vec<Finding>,
    waived: Vec<WaivedFinding>,
}

impl GateResult {
    fn to_json(&self) -> Value {
        let counts = json_object(vec![
            ("critical", Value::Number(self.counts[0] as f64)),
            ("high", Value::Number(self.counts[1] as f64)),
            ("medium", Value::Number(self.counts[2] as f64)),
            ("low", Value::Number(self.counts[3] as f64)),
        ]);
        json_object(vec![
            ("profile", Value::String(self.profile.as_str().to_string())),
            ("fail_on", Value::String(self.fail_on.as_str().to_string())),
            ("offline", Value::Bool(self.offline)),
            ("passed", Value::Bool(self.passed)),
            ("counts", counts),
            ("blocking_count", Value::Number(self.blocking_count as f64)),
            ("waived_count", Value::Number(self.waived_count as f64)),
            ("gitignore", self.gitignore.to_json()),
            (
                "findings",
                Value::Array(self.findings.iter().map(Finding::to_json).collect()),
            ),
            (
                "waived",
                Value::Array(self.waived.iter().map(WaivedFinding::to_json).collect()),
            ),
        ])
    }
}

// ---------------------------------------------------------------------------
// Generic helpers
// ---------------------------------------------------------------------------

fn json_object(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn json_string_array(items: &[String]) -> Value {
    Value::Array(items.iter().cloned().map(Value::String).collect())
}

/// Python's truthiness for a parsed JSON value.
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

/// Python's `str()` for a JSON value.
fn py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => py_number_str(*number),
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{}: {}", py_repr_str(key), py_repr(value)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

/// Python's `repr()` for a JSON value.
fn py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => py_number_str(*number),
        Value::String(text) => py_repr_str(text),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{}: {}", py_repr_str(key), py_repr(value)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn py_number_str(number: f64) -> String {
    if number.is_finite() && number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        (number as i64).to_string()
    } else {
        number.to_string()
    }
}

/// Python's `repr()` for a string (the quoting rules of CPython `unicode_repr`).
fn py_repr_str(text: &str) -> String {
    let has_single = text.contains('\'');
    let has_double = text.contains('"');
    let quote = if has_single && !has_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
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
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn read_text_bytes(path: &Path) -> Option<Vec<u8>> {
    fs::read(path).ok()
}

/// `Path.read_text(encoding="utf-8")`: strict decoding, universal newlines.
fn read_text_strict(path: &Path) -> Option<String> {
    let bytes = read_text_bytes(path)?;
    let text = String::from_utf8(bytes).ok()?;
    Some(universal_newlines(&text))
}

/// `Path.read_text(encoding="utf-8", errors="ignore")`: invalid bytes dropped,
/// universal newlines.
fn read_text_ignore(path: &Path) -> Option<String> {
    let bytes = read_text_bytes(path)?;
    Some(universal_newlines(&audit::decode_utf8_ignore(&bytes)))
}

fn universal_newlines(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_string()
    }
}

fn split_lines(text: &str) -> Vec<String> {
    audit::split_lines(text)
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// Python's `PurePath.suffix` (lowercased).
fn path_suffix_lower(name: &str) -> String {
    match name.rfind('.') {
        Some(position) if position > 0 && position + 1 < name.len() => {
            name[position..].to_lowercase()
        }
        _ => String::new(),
    }
}

/// The last component of a path that may use `/` or `\`.
fn path_name(rel: &str) -> &str {
    rel.rsplit(['/', '\\']).next().unwrap_or(rel)
}

/// Whether a path (absolute or relative) has a component in [`SKIP_DIRS`].
fn has_skipped_part(path: &Path) -> bool {
    path.components().any(|component| {
        let text = component.as_os_str().to_string_lossy();
        SKIP_DIRS.contains(&text.as_ref())
    })
}

/// Resolves the root like `Path(root).resolve()`: absolute, symlinks resolved,
/// without the Windows verbatim prefix.
fn resolve_root(root: &Path) -> PathBuf {
    resolve_path(root)
}

fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

/// A path like Python `Path.resolve()`: absolute, symlinks resolved, without
/// the Windows verbatim prefix. `Path.resolve()` is not strict, so a path that
/// cannot be resolved stays as it is.
fn resolve_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(current) => current.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let canonical = fs::canonicalize(&absolute).unwrap_or(absolute);
    strip_verbatim(&canonical)
}

/// The root-relative path in POSIX form, as the Python tool reports it.
fn relative_posix(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

/// The sort key of Python 3.11 `PurePath` on Windows: the parts, lowercased.
fn py_path_key(path: &Path) -> Vec<String> {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

fn sort_py_paths(paths: &mut [PathBuf]) {
    paths.sort_by_key(|left| py_path_key(left));
}

/// Python `os.scandir` / `Path.iterdir` order (raw directory order).
fn read_dir_raw(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect()
}

fn is_directory(path: &Path) -> bool {
    fs::metadata(path)
        .map(|meta| meta.is_dir())
        .unwrap_or(false)
}

fn is_regular_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|meta| meta.is_file())
        .unwrap_or(false)
}

/// Python `Path.rglob(pattern)` restricted to regular files, in Python's order:
/// the entries of a directory in directory order, then its subdirectories in
/// directory order.
fn rglob_files(base: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if is_directory(base) {
        rglob_into(base, pattern, &mut out);
    }
    out
}

fn rglob_into(directory: &Path, pattern: &str, out: &mut Vec<PathBuf>) {
    let entries = read_dir_raw(directory);
    let mut directories = Vec::new();
    for path in entries {
        if is_directory(&path) {
            directories.push(path);
        } else if is_regular_file(&path) {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if fnmatchcase(&name, pattern) {
                out.push(path);
            }
        }
    }
    for child in directories {
        rglob_into(&child, pattern, out);
    }
}

/// Python `Path.glob(pattern)` for a single pattern without `**`.
fn glob_files(base: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !is_directory(base) {
        return out;
    }
    for path in read_dir_raw(base) {
        if !is_regular_file(&path) {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if fnmatchcase(&name, pattern) {
            out.push(path);
        }
    }
    out
}

/// All regular files below a directory in Python `Path.rglob("*")` order.
fn all_files_python_order(base: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if is_directory(base) {
        all_files_into(base, &mut out);
    }
    out
}

fn all_files_into(directory: &Path, out: &mut Vec<PathBuf>) {
    let entries = read_dir_raw(directory);
    let mut directories = Vec::new();
    for path in entries {
        if is_directory(&path) {
            directories.push(path);
        } else if is_regular_file(&path) {
            out.push(path);
        }
    }
    for child in directories {
        all_files_into(&child, out);
    }
}

// ---------------------------------------------------------------------------
// Python fnmatch.fnmatchcase
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum GlobToken {
    Star,
    Any,
    Literal(char),
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

fn glob_tokens(pattern: &str) -> Vec<GlobToken> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let character = chars[index];
        index += 1;
        match character {
            '*' => {
                if !matches!(tokens.last(), Some(GlobToken::Star)) {
                    tokens.push(GlobToken::Star);
                }
            }
            '?' => tokens.push(GlobToken::Any),
            '[' => {
                let mut end = index;
                if end < chars.len() && chars[end] == '!' {
                    end += 1;
                }
                if end < chars.len() && chars[end] == ']' {
                    end += 1;
                }
                while end < chars.len() && chars[end] != ']' {
                    end += 1;
                }
                if end >= chars.len() {
                    tokens.push(GlobToken::Literal('['));
                } else {
                    let stuff = &chars[index..end];
                    index = end + 1;
                    if stuff.is_empty() {
                        tokens.push(GlobToken::Class {
                            negated: false,
                            ranges: Vec::new(),
                        });
                    } else if stuff == ['!'] {
                        tokens.push(GlobToken::Any);
                    } else {
                        let mut negated = false;
                        let mut start = 0usize;
                        if stuff[0] == '!' {
                            negated = true;
                            start = 1;
                        }
                        let body = &stuff[start..];
                        let mut ranges = Vec::new();
                        let mut position = 0usize;
                        while position < body.len() {
                            if position + 2 < body.len() && body[position + 1] == '-' {
                                let low = body[position];
                                let high = body[position + 2];
                                if low <= high {
                                    ranges.push((low, high));
                                }
                                position += 3;
                            } else {
                                let character = body[position];
                                ranges.push((character, character));
                                position += 1;
                            }
                        }
                        tokens.push(GlobToken::Class { negated, ranges });
                    }
                }
            }
            other => tokens.push(GlobToken::Literal(other)),
        }
    }
    tokens
}

fn class_matches(negated: bool, ranges: &[(char, char)], character: char) -> bool {
    let inside = ranges
        .iter()
        .any(|(low, high)| *low <= character && character <= *high);
    if negated { !inside } else { inside }
}

fn glob_match(tokens: &[GlobToken], name: &[char]) -> bool {
    let mut memo = vec![vec![-1i8; name.len() + 1]; tokens.len() + 1];
    glob_match_at(tokens, name, 0, 0, &mut memo)
}

fn glob_match_at(
    tokens: &[GlobToken],
    name: &[char],
    token_index: usize,
    name_index: usize,
    memo: &mut [Vec<i8>],
) -> bool {
    let cached = memo[token_index][name_index];
    if cached != -1 {
        return cached == 1;
    }
    let result = if token_index == tokens.len() {
        name_index == name.len()
    } else {
        match &tokens[token_index] {
            GlobToken::Star => {
                glob_match_at(tokens, name, token_index + 1, name_index, memo)
                    || (name_index < name.len()
                        && glob_match_at(tokens, name, token_index, name_index + 1, memo))
            }
            GlobToken::Any => {
                name_index < name.len()
                    && glob_match_at(tokens, name, token_index + 1, name_index + 1, memo)
            }
            GlobToken::Literal(wanted) => {
                name_index < name.len()
                    && name[name_index] == *wanted
                    && glob_match_at(tokens, name, token_index + 1, name_index + 1, memo)
            }
            GlobToken::Class { negated, ranges } => {
                name_index < name.len()
                    && class_matches(*negated, ranges, name[name_index])
                    && glob_match_at(tokens, name, token_index + 1, name_index + 1, memo)
            }
        }
    };
    memo[token_index][name_index] = if result { 1 } else { 0 };
    result
}

fn fnmatchcase(name: &str, pattern: &str) -> bool {
    let tokens = glob_tokens(pattern);
    let chars: Vec<char> = name.chars().collect();
    glob_match(&tokens, &chars)
}

// ---------------------------------------------------------------------------
// Python regex helpers (the patterns of security_gate.py)
// ---------------------------------------------------------------------------

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn is_py_space(character: char) -> bool {
    character.is_whitespace() || matches!(character, '\u{1c}'..='\u{1f}')
}

fn skip_space(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && is_py_space(chars[index]) {
        index += 1;
    }
    index
}

fn starts_at(chars: &[char], start: usize, text: &str) -> bool {
    if start > chars.len() {
        return false;
    }
    text.chars()
        .enumerate()
        .all(|(offset, wanted)| chars.get(start + offset) == Some(&wanted))
}

fn starts_ignoring_case(chars: &[char], start: usize, text: &str) -> bool {
    text.chars().enumerate().all(|(offset, wanted)| {
        chars
            .get(start + offset)
            .is_some_and(|found| found.eq_ignore_ascii_case(&wanted))
    })
}

fn contains_at(chars: &[char], start: usize, end: usize, needle: &str) -> bool {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() || end - start < needle_chars.len() {
        return false;
    }
    for position in start..=(end - needle_chars.len()) {
        if chars[position..position + needle_chars.len()] == needle_chars[..] {
            return true;
        }
    }
    false
}

fn is_uri_user_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
}

/// `HTTP_CRED_URI_RE.search(line)`.
fn has_http_cred_uri(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        let after_scheme = if starts_at(&chars, start, "https://") {
            start + 8
        } else if starts_at(&chars, start, "http://") {
            start + 7
        } else {
            continue;
        };
        let mut end_user = after_scheme;
        while end_user < chars.len() && is_uri_user_char(chars[end_user]) {
            end_user += 1;
        }
        if end_user == after_scheme || end_user >= chars.len() || chars[end_user] != ':' {
            continue;
        }
        let password_start = end_user + 1;
        let mut at = password_start;
        while at < chars.len()
            && chars[at] != '@'
            && !is_py_space(chars[at])
            && chars[at] != '"'
            && chars[at] != '\''
            && chars[at] != '<'
            && chars[at] != '>'
        {
            at += 1;
        }
        if at >= chars.len() || chars[at] != '@' || at - password_start < 4 {
            continue;
        }
        let host_start = at + 1;
        let mut host_end = host_start;
        while host_end < chars.len() && is_uri_user_char(chars[host_end]) {
            host_end += 1;
        }
        if host_end > host_start {
            return true;
        }
    }
    false
}

/// `CREDENTIAL_ASSIGN_RE.search(line)`; returns group 3 (the value).
fn credential_assign_value(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        if start > 0 && is_word(chars[start - 1]) {
            continue;
        }
        for keyword in CREDENTIAL_KEYS {
            if !starts_ignoring_case(&chars, start, keyword) {
                continue;
            }
            let after_keyword = start + keyword.chars().count();
            if after_keyword < chars.len() && is_word(chars[after_keyword]) {
                continue;
            }
            let mut position = skip_space(&chars, after_keyword);
            if position >= chars.len() || !matches!(chars[position], ':' | '=') {
                continue;
            }
            position = skip_space(&chars, position + 1);
            if position >= chars.len() || !matches!(chars[position], '"' | '\'') {
                continue;
            }
            let quote = chars[position];
            let value_start = position + 1;
            let mut value_end = value_start;
            while value_end < chars.len() && !matches!(chars[value_end], '"' | '\'' | '\r' | '\n') {
                value_end += 1;
            }
            if value_end - value_start >= 10 && value_end < chars.len() && chars[value_end] == quote
            {
                return Some(chars[value_start..value_end].iter().collect());
            }
        }
    }
    None
}

fn is_placeholder(value: &str) -> bool {
    let trimmed = value.trim();
    let low = trimmed.to_lowercase();
    if PLACEHOLDER_VALUES.contains(&low.as_str()) {
        return true;
    }
    if low.starts_with("<")
        || low.starts_with("${")
        || low.starts_with("{{")
        || low.starts_with("demo")
        || low.starts_with("test")
        || low.starts_with("example")
        || low.starts_with("fake")
        || low.starts_with("sample")
    {
        return true;
    }
    if is_env_reference(trimmed) {
        return true;
    }
    let distinct: std::collections::BTreeSet<char> = low.chars().collect();
    distinct.len() <= 2
}

fn is_env_reference(text: &str) -> bool {
    let mut chars = text.chars();
    if chars.next() != Some('$') {
        return false;
    }
    let mut rest = chars;
    let Some(first) = rest.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    rest.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// `UNSAFE_C_RE.search(line)`; returns group 1.
fn unsafe_c_call(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        if start > 0 && is_word(chars[start - 1]) {
            continue;
        }
        for name in ["strcpy", "strcat", "sprintf", "gets", "vsprintf"] {
            if !starts_at(&chars, start, name) {
                continue;
            }
            let after = start + name.chars().count();
            let position = skip_space(&chars, after);
            if position < chars.len() && chars[position] == '(' {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// `UNSAFE_JS_SINK_RE.search(line)`.
fn has_document_write(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        if start > 0 && is_word(chars[start - 1]) {
            continue;
        }
        if !starts_at(&chars, start, "document.write") {
            continue;
        }
        let position = skip_space(&chars, start + "document.write".len());
        if position < chars.len() && chars[position] == '(' {
            return true;
        }
    }
    false
}

/// `DYNAMIC_INNERHTML_RE.search(line)`.
fn has_dynamic_innerhtml(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        if !starts_at(&chars, start, ".innerHTML") {
            continue;
        }
        let mut position = skip_space(&chars, start + ".innerHTML".len());
        if chars.get(position) == Some(&'+') {
            position += 1;
        }
        if chars.get(position) != Some(&'=') {
            continue;
        }
        position = skip_space(&chars, position + 1);
        while position < chars.len() && !matches!(chars[position], '"' | '\'' | '`' | '\n' | ';') {
            position += 1;
        }
        if chars.get(position) != Some(&'`') {
            continue;
        }
        position += 1;
        let segment_start = position;
        while position < chars.len() && chars[position] != '`' {
            position += 1;
        }
        if contains_at(&chars, segment_start, position, "${") {
            return true;
        }
    }
    false
}

/// `EXTERNAL_URL_ATTR_RE.search(line)` with `re.IGNORECASE`.
fn has_external_url_attr(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        if chars[start] != '<' {
            continue;
        }
        let after_name = if starts_ignoring_case(&chars, start + 1, "script") {
            Some(start + 1 + 6)
        } else if starts_ignoring_case(&chars, start + 1, "link") {
            Some(start + 1 + 4)
        } else {
            None
        };
        let Some(after_name) = after_name else {
            continue;
        };
        if after_name < chars.len() && is_word(chars[after_name]) {
            continue;
        }
        let mut tag_end = after_name;
        while tag_end < chars.len() && chars[tag_end] != '>' {
            tag_end += 1;
        }
        let mut position = after_name;
        while position < tag_end {
            let attr_len = if starts_ignoring_case(&chars, position, "href") {
                Some(4)
            } else if starts_ignoring_case(&chars, position, "src") {
                Some(3)
            } else {
                None
            };
            let Some(attr_len) = attr_len else {
                position += 1;
                continue;
            };
            let mut cursor = skip_space(&chars, position + attr_len);
            if chars.get(cursor) != Some(&'=') {
                position += 1;
                continue;
            }
            cursor = skip_space(&chars, cursor + 1);
            if !matches!(chars.get(cursor), Some('"' | '\'')) {
                position += 1;
                continue;
            }
            cursor += 1;
            if starts_ignoring_case(&chars, cursor, "http://")
                || starts_ignoring_case(&chars, cursor, "https://")
            {
                return true;
            }
            position += 1;
        }
    }
    false
}

/// `LOCALHOST_ALLOW_RE.search(line)` (case-sensitive).
fn has_localhost_allow(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        for prefix in ["https://", "http://"] {
            if !starts_at(&chars, start, prefix) {
                continue;
            }
            let after = start + prefix.len();
            if starts_at(&chars, after, "127.0.0.1") || starts_at(&chars, after, "localhost") {
                return true;
            }
        }
    }
    false
}

/// `ZERO_BIND_RE.search(line)`.
fn has_zero_bind(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        let after_prefix = if starts_at(&chars, start, "host") {
            let mut position = skip_space(&chars, start + 4);
            if chars.get(position) == Some(&'=') {
                position = skip_space(&chars, position + 1);
                Some(position)
            } else {
                None
            }
        } else if chars[start] == '(' {
            Some(skip_space(&chars, start + 1))
        } else if starts_at(&chars, start, "bind") {
            let mut position = skip_space(&chars, start + 4);
            if chars.get(position) == Some(&'(') {
                position = skip_space(&chars, position + 1);
                if chars.get(position) == Some(&'(') {
                    position = skip_space(&chars, position + 1);
                    Some(position)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let Some(position) = after_prefix else {
            continue;
        };
        if !matches!(chars.get(position), Some('"' | '\'')) {
            continue;
        }
        let literal_start = position + 1;
        if starts_at(&chars, literal_start, "0.0.0.0")
            && matches!(chars.get(literal_start + 7), Some('"' | '\''))
        {
            return true;
        }
    }
    false
}

/// `UNTRUSTED_GHA_EXPR_RE.search(line)`.
fn has_untrusted_gha_expr(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    for start in 0..chars.len() {
        if !starts_at(&chars, start, "${{") {
            continue;
        }
        let mut position = skip_space(&chars, start + 3);
        let matched = if starts_at(&chars, position, "github.head_ref") {
            position += "github.head_ref".len();
            true
        } else if starts_at(&chars, position, "github.event.") {
            position += "github.event.".len();
            let mut found_event = None;
            for event in [
                "issue",
                "pull_request",
                "comment",
                "discussion",
                "head_commit",
            ] {
                if starts_at(&chars, position, event) {
                    found_event = Some(event.len());
                    break;
                }
            }
            if let Some(event_len) = found_event {
                position += event_len;
                if chars.get(position) == Some(&'.') {
                    position += 1;
                    let mut found_field = None;
                    for field in ["title", "body", "message", "name"] {
                        if starts_at(&chars, position, field) {
                            found_field = Some(field.len());
                            break;
                        }
                    }
                    if let Some(field_len) = found_field {
                        position += field_len;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };
        if !matched {
            continue;
        }
        let after = skip_space(&chars, position);
        if starts_at(&chars, after, "}}") {
            return true;
        }
    }
    false
}

/// `re.search(r'"wifi_pass"\s*,', text)`.
fn has_wifi_pass(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    for start in 0..chars.len() {
        if !starts_at(&chars, start, "\"wifi_pass\"") {
            continue;
        }
        let position = skip_space(&chars, start + "\"wifi_pass\"".len());
        if chars.get(position) == Some(&',') {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Python JSON parser with Python's error texts
// ---------------------------------------------------------------------------

struct PyJsonParser {
    chars: Vec<char>,
    pos: usize,
}

fn parse_json_python(text: &str) -> Result<Value, String> {
    let mut parser = PyJsonParser {
        chars: text.chars().collect(),
        pos: 0,
    };
    parser.skip_whitespace();
    let value = parser.parse_value()?;
    parser.skip_whitespace();
    if parser.pos != parser.chars.len() {
        return Err(parser.error("Extra data", parser.pos));
    }
    Ok(value)
}

impl PyJsonParser {
    fn error(&self, message: &str, position: usize) -> String {
        let mut line = 1usize;
        let mut last_newline: Option<usize> = None;
        for (index, character) in self
            .chars
            .iter()
            .enumerate()
            .take(position.min(self.chars.len()))
        {
            if *character == '\n' {
                line += 1;
                last_newline = Some(index);
            }
        }
        let column = match last_newline {
            Some(index) => position - index,
            None => position + 1,
        };
        format!("{message}: line {line} column {column} (char {position})")
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        let start = self.pos;
        let Some(character) = self.peek() else {
            return Err(self.error("Expecting value", start));
        };
        match character {
            '{' => self.parse_object(),
            '[' => self.parse_array(),
            '"' => self.parse_string().map(Value::String),
            't' => self.parse_literal("true", Value::Bool(true), start),
            'f' => self.parse_literal("false", Value::Bool(false), start),
            'n' => self.parse_literal("null", Value::Null, start),
            '-' | '0'..='9' => self.parse_number(),
            _ => Err(self.error("Expecting value", start)),
        }
    }

    fn parse_literal(
        &mut self,
        literal: &str,
        value: Value,
        start: usize,
    ) -> Result<Value, String> {
        let chars: Vec<char> = literal.chars().collect();
        if self.chars.get(self.pos..self.pos + chars.len()) == Some(chars.as_slice()) {
            self.pos += chars.len();
            Ok(value)
        } else {
            Err(self.error("Expecting value", start))
        }
    }

    fn parse_number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        let mut position = self.pos;
        if self.chars.get(position) == Some(&'-') {
            position += 1;
        }
        match self.chars.get(position).copied() {
            Some('0') => {
                position += 1;
            }
            Some(character) if character.is_ascii_digit() => {
                while self.chars.get(position).is_some_and(|c| c.is_ascii_digit()) {
                    position += 1;
                }
            }
            _ => return Err(self.error("Expecting value", start)),
        }
        if self.chars.get(position) == Some(&'.')
            && self
                .chars
                .get(position + 1)
                .is_some_and(|c| c.is_ascii_digit())
        {
            position += 2;
            while self.chars.get(position).is_some_and(|c| c.is_ascii_digit()) {
                position += 1;
            }
        }
        if matches!(self.chars.get(position), Some('e' | 'E')) {
            let mut exponent = position + 1;
            if matches!(self.chars.get(exponent), Some('+' | '-')) {
                exponent += 1;
            }
            if self.chars.get(exponent).is_some_and(|c| c.is_ascii_digit()) {
                while self.chars.get(exponent).is_some_and(|c| c.is_ascii_digit()) {
                    exponent += 1;
                }
                position = exponent;
            }
        }
        let text: String = self.chars[start..position].iter().collect();
        let number = text
            .parse::<f64>()
            .map_err(|_| self.error("Expecting value", start))?;
        self.pos = position;
        Ok(Value::Number(number))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        if self.peek() != Some('"') {
            return Err(self.error("Expecting value", start));
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(character) = self.peek() else {
                return Err(self.error("Unterminated string starting at", start));
            };
            match character {
                '"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                '\\' => {
                    let backslash = self.pos;
                    self.pos += 1;
                    let Some(escape) = self.peek() else {
                        return Err(self.error("Unterminated string starting at", start));
                    };
                    match escape {
                        '"' => {
                            out.push('"');
                            self.pos += 1;
                        }
                        '\\' => {
                            out.push('\\');
                            self.pos += 1;
                        }
                        '/' => {
                            out.push('/');
                            self.pos += 1;
                        }
                        'b' => {
                            out.push('\u{0008}');
                            self.pos += 1;
                        }
                        'f' => {
                            out.push('\u{000c}');
                            self.pos += 1;
                        }
                        'n' => {
                            out.push('\n');
                            self.pos += 1;
                        }
                        'r' => {
                            out.push('\r');
                            self.pos += 1;
                        }
                        't' => {
                            out.push('\t');
                            self.pos += 1;
                        }
                        'u' => {
                            let mut value = self.read_hex4(backslash + 1)?;
                            self.pos += 5;
                            if (0xd800..0xdc00).contains(&value)
                                && self.chars.get(self.pos) == Some(&'\\')
                                && self.chars.get(self.pos + 1) == Some(&'u')
                            {
                                let low = self.read_hex4(self.pos + 1)?;
                                if (0xdc00..0xe000).contains(&low) {
                                    self.pos += 5;
                                    value = 0x10000 + ((value - 0xd800) << 10) + (low - 0xdc00);
                                }
                            }
                            out.push(char::from_u32(value).unwrap_or('\u{fffd}'));
                        }
                        _ => return Err(self.error("Invalid \\escape", backslash)),
                    }
                }
                control if (control as u32) < 0x20 => {
                    let position = self.pos;
                    return Err(self.error("Invalid control character at", position));
                }
                other => {
                    out.push(other);
                    self.pos += 1;
                }
            }
        }
    }

    fn read_hex4(&self, position: usize) -> Result<u32, String> {
        let mut value = 0u32;
        for offset in 0..4 {
            let Some(character) = self.chars.get(position + 1 + offset).copied() else {
                return Err(self.error("Invalid \\uXXXX escape", position));
            };
            let Some(digit) = character.to_digit(16) else {
                return Err(self.error("Invalid \\uXXXX escape", position));
            };
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_whitespace();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_whitespace();
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.error("Expecting ',' delimiter", self.pos)),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let mut entries: Vec<(String, Value)> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Value::Object(entries));
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some('"') {
                return Err(self.error(
                    "Expecting property name enclosed in double quotes",
                    self.pos,
                ));
            }
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.peek() != Some(':') {
                return Err(self.error("Expecting ':' delimiter", self.pos));
            }
            self.pos += 1;
            self.skip_whitespace();
            let value = self.parse_value()?;
            if let Some(existing) = entries.iter_mut().find(|(name, _)| *name == key) {
                existing.1 = value;
            } else {
                entries.push((key, value));
            }
            self.skip_whitespace();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_whitespace();
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(Value::Object(entries));
                }
                _ => return Err(self.error("Expecting ',' delimiter", self.pos)),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// TOML subset (`[project]`, dependencies and optional-dependencies)
// ---------------------------------------------------------------------------

struct TomlParser {
    chars: Vec<char>,
    pos: usize,
}

fn parse_toml(text: &str) -> Result<Value, ()> {
    let mut parser = TomlParser {
        chars: text.chars().collect(),
        pos: 0,
    };
    parser.parse_document()
}

impl TomlParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_inline_space(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
    }

    fn skip_comment(&mut self) {
        if self.peek() == Some('#') {
            while self.peek().is_some_and(|c| c != '\n') {
                self.pos += 1;
            }
        }
    }

    fn skip_blank(&mut self) {
        loop {
            self.skip_inline_space();
            self.skip_comment();
            match self.peek() {
                Some('\n') => self.pos += 1,
                _ => break,
            }
        }
    }

    fn parse_document(&mut self) -> Result<Value, ()> {
        let mut root = Value::Object(Vec::new());
        let mut table: Vec<String> = Vec::new();
        loop {
            self.skip_blank();
            if self.pos >= self.chars.len() {
                break;
            }
            if self.peek() == Some('[') {
                self.pos += 1;
                let array_table = self.peek() == Some('[');
                if array_table {
                    self.pos += 1;
                }
                let path = self.parse_key_path()?;
                self.skip_inline_space();
                if self.peek() != Some(']') {
                    return Err(());
                }
                self.pos += 1;
                if array_table {
                    if self.peek() != Some(']') {
                        return Err(());
                    }
                    self.pos += 1;
                }
                self.skip_to_line_end()?;
                table = path;
                if array_table {
                    // Array-of-tables entries are not needed for the gate.
                    continue;
                }
                ensure_table(&mut root, &table)?;
            } else {
                let key_path = self.parse_key_path()?;
                self.skip_inline_space();
                if self.peek() != Some('=') {
                    return Err(());
                }
                self.pos += 1;
                self.skip_inline_space();
                let value = self.parse_value()?;
                self.skip_inline_space();
                self.skip_comment();
                if self.peek() == Some('\n') {
                    self.pos += 1;
                } else if self.pos < self.chars.len() {
                    return Err(());
                }
                let mut full_path = table.clone();
                full_path.extend(key_path);
                insert_path(&mut root, &full_path, value)?;
            }
        }
        Ok(root)
    }

    fn skip_to_line_end(&mut self) -> Result<(), ()> {
        self.skip_inline_space();
        self.skip_comment();
        match self.peek() {
            Some('\n') => {
                self.pos += 1;
                Ok(())
            }
            None => Ok(()),
            _ => Err(()),
        }
    }

    fn parse_key_path(&mut self) -> Result<Vec<String>, ()> {
        let mut path = Vec::new();
        loop {
            self.skip_inline_space();
            let key = match self.peek() {
                Some('"') => self.parse_basic_string()?,
                Some('\'') => self.parse_literal_string()?,
                _ => {
                    let start = self.pos;
                    while self
                        .peek()
                        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    {
                        self.pos += 1;
                    }
                    if self.pos == start {
                        return Err(());
                    }
                    self.chars[start..self.pos].iter().collect()
                }
            };
            path.push(key);
            self.skip_inline_space();
            if self.peek() == Some('.') {
                self.pos += 1;
                continue;
            }
            break;
        }
        Ok(path)
    }

    fn parse_value(&mut self) -> Result<Value, ()> {
        self.skip_inline_space();
        let Some(character) = self.peek() else {
            return Err(());
        };
        match character {
            '"' | '\'' => self.parse_string_value(),
            '[' => self.parse_array(),
            '{' => self.parse_inline_table(),
            _ => self.parse_scalar(),
        }
    }

    fn parse_string_value(&mut self) -> Result<Value, ()> {
        let triple = self.chars.get(self.pos..self.pos + 3)
            == Some(if self.peek() == Some('"') {
                &['"', '"', '"'][..]
            } else {
                &['\'', '\'', '\''][..]
            });
        let value = if triple {
            if self.peek() == Some('"') {
                self.parse_multiline_basic_string()?
            } else {
                self.parse_multiline_literal_string()?
            }
        } else if self.peek() == Some('"') {
            self.parse_basic_string()?
        } else {
            self.parse_literal_string()?
        };
        Ok(Value::String(value))
    }

    fn parse_basic_string(&mut self) -> Result<String, ()> {
        if self.peek() != Some('"') {
            return Err(());
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(character) = self.peek() else {
                return Err(());
            };
            self.pos += 1;
            match character {
                '"' => return Ok(out),
                '\n' => return Err(()),
                '\\' => {
                    let Some(escape) = self.peek() else {
                        return Err(());
                    };
                    self.pos += 1;
                    match escape {
                        'b' => out.push('\u{0008}'),
                        't' => out.push('\t'),
                        'n' => out.push('\n'),
                        'f' => out.push('\u{000c}'),
                        'r' => out.push('\r'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'u' | 'U' => {
                            let count = if escape == 'u' { 4 } else { 8 };
                            let start = self.pos;
                            if start + count > self.chars.len() {
                                return Err(());
                            }
                            let hex: String = self.chars[start..start + count].iter().collect();
                            let code = u32::from_str_radix(&hex, 16).map_err(|_| ())?;
                            self.pos += count;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return Err(()),
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn parse_literal_string(&mut self) -> Result<String, ()> {
        if self.peek() != Some('\'') {
            return Err(());
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(character) = self.peek() else {
                return Err(());
            };
            self.pos += 1;
            match character {
                '\'' => return Ok(out),
                '\n' => return Err(()),
                other => out.push(other),
            }
        }
    }

    fn parse_multiline_basic_string(&mut self) -> Result<String, ()> {
        self.pos += 3;
        if self.peek() == Some('\n') {
            self.pos += 1;
        }
        let mut out = String::new();
        loop {
            let Some(character) = self.peek() else {
                return Err(());
            };
            if self.chars.get(self.pos..self.pos + 3) == Some(&['"', '"', '"']) {
                self.pos += 3;
                return Ok(out);
            }
            self.pos += 1;
            match character {
                '\\' => {
                    let Some(escape) = self.peek() else {
                        return Err(());
                    };
                    self.pos += 1;
                    match escape {
                        'b' => out.push('\u{0008}'),
                        't' => out.push('\t'),
                        'n' => out.push('\n'),
                        'f' => out.push('\u{000c}'),
                        'r' => out.push('\r'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '\n' => {
                            while matches!(self.peek(), Some(' ' | '\t' | '\n')) {
                                self.pos += 1;
                            }
                        }
                        'u' | 'U' => {
                            let count = if escape == 'u' { 4 } else { 8 };
                            let start = self.pos;
                            if start + count > self.chars.len() {
                                return Err(());
                            }
                            let hex: String = self.chars[start..start + count].iter().collect();
                            let code = u32::from_str_radix(&hex, 16).map_err(|_| ())?;
                            self.pos += count;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return Err(()),
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn parse_multiline_literal_string(&mut self) -> Result<String, ()> {
        self.pos += 3;
        if self.peek() == Some('\n') {
            self.pos += 1;
        }
        let mut out = String::new();
        loop {
            let Some(character) = self.peek() else {
                return Err(());
            };
            if self.chars.get(self.pos..self.pos + 3) == Some(&['\'', '\'', '\'']) {
                self.pos += 3;
                return Ok(out);
            }
            self.pos += 1;
            out.push(character);
        }
    }

    fn parse_array(&mut self) -> Result<Value, ()> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_blank();
            if self.peek() == Some(']') {
                self.pos += 1;
                return Ok(Value::Array(items));
            }
            items.push(self.parse_value()?);
            self.skip_inline_space();
            self.skip_comment();
            self.skip_blank();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_inline_table(&mut self) -> Result<Value, ()> {
        self.pos += 1;
        let mut entries: Vec<(String, Value)> = Vec::new();
        loop {
            self.skip_inline_space();
            if self.peek() == Some('}') {
                self.pos += 1;
                return Ok(Value::Object(entries));
            }
            let key_path = self.parse_key_path()?;
            self.skip_inline_space();
            if self.peek() != Some('=') {
                return Err(());
            }
            self.pos += 1;
            let value = self.parse_value()?;
            let mut full = key_path;
            let key = full.remove(0);
            let mut nested = Value::Object(Vec::new());
            if full.is_empty() {
                nested = value;
            } else {
                insert_path(&mut nested, &full, value)?;
            }
            entries.push((key, nested));
            self.skip_inline_space();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some('}') => {
                    self.pos += 1;
                    return Ok(Value::Object(entries));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_scalar(&mut self) -> Result<Value, ()> {
        let start = self.pos;
        while let Some(character) = self.peek() {
            if matches!(character, ' ' | '\t' | '\n' | '\r' | '#' | ',' | ']' | '}') {
                break;
            }
            self.pos += 1;
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        if text.is_empty() {
            return Err(());
        }
        match text.as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => {
                if let Ok(number) = text.parse::<f64>() {
                    Ok(Value::Number(number))
                } else {
                    Ok(Value::String(text))
                }
            }
        }
    }
}

fn ensure_table(root: &mut Value, path: &[String]) -> Result<(), ()> {
    if let Some((first, rest)) = path.split_first() {
        if let Value::Object(entries) = root {
            if let Some(existing) = entries.iter_mut().find(|(key, _)| key == first) {
                if !matches!(existing.1, Value::Object(_)) {
                    return Err(());
                }
                return ensure_table(&mut existing.1, rest);
            }
            let mut nested = Value::Object(Vec::new());
            ensure_table(&mut nested, rest)?;
            entries.push((first.clone(), nested));
            return Ok(());
        }
        return Err(());
    }
    Ok(())
}

fn insert_path(root: &mut Value, path: &[String], value: Value) -> Result<(), ()> {
    if let Some((first, rest)) = path.split_first() {
        if !matches!(root, Value::Object(_)) {
            return Err(());
        }
        if rest.is_empty() {
            if let Value::Object(entries) = root {
                if let Some(existing) = entries.iter_mut().find(|(key, _)| key == first) {
                    existing.1 = value;
                    return Ok(());
                }
                entries.push((first.clone(), value));
                return Ok(());
            }
            return Err(());
        }
        if let Value::Object(entries) = root {
            if let Some(existing) = entries.iter_mut().find(|(key, _)| key == first) {
                if !matches!(existing.1, Value::Object(_)) {
                    return Err(());
                }
                return insert_path(&mut existing.1, rest, value);
            }
            let mut nested = Value::Object(Vec::new());
            insert_path(&mut nested, rest, value)?;
            entries.push((first.clone(), nested));
        }
        return Ok(());
    }
    Err(())
}

// ---------------------------------------------------------------------------
// Dates, UUIDv5 and Python string helpers for the SBOM
// ---------------------------------------------------------------------------

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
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
    (year, month, day)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn iso_weekday(days: i64) -> i64 {
    /* 1970-01-01 was a Thursday (ISO weekday 4). */
    (days + 3).rem_euclid(7) + 1
}

fn weeks_in_iso_year(year: i64) -> i64 {
    let jan4 = days_from_civil(year, 1, 4);
    let week1_monday = jan4 - (iso_weekday(jan4) - 1);
    let next_jan4 = days_from_civil(year + 1, 1, 4);
    let next_week1_monday = next_jan4 - (iso_weekday(next_jan4) - 1);
    (next_week1_monday - week1_monday) / 7
}

fn parse_iso_date(text: &str) -> Option<(i64, i64, i64)> {
    let chars: Vec<char> = text.chars().collect();
    let digits = |start: usize, end: usize| -> Option<i64> {
        if end > chars.len() {
            return None;
        }
        let slice: String = chars[start..end].iter().collect();
        if !slice.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        slice.parse::<i64>().ok()
    };
    let result = match chars.len() {
        10 if chars.get(4) == Some(&'-') && chars.get(7) == Some(&'-') => {
            let year = digits(0, 4)?;
            let month = digits(5, 7)?;
            let day = digits(8, 10)?;
            calendar_date(year, month, day)?
        }
        8 if chars.iter().all(|c| c.is_ascii_digit()) => {
            let year = digits(0, 4)?;
            let month = digits(4, 6)?;
            let day = digits(6, 8)?;
            calendar_date(year, month, day)?
        }
        10 if chars.get(4) == Some(&'-')
            && chars.get(5) == Some(&'W')
            && chars.get(8) == Some(&'-') =>
        {
            let year = digits(0, 4)?;
            let week = digits(6, 8)?;
            let weekday = digits(9, 10)?;
            week_date(year, week, weekday)?
        }
        8 if chars.get(4) == Some(&'W') => {
            let year = digits(0, 4)?;
            let week = digits(5, 7)?;
            let weekday = digits(7, 8)?;
            week_date(year, week, weekday)?
        }
        8 if chars.get(4) == Some(&'-') && chars.get(5) == Some(&'W') => {
            let year = digits(0, 4)?;
            let week = digits(6, 8)?;
            week_date(year, week, 1)?
        }
        7 if chars.get(4) == Some(&'W') => {
            let year = digits(0, 4)?;
            let week = digits(5, 7)?;
            week_date(year, week, 1)?
        }
        _ => return None,
    };
    Some(result)
}

fn calendar_date(year: i64, month: i64, day: i64) -> Option<(i64, i64, i64)> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    if !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

fn week_date(year: i64, week: i64, weekday: i64) -> Option<(i64, i64, i64)> {
    if !(1..=9999).contains(&year) || !(1..=7).contains(&weekday) {
        return None;
    }
    if !(1..=weeks_in_iso_year(year)).contains(&week) {
        return None;
    }
    let jan4 = days_from_civil(year, 1, 4);
    let week1_monday = jan4 - (iso_weekday(jan4) - 1);
    let days = week1_monday + (week - 1) * 7 + (weekday - 1);
    let (result_year, month, day) = civil_from_days(days);
    if !(1..=9999).contains(&result_year) {
        return None;
    }
    Some((result_year, month, day))
}

fn iso_date_text(date: (i64, i64, i64)) -> String {
    format!("{:04}-{:02}-{:02}", date.0, date.1, date.2)
}

fn today_utc() -> (i64, i64, i64) {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days(seconds.div_euclid(86_400))
}

fn utc_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        month,
        day,
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

fn uuid5_url(name: &str) -> String {
    const NAMESPACE: [u8; 16] = [
        0x6b, 0xa7, 0xb8, 0x11, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30,
        0xc8,
    ];
    let mut input = NAMESPACE.to_vec();
    input.extend_from_slice(name.as_bytes());
    let mut digest = sha1::digest(&input);
    digest[6] = (digest[6] & 0x0f) | 0x50;
    digest[8] = (digest[8] & 0x3f) | 0x80;
    let hex: String = digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

// ---------------------------------------------------------------------------
// Optional external tools
// ---------------------------------------------------------------------------

fn which(command: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    let has_separator = command.contains('/') || command.contains('\\');
    let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    let extensions: Vec<String> = pathext
        .split(';')
        .filter(|extension| !extension.is_empty())
        .map(str::to_string)
        .collect();
    for directory in env::split_paths(&path_var) {
        let base = if has_separator {
            PathBuf::from(command)
        } else {
            directory.join(command)
        };
        if is_regular_file(&base) {
            return true;
        }
        if cfg!(windows) {
            let has_known_extension = extensions
                .iter()
                .any(|extension| command.to_lowercase().ends_with(&extension.to_lowercase()));
            if !has_known_extension {
                for extension in &extensions {
                    let mut candidate = base.as_os_str().to_os_string();
                    candidate.push(extension);
                    if is_regular_file(&PathBuf::from(candidate)) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn run_command(program: &str, args: &[&str], cwd: Option<&Path>) -> Option<(i32, String)> {
    let mut command = Command::new(program);
    command.args(args);
    if let Some(directory) = cwd {
        command.current_dir(directory);
    }
    let output = command.output().ok()?;
    let code = output.status.code().unwrap_or(1);
    let stdout = audit::decode_utf8_ignore(&output.stdout);
    Some((code, stdout))
}

fn run_command_os(
    program: &str,
    args: &[std::ffi::OsString],
    cwd: Option<&Path>,
) -> Option<(i32, String)> {
    let output = {
        let mut command = Command::new(program);
        command.args(args);
        if let Some(directory) = cwd {
            command.current_dir(directory);
        }
        command.output().ok()?
    };
    Some((
        output.status.code().unwrap_or(1),
        audit::decode_utf8_ignore(&output.stdout),
    ))
}

// ---------------------------------------------------------------------------
// Git helpers
// ---------------------------------------------------------------------------

fn is_git_repo(root: &Path) -> bool {
    root.join(".git").exists()
}

/// `_git_lines(root, *args)`: the trimmed non-empty stdout lines and the return
/// code. Spawn errors behave like a failed call.
fn git_lines(root: &Path, args: &[&str]) -> (i32, Vec<String>) {
    let mut all = vec!["-C".to_string(), root.to_string_lossy().into_owned()];
    all.extend(args.iter().map(|arg| (*arg).to_string()));
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let Some((code, stdout)) = run_command("git", &refs, None) else {
        return (1, Vec::new());
    };
    let lines = split_lines(&stdout)
        .into_iter()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    (code, lines)
}

fn git_check_ignore(root: &Path, sample: &str) -> Option<bool> {
    let root_text = root.to_string_lossy().into_owned();
    let (code, _) = run_command(
        "git",
        &["-C", &root_text, "check-ignore", "--no-index", "-q", sample],
        None,
    )?;
    Some(code == 0)
}

// ---------------------------------------------------------------------------
// Checks
// ---------------------------------------------------------------------------

fn check_security_audit(root: &Path) -> Vec<Finding> {
    audit::scan(root)
        .into_iter()
        .map(|item| {
            let rule = item.rule.id();
            let (severity, remediation) = if AUDIT_SECRET_RULES.contains(&rule) {
                (Severity::Critical, SECRET_REMEDIATION)
            } else {
                (Severity::High, HOME_PATH_REMEDIATION)
            };
            Finding::new(
                &format!("audit.{rule}"),
                severity,
                &item.file,
                format!("security_audit flagged {rule} (matched value redacted)."),
                Some(item.line),
                remediation,
            )
        })
        .collect()
}

fn is_forbidden_secret_filename(rel_posix: &str) -> bool {
    let name = path_name(rel_posix).to_lowercase();
    if ALLOWED_ENV_EXAMPLES.contains(&name.as_str()) {
        return false;
    }
    if FORBIDDEN_SECRET_EXACT.contains(&name.as_str()) {
        return true;
    }
    FORBIDDEN_SECRET_GLOBS
        .iter()
        .any(|pattern| fnmatchcase(&name, pattern))
}

fn is_test_or_tool_scanner(rel_posix: &str) -> bool {
    if rel_posix == "tools/security_audit.py" || rel_posix == "tools/security_gate.py" {
        return true;
    }
    rel_posix
        .split(['/', '\\'])
        .any(|part| part == "tests" || part == "03. Testing")
}

fn tracked_files(root: &Path) -> Vec<PathBuf> {
    if is_git_repo(root) {
        let (code, lines) = git_lines(root, &["ls-files"]);
        if code == 0 && !lines.is_empty() {
            return lines
                .into_iter()
                .map(|line| root.join(line))
                .filter(|path| is_regular_file(path))
                .collect();
        }
    }
    // Python `_tracked_files` drops every path with a component in SKIP_DIRS.
    all_files_python_order(root)
        .into_iter()
        .filter(|path| match path.strip_prefix(root) {
            Ok(relative) => !has_skipped_part(relative),
            Err(_) => true,
        })
        .collect()
}

fn check_credentials(root: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let resolved_root = resolve_root(root);
    for path in tracked_files(root) {
        // Python reports `path.resolve().relative_to(root.resolve())` and skips
        // everything that leaves the root through a symlink.
        let Some(rel) = relative_posix(&resolved_root, &resolve_path(&path)) else {
            continue;
        };
        if is_forbidden_secret_filename(&rel) {
            findings.push(Finding::new(
                "credentials.forbidden_file",
                Severity::Critical,
                &rel,
                format!("Tracked credential/secret file `{rel}` must never be committed."),
                None,
                &format!(
                    "Remove `{rel}` with `git rm --cached`, rotate any secret inside it, and keep it in `.gitignore`."
                ),
            ));
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let suffix = path_suffix_lower(&name);
        if is_test_or_tool_scanner(&rel) || TEXT_SKIP_EXTS.contains(&suffix.as_str()) {
            continue;
        }
        let Some(text) = read_text_ignore(&path) else {
            continue;
        };
        for (index, line) in split_lines(&text).iter().enumerate() {
            let lineno = index + 1;
            if has_http_cred_uri(line) {
                findings.push(Finding::new(
                    "credentials.http_basic_auth_uri",
                    Severity::Critical,
                    &rel,
                    "Inline HTTP URL contains embedded credentials ([redacted]).".to_string(),
                    Some(lineno),
                    "Move credentials to environment variables or secrets store.",
                ));
            }
            if let Some(value) = credential_assign_value(line) {
                if !is_placeholder(&value) {
                    findings.push(Finding::new(
                        "credentials.hardcoded_assignment",
                        Severity::Critical,
                        &rel,
                        "Potential hardcoded credential assignment detected ([redacted])."
                            .to_string(),
                        Some(lineno),
                        "Load credential at runtime from env/NVS/vault instead of committing a literal value.",
                    ));
                }
            }
        }
    }
    if which("gitleaks") {
        let root_text = root.to_string_lossy().into_owned();
        if let Some((code, stdout)) = run_command(
            "gitleaks",
            &[
                "detect",
                "--source",
                &root_text,
                "--no-git",
                "--redact",
                "--report-format",
                "json",
                "--report-path",
                "-",
            ],
            None,
        ) {
            if code == 1 && stdout.trim_start().starts_with('[') {
                if let Ok(Value::Array(leaks)) = parse_json_python(&stdout) {
                    for leak in leaks {
                        let file = leak.get("File").map(py_str).unwrap_or_default();
                        let line = leak
                            .get("StartLine")
                            .filter(|value| py_truthy(value))
                            .map(|value| match value {
                                Value::Number(number) => *number as usize,
                                _ => 0,
                            })
                            .filter(|line| *line > 0);
                        findings.push(Finding::new(
                            "credentials.gitleaks",
                            Severity::Critical,
                            &file,
                            "gitleaks detected a potential credential ([redacted]).".to_string(),
                            line,
                            "Remove and rotate the exposed credential.",
                        ));
                    }
                }
            }
        }
    }
    findings
}

fn pattern_covered_offline(lines: &[String], pattern: &str, sample: &str) -> bool {
    let norm_target = pattern.trim().trim_start_matches('/').trim_end_matches('/');
    let sample_name = path_name(sample);
    for raw in lines {
        let entry = raw.trim();
        if entry.is_empty() || entry.starts_with('#') || entry.starts_with('!') {
            continue;
        }
        let norm_entry = entry.trim_start_matches('/').trim_end_matches('/');
        if norm_entry == norm_target {
            return true;
        }
        if fnmatchcase(sample, norm_entry) || fnmatchcase(sample_name, norm_entry) {
            return true;
        }
    }
    false
}

fn is_git_ignored(root: &Path, lines: &[String], pattern: &str, sample: &str) -> bool {
    if is_git_repo(root) {
        if let Some(ignored) = git_check_ignore(root, sample) {
            if ignored {
                return true;
            }
        }
    }
    pattern_covered_offline(lines, pattern, sample)
}

fn check_gitignore(root: &Path, profile: Profile) -> (Vec<Finding>, GitignoreSummary) {
    let mut findings = Vec::new();
    let gi_path = root.join(".gitignore");
    let mut summary = GitignoreSummary {
        exists: is_regular_file(&gi_path),
        ..GitignoreSummary::default()
    };
    if !summary.exists {
        findings.push(Finding::new(
            "gitignore.missing_file",
            Severity::High,
            ".gitignore",
            "Repository root is missing `.gitignore`.".to_string(),
            None,
            "Add a root `.gitignore` covering secrets, build outputs, and runtime logs.",
        ));
        return (findings, summary);
    }

    let text = read_text_ignore(&gi_path).unwrap_or_default();
    let lines = split_lines(&text);
    let mut required: Vec<(&str, &str)> = COMMON_REQUIRED_IGNORES.to_vec();
    let mut runtime: Vec<(&str, &str)> = COMMON_RUNTIME_GITIGNORE.to_vec();
    match profile {
        Profile::Webapp => {
            required.extend_from_slice(&WEBAPP_REQUIRED_IGNORES);
            runtime.extend_from_slice(&WEBAPP_RUNTIME_GITIGNORE);
        }
        Profile::Stopwatch => {
            required.extend_from_slice(&STOPWATCH_REQUIRED_IGNORES);
            runtime.extend_from_slice(&STOPWATCH_RUNTIME_GITIGNORE);
        }
    }

    for (pattern, sample) in &required {
        if !is_git_ignored(root, &lines, pattern, sample) {
            summary.missing_secret_patterns.push((*pattern).to_string());
            findings.push(Finding::new(
                "gitignore.missing_secret_pattern",
                Severity::High,
                ".gitignore",
                format!(
                    "`.gitignore` does not ignore mandatory rule `{pattern}` (probe `{sample}`)."
                ),
                None,
                &format!("Add `{pattern}` to `.gitignore` before releasing."),
            ));
        }
    }

    for (pattern, sample) in &runtime {
        if !is_git_ignored(root, &lines, pattern, sample) {
            summary
                .missing_runtime_patterns
                .push((*pattern).to_string());
            findings.push(Finding::new(
                "gitignore.missing_runtime_pattern",
                Severity::Medium,
                ".gitignore",
                format!(
                    "`.gitignore` does not ignore local build/runtime pattern `{pattern}` (probe `{sample}`)."
                ),
                None,
                &format!("Add `{pattern}` to `.gitignore`."),
            ));
        }
    }

    if is_git_repo(root) {
        let (code, tracked_ignored) =
            git_lines(root, &["ls-files", "-i", "-c", "--exclude-standard"]);
        if code == 0 {
            summary.tracked_ignored_files = tracked_ignored.clone();
            for rel in tracked_ignored {
                let severity = if is_forbidden_secret_filename(&rel) {
                    Severity::Critical
                } else {
                    Severity::High
                };
                findings.push(Finding::new(
                    "gitignore.tracked_ignored_file",
                    severity,
                    &rel,
                    format!(
                        "Tracked file `{rel}` matches `.gitignore` (`git ls-files -i -c --exclude-standard`)."
                    ),
                    None,
                    &format!(
                        "Untrack `{rel}` with `git rm --cached \"{rel}\"` (or explicitly unignore in `.gitignore` if intentional)."
                    ),
                ));
            }
        }
        let (code_untracked, untracked) =
            git_lines(root, &["ls-files", "--others", "--exclude-standard"]);
        if code_untracked == 0 {
            for rel in untracked {
                let name_low = path_name(&rel).to_lowercase();
                let suspicious = SUSPICIOUS_UNIGNORED_GLOBS
                    .iter()
                    .any(|pattern| fnmatchcase(&name_low, pattern));
                if !suspicious || ALLOWED_ENV_EXAMPLES.contains(&name_low.as_str()) {
                    continue;
                }
                findings.push(Finding::new(
                    "gitignore.unignored_local_artifact",
                    Severity::Medium,
                    &rel,
                    format!(
                        "Untracked local/sensitive file `{rel}` is not covered by `.gitignore`."
                    ),
                    None,
                    &format!("Delete `{rel}` or add a matching rule to `.gitignore`."),
                ));
            }
        }
    }
    (findings, summary)
}

fn check_dependency_vulns(root: &Path, offline: bool) -> Vec<Finding> {
    if offline {
        return Vec::new();
    }
    let mut findings = Vec::new();
    if is_regular_file(&root.join("pyproject.toml")) && which("pip-audit") {
        if let Some((_code, stdout)) = run_command(
            "pip-audit",
            &["-f", "json", "--progress-spinner", "off"],
            Some(root),
        ) {
            let trimmed = stdout.trim();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                if let Ok(data) = parse_json_python(trimmed) {
                    let deps = if matches!(data, Value::Object(_)) {
                        match data.get("dependencies") {
                            Some(value) => value.clone(),
                            None => data.clone(),
                        }
                    } else {
                        data.clone()
                    };
                    if let Value::Array(deps) = deps {
                        for dep in deps {
                            let name = dep.get("name").map(py_str).unwrap_or_default();
                            let version = dep.get("version").map(py_str).unwrap_or_default();
                            let vulns = match dep.get("vulns") {
                                Some(Value::Array(items)) => items.clone(),
                                _ => Vec::new(),
                            };
                            for vuln in vulns {
                                let id = vuln.get("id").map(py_str).unwrap_or_default();
                                let description =
                                    vuln.get("description").map(py_str).unwrap_or_default();
                                let short: String = description.chars().take(120).collect();
                                let fix_versions = match vuln.get("fix_versions") {
                                    Some(Value::Array(items)) if !items.is_empty() => {
                                        items.iter().map(py_str).collect::<Vec<_>>().join(", ")
                                    }
                                    _ => "latest".to_string(),
                                };
                                findings.push(Finding::new(
                                    "deps.pip_audit",
                                    Severity::High,
                                    "pyproject.toml",
                                    format!("{name}=={version} vulnerable ({id}): {short}"),
                                    None,
                                    &format!("Upgrade {name} to fixed version: {fix_versions}."),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    for lock in rglob_files(root, "package-lock.json") {
        if has_skipped_part(&lock) {
            continue;
        }
        if !which("npm") {
            break;
        }
        let prefix = lock
            .parent()
            .map(|parent| parent.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some((_code, stdout)) =
            run_command("npm", &["--prefix", &prefix, "audit", "--json"], None)
        {
            let trimmed = stdout.trim();
            if trimmed.starts_with('{') {
                if let Ok(data) = parse_json_python(trimmed) {
                    let Ok(rel_lock) = relative_posix(root, &lock).ok_or(()) else {
                        continue;
                    };
                    let parent_rel = lock
                        .parent()
                        .and_then(|parent| relative_posix(root, parent))
                        .filter(|path| !path.is_empty())
                        .unwrap_or_else(|| ".".to_string());
                    if let Some(Value::Object(vulns)) = data.get("vulnerabilities") {
                        for (pkg, info) in vulns {
                            let severity_raw = info
                                .get("severity")
                                .filter(|value| py_truthy(value))
                                .map(py_str)
                                .unwrap_or_else(|| "moderate".to_string())
                                .to_lowercase();
                            let severity = match severity_raw.as_str() {
                                "critical" => Severity::Critical,
                                "high" => Severity::High,
                                "moderate" => Severity::Medium,
                                _ => Severity::Low,
                            };
                            findings.push(Finding::new(
                                "deps.npm_audit",
                                severity,
                                &rel_lock,
                                format!(
                                    "npm package `{pkg}` has {severity_raw} vulnerability."
                                ),
                                None,
                                &format!(
                                    "Run `npm --prefix \"{parent_rel}\" audit fix` or upgrade `{pkg}`."
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }
    findings
}

fn check_static_webapp(root: &Path, offline: bool) -> Vec<Finding> {
    let mut findings = Vec::new();
    for base_name in ["src", "tools"] {
        let base = root.join(base_name);
        if !is_directory(&base) {
            continue;
        }
        let mut py_files = rglob_files(&base, "*.py");
        sort_py_paths(&mut py_files);
        for py_file in py_files {
            let Some(rel) = relative_posix(root, &py_file) else {
                continue;
            };
            if rel == "tools/security_audit.py" || rel == "tools/security_gate.py" {
                continue;
            }
            findings.extend(check_python_ast(&py_file, &rel));
        }
    }

    let site_dir = root.join("site");
    if is_directory(&site_dir) {
        let mut js_files = rglob_files(&site_dir, "*.js");
        sort_py_paths(&mut js_files);
        for js_file in js_files {
            let Some(rel) = relative_posix(root, &js_file) else {
                continue;
            };
            let text = read_text_ignore(&js_file).unwrap_or_default();
            for (index, line) in split_lines(&text).iter().enumerate() {
                let lineno = index + 1;
                if has_document_write(line) {
                    findings.push(Finding::new(
                        "static.js.document_write",
                        Severity::Medium,
                        &rel,
                        "`document.write(...)` is unsafe DOM injection.".to_string(),
                        Some(lineno),
                        "Use `textContent` or `createElement`.",
                    ));
                }
                if has_dynamic_innerhtml(line) {
                    findings.push(Finding::new(
                        "static.js.template_innerhtml",
                        Severity::Medium,
                        &rel,
                        "Template-interpolated `.innerHTML` assignment should be reviewed for XSS escaping.".to_string(),
                        Some(lineno),
                        "Prefer DOM nodes + `textContent` or explicit HTML escaping.",
                    ));
                }
            }
        }
    }

    let dist_dir = root.join("dist");
    if is_directory(&dist_dir) {
        let mut bundles = glob_files(&dist_dir, "*.html");
        sort_py_paths(&mut bundles);
        for bundle in bundles {
            let Some(rel) = relative_posix(root, &bundle) else {
                continue;
            };
            let text = read_text_ignore(&bundle).unwrap_or_default();
            for (index, line) in split_lines(&text).iter().enumerate() {
                if has_external_url_attr(line) && !has_localhost_allow(line) {
                    findings.push(Finding::new(
                        "static.bundle.external_asset",
                        Severity::High,
                        &rel,
                        "Standalone offline HTML bundle contains external `src`/`href` attribute."
                            .to_string(),
                        Some(index + 1),
                        "Ensure zero-CDN offline bundling.",
                    ));
                    break;
                }
            }
        }
    }

    if !offline && which("bandit") {
        let targets: Vec<String> = ["src", "tools"]
            .iter()
            .filter(|directory| is_directory(&root.join(directory)))
            .map(|directory| (*directory).to_string())
            .collect();
        if !targets.is_empty() {
            let mut args: Vec<String> = vec!["-r".to_string()];
            args.extend(targets);
            args.extend(
                ["-ll", "-f", "json", "--quiet"]
                    .iter()
                    .map(|arg| (*arg).to_string()),
            );
            let os_args: Vec<std::ffi::OsString> =
                args.into_iter().map(std::ffi::OsString::from).collect();
            if let Some((_code, stdout)) = run_command_os("bandit", &os_args, Some(root)) {
                let trimmed = stdout.trim();
                if trimmed.starts_with('{') {
                    if let Ok(data) = parse_json_python(trimmed) {
                        let results = match data.get("results") {
                            Some(Value::Array(items)) => items.clone(),
                            _ => Vec::new(),
                        };
                        for issue in results {
                            let severity_raw = issue
                                .get("issue_severity")
                                .filter(|value| py_truthy(value))
                                .map(py_str)
                                .unwrap_or_else(|| "MEDIUM".to_string())
                                .to_lowercase();
                            let severity = match severity_raw.as_str() {
                                "high" => Severity::High,
                                "medium" => Severity::Medium,
                                _ => Severity::Low,
                            };
                            let test_id = issue
                                .get("test_id")
                                .filter(|value| py_truthy(value))
                                .map(py_str)
                                .unwrap_or_else(|| "B000".to_string());
                            let filename = issue
                                .get("filename")
                                .map(py_str)
                                .unwrap_or_default()
                                .replace('\\', "/");
                            let text = issue.get("issue_text").map(py_str).unwrap_or_default();
                            let line = issue
                                .get("line_number")
                                .filter(|value| py_truthy(value))
                                .map(|value| match value {
                                    Value::Number(number) => *number as usize,
                                    _ => 0,
                                })
                                .filter(|line| *line > 0);
                            findings.push(Finding::new(
                                &format!("static.bandit.{test_id}"),
                                severity,
                                &filename,
                                text,
                                line,
                                "Fix the flagged Python security pattern or document why it is safe.",
                            ));
                        }
                    }
                }
            }
        }
    }
    findings
}

fn check_static_stopwatch(root: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let fw_src = root.join("02. Implementation").join("firmware").join("src");
    if is_directory(&fw_src) {
        for pattern in ["*.c", "*.cpp", "*.h", "*.hpp"] {
            let mut files = rglob_files(&fw_src, pattern);
            sort_py_paths(&mut files);
            for src_file in files {
                let Some(rel) = relative_posix(root, &src_file) else {
                    continue;
                };
                let text = read_text_ignore(&src_file).unwrap_or_default();
                for (index, line) in split_lines(&text).iter().enumerate() {
                    if let Some(function) = unsafe_c_call(line) {
                        findings.push(Finding::new(
                            "static.c.unsafe_string_fn",
                            Severity::High,
                            &rel,
                            format!("Unsafe C buffer call `{function}()` found."),
                            Some(index + 1),
                            "Use bounded `snprintf` / `strlcpy` / `strlcat` instead.",
                        ));
                    }
                }
                let has_api = text.contains("/api/")
                    && (text.contains("httpd_")
                        || text.contains("server.on(")
                        || text.contains("WebServer"));
                if has_api {
                    if !text.contains("X-Setup-Key") && !text.contains("Authorization") {
                        findings.push(Finding::new(
                            "static.stopwatch.unauthenticated_api",
                            Severity::High,
                            &rel,
                            "On-watch `/api/` handler without `X-Setup-Key` / `Authorization` header verification.".to_string(),
                            None,
                            "Enforce `X-Setup-Key` on mutating `/api/` endpoints.",
                        ));
                    }
                    if text.contains("deserializeJson") && !text.contains("NestingLimit") {
                        findings.push(Finding::new(
                            "static.stopwatch.json_nesting_limit",
                            Severity::High,
                            &rel,
                            "`deserializeJson` on untrusted AP input should specify `DeserializationOption::NestingLimit(...)`.".to_string(),
                            None,
                            "Pass `DeserializationOption::NestingLimit(2)` (or similar small bound).",
                        ));
                    }
                    let upper = text.to_uppercase();
                    if has_wifi_pass(&text)
                        && !upper.contains("REDACTED")
                        && !upper.contains("MASK")
                    {
                        findings.push(Finding::new(
                            "static.stopwatch.plaintext_wifi_pass_response",
                            Severity::High,
                            &rel,
                            "HTTP response may serialize `wifi_pass` without masking.".to_string(),
                            None,
                            "Return `****` or a boolean configured flag instead of the stored Wi-Fi passphrase.",
                        ));
                    }
                }
            }
        }
    }

    for html_rel in ["quick-reference.html", "companion/index.html"] {
        let html_path = root.join(html_rel);
        if !is_regular_file(&html_path) {
            continue;
        }
        let text = read_text_ignore(&html_path).unwrap_or_default();
        for (index, line) in split_lines(&text).iter().enumerate() {
            if has_external_url_attr(line) {
                findings.push(Finding::new(
                    "static.stopwatch.external_cdn_in_offline_ui",
                    Severity::High,
                    html_rel,
                    "Offline card/companion HTML loads an external script or stylesheet."
                        .to_string(),
                    Some(index + 1),
                    "Keep `quick-reference.html` and `companion/index.html` 100% self-contained without CDNs.",
                ));
            }
        }
    }
    findings
}

fn check_workflows(root: &Path, offline: bool) -> Vec<Finding> {
    let mut findings = Vec::new();
    let wf_dir = root.join(".github").join("workflows");
    if !is_directory(&wf_dir) {
        return findings;
    }
    let mut workflows = glob_files(&wf_dir, "*.y*ml");
    sort_py_paths(&mut workflows);
    for workflow in &workflows {
        let Some(rel) = relative_posix(root, workflow) else {
            continue;
        };
        let text = read_text_ignore(workflow).unwrap_or_default();
        if !text.contains("permissions:") {
            findings.push(Finding::new(
                "workflows.missing_permissions",
                Severity::Medium,
                &rel,
                "Workflow is missing explicit top-level `permissions:` block.".to_string(),
                None,
                "Set minimal explicit `permissions:` (e.g. `contents: read`).",
            ));
        }
        if text.contains("pull_request_target:")
            && text.contains("github.event.pull_request.head.sha")
        {
            findings.push(Finding::new(
                "workflows.pwn_request",
                Severity::Critical,
                &rel,
                "`pull_request_target` checks out untrusted PR head SHA.".to_string(),
                None,
                "Use `pull_request` instead or never check out PR head code under privileged triggers.",
            ));
        }
        for (index, line) in split_lines(&text).iter().enumerate() {
            if has_untrusted_gha_expr(line) && !line.contains("env:") {
                findings.push(Finding::new(
                    "workflows.script_injection",
                    Severity::High,
                    &rel,
                    "Untrusted GitHub event expression interpolated directly; bind via `env:` instead.".to_string(),
                    Some(index + 1),
                    "Pass event strings through an `env:` variable before reading in `run:`.",
                ));
            }
        }
    }

    if !offline && which("zizmor") {
        let wf_text = wf_dir.to_string_lossy().into_owned();
        if let Some((_code, stdout)) =
            run_command("zizmor", &["--format", "json", &wf_text], Some(root))
        {
            let trimmed = stdout.trim();
            if trimmed.starts_with('[') {
                if let Ok(Value::Array(items)) = parse_json_python(trimmed) {
                    let non_blocking = [
                        "unpinned-uses",
                        "artipacked",
                        "excessive-permissions",
                        "cache-poisoning",
                    ];
                    let blocking = [
                        "template-injection",
                        "dangerous-triggers",
                        "impostor-commit",
                        "github-env",
                    ];
                    for item in items {
                        let ident = item
                            .get("ident")
                            .map(py_str)
                            .unwrap_or_else(|| "finding".to_string());
                        let severity_raw = item
                            .get("determinations")
                            .and_then(|det| det.get("severity"))
                            .filter(|value| py_truthy(value))
                            .map(py_str)
                            .unwrap_or_else(|| "medium".to_string())
                            .to_lowercase();
                        let mut severity = Severity::from_external(&severity_raw, Severity::Medium);
                        if non_blocking.contains(&ident.as_str()) {
                            severity = Severity::Medium;
                        } else if blocking.contains(&ident.as_str())
                            && severity.rank() > Severity::High.rank()
                        {
                            severity = Severity::High;
                        }
                        let message = item
                            .get("desc")
                            .filter(|value| py_truthy(value))
                            .map(py_str)
                            .unwrap_or_else(|| {
                                if ident.is_empty() {
                                    "zizmor finding".to_string()
                                } else {
                                    ident.clone()
                                }
                            });
                        findings.push(Finding::new(
                            &format!("workflows.zizmor.{ident}"),
                            severity,
                            ".github/workflows",
                            message,
                            None,
                            "Review workflow hardening recommendation from zizmor.",
                        ));
                    }
                }
            }
        }
    }
    findings
}

// ---------------------------------------------------------------------------
// Waivers
// ---------------------------------------------------------------------------

fn load_waivers(root: &Path, today: (i64, i64, i64)) -> (Vec<Value>, Vec<Finding>) {
    let waiver_file = root.join(".security-ignore.json");
    if !is_regular_file(&waiver_file) {
        return (Vec::new(), Vec::new());
    }
    let mut errors = Vec::new();
    let mut active = Vec::new();
    let text = read_text_strict(&waiver_file).unwrap_or_default();
    let raw = match parse_json_python(&text) {
        Ok(value) => value,
        Err(message) => {
            errors.push(Finding::new(
                "waiver.invalid_json",
                Severity::High,
                ".security-ignore.json",
                format!("Invalid `.security-ignore.json`: {message}"),
                None,
                "Provide a valid JSON array of time-boxed waiver objects.",
            ));
            return (active, errors);
        }
    };
    let Value::Array(entries) = raw else {
        errors.push(Finding::new(
            "waiver.invalid_shape",
            Severity::High,
            ".security-ignore.json",
            "`.security-ignore.json` must be a JSON list of waiver objects.".to_string(),
            None,
            "Wrap waivers in a JSON array.",
        ));
        return (active, errors);
    };
    for (index, entry) in entries.into_iter().enumerate() {
        let number = index + 1;
        let is_object = matches!(entry, Value::Object(_));
        let has_reason = entry.get("reason").is_some_and(py_truthy);
        let has_expires = entry.get("expires_at").is_some_and(py_truthy);
        if !is_object || !has_expires || !has_reason {
            errors.push(Finding::new(
                "waiver.missing_fields",
                Severity::High,
                ".security-ignore.json",
                format!("Waiver #{number} must specify `reason` and `expires_at` (`YYYY-MM-DD`)."),
                None,
                "Add `reason` and `expires_at` to every waiver entry.",
            ));
            continue;
        }
        let raw_expires = entry.get("expires_at").cloned().unwrap_or(Value::Null);
        let expires_text = py_str(&raw_expires);
        let Some(expires) = parse_iso_date(&expires_text) else {
            errors.push(Finding::new(
                "waiver.bad_date",
                Severity::High,
                ".security-ignore.json",
                format!("Waiver #{number} has invalid `expires_at` `{expires_text}`."),
                None,
                "Use ISO date `YYYY-MM-DD`.",
            ));
            continue;
        };
        if expires < today {
            let identifier = ["id", "rule", "path"]
                .iter()
                .find_map(|key| entry.get(key).filter(|value| py_truthy(value)).map(py_str))
                .unwrap_or_else(|| "None".to_string());
            errors.push(Finding::new(
                "expired_security_waiver",
                Severity::High,
                ".security-ignore.json",
                format!(
                    "Security waiver expired on {}: {identifier}",
                    iso_date_text(expires)
                ),
                None,
                "Fix the underlying issue or renew the waiver with an updated `expires_at` and justification.",
            ));
            continue;
        }
        active.push(entry);
    }
    (active, errors)
}

fn matches_waiver(finding: &Finding, waiver: &Value) -> bool {
    if let Some(id) = waiver.get("id") {
        if py_truthy(id) && !matches!(id, Value::String(text) if *text == finding.id) {
            return false;
        }
    }
    if let Some(rule) = waiver.get("rule") {
        if py_truthy(rule) && !matches!(rule, Value::String(text) if *text == finding.rule) {
            return false;
        }
    }
    if let Some(path) = waiver.get("path") {
        if py_truthy(path) {
            match path {
                Value::String(pattern) => {
                    if !fnmatchcase(&finding.path, pattern) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    }
    ["id", "rule", "path"]
        .iter()
        .any(|key| waiver.get(key).is_some_and(py_truthy))
}

// ---------------------------------------------------------------------------
// SBOM
// ---------------------------------------------------------------------------

fn resolve_sbom_version(root: &Path, status: &Value, release_version: Option<&str>) -> String {
    if let Some(release) = release_version {
        let trimmed = release.trim();
        if !trimmed.is_empty() {
            return trimmed.trim_start_matches('v').to_string();
        }
    }
    let pyproject = root.join("pyproject.toml");
    if is_regular_file(&pyproject) {
        if let Some(text) = read_text_strict(&pyproject) {
            if let Ok(data) = parse_toml(&text) {
                if let Some(project) = data.get("project") {
                    let raw = project
                        .get("version")
                        .filter(|value| py_truthy(value))
                        .map(py_str)
                        .unwrap_or_default();
                    let version = raw.trim().trim_start_matches('v');
                    if !version.is_empty() {
                        return version.to_string();
                    }
                }
            }
        }
    }
    let branding_path = root.join("tools").join("branding.json");
    if is_regular_file(&branding_path) {
        if let Some(text) = read_text_strict(&branding_path) {
            if let Ok(branding) = parse_json_python(&text) {
                let raw = branding
                    .get("version")
                    .filter(|value| py_truthy(value))
                    .map(py_str)
                    .unwrap_or_default();
                let version = raw.trim().trim_start_matches('v');
                if !version.is_empty() {
                    return version.to_string();
                }
            }
        }
    }
    let raw = status
        .get("version")
        .filter(|value| py_truthy(value))
        .map(py_str)
        .unwrap_or_default();
    let version = raw.trim().trim_start_matches('v');
    if version.is_empty() {
        "0.0.0".to_string()
    } else {
        version.to_string()
    }
}

fn resolve_git_commit(root: &Path, commit: Option<&str>) -> String {
    if let Some(commit) = commit {
        let trimmed = commit.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if root.join(".git").exists() {
        if let Ok(output) = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(root)
            .stderr(Stdio::null())
            .output()
        {
            if output.status.success() {
                return audit::decode_utf8_ignore(&output.stdout).trim().to_string();
            }
        }
    }
    String::new()
}

struct SbomBuilder {
    components: Vec<Value>,
    seen: Vec<(String, String, String)>,
    namespace: String,
}

impl SbomBuilder {
    fn add(
        &mut self,
        name: &str,
        version: &str,
        ecosystem: &str,
        purl: Option<String>,
        scope: &str,
        layer: &str,
    ) {
        let key = (ecosystem.to_string(), name.to_string(), version.to_string());
        if self.seen.contains(&key) {
            return;
        }
        self.seen.push(key);
        let display_version = if version.is_empty() {
            "unpinned"
        } else {
            version
        };
        let properties = Value::Array(vec![
            json_object(vec![
                (
                    "name",
                    Value::String(format!("{}:ecosystem", self.namespace)),
                ),
                ("value", Value::String(ecosystem.to_string())),
            ]),
            json_object(vec![
                ("name", Value::String(format!("{}:layer", self.namespace))),
                ("value", Value::String(layer.to_string())),
            ]),
        ]);
        let mut entries = vec![
            ("type".to_string(), Value::String("library".to_string())),
            ("name".to_string(), Value::String(name.to_string())),
            (
                "version".to_string(),
                Value::String(display_version.to_string()),
            ),
            ("scope".to_string(), Value::String(scope.to_string())),
            ("properties".to_string(), properties),
        ];
        if let Some(purl) = purl {
            entries.push(("purl".to_string(), Value::String(purl)));
        }
        self.components.push(Value::Object(entries));
    }
}

/// The dependency spec match of `re.match(r"^([A-Za-z0-9_.-]+)\s*(.*)$", spec.strip())`.
fn split_python_spec(spec: &str) -> Option<(String, String)> {
    let trimmed = spec.trim();
    let mut characters = trimmed.chars().peekable();
    let mut package = String::new();
    while let Some(character) = characters.peek().copied() {
        if character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-') {
            package.push(character);
            characters.next();
        } else {
            break;
        }
    }
    if package.is_empty() {
        return None;
    }
    let rest: String = characters.collect();
    let rest = rest.trim_start_matches(is_py_space);
    if rest.contains('\n') {
        /* `.` does not match a newline; only a trailing newline is accepted by `$`. */
        if !rest.ends_with('\n') || rest[..rest.len() - 1].contains('\n') {
            return None;
        }
    }
    let version = rest.trim_end_matches('\n');
    let version = version.trim();
    Some((
        package,
        if version.is_empty() {
            "unspecified".to_string()
        } else {
            version.to_string()
        },
    ))
}

/// `platformio.ini` dependency matches of the reference's multiline pattern.
fn platformio_dependencies(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut results = Vec::new();
    let mut search = 0usize;
    while search < chars.len() {
        let candidate = if search == 0 {
            0
        } else {
            let mut position = search;
            while position < chars.len() && chars[position - 1] != '\n' {
                position += 1;
            }
            position
        };
        if candidate >= chars.len() {
            break;
        }
        if let Some((package, version, end)) = match_platformio_at(&chars, candidate) {
            results.push((package, version));
            search = end.max(candidate + 1);
        } else {
            search = candidate + 1;
        }
    }
    results
}

fn match_platformio_at(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    let position = skip_space(chars, start);
    let mut cursor = position;
    let is_package_char =
        |character: char| character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-');
    while cursor < chars.len() && is_package_char(chars[cursor]) {
        cursor += 1;
    }
    if cursor == position || chars.get(cursor) != Some(&'/') {
        return None;
    }
    cursor += 1;
    let second_start = cursor;
    while cursor < chars.len() && is_package_char(chars[cursor]) {
        cursor += 1;
    }
    if cursor == second_start {
        return None;
    }
    let package: String = chars[position..cursor].iter().collect();
    cursor = skip_space(chars, cursor);
    if chars.get(cursor) != Some(&'@') {
        return None;
    }
    cursor = skip_space(chars, cursor + 1);
    let version_start = cursor;
    while cursor < chars.len()
        && !is_py_space(chars[cursor])
        && chars[cursor] != ';'
        && chars[cursor] != '#'
    {
        cursor += 1;
    }
    if cursor == version_start {
        return None;
    }
    let version: String = chars[version_start..cursor].iter().collect();
    Some((package, version, cursor))
}

fn parse_uses_actions(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut results = Vec::new();
    let mut search = 0usize;
    let is_action_char =
        |character: char| character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-');
    while search < chars.len() {
        let mut found = None;
        for position in search..chars.len() {
            if starts_at(&chars, position, "uses:") {
                found = Some(position);
                break;
            }
        }
        let Some(position) = found else {
            break;
        };
        let mut cursor = skip_space(&chars, position + 5);
        let first_start = cursor;
        while cursor < chars.len() && is_action_char(chars[cursor]) {
            cursor += 1;
        }
        let first_end = cursor;
        let matched = if first_end == first_start || chars.get(cursor) != Some(&'/') {
            None
        } else {
            cursor += 1;
            let second_start = cursor;
            while cursor < chars.len() && is_action_char(chars[cursor]) {
                cursor += 1;
            }
            if cursor == second_start {
                None
            } else {
                let mut action_end = cursor;
                if chars.get(cursor) == Some(&'/') {
                    let third_start = cursor + 1;
                    let mut third_end = third_start;
                    while third_end < chars.len() && is_action_char(chars[third_end]) {
                        third_end += 1;
                    }
                    if third_end > third_start {
                        action_end = third_end;
                    }
                }
                if chars.get(action_end) != Some(&'@') {
                    None
                } else {
                    let ref_start = action_end + 1;
                    let mut ref_end = ref_start;
                    while ref_end < chars.len()
                        && !is_py_space(chars[ref_end])
                        && chars[ref_end] != '#'
                    {
                        ref_end += 1;
                    }
                    if ref_end == ref_start {
                        None
                    } else {
                        Some((
                            chars[first_start..action_end].iter().collect::<String>(),
                            chars[ref_start..ref_end].iter().collect::<String>(),
                            ref_end,
                        ))
                    }
                }
            }
        };
        match matched {
            Some((action, reference, end)) => {
                results.push((action, reference));
                search = end;
            }
            None => search = position + 1,
        }
    }
    results
}

fn generate_sbom(
    root: &Path,
    profile: Profile,
    release_version: Option<&str>,
    commit_sha: Option<&str>,
) -> Value {
    let status_path = root.join("project-status.json");
    let status = if is_regular_file(&status_path) {
        read_text_strict(&status_path)
            .and_then(|text| parse_json_python(&text).ok())
            .unwrap_or(Value::Object(Vec::new()))
    } else {
        Value::Object(Vec::new())
    };
    let app_name = status
        .get("slug")
        .filter(|value| py_truthy(value))
        .or_else(|| status.get("name").filter(|value| py_truthy(value)))
        .map(py_str)
        .unwrap_or_else(|| {
            root.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    let app_version = resolve_sbom_version(root, &status, release_version);
    let resolved_sha = resolve_git_commit(root, commit_sha);
    let namespace = if profile == Profile::Stopwatch {
        "stopwatch"
    } else {
        "webapp"
    };
    let mut builder = SbomBuilder {
        components: Vec::new(),
        seen: Vec::new(),
        namespace: namespace.to_string(),
    };

    let pyproject = root.join("pyproject.toml");
    if is_regular_file(&pyproject) {
        if let Some(text) = read_text_strict(&pyproject) {
            if let Ok(data) = parse_toml(&text) {
                if let Some(project) = data.get("project") {
                    if let Some(Value::Array(dependencies)) = project.get("dependencies") {
                        for spec in dependencies {
                            let spec_text = match spec {
                                Value::String(text) => text.clone(),
                                other => py_str(other),
                            };
                            if let Some((package, version)) = split_python_spec(&spec_text) {
                                builder.add(
                                    &package,
                                    &version,
                                    "pypi",
                                    Some(format!("pkg:pypi/{}", package.to_lowercase())),
                                    "required",
                                    "app",
                                );
                            }
                        }
                    }
                    if let Some(Value::Object(groups)) = project.get("optional-dependencies") {
                        for (group_name, group_deps) in groups {
                            let deps = match group_deps {
                                Value::Array(items) => items.clone(),
                                _ => Vec::new(),
                            };
                            let layer = if matches!(group_name.as_str(), "dev" | "test" | "qa") {
                                "dev-ci"
                            } else {
                                "optional"
                            };
                            let scope = if layer == "dev-ci" {
                                "excluded"
                            } else {
                                "optional"
                            };
                            for spec in deps {
                                let spec_text = match &spec {
                                    Value::String(text) => text.clone(),
                                    other => py_str(other),
                                };
                                if let Some((package, version)) = split_python_spec(&spec_text) {
                                    builder.add(
                                        &package,
                                        &version,
                                        "pypi",
                                        Some(format!("pkg:pypi/{}", package.to_lowercase())),
                                        scope,
                                        layer,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let platformio = root.join("platformio.ini");
    if is_regular_file(&platformio) {
        let text = read_text_ignore(&platformio).unwrap_or_default();
        for (package, version) in platformio_dependencies(&text) {
            builder.add(
                &package,
                &version,
                "platformio",
                Some(format!(
                    "pkg:platformio/{}@{}",
                    package.to_lowercase(),
                    version
                )),
                "required",
                "firmware",
            );
        }
    }

    let mut package_jsons = rglob_files(root, "package.json");
    sort_py_paths(&mut package_jsons);
    for package_json in package_jsons {
        if has_skipped_part(&package_json) {
            continue;
        }
        let Some(relative) = relative_posix(root, &package_json) else {
            continue;
        };
        let is_test_package =
            relative.starts_with("03. Testing/") || relative.starts_with("tests/");
        let Some(text) = read_text_strict(&package_json) else {
            continue;
        };
        let Ok(data) = parse_json_python(&text) else {
            continue;
        };
        for section in ["dependencies", "devDependencies"] {
            let layer = if is_test_package || section == "devDependencies" {
                "dev-ci"
            } else {
                "app"
            };
            let scope = if layer == "dev-ci" {
                "excluded"
            } else {
                "required"
            };
            if let Some(Value::Object(entries)) = data.get(section) {
                for (name, version_value) in entries {
                    let version = py_str(version_value);
                    let purl = format!(
                        "pkg:npm/{}@{}",
                        name.replace('@', "%40"),
                        version.trim_start_matches(['^', '~'])
                    );
                    builder.add(name, &version, "npm", Some(purl), scope, layer);
                }
            }
        }
    }

    let workflow_dir = root.join(".github").join("workflows");
    if is_directory(&workflow_dir) {
        let mut workflows = glob_files(&workflow_dir, "*.y*ml");
        sort_py_paths(&mut workflows);
        for workflow in workflows {
            let text = read_text_ignore(&workflow).unwrap_or_default();
            for (action, reference) in parse_uses_actions(&text) {
                builder.add(
                    &action,
                    &reference,
                    "github-actions",
                    Some(format!("pkg:github/{action}@{reference}")),
                    "excluded",
                    "dev-ci",
                );
            }
        }
    }

    let serial_seed = format!(
        "{}:{}:{}:{}",
        app_name,
        profile.as_str(),
        app_version,
        resolved_sha
    );
    let mut component_properties = vec![json_object(vec![
        ("name", Value::String(format!("{namespace}:profile"))),
        ("value", Value::String(profile.as_str().to_string())),
    ])];
    if !resolved_sha.is_empty() {
        component_properties.push(json_object(vec![
            ("name", Value::String(format!("{namespace}:commit_sha"))),
            ("value", Value::String(resolved_sha.clone())),
        ]));
    }
    if let Some(release) = release_version {
        if !release.is_empty() {
            component_properties.push(json_object(vec![
                ("name", Value::String(format!("{namespace}:release_tag"))),
                ("value", Value::String(release.to_string())),
            ]));
        }
    }
    let component = json_object(vec![
        ("type", Value::String("application".to_string())),
        ("name", Value::String(app_name)),
        ("version", Value::String(app_version)),
        ("properties", Value::Array(component_properties)),
    ]);
    let metadata = json_object(vec![
        ("timestamp", Value::String(utc_timestamp())),
        ("component", component),
    ]);
    json_object(vec![
        ("bomFormat", Value::String("CycloneDX".to_string())),
        ("specVersion", Value::String("1.5".to_string())),
        (
            "serialNumber",
            Value::String(format!("urn:uuid:{}", uuid5_url(&serial_seed))),
        ),
        ("version", Value::Number(1.0)),
        ("metadata", metadata),
        ("components", Value::Array(builder.components)),
    ])
}

fn validate_cyclonedx_sbom(sbom: &Value, expected_version: Option<&str>) -> Vec<String> {
    let mut errors = Vec::new();
    if sbom.get("bomFormat").and_then(Value::as_str) != Some("CycloneDX") {
        errors.push("bomFormat must be 'CycloneDX'".to_string());
    }
    if sbom.get("specVersion").and_then(Value::as_str) != Some("1.5") {
        errors.push("specVersion must be '1.5'".to_string());
    }
    let serial = sbom
        .get("serialNumber")
        .filter(|value| py_truthy(value))
        .map(py_str)
        .unwrap_or_default();
    if !serial.starts_with("urn:uuid:") {
        errors.push("serialNumber must be urn:uuid:...".to_string());
    }
    let metadata = sbom.get("metadata").cloned().unwrap_or(Value::Null);
    let component = metadata
        .get("component")
        .filter(|value| py_truthy(value))
        .cloned()
        .unwrap_or(Value::Null);
    let version = component
        .get("version")
        .filter(|value| py_truthy(value))
        .map(py_str)
        .unwrap_or_default();
    if version.is_empty() || version == "0.0.0" {
        errors.push(format!(
            "metadata.component.version must be real release version, got {}",
            py_repr_str(&version)
        ));
    }
    if let Some(expected) = expected_version {
        if !expected.is_empty() {
            let wanted = expected.trim_start_matches('v');
            if version != wanted {
                errors.push(format!(
                    "SBOM version {} does not match expected {}",
                    py_repr_str(&version),
                    py_repr_str(wanted)
                ));
            }
        }
    }
    let components_valid =
        matches!(sbom.get("components"), Some(Value::Array(items)) if !items.is_empty());
    if !components_valid {
        errors.push("SBOM components list must be non-empty".to_string());
    }
    errors
}

// ---------------------------------------------------------------------------
// Gate run, report and console output
// ---------------------------------------------------------------------------

fn run_security_gate(
    root: &Path,
    profile: Profile,
    fail_on: Severity,
    offline: bool,
) -> GateResult {
    let mut all_findings = Vec::new();
    all_findings.extend(check_security_audit(root));
    all_findings.extend(check_credentials(root));
    let (gitignore_findings, gitignore_summary) = check_gitignore(root, profile);
    all_findings.extend(gitignore_findings);
    all_findings.extend(check_dependency_vulns(root, offline));
    if profile == Profile::Webapp {
        all_findings.extend(check_static_webapp(root, offline));
    } else {
        all_findings.extend(check_static_stopwatch(root));
    }
    all_findings.extend(check_workflows(root, offline));

    let (waivers, waiver_errors) = load_waivers(root, today_utc());
    all_findings.extend(waiver_errors);

    let mut active_findings = Vec::new();
    let mut waived_findings = Vec::new();
    for finding in all_findings {
        let matched = waivers
            .iter()
            .find(|waiver| matches_waiver(&finding, waiver));
        let waivable =
            !(finding.rule.starts_with("expired_") || finding.rule.starts_with("waiver."));
        if let Some(waiver) = matched {
            if waivable {
                waived_findings.push(WaivedFinding {
                    finding,
                    reason: waiver.get("reason").cloned().unwrap_or(Value::Null),
                    expires_at: waiver.get("expires_at").cloned().unwrap_or(Value::Null),
                });
                continue;
            }
        }
        active_findings.push(finding);
    }

    let mut counts = [0usize; SEVERITY_COUNT];
    for finding in &active_findings {
        counts[finding.severity.rank()] += 1;
    }
    let threshold = fail_on.rank();
    let blocking_count = active_findings
        .iter()
        .filter(|finding| finding.severity.rank() <= threshold)
        .count();
    let waived_count = waived_findings.len();
    GateResult {
        profile,
        fail_on,
        offline,
        passed: blocking_count == 0,
        counts,
        blocking_count,
        waived_count,
        gitignore: gitignore_summary,
        findings: active_findings,
        waived: waived_findings,
    }
}

fn format_markdown_report(result: &GateResult) -> String {
    let counts = &result.counts;
    let status = if result.passed { "PASSED" } else { "FAILED" };
    let gitignore = &result.gitignore;
    let credentials_status = if result.findings.iter().any(|finding| {
        finding.rule.starts_with("credentials.")
            || finding.rule.starts_with("audit.api_")
            || finding.rule.starts_with("audit.private_")
            || finding.rule.starts_with("audit.credentialed_")
    }) {
        "FAILED"
    } else {
        "PASSED"
    };
    let gitignore_status = if gitignore.exists
        && gitignore.missing_secret_patterns.is_empty()
        && gitignore.tracked_ignored_files.is_empty()
    {
        "PASSED"
    } else {
        "ATTENTION REQUIRED"
    };
    let mut lines = vec![
        format!("# Security Gate Report ({status})"),
        String::new(),
        format!(
            "- **Profile**: `{}` | **Fail threshold**: `{}+` | **Mode**: `{}`",
            result.profile.as_str(),
            result.fail_on.as_str(),
            if result.offline { "offline" } else { "online" }
        ),
        format!(
            "- **Unwaived findings**: Critical `{}` · High `{}` · Medium `{}` · Low `{}` (Waived: `{}`)",
            counts[0], counts[1], counts[2], counts[3], result.waived_count
        ),
        format!("- **Credentials check**: `{credentials_status}`"),
        format!(
            "- **`.gitignore` completeness & tracked-ignored verification**: `{gitignore_status}`"
        ),
    ];
    if !gitignore.missing_secret_patterns.is_empty() {
        let patterns: Vec<String> = gitignore
            .missing_secret_patterns
            .iter()
            .map(|pattern| format!("`{pattern}`"))
            .collect();
        lines.push(format!(
            "  - Missing secret `.gitignore` patterns: {}",
            patterns.join(", ")
        ));
    }
    if !gitignore.missing_runtime_patterns.is_empty() {
        let patterns: Vec<String> = gitignore
            .missing_runtime_patterns
            .iter()
            .map(|pattern| format!("`{pattern}`"))
            .collect();
        lines.push(format!(
            "  - Missing runtime `.gitignore` patterns: {}",
            patterns.join(", ")
        ));
    }
    if !gitignore.tracked_ignored_files.is_empty() {
        let files: Vec<String> = gitignore
            .tracked_ignored_files
            .iter()
            .map(|path| format!("`{path}`"))
            .collect();
        lines.push(format!(
            "  - Tracked files matching `.gitignore`: {}",
            files.join(", ")
        ));
    }
    lines.push(String::new());

    if result.findings.is_empty() {
        lines.push("No active security findings.".to_string());
    } else {
        lines.push("## Findings".to_string());
        lines.push(String::new());
        lines.push("| Severity | Rule | Location | Message | Remediation |".to_string());
        lines.push("| :--- | :--- | :--- | :--- | :--- |".to_string());
        let mut sorted: Vec<&Finding> = result.findings.iter().collect();
        sorted.sort_by_key(|finding| finding.severity.rank());
        for finding in sorted {
            let location = match finding.line {
                Some(line) if line > 0 => format!("`{}:{line}`", finding.path),
                _ => format!("`{}`", finding.path),
            };
            lines.push(format!(
                "| **{}** | `{}` | {} | {} | {} |",
                finding.severity.upper(),
                finding.rule,
                location,
                finding.message.replace('|', "/"),
                finding.remediation.replace('|', "/")
            ));
        }
    }

    if !result.waived.is_empty() {
        lines.push(String::new());
        lines.push("## Waived Findings (`.security-ignore.json`)".to_string());
        lines.push(String::new());
        for waived in &result.waived {
            lines.push(format!(
                "- `{}` (expires `{}`): {}",
                waived.finding.id,
                py_str(&waived.expires_at),
                py_str(&waived.reason)
            ));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

fn write_report(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let _ = fs::write(path, text.as_bytes());
}

/// Runs the gate and returns the console output, the written files and the
/// exit code.
pub fn run(options: &GateOptions) -> GateOutcome {
    let root = resolve_root(&options.root);
    let result = run_security_gate(&root, options.profile, options.fail_on, options.offline);

    let markdown = format_markdown_report(&result);
    if let Some(out) = &options.out {
        write_report(out, &markdown);
    }
    if let Some(json_out) = &options.json_out {
        let mut text = to_string_pretty(&result.to_json(), 2);
        text.push('\n');
        write_report(json_out, &text);
    }
    if options.sbom_out.is_some() || options.validate_sbom {
        let sbom = generate_sbom(
            &root,
            options.profile,
            options.release_version.as_deref(),
            options.commit.as_deref(),
        );
        let errors = validate_cyclonedx_sbom(&sbom, options.release_version.as_deref());
        if !errors.is_empty() {
            return GateOutcome {
                stdout: String::new(),
                stderr: format!("SBOM VALIDATION FAILED: {}\n", errors.join("; ")),
                exit_code: 1,
            };
        }
        if let Some(sbom_out) = &options.sbom_out {
            let mut text = to_string_pretty(&sbom, 2);
            text.push('\n');
            write_report(sbom_out, &text);
        }
    }

    let mut stdout = format!(
        "SECURITY GATE {} [{}]: critical={} high={} medium={} low={} waived={}\n",
        if result.passed { "PASSED" } else { "FAILED" },
        result.profile.as_str(),
        result.counts[0],
        result.counts[1],
        result.counts[2],
        result.counts[3],
        result.waived_count
    );
    if !result.passed {
        for finding in &result.findings {
            if finding.severity.rank() <= result.fail_on.rank() {
                stdout.push_str(&format!(
                    "  [{}] {} ({})\n",
                    finding.severity.upper(),
                    finding.rule,
                    location_text(&finding.path, finding.line)
                ));
            }
        }
    }
    GateOutcome {
        stdout,
        stderr: String::new(),
        exit_code: if result.passed { 0 } else { 1 },
    }
}

// ---------------------------------------------------------------------------
// Python AST checks (`src/**/*.py`, `tools/**/*.py`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum PyTok {
    Name(String),
    Number,
    Str,
    FStr(Vec<char>),
    Op(String),
    Newline,
    Indent,
    Dedent,
    End,
}

#[derive(Debug, Clone)]
struct PyToken {
    kind: PyTok,
    line: usize,
}

fn is_py_keyword(word: &str) -> bool {
    matches!(
        word,
        "False"
            | "None"
            | "True"
            | "and"
            | "as"
            | "assert"
            | "async"
            | "await"
            | "break"
            | "class"
            | "continue"
            | "def"
            | "del"
            | "elif"
            | "else"
            | "except"
            | "finally"
            | "for"
            | "from"
            | "global"
            | "if"
            | "import"
            | "in"
            | "is"
            | "lambda"
            | "nonlocal"
            | "not"
            | "or"
            | "pass"
            | "raise"
            | "return"
            | "try"
            | "while"
            | "with"
            | "yield"
    )
}

fn string_prefix_info(chars: &[char], index: usize) -> Option<(usize, bool)> {
    let quote_at = |position: usize| matches!(chars.get(position), Some('"' | '\''));
    if quote_at(index) {
        return Some((0, false));
    }
    for prefix_len in [2usize, 1usize] {
        if quote_at(index + prefix_len) {
            let prefix: String = chars[index..index + prefix_len]
                .iter()
                .collect::<String>()
                .to_lowercase();
            if matches!(
                prefix.as_str(),
                "r" | "u" | "b" | "f" | "br" | "rb" | "fr" | "rf"
            ) {
                return Some((prefix_len, prefix.contains('f')));
            }
        }
    }
    None
}

fn tokenize_python(src: &str) -> Option<Vec<PyToken>> {
    let chars: Vec<char> = src.chars().collect();
    let mut tokens: Vec<PyToken> = Vec::new();
    let mut index = 0usize;
    let mut line = 1usize;
    let mut paren_depth = 0i32;
    let mut indent_stack = vec![0usize];
    let mut at_line_start = true;
    let mut line_has_code = false;

    if chars.first() == Some(&'\u{feff}') {
        index = 1;
    }

    while index < chars.len() {
        if at_line_start && paren_depth == 0 {
            let mut column = 0usize;
            while index < chars.len() {
                match chars[index] {
                    ' ' => {
                        column += 1;
                        index += 1;
                    }
                    '\t' => {
                        column = (column / 8 + 1) * 8;
                        index += 1;
                    }
                    '\u{000c}' => {
                        column = 0;
                        index += 1;
                    }
                    _ => break,
                }
            }
            if index >= chars.len() {
                break;
            }
            if chars[index] == '#' {
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
                continue;
            }
            if chars[index] == '\n' {
                index += 1;
                line += 1;
                continue;
            }
            let top = *indent_stack.last().unwrap_or(&0);
            if column > top {
                indent_stack.push(column);
                tokens.push(PyToken {
                    kind: PyTok::Indent,
                    line,
                });
            } else if column < top {
                while *indent_stack.last().unwrap_or(&0) > column {
                    indent_stack.pop();
                    tokens.push(PyToken {
                        kind: PyTok::Dedent,
                        line,
                    });
                }
                if *indent_stack.last().unwrap_or(&0) != column {
                    return None;
                }
            }
            at_line_start = false;
            line_has_code = false;
        }

        let character = chars[index];
        match character {
            ' ' | '\t' | '\u{000c}' => {
                index += 1;
            }
            '#' => {
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
            }
            '\n' => {
                index += 1;
                line += 1;
                if paren_depth == 0 {
                    if line_has_code {
                        tokens.push(PyToken {
                            kind: PyTok::Newline,
                            line: line - 1,
                        });
                        line_has_code = false;
                    }
                    at_line_start = true;
                }
            }
            '\\' => {
                if chars.get(index + 1) == Some(&'\n') {
                    index += 2;
                    line += 1;
                } else {
                    return None;
                }
            }
            '(' | '[' | '{' => {
                index += 1;
                paren_depth += 1;
                tokens.push(PyToken {
                    kind: PyTok::Op(character.to_string()),
                    line,
                });
                line_has_code = true;
            }
            ')' | ']' | '}' => {
                index += 1;
                paren_depth -= 1;
                if paren_depth < 0 {
                    return None;
                }
                tokens.push(PyToken {
                    kind: PyTok::Op(character.to_string()),
                    line,
                });
                line_has_code = true;
            }
            '"' | '\'' => {
                let start_line = line;
                let (consumed, _) = scan_python_string(&chars, index, &mut line, false)?;
                index = consumed;
                tokens.push(PyToken {
                    kind: PyTok::Str,
                    line: start_line,
                });
                line_has_code = true;
            }
            _ => {
                if let Some((prefix_len, is_fstring)) = string_prefix_info(&chars, index) {
                    let quote_at = index + prefix_len;
                    let start_line = line;
                    let (consumed, content) =
                        scan_python_string(&chars, quote_at, &mut line, is_fstring)?;
                    index = consumed;
                    let kind = match content {
                        Some(content) => PyTok::FStr(content),
                        None => PyTok::Str,
                    };
                    tokens.push(PyToken {
                        kind,
                        line: start_line,
                    });
                    line_has_code = true;
                    continue;
                }
                if character.is_alphabetic() || character == '_' {
                    let start = index;
                    while index < chars.len()
                        && (chars[index].is_alphanumeric() || chars[index] == '_')
                    {
                        index += 1;
                    }
                    let word: String = chars[start..index].iter().collect();
                    tokens.push(PyToken {
                        kind: PyTok::Name(word),
                        line,
                    });
                    line_has_code = true;
                } else if character.is_ascii_digit()
                    || (character == '.'
                        && chars.get(index + 1).is_some_and(|c| c.is_ascii_digit()))
                {
                    index = scan_python_number(&chars, index);
                    tokens.push(PyToken {
                        kind: PyTok::Number,
                        line,
                    });
                    line_has_code = true;
                } else {
                    let operators = [
                        "**=", "//=", ">>=", "<<=", "...", "==", "!=", "<=", ">=", "<<", ">>",
                        "**", "//", "+=", "-=", "*=", "/=", "%=", "@=", "&=", "|=", "^=", ":=",
                        "->",
                    ];
                    let matched = operators
                        .iter()
                        .find(|operator| starts_at(&chars, index, operator));
                    let (operator, length) = match matched {
                        Some(operator) => ((*operator).to_string(), operator.chars().count()),
                        None => {
                            if matches!(
                                character,
                                '+' | '-'
                                    | '*'
                                    | '/'
                                    | '%'
                                    | '@'
                                    | '&'
                                    | '|'
                                    | '^'
                                    | '~'
                                    | '<'
                                    | '>'
                                    | '='
                                    | ','
                                    | ':'
                                    | ';'
                                    | '.'
                            ) {
                                (character.to_string(), 1)
                            } else {
                                return None;
                            }
                        }
                    };
                    index += length;
                    tokens.push(PyToken {
                        kind: PyTok::Op(operator),
                        line,
                    });
                    line_has_code = true;
                }
            }
        }
    }

    if paren_depth != 0 {
        return None;
    }
    if line_has_code {
        tokens.push(PyToken {
            kind: PyTok::Newline,
            line,
        });
    }
    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(PyToken {
            kind: PyTok::Dedent,
            line,
        });
    }
    tokens.push(PyToken {
        kind: PyTok::End,
        line,
    });
    Some(tokens)
}

fn scan_python_string(
    chars: &[char],
    start: usize,
    line: &mut usize,
    capture: bool,
) -> Option<(usize, Option<Vec<char>>)> {
    let quote = *chars.get(start)?;
    let triple = chars.get(start + 1) == Some(&quote) && chars.get(start + 2) == Some(&quote);
    let inner_start = start + if triple { 3 } else { 1 };
    let mut index = inner_start;
    loop {
        let character = *chars.get(index)?;
        if triple {
            if character == quote
                && chars.get(index + 1) == Some(&quote)
                && chars.get(index + 2) == Some(&quote)
            {
                let content = if capture {
                    Some(chars[inner_start..index].to_vec())
                } else {
                    None
                };
                return Some((index + 3, content));
            }
        } else if character == quote {
            let content = if capture {
                Some(chars[inner_start..index].to_vec())
            } else {
                None
            };
            return Some((index + 1, content));
        }
        if character == '\\' {
            let next = *chars.get(index + 1)?;
            if next == '\n' {
                *line += 1;
            }
            index += 2;
            continue;
        }
        if character == '\n' {
            if !triple {
                return None;
            }
            *line += 1;
        }
        index += 1;
    }
}

fn scan_python_number(chars: &[char], start: usize) -> usize {
    let mut index = start;
    if chars.get(index) == Some(&'0')
        && matches!(
            chars.get(index + 1),
            Some('x' | 'X' | 'b' | 'B' | 'o' | 'O')
        )
    {
        index += 2;
        while index < chars.len() && (chars[index].is_ascii_alphanumeric() || chars[index] == '_') {
            index += 1;
        }
        return index;
    }
    while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '_') {
        index += 1;
    }
    if chars.get(index) == Some(&'.')
        && !matches!(chars.get(index + 1), Some(c) if c.is_alphabetic() || *c == '_' || *c == '.')
    {
        index += 1;
        while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '_') {
            index += 1;
        }
    }
    if matches!(chars.get(index), Some('e' | 'E')) {
        let mut cursor = index + 1;
        if matches!(chars.get(cursor), Some('+' | '-')) {
            cursor += 1;
        }
        if chars.get(cursor).is_some_and(|c| c.is_ascii_digit()) {
            index = cursor;
            while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '_') {
                index += 1;
            }
        }
    }
    if matches!(chars.get(index), Some('j' | 'J')) {
        index += 1;
    }
    index
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CallKind {
    Other,
    Eval,
    Exec,
    PickleLoads,
}

#[derive(Debug, Clone)]
struct CallInfo {
    kind: CallKind,
    lineno: usize,
    shell_true: usize,
}

#[derive(Debug, Clone, Default)]
struct PyNode {
    children: Vec<PyNode>,
    call: Option<CallInfo>,
}

impl PyNode {
    fn leaf() -> PyNode {
        PyNode::default()
    }

    fn wrapper(children: Vec<PyNode>) -> PyNode {
        PyNode {
            children,
            call: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprInfo {
    Other,
    Name(String),
    Attr {
        attr: String,
        base_name: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct ExprRes {
    node: PyNode,
    line: usize,
    info: ExprInfo,
    const_true: bool,
}

impl ExprRes {
    fn simple(node: PyNode, line: usize) -> ExprRes {
        ExprRes {
            node,
            line,
            info: ExprInfo::Other,
            const_true: false,
        }
    }
}

struct PyParser {
    tokens: Vec<PyToken>,
    pos: usize,
}

fn parse_python_tree(src: &str) -> Option<PyNode> {
    let tokens = tokenize_python(src)?;
    let mut parser = PyParser { tokens, pos: 0 };
    parser.parse_module().ok()
}

struct FField {
    expr: String,
    format: Option<Vec<FField>>,
}

/// Python 3.11 attributes every node inside an f-string to the line where the
/// f-string literal starts, so the nested parser reuses that line for all tokens.
fn parse_fstring_fields(chars: &[char], fstring_line: usize) -> Option<Vec<PyNode>> {
    let (fields, end) = scan_fstring_sequence(chars, 0, false)?;
    if end != chars.len() {
        return None;
    }
    build_fstring_fields(fields, fstring_line)
}

fn build_fstring_fields(fields: Vec<FField>, fstring_line: usize) -> Option<Vec<PyNode>> {
    let mut nodes = Vec::new();
    for field in fields {
        let value = parse_fstring_expression(&field.expr, fstring_line)?;
        let mut children = vec![value];
        if let Some(format_fields) = field.format {
            children.push(PyNode::wrapper(build_fstring_fields(
                format_fields,
                fstring_line,
            )?));
        }
        nodes.push(PyNode::wrapper(children));
    }
    Some(nodes)
}

fn parse_fstring_expression(text: &str, fstring_line: usize) -> Option<PyNode> {
    if text.trim().is_empty() {
        return None;
    }
    let wrapped = format!("({text})");
    let mut tokens = tokenize_python(&wrapped)?;
    let last = tokens.pop()?;
    if !matches!(last.kind, PyTok::End) {
        return None;
    }
    if matches!(tokens.last().map(|token| &token.kind), Some(PyTok::Newline)) {
        tokens.pop()?;
    }
    if !matches!(tokens.last().map(|token| &token.kind), Some(PyTok::Op(op)) if op == ")") {
        return None;
    }
    tokens.pop()?;
    if !matches!(tokens.first().map(|token| &token.kind), Some(PyTok::Op(op)) if op == "(") {
        return None;
    }
    tokens.remove(0);
    for token in &mut tokens {
        token.line = fstring_line;
    }
    tokens.push(PyToken {
        kind: PyTok::End,
        line: fstring_line,
    });
    let mut parser = PyParser { tokens, pos: 0 };
    let expression = parser.parse_testlist_starred().ok()?;
    if !parser.is_end() {
        return None;
    }
    Some(expression.node)
}

fn scan_fstring_sequence(
    chars: &[char],
    mut index: usize,
    stop_on_rbrace: bool,
) -> Option<(Vec<FField>, usize)> {
    let mut fields = Vec::new();
    while index < chars.len() {
        match chars[index] {
            '{' => {
                if chars.get(index + 1) == Some(&'{') {
                    index += 2;
                    continue;
                }
                let (field, next) = scan_fstring_field(chars, index + 1)?;
                fields.push(field);
                index = next;
            }
            '}' => {
                if chars.get(index + 1) == Some(&'}') {
                    index += 2;
                    continue;
                }
                if stop_on_rbrace {
                    return Some((fields, index + 1));
                }
                return None;
            }
            _ => index += 1,
        }
    }
    if stop_on_rbrace {
        return None;
    }
    Some((fields, index))
}

fn scan_fstring_field(chars: &[char], start: usize) -> Option<(FField, usize)> {
    let mut index = start;
    let mut depth = 0i32;
    while index < chars.len() {
        let character = chars[index];
        if matches!(character, '\'' | '"') {
            index = skip_fexpr_string(chars, index)?;
            continue;
        }
        match character {
            '(' | '[' | '{' => {
                depth += 1;
                index += 1;
            }
            ')' | ']' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                index += 1;
            }
            '}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                index += 1;
            }
            '!' if depth == 0 => {
                if chars.get(index + 1) == Some(&'=') {
                    index += 2;
                    continue;
                }
                break;
            }
            ':' if depth == 0 => break,
            '=' if depth == 0 => {
                if chars.get(index + 1) == Some(&'=') {
                    index += 2;
                    continue;
                }
                break;
            }
            '<' | '>' if depth == 0 => {
                if chars.get(index + 1) == Some(&'=') {
                    index += 2;
                    continue;
                }
                index += 1;
            }
            _ => index += 1,
        }
    }
    if index >= chars.len() {
        return None;
    }
    let expression: String = chars[start..index].iter().collect();
    if expression.trim().is_empty() {
        return None;
    }
    if chars[index] == '=' {
        index += 1;
    }
    if chars.get(index) == Some(&'!') {
        index += 1;
        if !matches!(chars.get(index), Some('s' | 'r' | 'a')) {
            return None;
        }
        index += 1;
    }
    let format = if chars.get(index) == Some(&':') {
        index += 1;
        let (fields, next) = scan_fstring_sequence(chars, index, true)?;
        index = next;
        Some(fields)
    } else if chars.get(index) == Some(&'}') {
        index += 1;
        None
    } else {
        return None;
    };
    Some((
        FField {
            expr: expression,
            format,
        },
        index,
    ))
}

fn skip_fexpr_string(chars: &[char], start: usize) -> Option<usize> {
    let quote = *chars.get(start)?;
    let triple = chars.get(start + 1) == Some(&quote) && chars.get(start + 2) == Some(&quote);
    let mut index = start + if triple { 3 } else { 1 };
    loop {
        let character = *chars.get(index)?;
        if triple {
            if character == quote
                && chars.get(index + 1) == Some(&quote)
                && chars.get(index + 2) == Some(&quote)
            {
                return Some(index + 3);
            }
        } else if character == quote {
            return Some(index + 1);
        }
        if character == '\\' {
            index += 2;
            continue;
        }
        index += 1;
    }
}

impl PyParser {
    fn peek_kind(&self) -> Option<&PyTok> {
        self.tokens.get(self.pos).map(|token| &token.kind)
    }

    fn peek_line(&self) -> usize {
        self.tokens
            .get(self.pos)
            .map(|token| token.line)
            .unwrap_or(1)
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek_kind(), Some(PyTok::Op(value)) if value == op)
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self.peek_kind(), Some(PyTok::Name(value)) if value == name)
    }

    fn is_end(&self) -> bool {
        matches!(self.peek_kind(), Some(PyTok::End))
    }

    fn is_newline(&self) -> bool {
        matches!(self.peek_kind(), Some(PyTok::Newline))
    }

    fn is_terminator(&self) -> bool {
        matches!(
            self.peek_kind(),
            Some(PyTok::Newline | PyTok::End | PyTok::Dedent)
        ) || self.is_op(";")
    }

    fn eat_op(&mut self, op: &str) -> bool {
        if self.is_op(op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_name(&mut self, name: &str) -> bool {
        if self.is_name(name) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_op(&mut self, op: &str) -> Result<(), ()> {
        if self.eat_op(op) { Ok(()) } else { Err(()) }
    }

    fn expect_name(&mut self, name: &str) -> Result<(), ()> {
        if self.eat_name(name) { Ok(()) } else { Err(()) }
    }

    fn advance_name(&mut self) -> Result<String, ()> {
        match self.peek_kind().cloned() {
            Some(PyTok::Name(name)) => {
                self.pos += 1;
                Ok(name)
            }
            _ => Err(()),
        }
    }

    fn advance_identifier(&mut self) -> Result<String, ()> {
        let name = self.advance_name()?;
        if is_py_keyword(&name) {
            return Err(());
        }
        Ok(name)
    }

    fn expect_identifier(&mut self) -> Result<String, ()> {
        self.advance_identifier()
    }

    fn parse_module(&mut self) -> Result<PyNode, ()> {
        let mut body = Vec::new();
        loop {
            match self.peek_kind() {
                Some(PyTok::End) => {
                    self.pos += 1;
                    break;
                }
                Some(PyTok::Newline) => {
                    self.pos += 1;
                }
                Some(PyTok::Indent | PyTok::Dedent) | None => return Err(()),
                _ => body.extend(self.parse_statement_line()?),
            }
        }
        Ok(PyNode::wrapper(body))
    }

    fn parse_statement_line(&mut self) -> Result<Vec<PyNode>, ()> {
        if self.is_op("@") {
            let decorators = self.parse_decorators()?;
            return Ok(vec![self.parse_decorated(decorators)?]);
        }
        if self.is_name("if") {
            return Ok(vec![self.parse_if(true)?]);
        }
        if self.is_name("while") {
            return Ok(vec![self.parse_while()?]);
        }
        if self.is_name("for") {
            return Ok(vec![self.parse_for(false)?]);
        }
        if self.is_name("try") {
            return Ok(vec![self.parse_try()?]);
        }
        if self.is_name("with") {
            return Ok(vec![self.parse_with(false)?]);
        }
        if self.is_name("def") {
            return Ok(vec![self.parse_def(Vec::new(), false)?]);
        }
        if self.is_name("class") {
            return Ok(vec![self.parse_class(Vec::new())?]);
        }
        if self.is_name("async") {
            self.pos += 1;
            if self.is_name("def") {
                return Ok(vec![self.parse_def(Vec::new(), true)?]);
            }
            if self.is_name("for") {
                return Ok(vec![self.parse_for(true)?]);
            }
            if self.is_name("with") {
                return Ok(vec![self.parse_with(true)?]);
            }
            return Err(());
        }
        if self.is_name("match") && self.looks_like_match_statement() {
            return Ok(vec![self.parse_match()?]);
        }
        self.parse_simple_line()
    }

    fn looks_like_match_statement(&self) -> bool {
        let Some(next) = self.tokens.get(self.pos + 1) else {
            return false;
        };
        if let PyTok::Op(op) = &next.kind {
            if matches!(op.as_str(), ":" | "=" | ":=" | "." | "," | ";") {
                return false;
            }
        }
        let mut depth = 0i32;
        let mut found = false;
        for token in self.tokens.iter().skip(self.pos + 1) {
            match &token.kind {
                PyTok::Newline | PyTok::End => break,
                PyTok::Op(op) if matches!(op.as_str(), "(" | "[" | "{") => depth += 1,
                PyTok::Op(op) if matches!(op.as_str(), ")" | "]" | "}") => depth -= 1,
                PyTok::Op(op) if op == ":" && depth == 0 => {
                    found = true;
                    break;
                }
                _ => {}
            }
        }
        found
    }

    fn parse_decorators(&mut self) -> Result<Vec<PyNode>, ()> {
        let mut decorators = Vec::new();
        while self.eat_op("@") {
            let expression = self.parse_namedexpr()?;
            decorators.push(expression.node);
            if !self.is_newline() {
                return Err(());
            }
            self.pos += 1;
        }
        Ok(decorators)
    }

    fn parse_decorated(&mut self, decorators: Vec<PyNode>) -> Result<PyNode, ()> {
        if self.is_name("def") {
            self.parse_def(decorators, false)
        } else if self.is_name("class") {
            self.parse_class(decorators)
        } else if self.is_name("async") {
            self.pos += 1;
            if !self.is_name("def") {
                return Err(());
            }
            self.parse_def(decorators, true)
        } else {
            Err(())
        }
    }

    fn parse_suite(&mut self) -> Result<Vec<PyNode>, ()> {
        if self.is_newline() {
            self.pos += 1;
            if !matches!(self.peek_kind(), Some(PyTok::Indent)) {
                return Err(());
            }
            self.pos += 1;
            let mut body = Vec::new();
            loop {
                match self.peek_kind() {
                    Some(PyTok::Dedent) => {
                        self.pos += 1;
                        break;
                    }
                    Some(PyTok::End) | Some(PyTok::Indent) | None => return Err(()),
                    Some(PyTok::Newline) => self.pos += 1,
                    _ => body.extend(self.parse_statement_line()?),
                }
            }
            if body.is_empty() {
                return Err(());
            }
            Ok(body)
        } else {
            self.parse_simple_line()
        }
    }

    fn parse_if(&mut self, consume_keyword: bool) -> Result<PyNode, ()> {
        if consume_keyword {
            self.expect_name("if")?;
        }
        let test = self.parse_namedexpr()?;
        self.expect_op(":")?;
        let body = self.parse_suite()?;
        let orelse = if self.eat_name("elif") {
            vec![self.parse_if(false)?]
        } else if self.eat_name("else") {
            self.expect_op(":")?;
            self.parse_suite()?
        } else {
            Vec::new()
        };
        let mut children = vec![test.node];
        children.extend(body);
        children.extend(orelse);
        Ok(PyNode::wrapper(children))
    }

    fn parse_while(&mut self) -> Result<PyNode, ()> {
        self.expect_name("while")?;
        let test = self.parse_namedexpr()?;
        self.expect_op(":")?;
        let body = self.parse_suite()?;
        let orelse = if self.eat_name("else") {
            self.expect_op(":")?;
            self.parse_suite()?
        } else {
            Vec::new()
        };
        let mut children = vec![test.node];
        children.extend(body);
        children.extend(orelse);
        Ok(PyNode::wrapper(children))
    }

    fn parse_for(&mut self, _is_async: bool) -> Result<PyNode, ()> {
        self.expect_name("for")?;
        let target = self.parse_target_list()?;
        self.expect_name("in")?;
        let iterable = self.parse_testlist_starred()?;
        self.expect_op(":")?;
        let body = self.parse_suite()?;
        let orelse = if self.eat_name("else") {
            self.expect_op(":")?;
            self.parse_suite()?
        } else {
            Vec::new()
        };
        let mut children = vec![target.node, iterable.node];
        children.extend(body);
        children.extend(orelse);
        Ok(PyNode::wrapper(children))
    }

    fn parse_with(&mut self, _is_async: bool) -> Result<PyNode, ()> {
        self.expect_name("with")?;
        let mut items = Vec::new();
        loop {
            let context = self.parse_test()?;
            let optional_vars = if self.eat_name("as") {
                let target = self.parse_target_atom()?;
                Some(target.node)
            } else {
                None
            };
            let mut children = vec![context.node];
            if let Some(vars) = optional_vars {
                children.push(vars);
            }
            items.push(PyNode::wrapper(children));
            if !self.eat_op(",") {
                break;
            }
            if self.is_op(":") {
                break;
            }
        }
        self.expect_op(":")?;
        let body = self.parse_suite()?;
        let mut children = items;
        children.extend(body);
        Ok(PyNode::wrapper(children))
    }

    fn parse_try(&mut self) -> Result<PyNode, ()> {
        self.expect_name("try")?;
        self.expect_op(":")?;
        let body = self.parse_suite()?;
        let mut handlers = Vec::new();
        while self.eat_name("except") {
            self.eat_op("*");
            let handler_type = if self.is_op(":") {
                None
            } else {
                Some(self.parse_test()?.node)
            };
            if self.eat_name("as") {
                self.expect_identifier()?;
            }
            self.expect_op(":")?;
            let handler_body = self.parse_suite()?;
            let mut children = Vec::new();
            if let Some(node) = handler_type {
                children.push(node);
            }
            children.extend(handler_body);
            handlers.push(PyNode::wrapper(children));
        }
        let orelse = if self.eat_name("else") {
            self.expect_op(":")?;
            self.parse_suite()?
        } else {
            Vec::new()
        };
        let finalbody = if self.eat_name("finally") {
            self.expect_op(":")?;
            self.parse_suite()?
        } else {
            Vec::new()
        };
        let mut children = body;
        children.extend(handlers);
        children.extend(orelse);
        children.extend(finalbody);
        Ok(PyNode::wrapper(children))
    }

    fn parse_def(&mut self, decorators: Vec<PyNode>, _is_async: bool) -> Result<PyNode, ()> {
        self.expect_name("def")?;
        self.expect_identifier()?;
        self.expect_op("(")?;
        let arguments = if self.is_op(")") {
            PyNode::leaf()
        } else {
            self.parse_parameters(true)?
        };
        self.expect_op(")")?;
        let returns = if self.eat_op("->") {
            Some(self.parse_test()?.node)
        } else {
            None
        };
        self.expect_op(":")?;
        let body = self.parse_suite()?;
        let mut children = vec![arguments];
        children.extend(body);
        children.extend(decorators);
        if let Some(returns) = returns {
            children.push(returns);
        }
        Ok(PyNode::wrapper(children))
    }

    fn parse_class(&mut self, decorators: Vec<PyNode>) -> Result<PyNode, ()> {
        self.expect_name("class")?;
        self.expect_identifier()?;
        let mut bases: Vec<PyNode> = Vec::new();
        let mut keywords: Vec<PyNode> = Vec::new();
        if self.eat_op("(") {
            if !self.is_op(")") {
                let parsed = self.parse_argument_list(")")?;
                bases = parsed.0;
                keywords = parsed
                    .1
                    .into_iter()
                    .map(|keyword| PyNode::wrapper(vec![keyword.node]))
                    .collect();
            }
            self.expect_op(")")?;
        }
        self.expect_op(":")?;
        let body = self.parse_suite()?;
        let mut children = bases;
        children.extend(keywords);
        children.extend(body);
        children.extend(decorators);
        Ok(PyNode::wrapper(children))
    }

    fn parse_match(&mut self) -> Result<PyNode, ()> {
        self.expect_name("match")?;
        let subject = self.parse_testlist_starred()?;
        self.expect_op(":")?;
        if !self.is_newline() {
            return Err(());
        }
        self.pos += 1;
        if !matches!(self.peek_kind(), Some(PyTok::Indent)) {
            return Err(());
        }
        self.pos += 1;
        let mut cases = Vec::new();
        loop {
            match self.peek_kind() {
                Some(PyTok::Dedent) => {
                    self.pos += 1;
                    break;
                }
                Some(PyTok::Newline) => self.pos += 1,
                Some(PyTok::End) | Some(PyTok::Indent) | None => return Err(()),
                _ => {
                    self.expect_name("case")?;
                    let guard = self.skip_match_pattern()?;
                    self.expect_op(":")?;
                    let body = self.parse_suite()?;
                    let mut children = Vec::new();
                    if let Some(guard) = guard {
                        children.push(guard);
                    }
                    children.extend(body);
                    cases.push(PyNode::wrapper(children));
                }
            }
        }
        let mut children = vec![subject.node];
        children.extend(cases);
        Ok(PyNode::wrapper(children))
    }

    fn skip_match_pattern(&mut self) -> Result<Option<PyNode>, ()> {
        let mut depth = 0i32;
        loop {
            match self.peek_kind() {
                Some(PyTok::Newline | PyTok::End | PyTok::Dedent) | None => return Err(()),
                Some(PyTok::Op(op)) if matches!(op.as_str(), "(" | "[" | "{") => {
                    depth += 1;
                    self.pos += 1;
                }
                Some(PyTok::Op(op)) if matches!(op.as_str(), ")" | "]" | "}") => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(());
                    }
                    self.pos += 1;
                }
                Some(PyTok::Op(op)) if op == ":" && depth == 0 => return Ok(None),
                Some(PyTok::Name(name)) if name == "if" && depth == 0 => {
                    self.pos += 1;
                    let guard = self.parse_test()?;
                    return Ok(Some(guard.node));
                }
                _ => self.pos += 1,
            }
        }
    }

    fn parse_target_atom(&mut self) -> Result<ExprRes, ()> {
        if self.is_op("*") {
            let line = self.peek_line();
            self.pos += 1;
            let inner = self.parse_primary()?;
            return Ok(ExprRes::simple(PyNode::wrapper(vec![inner.node]), line));
        }
        self.parse_primary()
    }

    fn parse_target_list(&mut self) -> Result<ExprRes, ()> {
        let first = self.parse_target_atom()?;
        if !self.is_op(",") {
            return Ok(first);
        }
        let line = first.line;
        let mut elements = vec![first.node];
        while self.eat_op(",") {
            if self.is_name("in") || self.is_op("=") || self.is_op(":") {
                break;
            }
            let element = self.parse_target_atom()?;
            elements.push(element.node);
        }
        Ok(ExprRes::simple(PyNode::wrapper(elements), line))
    }

    fn parse_simple_line(&mut self) -> Result<Vec<PyNode>, ()> {
        let mut nodes = Vec::new();
        loop {
            if self.is_newline() || self.is_end() {
                break;
            }
            nodes.push(self.parse_simple_statement()?);
            if self.eat_op(";") {
                if self.is_newline() || self.is_end() {
                    break;
                }
                continue;
            }
            break;
        }
        match self.peek_kind() {
            Some(PyTok::Newline) => {
                self.pos += 1;
                Ok(nodes)
            }
            Some(PyTok::End) => Ok(nodes),
            _ => Err(()),
        }
    }

    fn parse_simple_statement(&mut self) -> Result<PyNode, ()> {
        if self.is_name("pass") || self.is_name("break") || self.is_name("continue") {
            self.pos += 1;
            return Ok(PyNode::leaf());
        }
        if self.eat_name("return") {
            let value = if self.is_terminator() {
                None
            } else {
                Some(self.parse_testlist_starred()?.node)
            };
            return Ok(PyNode::wrapper(value.into_iter().collect()));
        }
        if self.eat_name("raise") {
            let mut children = Vec::new();
            if !self.is_terminator() {
                children.push(self.parse_test()?.node);
                if self.eat_name("from") {
                    children.push(self.parse_test()?.node);
                }
            }
            return Ok(PyNode::wrapper(children));
        }
        if self.eat_name("assert") {
            let mut children = vec![self.parse_test()?.node];
            if self.eat_op(",") {
                children.push(self.parse_test()?.node);
            }
            return Ok(PyNode::wrapper(children));
        }
        if self.eat_name("del") {
            let mut children = Vec::new();
            loop {
                let target = self.parse_target_atom()?;
                children.push(target.node);
                if !self.eat_op(",") || self.is_terminator() {
                    break;
                }
            }
            return Ok(PyNode::wrapper(children));
        }
        if self.eat_name("import") {
            loop {
                self.advance_identifier()?;
                while self.eat_op(".") {
                    self.advance_identifier()?;
                }
                if self.eat_name("as") {
                    self.expect_identifier()?;
                }
                if !self.eat_op(",") {
                    break;
                }
            }
            return Ok(PyNode::leaf());
        }
        if self.eat_name("from") {
            while self.eat_op(".") || self.eat_op("...") {}
            if matches!(self.peek_kind(), Some(PyTok::Name(_))) {
                let save = self.pos;
                self.pos += 1;
                while self.eat_op(".") {
                    self.advance_identifier()?;
                }
                if !self.is_name("import") {
                    self.pos = save;
                }
            }
            self.expect_name("import")?;
            if self.eat_op("*") {
                return Ok(PyNode::leaf());
            }
            let parenthesized = self.eat_op("(");
            loop {
                self.expect_identifier()?;
                if self.eat_name("as") {
                    self.expect_identifier()?;
                }
                if !self.eat_op(",") {
                    break;
                }
                if parenthesized && self.is_op(")") {
                    break;
                }
            }
            if parenthesized {
                self.expect_op(")")?;
            }
            return Ok(PyNode::leaf());
        }
        if self.eat_name("global") || self.eat_name("nonlocal") {
            loop {
                self.expect_identifier()?;
                if !self.eat_op(",") {
                    break;
                }
            }
            return Ok(PyNode::leaf());
        }

        let first = self.parse_testlist_starred()?;
        if self.eat_op("=") {
            let mut targets = vec![first.node];
            let mut current = self.parse_testlist_starred()?;
            while self.eat_op("=") {
                targets.push(current.node);
                current = self.parse_testlist_starred()?;
            }
            targets.push(current.node);
            return Ok(PyNode::wrapper(targets));
        }
        if matches!(
            self.peek_kind(),
            Some(PyTok::Op(op))
                if matches!(
                    op.as_str(),
                    "+=" | "-=" | "*=" | "/=" | "//=" | "%=" | "@=" | "&=" | "|=" | "^="
                        | ">>=" | "<<=" | "**="
                )
        ) {
            self.pos += 1;
            let value = self.parse_testlist_starred()?;
            return Ok(PyNode::wrapper(vec![first.node, value.node]));
        }
        if self.eat_op(":") {
            let annotation = self.parse_test()?;
            let mut children = vec![first.node, annotation.node];
            if self.eat_op("=") {
                children.push(self.parse_testlist_starred()?.node);
            }
            return Ok(PyNode::wrapper(children));
        }
        Ok(PyNode::wrapper(vec![first.node]))
    }

    fn parse_parameters(&mut self, allow_annotations: bool) -> Result<PyNode, ()> {
        let mut posonly: Vec<PyNode> = Vec::new();
        let mut positional: Vec<PyNode> = Vec::new();
        let mut positional_defaults: Vec<PyNode> = Vec::new();
        let mut kwonly: Vec<PyNode> = Vec::new();
        let mut kw_defaults: Vec<Option<PyNode>> = Vec::new();
        let mut vararg: Option<PyNode> = None;
        let mut kwarg: Option<PyNode> = None;
        let mut kwonly_mode = false;
        let mut default_seen = false;

        loop {
            let at_end = self.is_op(")") || self.is_op(":");
            if at_end {
                break;
            }
            if self.eat_op("/") {
                posonly.append(&mut positional);
                if !self.eat_op(",") {
                    break;
                }
                continue;
            }
            if self.eat_op("**") {
                let name = self.expect_identifier()?;
                let annotation = if allow_annotations && self.eat_op(":") {
                    Some(self.parse_test()?.node)
                } else {
                    None
                };
                let _ = name;
                kwarg = Some(PyNode::wrapper(annotation.into_iter().collect()));
                if !self.eat_op(",") {
                    break;
                }
                continue;
            }
            if self.eat_op("*") {
                if matches!(self.peek_kind(), Some(PyTok::Name(_))) {
                    self.advance_identifier()?;
                    let annotation = if allow_annotations && self.eat_op(":") {
                        Some(self.parse_test()?.node)
                    } else {
                        None
                    };
                    vararg = Some(PyNode::wrapper(annotation.into_iter().collect()));
                } else {
                    kwonly_mode = true;
                }
                if !self.eat_op(",") {
                    break;
                }
                continue;
            }
            self.expect_identifier()?;
            let annotation = if allow_annotations && self.eat_op(":") {
                Some(self.parse_test()?.node)
            } else {
                None
            };
            let arg_node = PyNode::wrapper(annotation.into_iter().collect());
            let default = if self.eat_op("=") {
                Some(self.parse_test()?.node)
            } else {
                None
            };
            if kwonly_mode {
                kw_defaults.push(default);
                kwonly.push(arg_node);
            } else {
                if default_seen && default.is_none() {
                    return Err(());
                }
                if let Some(default) = default {
                    default_seen = true;
                    positional_defaults.push(default);
                }
                positional.push(arg_node);
            }
            if !self.eat_op(",") {
                break;
            }
        }

        let mut children = Vec::new();
        children.extend(posonly);
        children.extend(positional);
        if let Some(node) = vararg {
            children.push(node);
        }
        children.extend(kwonly);
        children.extend(kw_defaults.into_iter().flatten());
        if let Some(node) = kwarg {
            children.push(node);
        }
        children.extend(positional_defaults);
        Ok(PyNode::wrapper(children))
    }

    fn parse_argument_list(&mut self, end_op: &str) -> Result<(Vec<PyNode>, Vec<KeywordArg>), ()> {
        let mut positional = Vec::new();
        let mut keywords = Vec::new();
        loop {
            if self.is_op(end_op) {
                break;
            }
            if self.eat_op("**") {
                let value = self.parse_test()?;
                keywords.push(KeywordArg {
                    arg: None,
                    node: value.node,
                    const_true: value.const_true,
                });
            } else if self.eat_op("*") {
                let line = self.peek_line();
                let value = self.parse_test()?;
                positional.push(PyNode::wrapper(vec![value.node]));
                let _ = line;
            } else {
                let is_keyword = matches!(self.peek_kind(), Some(PyTok::Name(_)))
                    && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(PyTok::Op(op)) if op == "=");
                if is_keyword {
                    let name = self.advance_name()?;
                    self.expect_op("=")?;
                    let value = self.parse_test()?;
                    keywords.push(KeywordArg {
                        arg: Some(name),
                        node: value.node,
                        const_true: value.const_true,
                    });
                } else {
                    let mut value = self.parse_namedexpr()?;
                    if self.is_name("for") || self.is_name("async") {
                        let comprehensions = self.parse_comprehensions()?;
                        let mut children = vec![value.node];
                        children.extend(comprehensions);
                        value = ExprRes::simple(PyNode::wrapper(children), value.line);
                    }
                    positional.push(value.node);
                }
            }
            if !self.eat_op(",") {
                break;
            }
        }
        Ok((positional, keywords))
    }

    fn parse_comprehensions(&mut self) -> Result<Vec<PyNode>, ()> {
        let mut comprehensions = Vec::new();
        loop {
            let start = self.pos;
            self.eat_name("async");
            if !self.eat_name("for") {
                self.pos = start;
                break;
            }
            let target = self.parse_target_list()?;
            self.expect_name("in")?;
            let iterable = self.parse_or()?;
            let mut children = vec![target.node, iterable.node];
            while self.eat_name("if") {
                children.push(self.parse_test()?.node);
            }
            comprehensions.push(PyNode::wrapper(children));
            if !(self.is_name("for") || self.is_name("async")) {
                break;
            }
        }
        if comprehensions.is_empty() {
            return Err(());
        }
        Ok(comprehensions)
    }

    fn parse_testlist_starred(&mut self) -> Result<ExprRes, ()> {
        let first = self.parse_starred_or_named()?;
        if !self.is_op(",") {
            return Ok(first);
        }
        let line = first.line;
        let mut elements = vec![first.node];
        while self.eat_op(",") {
            if self.is_terminator()
                || self.is_op(":")
                || self.is_op("=")
                || self.is_op(")")
                || self.is_op("]")
                || self.is_op("}")
            {
                break;
            }
            let element = self.parse_starred_or_named()?;
            elements.push(element.node);
        }
        Ok(ExprRes::simple(PyNode::wrapper(elements), line))
    }

    fn parse_starred_or_named(&mut self) -> Result<ExprRes, ()> {
        if self.is_op("*") {
            let line = self.peek_line();
            self.pos += 1;
            let inner = self.parse_test()?;
            return Ok(ExprRes::simple(PyNode::wrapper(vec![inner.node]), line));
        }
        self.parse_namedexpr()
    }

    fn parse_namedexpr(&mut self) -> Result<ExprRes, ()> {
        let first = self.parse_test()?;
        if self.eat_op(":=") {
            let value = self.parse_test()?;
            let line = first.line;
            return Ok(ExprRes::simple(
                PyNode::wrapper(vec![first.node, value.node]),
                line,
            ));
        }
        Ok(first)
    }

    fn parse_test(&mut self) -> Result<ExprRes, ()> {
        if self.is_name("lambda") {
            return self.parse_lambda();
        }
        if self.is_name("yield") {
            return self.parse_yield();
        }
        let body = self.parse_or()?;
        if self.eat_name("if") {
            let condition = self.parse_or()?;
            self.expect_name("else")?;
            let orelse = self.parse_test()?;
            let line = body.line;
            return Ok(ExprRes::simple(
                PyNode::wrapper(vec![condition.node, body.node, orelse.node]),
                line,
            ));
        }
        Ok(body)
    }

    fn parse_lambda(&mut self) -> Result<ExprRes, ()> {
        let line = self.peek_line();
        self.expect_name("lambda")?;
        let arguments = if self.is_op(":") {
            PyNode::leaf()
        } else {
            self.parse_parameters(false)?
        };
        self.expect_op(":")?;
        let body = self.parse_test()?;
        Ok(ExprRes::simple(
            PyNode::wrapper(vec![arguments, body.node]),
            line,
        ))
    }

    fn parse_yield(&mut self) -> Result<ExprRes, ()> {
        let line = self.peek_line();
        self.expect_name("yield")?;
        if self.eat_name("from") {
            let value = self.parse_test()?;
            return Ok(ExprRes::simple(PyNode::wrapper(vec![value.node]), line));
        }
        let value = if self.is_terminator()
            || self.is_op(")")
            || self.is_op("]")
            || self.is_op("}")
            || self.is_op(",")
            || self.is_op(":")
        {
            None
        } else {
            Some(self.parse_testlist_starred()?.node)
        };
        Ok(ExprRes::simple(
            PyNode::wrapper(value.into_iter().collect()),
            line,
        ))
    }

    fn parse_or(&mut self) -> Result<ExprRes, ()> {
        let first = self.parse_and()?;
        if !self.is_name("or") {
            return Ok(first);
        }
        let line = first.line;
        let mut values = vec![first.node];
        while self.eat_name("or") {
            values.push(self.parse_and()?.node);
        }
        Ok(ExprRes::simple(PyNode::wrapper(values), line))
    }

    fn parse_and(&mut self) -> Result<ExprRes, ()> {
        let first = self.parse_not()?;
        if !self.is_name("and") {
            return Ok(first);
        }
        let line = first.line;
        let mut values = vec![first.node];
        while self.eat_name("and") {
            values.push(self.parse_not()?.node);
        }
        Ok(ExprRes::simple(PyNode::wrapper(values), line))
    }

    fn parse_not(&mut self) -> Result<ExprRes, ()> {
        if self.is_name("not") {
            let line = self.peek_line();
            self.pos += 1;
            let operand = self.parse_not()?;
            return Ok(ExprRes::simple(PyNode::wrapper(vec![operand.node]), line));
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<ExprRes, ()> {
        let first = self.parse_bitwise_or()?;
        let line = first.line;
        let mut comparators = Vec::new();
        loop {
            let matched = if self.is_name("in")
                || matches!(
                    self.peek_kind(),
                    Some(PyTok::Op(op))
                        if matches!(op.as_str(), "==" | "!=" | "<" | ">" | "<=" | ">=")
                ) {
                self.pos += 1;
                true
            } else if self.is_name("is") {
                self.pos += 1;
                self.eat_name("not");
                true
            } else if self.is_name("not")
                && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(PyTok::Name(name)) if name == "in")
            {
                self.pos += 2;
                true
            } else {
                false
            };
            if !matched {
                break;
            }
            comparators.push(self.parse_bitwise_or()?.node);
        }
        if comparators.is_empty() {
            return Ok(first);
        }
        let mut children = vec![first.node];
        children.extend(comparators);
        Ok(ExprRes::simple(PyNode::wrapper(children), line))
    }

    fn parse_bitwise_or(&mut self) -> Result<ExprRes, ()> {
        self.parse_binary_chain(|parser| parser.parse_bitwise_xor(), &["|"])
    }

    fn parse_bitwise_xor(&mut self) -> Result<ExprRes, ()> {
        self.parse_binary_chain(|parser| parser.parse_bitwise_and(), &["^"])
    }

    fn parse_bitwise_and(&mut self) -> Result<ExprRes, ()> {
        self.parse_binary_chain(|parser| parser.parse_shift(), &["&"])
    }

    fn parse_shift(&mut self) -> Result<ExprRes, ()> {
        self.parse_binary_chain(|parser| parser.parse_arith(), &["<<", ">>"])
    }

    fn parse_arith(&mut self) -> Result<ExprRes, ()> {
        self.parse_binary_chain(|parser| parser.parse_term(), &["+", "-"])
    }

    fn parse_term(&mut self) -> Result<ExprRes, ()> {
        self.parse_binary_chain(|parser| parser.parse_factor(), &["*", "@", "/", "%", "//"])
    }

    fn parse_binary_chain<F>(&mut self, mut operand: F, operators: &[&str]) -> Result<ExprRes, ()>
    where
        F: FnMut(&mut PyParser) -> Result<ExprRes, ()>,
    {
        let mut left = operand(self)?;
        let line = left.line;
        let mut changed = false;
        loop {
            let matched = operators.iter().any(|operator| self.is_op(operator));
            if !matched {
                break;
            }
            changed = true;
            self.pos += 1;
            let right = operand(self)?;
            left = ExprRes::simple(PyNode::wrapper(vec![left.node, right.node]), line);
        }
        if changed {
            left.line = line;
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<ExprRes, ()> {
        if self.is_op("+") || self.is_op("-") || self.is_op("~") {
            let line = self.peek_line();
            self.pos += 1;
            let operand = self.parse_factor()?;
            return Ok(ExprRes::simple(PyNode::wrapper(vec![operand.node]), line));
        }
        self.parse_power()
    }

    fn parse_power(&mut self) -> Result<ExprRes, ()> {
        let base = self.parse_await_primary()?;
        if self.eat_op("**") {
            let exponent = self.parse_factor()?;
            let line = base.line;
            return Ok(ExprRes::simple(
                PyNode::wrapper(vec![base.node, exponent.node]),
                line,
            ));
        }
        Ok(base)
    }

    fn parse_await_primary(&mut self) -> Result<ExprRes, ()> {
        if self.is_name("await") {
            let line = self.peek_line();
            self.pos += 1;
            let value = self.parse_primary()?;
            return Ok(ExprRes::simple(PyNode::wrapper(vec![value.node]), line));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<ExprRes, ()> {
        let mut expression = self.parse_atom()?;
        loop {
            if self.eat_op("(") {
                let (positional, keywords) = if self.is_op(")") {
                    (Vec::new(), Vec::new())
                } else {
                    self.parse_argument_list(")")?
                };
                self.expect_op(")")?;
                let function_name = match &expression.info {
                    ExprInfo::Name(name) => Some(name.as_str()),
                    ExprInfo::Attr { attr, .. } => Some(attr.as_str()),
                    ExprInfo::Other => None,
                };
                let kind = match function_name {
                    Some("eval") => CallKind::Eval,
                    Some("exec") => CallKind::Exec,
                    _ => match &expression.info {
                        ExprInfo::Attr { attr, base_name }
                            if attr == "loads" && base_name.as_deref() == Some("pickle") =>
                        {
                            CallKind::PickleLoads
                        }
                        _ => CallKind::Other,
                    },
                };
                let shell_true = keywords
                    .iter()
                    .filter(|keyword| keyword.arg.as_deref() == Some("shell") && keyword.const_true)
                    .count();
                let line = expression.line;
                let mut children = vec![expression.node];
                children.extend(positional);
                for keyword in keywords {
                    children.push(PyNode::wrapper(vec![keyword.node]));
                }
                let call = CallInfo {
                    kind,
                    lineno: line,
                    shell_true,
                };
                expression = ExprRes {
                    node: PyNode {
                        children,
                        call: Some(call),
                    },
                    line,
                    info: ExprInfo::Other,
                    const_true: false,
                };
            } else if self.eat_op("[") {
                let slice = self.parse_subscript()?;
                self.expect_op("]")?;
                let line = expression.line;
                expression = ExprRes::simple(PyNode::wrapper(vec![expression.node, slice]), line);
            } else if self.eat_op(".") {
                let attr = self.advance_name()?;
                let line = expression.line;
                let base_name = match &expression.info {
                    ExprInfo::Name(name) => Some(name.clone()),
                    _ => None,
                };
                let info = ExprInfo::Attr {
                    attr: attr.clone(),
                    base_name,
                };
                expression = ExprRes {
                    node: PyNode::wrapper(vec![expression.node]),
                    line,
                    info,
                    const_true: false,
                };
            } else {
                break;
            }
        }
        Ok(expression)
    }

    fn parse_subscript(&mut self) -> Result<PyNode, ()> {
        let first = self.parse_slice_item()?;
        if !self.is_op(",") {
            return Ok(first);
        }
        let mut elements = vec![first];
        while self.eat_op(",") {
            if self.is_op("]") {
                break;
            }
            elements.push(self.parse_slice_item()?);
        }
        Ok(PyNode::wrapper(elements))
    }

    fn parse_slice_item(&mut self) -> Result<PyNode, ()> {
        let lower = if self.is_op(":") {
            None
        } else {
            Some(self.parse_test()?.node)
        };
        if self.eat_op(":") {
            let upper = if self.is_op(":") || self.is_op(",") || self.is_op("]") || self.is_end() {
                None
            } else {
                Some(self.parse_test()?.node)
            };
            let step = if self.eat_op(":") {
                if self.is_op(",") || self.is_op("]") || self.is_end() {
                    None
                } else {
                    Some(self.parse_test()?.node)
                }
            } else {
                None
            };
            let mut children = Vec::new();
            if let Some(node) = lower {
                children.push(node);
            }
            if let Some(node) = upper {
                children.push(node);
            }
            if let Some(node) = step {
                children.push(node);
            }
            return Ok(PyNode::wrapper(children));
        }
        lower.ok_or(())
    }

    fn parse_atom(&mut self) -> Result<ExprRes, ()> {
        let line = self.peek_line();
        match self.peek_kind().cloned() {
            Some(PyTok::Name(name)) => {
                if name == "True" {
                    self.pos += 1;
                    return Ok(ExprRes {
                        node: PyNode::leaf(),
                        line,
                        info: ExprInfo::Other,
                        const_true: true,
                    });
                }
                if name == "False" || name == "None" {
                    self.pos += 1;
                    return Ok(ExprRes::simple(PyNode::leaf(), line));
                }
                if is_py_keyword(&name) {
                    if name == "lambda" {
                        return self.parse_lambda();
                    }
                    if name == "yield" {
                        return self.parse_yield();
                    }
                    if name == "await" {
                        return self.parse_await_primary();
                    }
                    if name == "not" {
                        return self.parse_not();
                    }
                    return Err(());
                }
                self.pos += 1;
                Ok(ExprRes {
                    node: PyNode::leaf(),
                    line,
                    info: ExprInfo::Name(name),
                    const_true: false,
                })
            }
            Some(PyTok::Number) => {
                self.pos += 1;
                Ok(ExprRes::simple(PyNode::leaf(), line))
            }
            Some(PyTok::Str | PyTok::FStr(_)) => {
                let mut formatted_nodes: Option<Vec<PyNode>> = None;
                loop {
                    match self.peek_kind().cloned() {
                        Some(PyTok::Str) => {
                            self.pos += 1;
                        }
                        Some(PyTok::FStr(content)) => {
                            let token_line = self.peek_line();
                            self.pos += 1;
                            let fields = parse_fstring_fields(&content, token_line).ok_or(())?;
                            formatted_nodes.get_or_insert_with(Vec::new).extend(fields);
                        }
                        _ => break,
                    }
                }
                match formatted_nodes {
                    Some(children) => Ok(ExprRes::simple(PyNode::wrapper(children), line)),
                    None => Ok(ExprRes::simple(PyNode::leaf(), line)),
                }
            }
            Some(PyTok::Op(op)) if op == "(" => {
                self.pos += 1;
                if self.eat_op(")") {
                    return Ok(ExprRes::simple(PyNode::leaf(), line));
                }
                let first = self.parse_starred_or_named()?;
                if self.is_name("for") || self.is_name("async") {
                    let comprehensions = self.parse_comprehensions()?;
                    self.expect_op(")")?;
                    let mut children = vec![first.node];
                    children.extend(comprehensions);
                    return Ok(ExprRes::simple(PyNode::wrapper(children), line));
                }
                if self.is_op(",") {
                    let mut elements = vec![first.node];
                    while self.eat_op(",") {
                        if self.is_op(")") {
                            break;
                        }
                        let element = self.parse_starred_or_named()?;
                        elements.push(element.node);
                    }
                    self.expect_op(")")?;
                    return Ok(ExprRes::simple(PyNode::wrapper(elements), line));
                }
                self.expect_op(")")?;
                Ok(first)
            }
            Some(PyTok::Op(op)) if op == "[" => {
                self.pos += 1;
                if self.eat_op("]") {
                    return Ok(ExprRes::simple(PyNode::leaf(), line));
                }
                let first = self.parse_starred_or_named()?;
                if self.is_name("for") || self.is_name("async") {
                    let comprehensions = self.parse_comprehensions()?;
                    self.expect_op("]")?;
                    let mut children = vec![first.node];
                    children.extend(comprehensions);
                    return Ok(ExprRes::simple(PyNode::wrapper(children), line));
                }
                let mut elements = vec![first.node];
                while self.eat_op(",") {
                    if self.is_op("]") {
                        break;
                    }
                    let element = self.parse_starred_or_named()?;
                    elements.push(element.node);
                }
                self.expect_op("]")?;
                Ok(ExprRes::simple(PyNode::wrapper(elements), line))
            }
            Some(PyTok::Op(op)) if op == "{" => {
                self.pos += 1;
                if self.eat_op("}") {
                    return Ok(ExprRes::simple(PyNode::leaf(), line));
                }
                self.parse_brace_display(line)
            }
            Some(PyTok::Op(op)) if op == "..." => {
                self.pos += 1;
                Ok(ExprRes::simple(PyNode::leaf(), line))
            }
            _ => Err(()),
        }
    }

    fn parse_brace_display(&mut self, line: usize) -> Result<ExprRes, ()> {
        let mut keys: Vec<Option<PyNode>> = Vec::new();
        let mut values: Vec<PyNode> = Vec::new();
        let mut set_elements: Vec<PyNode> = Vec::new();
        let mut dict_mode = false;
        let mut set_mode = false;

        let mut first = true;
        loop {
            if self.is_op("}") {
                break;
            }
            if first {
                first = false;
                if self.eat_op("**") {
                    dict_mode = true;
                    let value = self.parse_test()?;
                    keys.push(None);
                    values.push(value.node);
                } else if self.is_op("*") {
                    set_mode = true;
                    let element = self.parse_starred_or_named()?;
                    set_elements.push(element.node);
                } else {
                    let key = self.parse_starred_or_named()?;
                    if self.eat_op(":") {
                        dict_mode = true;
                        let value = self.parse_test()?;
                        if self.is_name("for") || self.is_name("async") {
                            let comprehensions = self.parse_comprehensions()?;
                            self.expect_op("}")?;
                            let mut children = vec![key.node, value.node];
                            children.extend(comprehensions);
                            return Ok(ExprRes::simple(PyNode::wrapper(children), line));
                        }
                        keys.push(Some(key.node));
                        values.push(value.node);
                    } else if self.is_name("for") || self.is_name("async") {
                        let comprehensions = self.parse_comprehensions()?;
                        self.expect_op("}")?;
                        let mut children = vec![key.node];
                        children.extend(comprehensions);
                        return Ok(ExprRes::simple(PyNode::wrapper(children), line));
                    } else {
                        set_mode = true;
                        set_elements.push(key.node);
                    }
                }
            } else if dict_mode {
                if self.eat_op("**") {
                    let value = self.parse_test()?;
                    keys.push(None);
                    values.push(value.node);
                } else {
                    let key = self.parse_test()?;
                    self.expect_op(":")?;
                    let value = self.parse_test()?;
                    keys.push(Some(key.node));
                    values.push(value.node);
                }
            } else if set_mode {
                let element = self.parse_starred_or_named()?;
                set_elements.push(element.node);
            } else {
                return Err(());
            }
            if !self.eat_op(",") {
                break;
            }
        }
        self.expect_op("}")?;
        if dict_mode {
            let mut children: Vec<PyNode> = keys.into_iter().flatten().collect();
            children.extend(values);
            Ok(ExprRes::simple(PyNode::wrapper(children), line))
        } else {
            Ok(ExprRes::simple(PyNode::wrapper(set_elements), line))
        }
    }
}

struct KeywordArg {
    arg: Option<String>,
    node: PyNode,
    const_true: bool,
}

/// The findings of `_check_python_ast`: breadth-first over the call nodes,
/// then the `0.0.0.0` bindings of every source line.
fn check_python_ast(path: &Path, rel: &str) -> Vec<Finding> {
    let Some(src) = read_text_strict(path) else {
        return Vec::new();
    };
    let Some(tree) = parse_python_tree(&src) else {
        return Vec::new();
    };
    let lines = split_lines(&src);
    let mut findings = Vec::new();
    let mut queue: Vec<&PyNode> = vec![&tree];
    let mut head = 0usize;
    while head < queue.len() {
        let node = queue[head];
        head += 1;
        if let Some(info) = &node.call {
            let line_text = if info.lineno >= 1 && info.lineno <= lines.len() {
                lines[info.lineno - 1].as_str()
            } else {
                ""
            };
            if !line_text.contains("# nosec") {
                match info.kind {
                    CallKind::Eval | CallKind::Exec => {
                        let name = if info.kind == CallKind::Eval {
                            "eval"
                        } else {
                            "exec"
                        };
                        findings.push(Finding::new(
                            &format!("static.python.{name}"),
                            Severity::High,
                            rel,
                            format!("Avoid `{name}(...)` on code paths."),
                            Some(info.lineno),
                            "Use safe explicit parsing or dispatch tables instead.",
                        ));
                    }
                    CallKind::PickleLoads => {
                        findings.push(Finding::new(
                            "static.python.pickle_loads",
                            Severity::High,
                            rel,
                            "`pickle.loads` can execute arbitrary code on untrusted input."
                                .to_string(),
                            Some(info.lineno),
                            "Use `json.loads` instead.",
                        ));
                    }
                    CallKind::Other => {}
                }
                for _ in 0..info.shell_true {
                    findings.push(Finding::new(
                        "static.python.shell_true",
                        Severity::High,
                        rel,
                        "`subprocess(..., shell=True)` widens command-injection surface."
                            .to_string(),
                        Some(info.lineno),
                        "Pass an argument list without `shell=True`.",
                    ));
                }
            }
        }
        queue.extend(node.children.iter());
    }
    for (index, line) in lines.iter().enumerate() {
        if has_zero_bind(line) {
            findings.push(Finding::new(
                "static.python.zero_bind",
                Severity::High,
                rel,
                "Binding local dev server to `0.0.0.0` exposes it on all interfaces.".to_string(),
                Some(index + 1),
                "Bind strictly to `127.0.0.1`.",
            ));
        }
    }
    findings
}
