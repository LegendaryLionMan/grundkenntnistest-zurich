//! Contract tests of `gkt release`, the port of `tools/auto_release.py`.
//!
//! The tests work on temporary trees only. `prepare` and `guard` run in a
//! temporary git repository with a stub `gh` on `PATH`; nothing touches the
//! network or the real repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use gkt_cli::release::{self, Changelog, Pr};
use gkt_core::json::{self, Value};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gkt-release-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary root");
        TempRoot { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, relative: &str, content: &str) {
        write_file(&self.path, relative, content);
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_file(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, content).expect("write file");
}

fn read_file(root: &Path, relative: &str) -> String {
    fs::read_to_string(root.join(relative)).expect("read file")
}

fn json_string(text: &str) -> String {
    json::to_string(&Value::String(text.to_string()))
}

fn config_json(extra: &str) -> String {
    format!(
        r###"{{
  "branch": "main",
  "tag_prefix": "v",
  "version_file": {{"path": "project-status.json", "pattern": "\"version\": \"{{version}}\""}},
  "files": [
    {{"path": "project-status.json", "regex": "\"updated\": \"\\d{{4}}-\\d{{2}}-\\d{{2}}\"", "replace": "\"updated\": \"{{date}}\""}},
    {{"path": "play/index.html", "regex": "Version \\d+\\.\\d+\\.\\d+ vom \\d{{2}}\\.\\d{{2}}\\.\\d{{4}}", "replace": "Version {{version}} vom {{date_de}}"}},
    {{"path": "play/index.html", "pattern": "releases/tag/v{{version}}\""}}
  ],
  "changelog": {{
    "path": "CHANGELOG.md",
    "unreleased": "## [Unreleased]",
    "heading": "## [v{{version}}] - {{date}}"
  }},
  "after_bump": [],
  "publish": [
    {{"workflow": "release.yml", "ref": "tag"}},
    {{"workflow": "pages.yml", "ref": "branch"}}
  ],
  "check_workflows": ["ci.yml"]{extra}
}}
"###
    )
}

fn base_project(root: &Path) {
    write_file(root, "tools/release.json", &config_json(""));
    write_file(
        root,
        "project-status.json",
        "{\"version\": \"1.2.3\", \"updated\": \"2020-01-01\"}\n",
    );
    write_file(
        root,
        "play/index.html",
        "<span>Version 1.2.3 vom 01.02.2026</span>\n\
         <a href=\"https://github.com/o/r/releases/tag/v1.2.3\">Release</a>\n",
    );
    write_file(
        root,
        "CHANGELOG.md",
        "# Changelog\n\n## [Unreleased]\n\n### Added\n- Something new.\n\n\
         ## [v1.2.3] - 2026-01-01\n\n### Changed\n- Old.\n",
    );
}

// ---------------------------------------------------------------------------
// Config, dates, rule
// ---------------------------------------------------------------------------

#[test]
fn config_merges_defaults_and_missing_version_file_is_an_error() {
    let temp = TempRoot::new("config");
    temp.write(
        "tools/release.json",
        r#"{
  "version_file": {"path": "v.txt", "pattern": "Version: {version}"},
  "branch": "trunk",
  "changelog": {"path": "NOTES.md"},
  "custom": "x"
}
"#,
    );
    let cfg = release::load_config(temp.path()).expect("config");
    assert_eq!(
        cfg.get("branch").and_then(Value::as_str),
        Some("trunk"),
        "branch overridden"
    );
    assert_eq!(cfg.get("tag_prefix").and_then(Value::as_str), Some("v"));
    assert_eq!(
        cfg.get("minor_threshold").and_then(Value::as_f64),
        Some(5.0)
    );
    assert_eq!(
        cfg.get("first_release_scan").and_then(Value::as_f64),
        Some(500.0)
    );
    assert_eq!(cfg.get("setup").and_then(Value::as_str), Some(""));
    assert_eq!(cfg.get("verify").and_then(Value::as_str), Some(""));
    assert_eq!(cfg.get("custom").and_then(Value::as_str), Some("x"));
    let changelog = cfg
        .get("changelog")
        .and_then(Value::as_object)
        .expect("changelog");
    let keys: Vec<&str> = changelog.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "path",
            "unreleased",
            "heading",
            "changes_heading",
            "pr_heading"
        ]
    );
    assert_eq!(
        cfg.get("changelog")
            .and_then(|cl| cl.get("path"))
            .and_then(Value::as_str),
        Some("NOTES.md")
    );
    assert_eq!(
        cfg.get("changelog")
            .and_then(|cl| cl.get("unreleased"))
            .and_then(Value::as_str),
        Some("## [Unreleased]")
    );
    assert_eq!(
        cfg.get("changelog")
            .and_then(|cl| cl.get("heading"))
            .and_then(Value::as_str),
        Some("## [v{version}] - {date}")
    );

    temp.write("tools/release.json", "{\"branch\": \"main\"}\n");
    let error = release::load_config(temp.path()).expect_err("missing version_file");
    assert_eq!(
        error,
        "tools/release.json needs a version_file {path, pattern}"
    );
}

#[test]
fn date_fields_match_the_python_tool() {
    let fields = release::date_fields(2026, 3, 5);
    assert_eq!(fields.date, "2026-03-05");
    assert_eq!(fields.date_de, "05.03.2026");
    assert_eq!(fields.date_pt, "5 de março de 2026");
    let fields = release::date_fields(2025, 12, 31);
    assert_eq!(fields.date, "2025-12-31");
    assert_eq!(fields.date_de, "31.12.2025");
    assert_eq!(fields.date_pt, "31 de dezembro de 2025");
}

#[test]
fn next_version_bumps_each_part() {
    assert_eq!(release::next_version("1.4.2", "patch").unwrap(), "1.4.3");
    assert_eq!(release::next_version("1.4.2", "minor").unwrap(), "1.5.0");
    assert_eq!(release::next_version("1.4.2", "major").unwrap(), "2.0.0");
    assert!(release::next_version("1.4.2", "auto").is_err());
    assert!(release::next_version("1.4", "patch").is_err());
}

#[test]
fn decide_bump_follows_the_release_rule() {
    assert_eq!(release::decide_bump(0, "auto", 5).unwrap(), None);
    assert_eq!(
        release::decide_bump(1, "auto", 5).unwrap(),
        Some("patch".to_string())
    );
    assert_eq!(
        release::decide_bump(4, "auto", 5).unwrap(),
        Some("patch".to_string())
    );
    assert_eq!(
        release::decide_bump(5, "auto", 5).unwrap(),
        Some("minor".to_string())
    );
    assert_eq!(
        release::decide_bump(9, "auto", 3).unwrap(),
        Some("minor".to_string())
    );
    assert_eq!(
        release::decide_bump(0, "patch", 5).unwrap(),
        Some("patch".to_string())
    );
    assert_eq!(
        release::decide_bump(0, "major", 5).unwrap(),
        Some("major".to_string())
    );
    assert!(release::decide_bump(1, "nope", 5).is_err());
}

#[test]
fn release_pull_requests_are_recognised_by_their_title() {
    let pr = |title: &str| Pr {
        number: 1,
        title: title.to_string(),
    };
    for title in [
        "release: v1.2.3",
        "release: 1.2.3",
        "release: v10.20.30",
        // Python's `$` also matches just before a trailing newline.
        "release: v1.2.3\n",
    ] {
        assert!(release::is_release_pr(&pr(title)), "{title}");
    }
    for title in [
        "release: v1.2",
        "release: v1.2.3 extra",
        "xrelease: v1.2.3",
        "release: vv1.2.3",
        "Add feature",
        "",
    ] {
        assert!(!release::is_release_pr(&pr(title)), "{title}");
    }
    assert_eq!(
        release::release_version_of(&[pr("Feature"), pr("release: v1.2.3"), pr("release: v2.0.0")]),
        Some("1.2.3".to_string())
    );
    assert_eq!(release::release_version_of(&[pr("Feature")]), None);
}

#[test]
fn prs_until_release_stops_at_the_release_merge_and_sorts() {
    let pr = |number: i64, title: &str| Pr {
        number,
        title: title.to_string(),
    };
    let commits = vec![
        vec![pr(9, "Newest change")],
        vec![pr(4, "Older change"), pr(9, "Newest change")],
        vec![pr(12, "release: v1.2.3")],
        vec![pr(2, "Before the release PR")],
    ];
    let found = release::prs_until_release(&commits);
    assert_eq!(
        found,
        vec![pr(4, "Older change"), pr(9, "Newest change")],
        "release merge ends the range, de-duplicated and sorted by number"
    );
    assert!(release::prs_until_release(&[]).is_empty());
}

#[test]
fn last_release_tag_ignores_newer_and_foreign_tags() {
    let tags: Vec<String> = [
        "v1.0.0",
        "v1.2.0",
        "v1.10.0",
        "v2.0.0",
        "v1.2.1-rc1",
        "x1.2.0",
        "v1.2",
        "v0.9.9",
        " v1.1.0 ",
    ]
    .iter()
    .map(|tag| tag.to_string())
    .collect();
    assert_eq!(
        release::last_release_tag(&tags, "1.2.3", "v"),
        Some("v1.2.0".to_string())
    );
    assert_eq!(
        release::last_release_tag(&tags, "1.10.0", "v"),
        Some("v1.10.0".to_string())
    );
    assert_eq!(release::last_release_tag(&tags, "0.1.0", "v"), None);
    assert_eq!(
        release::last_release_tag(&tags, "1.0.0", "v"),
        Some("v1.0.0".to_string())
    );
    assert_eq!(
        release::last_release_tag(&["v1.0.0".to_string()], "0.1.0", "v"),
        None
    );
    assert_eq!(
        release::last_release_tag(&["rel-1.2.0".to_string()], "2.0.0", "rel-"),
        Some("rel-1.2.0".to_string())
    );
    assert_eq!(release::last_release_tag(&[], "1.0.0", "v"), None);
}

// ---------------------------------------------------------------------------
// Version files and CHANGELOG
// ---------------------------------------------------------------------------

#[test]
fn read_version_handles_both_pattern_modes() {
    let temp = TempRoot::new("read");
    temp.write(
        "tools/release.json",
        r#"{"version_file": {"path": "project-status.json", "pattern": "\"version\": \"{version}\""}}"#,
    );
    temp.write("project-status.json", "{\n  \"version\": \"2.3.4\"\n}\n");
    let cfg = release::load_config(temp.path()).expect("config");
    assert_eq!(
        release::read_version(&cfg, temp.path(), None).unwrap(),
        "2.3.4"
    );
    assert_eq!(
        release::read_version(&cfg, temp.path(), Some("x \"version\": \"9.8.7\" y")).unwrap(),
        "9.8.7"
    );
    let error = release::read_version(&cfg, temp.path(), Some("no version here")).unwrap_err();
    assert_eq!(
        error,
        "No version matching '\"version\": \"{version}\"' in project-status.json"
    );

    // With a concrete version the pattern must not match inside a longer one.
    temp.write(
        "tools/release.json",
        r#"{"version_file": {"path": "v.txt", "pattern": "Version: {version}"}}"#,
    );
    temp.write("v.txt", "Version: 1.2.3 extra Version: 1.2.30\n");
    let cfg = release::load_config(temp.path()).expect("config");
    assert_eq!(
        release::read_version(&cfg, temp.path(), None).unwrap(),
        "1.2.3"
    );
    let concrete = release::pattern_regex("Version: {version}", Some("1.2.3")).unwrap();
    let regex = gkt_cli::regex::Regex::new(&concrete).expect("regex");
    assert!(regex.search("Version: 1.2.3 extra").is_some());
    assert!(regex.search("Version: 1.2.30").is_none());

    let error = release::pattern_regex("no placeholder", None).unwrap_err();
    assert_eq!(error, "Pattern without {version}: 'no placeholder'");
}

#[test]
fn apply_version_rewrites_regex_and_pattern_entries() {
    let temp = TempRoot::new("apply");
    base_project(temp.path());
    let cfg = release::load_config(temp.path()).expect("config");
    let day = release::date_fields(2026, 12, 24);
    let changed = release::apply_version(&cfg, temp.path(), "1.2.3", "1.2.4", &day).unwrap();
    assert_eq!(
        changed,
        vec![
            "project-status.json".to_string(),
            "project-status.json".to_string(),
            "play/index.html".to_string(),
            "play/index.html".to_string(),
        ]
    );
    assert_eq!(
        read_file(temp.path(), "project-status.json"),
        "{\"version\": \"1.2.4\", \"updated\": \"2026-12-24\"}\n"
    );
    assert_eq!(
        read_file(temp.path(), "play/index.html"),
        "<span>Version 1.2.4 vom 24.12.2026</span>\n\
         <a href=\"https://github.com/o/r/releases/tag/v1.2.4\">Release</a>\n"
    );
    assert!(!read_file(temp.path(), "project-status.json").contains('\r'));
}

#[test]
fn apply_version_reports_a_missing_match_and_skips_unchanged_files() {
    let temp = TempRoot::new("apply-errors");
    temp.write(
        "tools/release.json",
        r#"{
  "version_file": {"path": "status.json", "pattern": "\"version\": \"{version}\""},
  "files": [
    {"path": "note.txt", "regex": "fixed", "replace": "fixed"},
    {"path": "other.txt", "pattern": "build-{version}"}
  ]
}"#,
    );
    temp.write("status.json", "{\"version\": \"1.0.0\"}\n");
    temp.write("note.txt", "fixed text\n");
    temp.write("other.txt", "build-1.0.0\n");
    let cfg = release::load_config(temp.path()).expect("config");
    let day = release::date_fields(2026, 1, 2);
    let changed = release::apply_version(&cfg, temp.path(), "1.0.0", "1.0.1", &day).unwrap();
    assert_eq!(
        changed,
        vec!["status.json".to_string(), "other.txt".to_string()],
        "the regex entry that does not change the text is not written"
    );
    assert_eq!(read_file(temp.path(), "note.txt"), "fixed text\n");
    assert_eq!(read_file(temp.path(), "other.txt"), "build-1.0.1\n");

    temp.write("other.txt", "no build marker\n");
    temp.write("status.json", "{\"version\": \"1.0.0\"}\n");
    let error = release::apply_version(&cfg, temp.path(), "1.0.0", "1.0.1", &day).unwrap_err();
    assert_eq!(
        error,
        "tools/release.json: 'build-{version}' not found in other.txt"
    );

    temp.write("other.txt", "build-1.0.0\n");
    temp.write("status.json", "{\"version\": \"1.0.0\"}\n");
    temp.write(
        "tools/release.json",
        r#"{
  "version_file": {"path": "status.json", "pattern": "\"version\": \"{version}\""},
  "files": [{"path": "note.txt", "regex": "missing-regex", "replace": "x"}]
}"#,
    );
    let cfg = release::load_config(temp.path()).expect("config");
    let error = release::apply_version(&cfg, temp.path(), "1.0.0", "1.0.1", &day).unwrap_err();
    assert_eq!(
        error,
        "tools/release.json: 'missing-regex' not found in note.txt"
    );
}

fn changelog() -> Changelog {
    load_changelog(&TempRoot::new("changelog-defaults"))
}

fn load_changelog(temp: &TempRoot) -> Changelog {
    temp.write(
        "tools/release.json",
        "{\"version_file\": {\"path\": \"v\", \"pattern\": \"{version}\"}}",
    );
    release::load_config(temp.path())
        .expect("config")
        .changelog()
        .clone()
}

#[test]
fn roll_changelog_moves_unreleased_notes_and_lists_prs() {
    let cl = changelog();
    let day = release::date_fields(2026, 12, 24);
    let text = "# Changelog\n\n## [Unreleased]\n\n### Added\n- Something new.\n\n\
                ## [v1.2.3] - 2026-01-01\n\n### Changed\n- Old.\n";
    let prs = vec![
        Pr {
            number: 7,
            title: "Add feature".to_string(),
        },
        Pr {
            number: 9,
            title: "Fix bug".to_string(),
        },
    ];
    let rolled = release::roll_changelog(text, &cl, "1.2.4", &day, &prs).unwrap();
    assert_eq!(
        rolled,
        "# Changelog\n\n## [Unreleased]\n\n## [v1.2.4] - 2026-12-24\n\n\
         ### Added\n- Something new.\n\n### Pull requests\n- Add feature (#7)\n- Fix bug (#9)\n\n\
         ## [v1.2.3] - 2026-01-01\n\n### Changed\n- Old.\n"
    );
}

#[test]
fn roll_changelog_without_unreleased_block_uses_the_maintenance_fallback() {
    let cl = changelog();
    let day = release::date_fields(2026, 12, 24);
    let text = "# Changelog\n\n## [v1.2.3] - 2026-01-01\n\n### Changed\n- Old.\n";
    let rolled = release::roll_changelog(text, &cl, "1.2.4", &day, &[]).unwrap();
    assert_eq!(
        rolled,
        "# Changelog\n\n## [v1.2.4] - 2026-12-24\n\n### Changed\n- Maintenance release.\n\n\
         ## [v1.2.3] - 2026-01-01\n\n### Changed\n- Old.\n"
    );

    // No unreleased block, but PRs: they are listed under the changes heading.
    let prs = vec![Pr {
        number: 3,
        title: "Change".to_string(),
    }];
    let rolled = release::roll_changelog(text, &cl, "1.2.4", &day, &prs).unwrap();
    assert!(
        rolled.starts_with(
            "# Changelog\n\n## [v1.2.4] - 2026-12-24\n\n### Changed\n- Change (#3)\n\n"
        ),
        "{rolled}"
    );

    // An empty file gets the heading at the top.
    let rolled = release::roll_changelog("", &cl, "1.2.4", &day, &[]).unwrap();
    assert_eq!(
        rolled,
        "## [v1.2.4] - 2026-12-24\n\n### Changed\n- Maintenance release.\n\n"
    );

    // Unreleased block with notes but no PRs: the notes stay, without a PR heading.
    let text = "# Changelog\n\n## [Unreleased]\n\n### Added\n- Note.\n\n## [v1.0.0] - 2025-01-01\n";
    let rolled = release::roll_changelog(text, &cl, "1.1.0", &day, &[]).unwrap();
    assert_eq!(
        rolled,
        "# Changelog\n\n## [Unreleased]\n\n## [v1.1.0] - 2026-12-24\n\n### Added\n- Note.\n\n\
         ## [v1.0.0] - 2025-01-01\n"
    );

    // Unreleased block without notes and without PRs uses the fallback.
    let text = "# Changelog\n\n## [Unreleased]\n\n## [v1.0.0] - 2025-01-01\n";
    let rolled = release::roll_changelog(text, &cl, "1.1.0", &day, &[]).unwrap();
    assert_eq!(
        rolled,
        "# Changelog\n\n## [Unreleased]\n\n## [v1.1.0] - 2026-12-24\n\n\
         ### Changed\n- Maintenance release.\n\n## [v1.0.0] - 2025-01-01\n"
    );
}

#[test]
fn roll_changelog_uses_the_configured_heading_and_headings() {
    let cl = Changelog {
        path: "CHANGELOG.md".to_string(),
        unreleased: "## Unreleased".to_string(),
        heading: "## {version} ({date_de})".to_string(),
        changes_heading: "### Changes".to_string(),
        pr_heading: "### Merged".to_string(),
    };
    let day = release::date_fields(2026, 1, 2);
    let text = "## Unreleased\n\n### Changes\n- Note.\n\n## 1.0.0 (01.01.2026)\n";
    let prs = vec![Pr {
        number: 1,
        title: "T".to_string(),
    }];
    let rolled = release::roll_changelog(text, &cl, "1.1.0", &day, &prs).unwrap();
    assert_eq!(
        rolled,
        "## Unreleased\n\n## 1.1.0 (02.01.2026)\n\n### Changes\n- Note.\n\n\
         ### Merged\n- T (#1)\n\n## 1.0.0 (01.01.2026)\n"
    );
}

#[test]
fn changelog_section_returns_the_section_or_reports_it_missing() {
    let cl = changelog();
    let text = "# Changelog\n\n## [v1.2.4] - 2026-12-24\n\n### Added\n- A.\n\n\
                ## [v1.2.3] - 2026-01-01\n\n### Changed\n- B.\n";
    assert_eq!(
        release::changelog_section(text, &cl, "1.2.4").unwrap(),
        "### Added\n- A.\n"
    );
    assert_eq!(
        release::changelog_section(text, &cl, "1.2.3").unwrap(),
        "### Changed\n- B.\n"
    );
    assert_eq!(
        release::changelog_section(text, &cl, "9.9.9").unwrap_err(),
        "No CHANGELOG section for 9.9.9"
    );
    // An older version does not need to match as a prefix of a newer one.
    let text = "## [v1.2.40] - 2026-12-24\n\n### Added\n- A.\n";
    assert!(release::changelog_section(text, &cl, "1.2.4").is_err());
}

// ---------------------------------------------------------------------------
// check-tag (tag_mismatches)
// ---------------------------------------------------------------------------

fn check_tag_root(label: &str) -> TempRoot {
    let temp = TempRoot::new(label);
    base_project(temp.path());
    temp
}

#[test]
fn tag_mismatches_accepts_a_matching_checkout() {
    let temp = check_tag_root("tag-good");
    let cfg = release::load_config(temp.path()).expect("config");
    temp.write(
        "project-status.json",
        "{\"version\": \"1.2.3\", \"updated\": \"2026-01-01\"}\n",
    );
    temp.write(
        "play/index.html",
        "<span>Version 1.2.3 vom 01.02.2026</span>\n\
         <a href=\"https://github.com/o/r/releases/tag/v1.2.3\">Release</a>\n",
    );
    let problems = release::tag_mismatches(&cfg, temp.path(), "v1.2.3").unwrap();
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn tag_mismatches_reports_every_failure_mode() {
    let temp = check_tag_root("tag-bad");
    let cfg = release::load_config(temp.path()).expect("config");

    let problems = release::tag_mismatches(&cfg, temp.path(), "1.2.3").unwrap();
    assert_eq!(
        problems,
        vec!["'1.2.3' is not a release tag (vMAJOR.MINOR.PATCH)".to_string()]
    );
    let problems = release::tag_mismatches(&cfg, temp.path(), "v1.2").unwrap();
    assert_eq!(
        problems,
        vec!["'v1.2' is not a release tag (vMAJOR.MINOR.PATCH)".to_string()]
    );

    // Version file differs.
    let problems = release::tag_mismatches(&cfg, temp.path(), "v1.2.4").unwrap();
    assert_eq!(
        problems,
        vec![
            "project-status.json has 1.2.3, the tag says 1.2.4".to_string(),
            "play/index.html: regex 'Version \\\\d+\\\\.\\\\d+\\\\.\\\\d+ vom \\\\d{2}\\\\.\\\\d{2}\\\\.\\\\d{4}' matches text without 1.2.4".to_string(),
            "play/index.html: 'releases/tag/v1.2.4\"' not found".to_string(),
            "CHANGELOG.md has no section for 1.2.4".to_string(),
        ]
    );

    // Regex entry that does not match at all, pattern entry missing, changelog missing.
    temp.write("play/index.html", "nothing here\n");
    temp.write("CHANGELOG.md", "# Changelog\n");
    let problems = release::tag_mismatches(&cfg, temp.path(), "v1.2.3").unwrap();
    assert_eq!(
        problems,
        vec![
            "play/index.html: regex 'Version \\\\d+\\\\.\\\\d+\\\\.\\\\d+ vom \\\\d{2}\\\\.\\\\d{2}\\\\.\\\\d{4}' not found".to_string(),
            "play/index.html: 'releases/tag/v1.2.3\"' not found".to_string(),
            "CHANGELOG.md has no section for 1.2.3".to_string(),
        ]
    );
}

#[test]
fn tag_mismatches_skips_date_only_regex_entries() {
    let temp = TempRoot::new("tag-date-only");
    temp.write(
        "tools/release.json",
        r#"{
  "version_file": {"path": "status.json", "pattern": "\"version\": \"{version}\""},
  "files": [{"path": "status.json", "regex": "\"updated\": \"\\d{4}-\\d{2}-\\d{2}\"", "replace": "\"updated\": \"{date}\""}],
  "changelog": {"path": "CHANGELOG.md"}
}"#,
    );
    temp.write(
        "status.json",
        "{\"version\": \"1.2.3\", \"updated\": \"2020-01-01\"}\n",
    );
    temp.write(
        "CHANGELOG.md",
        "## [v1.2.3] - 2026-01-01\n\n### Changed\n- x\n",
    );
    let cfg = release::load_config(temp.path()).expect("config");
    assert!(
        release::tag_mismatches(&cfg, temp.path(), "v1.2.3")
            .unwrap()
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// CLI: get, notes, check-tag
// ---------------------------------------------------------------------------

fn gkt(args: &[&str], cwd: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gkt"))
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("run gkt")
}

fn stdout_of(output: &Output) -> String {
    normalize_newlines(&String::from_utf8_lossy(&output.stdout))
}

fn stderr_of(output: &Output) -> String {
    normalize_newlines(&String::from_utf8_lossy(&output.stderr))
}

fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

#[test]
fn get_prints_scalars_and_lists() {
    let temp = TempRoot::new("get");
    base_project(temp.path());
    let root = temp.path().to_str().expect("path");

    let output = gkt(
        &["release", "get", "tag_prefix", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output), "v\n");

    let output = gkt(
        &["release", "get", "changelog.path", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output), "CHANGELOG.md\n");

    let output = gkt(
        &["release", "get", "check_workflows", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output), "ci.yml\n");

    let output = gkt(&["release", "get", "publish", "--root", root], temp.path());
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output), "release.yml tag\npages.yml branch\n");

    let output = gkt(
        &["release", "get", "changelog", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output),
        "{'path': 'CHANGELOG.md', 'unreleased': '## [Unreleased]', \
         'heading': '## [v{version}] - {date}', 'changes_heading': '### Changed', \
         'pr_heading': '### Pull requests'}\n"
    );

    let output = gkt(
        &["release", "get", "does.not.exist", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).starts_with("gkt release: "),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn notes_prints_the_section_with_and_without_the_tag_prefix() {
    let temp = TempRoot::new("notes");
    base_project(temp.path());
    let root = temp.path().to_str().expect("path");
    for argument in ["v1.2.3", "1.2.3"] {
        let output = gkt(&["release", "notes", argument, "--root", root], temp.path());
        assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
        assert_eq!(stdout_of(&output), "### Changed\n- Old.\n");
        assert_eq!(stderr_of(&output), "");
    }
    let output = gkt(&["release", "notes", "v9.9.9", "--root", root], temp.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        "gkt release: No CHANGELOG section for 9.9.9\n"
    );
}

#[test]
fn check_tag_prints_mismatches_on_stderr() {
    let temp = TempRoot::new("check-tag-cli");
    base_project(temp.path());
    let root = temp.path().to_str().expect("path");

    let output = gkt(
        &["release", "check-tag", "v1.2.3", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output), "v1.2.3 matches every version field.\n");
    assert_eq!(stderr_of(&output), "");

    let output = gkt(
        &["release", "check-tag", "v1.2.4", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("::error::project-status.json has 1.2.3, the tag says 1.2.4\n"),
        "{stderr}"
    );
    assert!(
        stderr.contains("::error::CHANGELOG.md has no section for 1.2.4\n"),
        "{stderr}"
    );

    let output = gkt(
        &["release", "check-tag", "1.2.3", "--root", root],
        temp.path(),
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr_of(&output),
        "::error::'1.2.3' is not a release tag (vMAJOR.MINOR.PATCH)\n"
    );
}

#[test]
fn release_arguments_are_checked() {
    let temp = TempRoot::new("args");
    base_project(temp.path());
    let root = temp.path().to_str().expect("path");
    for args in [
        vec!["release"],
        vec!["release", "nope"],
        vec!["release", "get"],
        vec!["release", "get", "a", "b"],
        vec!["release", "prepare"],
        vec![
            "release", "prepare", "--repo", "o/n", "--bump", "nope", "--root", root,
        ],
        vec!["release", "guard"],
        vec!["release", "check-tag"],
        vec!["release", "notes"],
        vec!["release", "get", "tag_prefix", "--unknown"],
    ] {
        let output = gkt(&args, temp.path());
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr_of(&output)
        );
        assert!(
            stderr_of(&output).contains("Usage:"),
            "{args:?}: {}",
            stderr_of(&output)
        );
    }
    let output = gkt(&["release", "--help"], temp.path());
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout_of(&output).contains("gkt release"));
}

// ---------------------------------------------------------------------------
// prepare and guard in a temporary git repository with a stub gh
// ---------------------------------------------------------------------------

fn stub_gh_bin() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(build_stub_gh).clone()
}

#[cfg(windows)]
fn build_stub_gh() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gkt-release-gh-stub");
    fs::create_dir_all(&dir).expect("create stub directory");
    let exe = dir.join("gh.exe");
    if !exe.exists() {
        let source = dir.join("gh_stub.rs");
        fs::write(
            &source,
            r#"use std::{env, fs};
fn main() {
    let args: Vec<String> = env::args().collect();
    let url = args.get(2).cloned().unwrap_or_default();
    let sha = url.rsplit('/').nth(1).unwrap_or("").to_string();
    let dir = env::var("GKT_GH_STUB_DIR").unwrap_or_default();
    let path = format!("{}/pulls-{}.json", dir, sha);
    match fs::read_to_string(path) {
        Ok(text) => print!("{}", text),
        Err(_) => println!("[]"),
    }
}
"#,
        )
        .expect("write stub source");
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
        let status = Command::new(rustc)
            .args(["--edition=2021", "-o"])
            .arg(&exe)
            .arg(&source)
            .status()
            .expect("run rustc for the gh stub");
        assert!(status.success(), "building the gh stub failed");
        let _ = fs::remove_file(&source);
    }
    dir
}

#[cfg(not(windows))]
fn build_stub_gh() -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gkt-release-gh-stub");
    fs::create_dir_all(&dir).expect("create stub directory");
    let script = dir.join("gh");
    fs::write(
        &script,
        "#!/bin/sh\n\
         sha=\"${2##*/commits/}\"\n\
         sha=\"${sha%/pulls}\"\n\
         if [ -f \"$GKT_GH_STUB_DIR/pulls-$sha.json\" ]; then\n\
           cat \"$GKT_GH_STUB_DIR/pulls-$sha.json\"\n\
         else\n\
           echo '[]'\n\
         fi\n",
    )
    .expect("write stub script");
    let mut permissions = fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&script, permissions).expect("chmod stub");
    dir
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap_or_else(|error| panic!("run git {args:?}: {error}"));
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn init_repo(root: &Path) {
    git(root, &["init", "-q"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["config", "user.email", "test@example.com"]);
    git(root, &["config", "commit.gpgsign", "false"]);
}

fn commit_all(root: &Path, message: &str) -> String {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
    git(root, &["rev-parse", "HEAD"])
}

fn stub_path(existing: Option<&str>) -> String {
    let stub = stub_gh_bin();
    let mut parts = vec![stub];
    if let Some(path) = existing {
        parts.extend(std::env::split_paths(std::ffi::OsStr::new(path)));
    }
    std::env::join_paths(parts)
        .expect("join PATH")
        .to_string_lossy()
        .into_owned()
}

fn gkt_with_stub(root: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let path = stub_path(std::env::var("PATH").ok().as_deref());
    let mut command = Command::new(env!("CARGO_BIN_EXE_gkt"));
    command
        .args(args)
        .current_dir(root)
        .env("PATH", path)
        .env("GKT_GH_STUB_DIR", root)
        .env_remove("GITHUB_EVENT_PATH");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    command.output().expect("run gkt")
}

fn after_bump_command() -> &'static str {
    if cfg!(windows) {
        "echo %RELEASE_VERSION% > after-bump.txt"
    } else {
        "echo \"$RELEASE_VERSION\" > after-bump.txt"
    }
}

fn prepare_args<'a>(root: &'a str, repo: &'a str, bump: &'a str) -> Vec<&'a str> {
    vec![
        "release", "prepare", "--repo", repo, "--bump", bump, "--root", root,
    ]
}

#[test]
fn prepare_writes_version_fields_changelog_and_plan() {
    let temp = TempRoot::new("prepare");
    base_project(temp.path());
    let command = after_bump_command();
    let config = config_json("").replace(
        "\"after_bump\": []",
        &format!("\"after_bump\": [{}]", json_string(command)),
    );
    temp.write("tools/release.json", &config);
    init_repo(temp.path());
    commit_all(temp.path(), "base");
    git(temp.path(), &["tag", "v1.2.2"]);
    temp.write("note.txt", "a change\n");
    let head = commit_all(temp.path(), "change");
    temp.write(
        &format!("pulls-{head}.json"),
        r#"[{"number": 7, "title": "Add feature"}]"#,
    );

    let root = temp.path().to_str().expect("path");
    let args = prepare_args(root, "owner/name", "auto");
    let output = gkt_with_stub(temp.path(), &args, &[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    let day = release::today_fields();
    let expected_plan = "{\"last_tag\": \"v1.2.2\", \"prs\": [{\"number\": 7, \"title\": \"Add feature\"}], \
         \"bump\": \"patch\", \"from\": \"1.2.3\", \"pending_tag\": null, \"pending_commit\": null, \
         \"version\": \"1.2.4\", \"files\": [\"project-status.json\", \"project-status.json\", \
         \"play/index.html\", \"play/index.html\"]}\n";
    assert_eq!(stdout_of(&output), expected_plan);
    assert_eq!(stderr_of(&output), format!("$ {command}\n"));
    assert_eq!(
        fs::read_to_string(temp.path().join("after-bump.txt"))
            .expect("after-bump output")
            .trim(),
        "1.2.4"
    );
    assert_eq!(
        read_file(temp.path(), "project-status.json"),
        format!(
            "{{\"version\": \"1.2.4\", \"updated\": \"{}\"}}\n",
            day.date
        )
    );
    assert_eq!(
        read_file(temp.path(), "play/index.html"),
        format!(
            "<span>Version 1.2.4 vom {}</span>\n\
             <a href=\"https://github.com/o/r/releases/tag/v1.2.4\">Release</a>\n",
            day.date_de
        )
    );
    assert_eq!(
        read_file(temp.path(), "CHANGELOG.md"),
        format!(
            "# Changelog\n\n## [Unreleased]\n\n## [v1.2.4] - {}\n\n\
             ### Added\n- Something new.\n\n### Pull requests\n- Add feature (#7)\n\n\
             ## [v1.2.3] - 2026-01-01\n\n### Changed\n- Old.\n",
            day.date
        )
    );
}

#[test]
fn prepare_refuses_a_tag_that_already_exists() {
    let temp = TempRoot::new("prepare-tag-exists");
    base_project(temp.path());
    write_file(temp.path(), "tools/release.json", &config_json(""));
    init_repo(temp.path());
    commit_all(temp.path(), "base");
    git(temp.path(), &["tag", "v1.2.2"]);
    temp.write("note.txt", "a change\n");
    let head = commit_all(temp.path(), "change");
    temp.write(
        &format!("pulls-{head}.json"),
        r#"[{"number": 7, "title": "Add feature"}]"#,
    );
    git(temp.path(), &["tag", "v1.2.4"]);

    let root = temp.path().to_str().expect("path");
    let args = prepare_args(root, "owner/name", "auto");
    let output = gkt_with_stub(temp.path(), &args, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr_of(&output),
        "gkt release: Tag v1.2.4 already exists but the version is 1.2.3: it was probably \
         inherited from the boilerplate when this repository was cloned. Delete it (git push \
         origin :refs/tags/v1.2.4 and git tag -d v1.2.4) and run the workflow again.\n"
    );
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        read_file(temp.path(), "project-status.json"),
        "{\"version\": \"1.2.3\", \"updated\": \"2020-01-01\"}\n",
        "no file is rewritten when the tag exists"
    );
}

#[test]
fn prepare_waits_for_a_pending_release() {
    let temp = TempRoot::new("prepare-pending");
    base_project(temp.path());
    temp.write("tools/release.json", &config_json(""));
    init_repo(temp.path());
    let base = commit_all(temp.path(), "base");
    // The base commit itself is an untagged release merge (no tag exists yet).
    temp.write(
        &format!("pulls-{base}.json"),
        r#"[{"number": 4, "title": "release: v1.2.3"}]"#,
    );

    let root = temp.path().to_str().expect("path");
    let args = prepare_args(root, "owner/name", "auto");
    let output = gkt_with_stub(temp.path(), &args, &[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    let day_json = stdout_of(&output);
    assert!(
        day_json.contains(&format!(
            "\"bump\": null, \"from\": \"1.2.3\", \"pending_tag\": \"1.2.3\", \"pending_commit\": \"{base}\", \"version\": null"
        )),
        "{day_json}"
    );
    assert_eq!(
        read_file(temp.path(), "project-status.json"),
        "{\"version\": \"1.2.3\", \"updated\": \"2020-01-01\"}\n"
    );
}

#[test]
fn guard_lets_only_the_release_workflow_change_the_version() {
    let temp = TempRoot::new("guard");
    temp.write("tools/release.json", &config_json(""));
    temp.write("project-status.json", "{\"version\": \"1.2.3\"}\n");
    init_repo(temp.path());
    let base = commit_all(temp.path(), "base");
    temp.write("project-status.json", "{\"version\": \"1.2.4\"}\n");
    commit_all(temp.path(), "bump");
    let root = temp.path().to_str().expect("path");

    // A version change without the release event is refused.
    let output = gkt_with_stub(
        temp.path(),
        &["release", "guard", "--base", &base, "--root", root],
        &[],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout_of(&output),
        "::error::This pull request changes the version (1.2.3 -> 1.2.4). Versions are bumped \
         only by the release workflow after the merge (HARNESS-RULES.md rule 7, Release on \
         merge). Describe the change under the CHANGELOG's Unreleased section instead.\n"
    );

    // A non-release event is refused as well.
    let event = temp.path().join("event.json");
    fs::write(
        &event,
        r#"{"pull_request": {"title": "bump version", "head": {"ref": "feature/x", "repo": {"full_name": "owner/name"}}, "base": {"repo": {"full_name": "owner/name"}}}}"#,
    )
    .expect("write event");
    let event_text = event.to_str().expect("event path").to_string();
    let output = gkt_with_stub(
        temp.path(),
        &["release", "guard", "--base", &base, "--root", root],
        &[("GITHUB_EVENT_PATH", &event_text)],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_of(&output).starts_with("::error::This pull request changes the version"));

    // The release workflow's own pull request passes.
    fs::write(
        &event,
        r#"{"pull_request": {"title": "release: v1.2.4", "head": {"ref": "release/v1.2.4", "repo": {"full_name": "owner/name"}}, "base": {"repo": {"full_name": "owner/name"}}}}"#,
    )
    .expect("write release event");
    let output = gkt_with_stub(
        temp.path(),
        &["release", "guard", "--base", &base, "--root", root],
        &[("GITHUB_EVENT_PATH", &event_text)],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(
        stdout_of(&output),
        "Release pull request: version 1.2.3 -> 1.2.4 by the release workflow.\n"
    );

    // Another repository does not pass.
    fs::write(
        &event,
        r#"{"pull_request": {"title": "release: v1.2.4", "head": {"ref": "release/v1.2.4", "repo": {"full_name": "fork/name"}}, "base": {"repo": {"full_name": "owner/name"}}}}"#,
    )
    .expect("write fork event");
    let output = gkt_with_stub(
        temp.path(),
        &["release", "guard", "--base", &base, "--root", root],
        &[("GITHUB_EVENT_PATH", &event_text)],
    );
    assert_eq!(output.status.code(), Some(1));

    // Unchanged version passes without any event.
    let head = git(temp.path(), &["rev-parse", "HEAD"]);
    let output = gkt_with_stub(
        temp.path(),
        &["release", "guard", "--base", &head, "--root", root],
        &[],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(stdout_of(&output), "Version unchanged (1.2.4).\n");
}

#[test]
fn prepare_uses_the_minor_bump_at_the_threshold_and_can_be_forced() {
    let temp = TempRoot::new("prepare-minor");
    base_project(temp.path());
    temp.write("tools/release.json", &config_json(""));
    init_repo(temp.path());
    commit_all(temp.path(), "base");
    temp.write("note.txt", "a change\n");
    let head = commit_all(temp.path(), "change");
    temp.write(
        &format!("pulls-{head}.json"),
        r#"[{"number": 1, "title": "A"}, {"number": 2, "title": "B"}, {"number": 3, "title": "C"}, {"number": 4, "title": "D"}, {"number": 5, "title": "E"}]"#,
    );
    let root = temp.path().to_str().expect("path");
    let args = prepare_args(root, "owner/name", "auto");
    let output = gkt_with_stub(temp.path(), &args, &[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert!(
        stdout_of(&output).contains("\"bump\": \"minor\", \"from\": \"1.2.3\""),
        "{}",
        stdout_of(&output)
    );
    assert!(read_file(temp.path(), "project-status.json").contains("\"version\": \"1.3.0\""));
}

#[test]
fn prepare_without_pull_requests_changes_nothing() {
    let temp = TempRoot::new("prepare-none");
    base_project(temp.path());
    temp.write("tools/release.json", &config_json(""));
    init_repo(temp.path());
    commit_all(temp.path(), "base");
    temp.write("note.txt", "nothing to release\n");
    commit_all(temp.path(), "nothing");
    let root = temp.path().to_str().expect("path");
    let args = prepare_args(root, "owner/name", "auto");
    let output = gkt_with_stub(temp.path(), &args, &[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(
        stdout_of(&output),
        "{\"last_tag\": null, \"prs\": [], \"bump\": null, \"from\": \"1.2.3\", \
         \"pending_tag\": null, \"pending_commit\": null, \"version\": null}\n"
    );
    assert_eq!(
        read_file(temp.path(), "project-status.json"),
        "{\"version\": \"1.2.3\", \"updated\": \"2020-01-01\"}\n"
    );
}
