//! The contract of `gkt deps`, the port of `tools/deps_check.py`.
//!
//! Every fixture under `tests/fixtures/deps` was captured from the Python
//! reference on the synthetic tree below. The tests never touch the network.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use gkt_cli::deps::{self, Date, Dep, Lookup};
use gkt_cli::gate::Profile;
use gkt_core::json::{self, Value};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn fixture(name: &str) -> String {
    fs::read_to_string(fixtures_dir().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    fs::read(fixtures_dir().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("deps")
}

fn platform_text(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gkt-deps-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary root");
        TempRoot { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent directory");
        }
        fs::write(path, content).expect("write fixture file");
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

const POLICY: &str = r#"{
  "custom_key": "extra",
  "ignore_packages": ["Left-Pad"],
  "disallowed_licenses": [
    "GPL-3.0-only",
    "AGPL-3.0-only",
    "SSPL-1.0",
    "GPL-3.0-only | OR"
  ],
  "cooldown_days": 5,
  "auto_pr": false,
  "another": [1, 2]
}
"#;

const PYPROJECT: &str = r#"# Demo project
[project]
name = "demo"
version = "1.0.0"
dependencies = [
  "requests>=2.28,<3",   # http client
  "Flask[async]==3.0.0",
  "PyYAML==6.0.1",
  "left-pad==1.3.0",
  "rich",
  "badname==1.0.0",
  "requests>=2.28,<3",
]

[project.optional-dependencies]
dev = ["pytest==8.0.0", "mypy"]
"ui test" = ["playwright>=1.40"]
docs = [
  'sphinx>=7',
]

[tool.ruff]
line-length = 100
"#;

const PLATFORMIO: &str = r#"[env:esp32]
platform = espressif32
board = m5stack-core-esp32
build_flags = -DDEBUG

lib_deps =
    knolleary/PubSubClient@2.8 # mqtt

    m5stack/M5Unified @ 0.1.6
    bblanchon/ArduinoJson@7.0.4 ; json
    m5stack/M5Unified @ 0.1.6
"#;

const CI_YML: &str = r#"name: CI
on: [push]

jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: actions/setup-python@v7
      - uses: actions/setup-node@v4
      - uses: org/repo/path@v1.2.3
      - run: pip install platformio==6.1.15
      - run: pip install platformio==6.2.0
      - uses: actions/checkout@v7
"#;

const RELEASE_YAML: &str = r#"name: Release
on:
  push:
    tags: ["v*"]
jobs:
  release:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - run: pip install platformio==6.2.0
"#;

const ROOT_PACKAGE: &str = "{\"name\": \"root-demo\", \"dependencies\": {\"zod\": \"3.22.0\"}}\n";
const API_PACKAGE: &str = "{\"dependencies\": {\"express\": \"4.18.2\"}}\n";
const WEB_PACKAGE: &str = "{\"dependencies\": {\"react\": \"^18.2.0\", \"left-pad\": \"1.3.0\"}, \"devDependencies\": {\"vite\": \"~5.0.0\"}}\n";
const BROKEN_PACKAGE: &str = "{not json\n";
const NOTES_TXT: &str = "uses: fake/ignored@v1\nrun: pip install platformio==9.9.9\n";

fn write_tree(root: &Path) {
    let files: [(&str, &str); 18] = [
        ("tools/deps-policy.json", POLICY),
        ("pyproject.toml", PYPROJECT),
        ("platformio.ini", PLATFORMIO),
        ("package.json", ROOT_PACKAGE),
        ("services/api/package.json", API_PACKAGE),
        ("web/package.json", WEB_PACKAGE),
        (
            "web/node_modules/ignored/package.json",
            "{\"dependencies\": {\"ignored-pkg\": \"1.0.0\"}}\n",
        ),
        (
            ".git/pkg/package.json",
            "{\"dependencies\": {\"git-pkg\": \"1.0.0\"}}\n",
        ),
        (
            ".pio/libdeps/package.json",
            "{\"dependencies\": {\"pio-pkg\": \"1.0.0\"}}\n",
        ),
        (
            ".tmp/package.json",
            "{\"dependencies\": {\"tmp-pkg\": \"1.0.0\"}}\n",
        ),
        (
            ".venv/package.json",
            "{\"dependencies\": {\"venv-pkg\": \"1.0.0\"}}\n",
        ),
        (
            "venv/package.json",
            "{\"dependencies\": {\"venv2-pkg\": \"1.0.0\"}}\n",
        ),
        ("broken/package.json", BROKEN_PACKAGE),
        (".github/workflows/ci.yml", CI_YML),
        (".github/workflows/release.yaml", RELEASE_YAML),
        (".github/workflows/notes.txt", NOTES_TXT),
        ("unrelated/readme.txt", "hello\n"),
        ("unrelated/empty.txt", ""),
    ];
    for (relative, content) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create fixture directory");
        }
        fs::write(path, content).expect("write fixture file");
    }
}

fn lookup(dep: &Dep, _today: Date) -> Lookup {
    let entry: Option<(&str, i64, &str)> = match (dep.ecosystem.as_str(), dep.name.as_str()) {
        ("pypi", "requests") => Some(("2.32.3", 30, "Apache-2.0")),
        ("pypi", "Flask") => Some(("3.0.1", 40, "BSD-3-Clause")),
        ("pypi", "PyYAML") => Some(("6.0.2", 3, "MIT")),
        ("pypi", "left-pad") => Some(("1.3.1", 100, "GPL-3.0-only")),
        ("pypi", "rich") => Some(("13.7.1", 100, "MIT")),
        ("pypi", "badname") => Some(("1.0.0", 50, "")),
        ("pypi", "pytest") => Some(("8.3.0", 60, "MIT")),
        ("pypi", "mypy") => Some(("1.9.0-beta1", 20, "MIT")),
        ("pypi", "playwright") => Some(("1.41.0", 10, "Apache-2.0")),
        ("pypi", "sphinx") => Some(("7.2.6", 20, "BSD — Übung")),
        ("pypi", "platformio") => Some(("6.2.0", 20, "Apache-2.0")),
        ("platformio", "knolleary/PubSubClient") => Some(("2.8.0", 50, "GPL-3.0-only | OR")),
        ("platformio", "m5stack/M5Unified") => Some(("0.2.0", 12, "MIT")),
        ("platformio", "bblanchon/ArduinoJson") => Some(("7.1.0", 2, "MIT")),
        ("npm", "zod") => Some(("3.22.4", 30, "MIT")),
        ("npm", "express") => Some(("4.19.2", 25, "MIT")),
        ("npm", "react") => Some(("18.3.1", 60, "MIT")),
        ("npm", "left-pad") => Some(("1.3.1", 500, "MIT")),
        ("npm", "vite") => Some(("5.4.0", 10, "MIT")),
        _ => None,
    };
    match entry {
        Some((latest, age_days, license)) => Lookup {
            latest: Some(latest.to_string()),
            age_days: Some(age_days),
            license: license.to_string(),
        },
        None => Lookup::unknown(),
    }
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn env_true(_: &str) -> Option<String> {
    Some("true".to_string())
}

fn run_gkt(args: &[OsString], env: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gkt"))
        .args(args)
        .env_remove("INPUT_OPEN_PR")
        .env_remove("VARS_DEPS_AUTO_PR")
        .envs(env.iter().copied())
        .output()
        .expect("run gkt")
}

fn deps_args(root: &Path, flags: &[&str]) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        OsString::from("deps"),
        OsString::from("--root"),
        root.as_os_str().to_os_string(),
    ];
    args.extend(flags.iter().map(OsString::from));
    args
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn offline_cli_matches_python_reference() {
    let temp = TempRoot::new("offline");
    write_tree(temp.path());

    let json_path = temp.path().join("reports/offline.json");
    let json_arg = json_path.to_string_lossy().into_owned();
    let output = run_gkt(
        &deps_args(
            temp.path(),
            &["--offline", "--markdown", "--json-out", &json_arg],
        ),
        &[],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("offline-report.md"))
    );
    assert_eq!(stderr_of(&output), "");
    assert_eq!(
        fs::read(&json_path).expect("read json report"),
        fixture_bytes("offline-report.json")
    );

    let output = run_gkt(&deps_args(temp.path(), &["--offline"]), &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("offline-summary.txt"))
    );
    assert_eq!(stderr_of(&output), "");

    let output = run_gkt(&deps_args(temp.path(), &["--check-policy"]), &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("offline-policy.txt"))
    );
    assert_eq!(stderr_of(&output), "");

    let applied_path = temp.path().join("reports/applied.json");
    let applied_arg = applied_path.to_string_lossy().into_owned();
    let output = run_gkt(
        &deps_args(
            temp.path(),
            &[
                "--offline",
                "--apply-safe-updates",
                "--json-out",
                &applied_arg,
            ],
        ),
        &[],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("offline-summary.txt"))
    );
    assert_eq!(
        fs::read(&applied_path).expect("read applied json report"),
        fixture_bytes("offline-applied-report.json")
    );
}

#[test]
fn should_open_pr_modes_and_argument_errors() {
    let temp = TempRoot::new("open-pr");
    write_tree(temp.path());

    let output = run_gkt(&deps_args(temp.path(), &["--should-open-pr"]), &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("should-open-pr-off.txt"))
    );

    let output = run_gkt(
        &deps_args(temp.path(), &["--should-open-pr"]),
        &[("INPUT_OPEN_PR", "TRUE")],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("should-open-pr-input.txt"))
    );

    let output = run_gkt(
        &deps_args(temp.path(), &["--should-open-pr"]),
        &[("VARS_DEPS_AUTO_PR", "true")],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("should-open-pr-var.txt"))
    );

    // A policy with `auto_pr: true` opts in; explicit env overrides win.
    let temp_true = TempRoot::new("open-pr-policy");
    temp_true.write("tools/deps-policy.json", "{\"auto_pr\": true}\n");
    let output = run_gkt(&deps_args(temp_true.path(), &["--should-open-pr"]), &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout_of(&output), platform_text("true\n"));
    let output = run_gkt(
        &deps_args(temp_true.path(), &["--should-open-pr"]),
        &[("INPUT_OPEN_PR", "false"), ("VARS_DEPS_AUTO_PR", "false")],
    );
    assert_eq!(stdout_of(&output), platform_text("true\n"));

    // `--should-open-pr` wins over `--check-policy` and the report.
    let output = run_gkt(
        &deps_args(
            temp.path(),
            &["--should-open-pr", "--check-policy", "--offline"],
        ),
        &[],
    );
    assert_eq!(stdout_of(&output), platform_text("false\n"));

    // `--check-policy` only short-circuits without --markdown/--json-out.
    let output = run_gkt(
        &deps_args(temp.path(), &["--check-policy", "--offline", "--markdown"]),
        &[],
    );
    assert_eq!(
        stdout_of(&output),
        platform_text(&fixture("offline-report.md"))
    );

    let output = run_gkt(&args_for(&["deps", "--help"]), &[]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout_of(&output).contains("gkt deps"));

    for bad in [
        vec!["deps", "--profile", "nope"],
        vec!["deps", "--markdown=1"],
        vec!["deps", "--root"],
        vec!["deps", "--bogus"],
    ] {
        let output = run_gkt(&args_for(&bad), &[]);
        assert_eq!(output.status.code(), Some(2), "{bad:?}");
        assert!(!stderr_of(&output).is_empty());
    }
}

fn args_for(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

#[test]
fn policy_defaults_merge_and_validation() {
    let temp = TempRoot::new("policy-default");
    let policy = deps::load_policy(temp.path()).expect("default policy");
    assert!(!policy.auto_pr());
    assert_eq!(policy.cooldown_days(), 5);
    let rendered = json::to_string_pretty(&policy.to_value(), 2);
    let keys: Vec<&str> = [
        "schema_version",
        "auto_pr",
        "cooldown_days",
        "schedule",
        "disallowed_licenses",
        "ignore_packages",
    ]
    .into_iter()
    .collect();
    let mut previous = 0usize;
    for key in keys {
        let position = rendered
            .find(&format!("\"{key}\":"))
            .unwrap_or_else(|| panic!("missing key {key}"));
        assert!(position >= previous, "key order for {key}");
        previous = position;
    }
    assert!(rendered.contains("\"schema_version\": 1"));
    assert!(rendered.contains("\"cooldown_days\": 5"));
    assert!(rendered.contains("\"auto_pr\": false"));

    let temp = TempRoot::new("policy-merge");
    temp.write("tools/deps-policy.json", POLICY);
    let policy = deps::load_policy(temp.path()).expect("merged policy");
    let value = policy.to_value();
    let keys: Vec<String> = value
        .as_object()
        .expect("policy object")
        .iter()
        .map(|(key, _)| key.clone())
        .collect();
    assert_eq!(
        keys,
        [
            "schema_version",
            "auto_pr",
            "cooldown_days",
            "schedule",
            "disallowed_licenses",
            "ignore_packages",
            "custom_key",
            "another"
        ]
    );
    assert_eq!(
        value.get("custom_key").and_then(Value::as_str),
        Some("extra")
    );

    for (content, expected) in [
        ("[]", "tools/deps-policy.json must be a JSON object."),
        (
            "{\"auto_pr\": \"yes\"}",
            "tools/deps-policy.json `auto_pr` must be boolean.",
        ),
        (
            "{\"cooldown_days\": -1}",
            "tools/deps-policy.json `cooldown_days` must be >= 0.",
        ),
        ("{broken", "tools/deps-policy.json"),
    ] {
        let temp = TempRoot::new("policy-error");
        temp.write("tools/deps-policy.json", content);
        let error = deps::load_policy(temp.path()).expect_err("invalid policy");
        assert!(
            error.contains(expected),
            "{error} does not contain {expected}"
        );
    }
}

#[test]
fn parse_dependencies_matches_reference_report() {
    let temp = TempRoot::new("parse");
    write_tree(temp.path());

    let parsed = deps::parse_dependencies(temp.path(), Profile::Webapp).expect("parse");
    let expected_doc = json::parse(&fixture("offline-report.json")).expect("fixture json");
    let expected: Vec<(String, String, String, String)> = expected_doc
        .get("dependencies")
        .and_then(Value::as_array)
        .expect("dependencies")
        .iter()
        .map(|row| {
            (
                row.get("ecosystem")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                row.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                row.get("spec")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                row.get("source")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            )
        })
        .collect();
    let got: Vec<(String, String, String, String)> = parsed
        .iter()
        .map(|dep| {
            (
                dep.ecosystem.clone(),
                dep.name.clone(),
                dep.spec.clone(),
                dep.source.clone(),
            )
        })
        .collect();
    assert_eq!(got, expected);

    let names: Vec<&str> = parsed.iter().map(|dep| dep.name.as_str()).collect();
    for skipped in [
        "ignored-pkg",
        "git-pkg",
        "pio-pkg",
        "tmp-pkg",
        "venv-pkg",
        "venv2-pkg",
        "fake/ignored",
    ] {
        assert!(!names.contains(&skipped), "{skipped} must be skipped");
    }
    assert_eq!(names.iter().filter(|name| **name == "requests").count(), 1);
    assert_eq!(
        names
            .iter()
            .filter(|name| **name == "m5stack/M5Unified")
            .count(),
        1
    );
    let pio = parsed
        .iter()
        .find(|dep| dep.name == "m5stack/M5Unified")
        .expect("platformio dependency");
    assert_eq!(pio.spec, "0.1.6");
    assert_eq!(
        deps::parse_dependencies(temp.path(), Profile::Stopwatch).expect("stopwatch"),
        parsed
    );
}

#[test]
fn evaluation_matches_reference_and_gates_updates() {
    let temp = TempRoot::new("eval");
    write_tree(temp.path());
    let today = Date::new(2026, 1, 15);
    let report = deps::evaluate_dependencies_with(
        temp.path(),
        Profile::Webapp,
        false,
        today,
        &lookup,
        &no_env,
    )
    .expect("evaluate");

    assert_eq!(deps::report_json(&report), fixture("evaluated-report.json"));
    assert_eq!(
        format!("{}\n", deps::format_markdown(&report)),
        fixture("evaluated-report.md")
    );
    assert_eq!(
        format!("{}\n", deps::summary_line(&report)),
        fixture("evaluated-summary.txt")
    );
    assert_eq!(deps::exit_code(&report), 1);

    let markdown = deps::format_markdown(&report);
    assert!(markdown.contains("**BLOCKED (GPL-3.0-only / OR)**"));
    assert!(markdown.contains("BSD — Übung"));

    let safe: Vec<&str> = report
        .safe_candidates
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(safe, ["Flask", "pytest", "m5stack/M5Unified", "platformio"]);
    let violations: Vec<&str> = report
        .license_violations
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(violations, ["left-pad", "knolleary/PubSubClient"]);

    let row = |name: &str| {
        report
            .dependencies
            .iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("missing row {name}"))
    };
    assert_eq!(row("Flask").bump, "patch");
    assert!(row("Flask").safe_update);
    assert_eq!(row("mypy").bump, "prerelease");
    assert_eq!(row("rich").bump, "unknown");
    assert_eq!(row("badname").bump, "up-to-date");
    assert!(!row("PyYAML").cooldown_ok);
    assert!(!row("PyYAML").safe_update);
    assert!(!row("bblanchon/ArduinoJson").cooldown_ok);
    assert!(!row("knolleary/PubSubClient").license_ok);
    assert!(!row("knolleary/PubSubClient").ignored);
    assert!(row("left-pad").ignored);
    assert_eq!(row("requests").bump, "minor");
    assert!(!row("requests").safe_update);

    let offline = deps::evaluate_dependencies_with(
        temp.path(),
        Profile::Webapp,
        true,
        today,
        &lookup,
        &no_env,
    )
    .expect("offline evaluate");
    assert!(
        offline
            .dependencies
            .iter()
            .all(|row| row.bump == "offline" && !row.cooldown_ok && !row.safe_update)
    );
    assert_eq!(deps::exit_code(&offline), 0);

    let with_env = deps::evaluate_dependencies_with(
        temp.path(),
        Profile::Webapp,
        true,
        today,
        &lookup,
        &env_true,
    )
    .expect("env evaluate");
    assert!(with_env.auto_pr_enabled);
}

#[test]
fn apply_safe_updates_matches_reference_and_is_idempotent() {
    let temp = TempRoot::new("apply");
    write_tree(temp.path());
    let report = deps::evaluate_dependencies_with(
        temp.path(),
        Profile::Webapp,
        false,
        Date::new(2026, 1, 15),
        &lookup,
        &no_env,
    )
    .expect("evaluate");

    let changed = deps::apply_safe_updates(temp.path(), &report).expect("apply");
    let expected_doc = json::parse(&fixture("applied-changes.json")).expect("fixture json");
    let expected: Vec<String> = expected_doc
        .get("changed")
        .and_then(Value::as_array)
        .expect("changed")
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(changed, expected);
    for (relative, fixture_name) in [
        ("platformio.ini", "applied-platformio.ini"),
        ("pyproject.toml", "applied-pyproject.toml"),
        (".github/workflows/ci.yml", "applied-ci.yml"),
    ] {
        let bytes = fs::read(temp.path().join(relative)).expect("read rewritten file");
        assert_eq!(
            String::from_utf8(bytes.clone()).expect("utf8"),
            fixture(fixture_name)
        );
        assert!(!bytes.contains(&b'\r'), "{relative} must be LF");
    }
    assert_eq!(
        fs::read_to_string(temp.path().join(".github/workflows/release.yaml")).expect("release"),
        RELEASE_YAML
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("web/package.json")).expect("package"),
        WEB_PACKAGE
    );

    let again = deps::apply_safe_updates(temp.path(), &report).expect("apply again");
    assert!(again.is_empty());

    let temp = TempRoot::new("apply-noop");
    write_tree(temp.path());
    let offline = deps::evaluate_dependencies_with(
        temp.path(),
        Profile::Webapp,
        true,
        Date::new(2026, 1, 15),
        &lookup,
        &no_env,
    )
    .expect("offline evaluate");
    assert!(
        deps::apply_safe_updates(temp.path(), &offline)
            .expect("noop apply")
            .is_empty()
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("pyproject.toml")).expect("pyproject"),
        PYPROJECT
    );
}

#[test]
fn registry_payload_parsing_matches_reference() {
    let today = Date::new(2026, 1, 15);
    let expected = json::parse(&fixture("registry-lookups.json")).expect("fixture json");

    let pypi = deps::parse_pypi_payload(&fixture("registry-pypi.json"), today);
    let pypi_license = deps::parse_pypi_payload(&fixture("registry-pypi-license-only.json"), today);
    let npm = deps::parse_npm_payload(&fixture("registry-npm.json"), today);
    let platformio = deps::parse_platformio_payload(&fixture("registry-platformio.json"), today);

    for (key, got) in [
        ("pypi", &pypi),
        ("pypi_license_only", &pypi_license),
        ("npm", &npm),
        ("platformio", &platformio),
    ] {
        let want = expected.get(key).unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(
            got.latest,
            want.get("latest")
                .and_then(Value::as_str)
                .map(str::to_string),
            "{key} latest"
        );
        assert_eq!(
            got.age_days,
            want.get("age_days").and_then(|value| value.as_i64_compat()),
            "{key} age_days"
        );
        assert_eq!(
            want.get("license").and_then(Value::as_str),
            Some(got.license.as_str()),
            "{key} license"
        );
    }
    assert_eq!(pypi.latest.as_deref(), Some("2.32.3"));
    assert_eq!(pypi.age_days, Some(391));
    assert_eq!(
        pypi.license,
        "Apache-2.0 AND MIT — a very long first line that must be cut"
    );
    assert_eq!(pypi_license.latest.as_deref(), Some("1.0.0"));
    assert_eq!(pypi_license.age_days, None);
    assert_eq!(pypi_license.license, "GPL-3.0-only");

    assert_eq!(
        deps::parse_pypi_payload("not json", today),
        Lookup::unknown()
    );
    assert_eq!(
        deps::parse_pypi_payload("{\"info\": []}", today),
        Lookup::unknown()
    );
    assert_eq!(deps::parse_npm_payload("{}", today), Lookup::unknown());
    assert_eq!(
        deps::parse_platformio_payload("{\"version\": {}}", today),
        Lookup::unknown()
    );

    let encodings = json::parse(&fixture("encoding.json")).expect("encoding json");
    for entry in encodings.as_array().expect("encoding entries") {
        let input = entry.get("input").and_then(Value::as_str).expect("input");
        let default = entry
            .get("default")
            .and_then(Value::as_str)
            .expect("default");
        let npm = entry.get("npm").and_then(Value::as_str).expect("npm");
        assert_eq!(deps::percent_encode(input, true), default, "{input}");
        assert_eq!(deps::percent_encode(input, false), npm, "{input}");
    }
}

/// Helper: fetches an integer from a JSON number/value for fixture checks.
trait AsI64Compat {
    fn as_i64_compat(&self) -> Option<i64>;
}

impl AsI64Compat for Value {
    fn as_i64_compat(&self) -> Option<i64> {
        match self {
            Value::Number(number) => Some(*number as i64),
            _ => None,
        }
    }
}
