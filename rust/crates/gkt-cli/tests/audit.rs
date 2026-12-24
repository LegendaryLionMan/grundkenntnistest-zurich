//! The contract of `gkt audit`, the port of `tools/security_audit.py`.
//!
//! Every fixture is assembled at run time: a literal secret or personal path in
//! a tracked file would be reported by the audit itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use gkt_cli::audit::{self, Finding, Rule};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A throwaway directory outside the repository.
struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gkt-audit-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp root");
        TempRoot(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("parent directory");
        }
        fs::write(path, content).expect("write");
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn body(len: usize, character: char) -> String {
    std::iter::repeat_n(character, len).collect()
}

fn token(prefix: &str, rest: &str) -> String {
    format!("{prefix}{rest}")
}

fn key_header(kind: &str) -> String {
    let head = "-----BEGIN ";
    let tail = "PRIVATE KEY-----";
    format!("{head}{kind}{tail}")
}

fn db_uri(scheme: &str, rest: &str) -> String {
    format!("{scheme}://{rest}")
}

fn macos(user: &str) -> String {
    let mut path = String::from("/Users");
    path.push('/');
    path.push_str(user);
    path
}

fn linux(user: &str) -> String {
    let mut path = String::from("/home");
    path.push('/');
    path.push_str(user);
    path
}

fn windows_raw(drive: &str, first: &str, users: &str, second: &str, user: &str) -> String {
    format!("{drive}:{first}{users}{second}{user}")
}

fn windows(drive: &str, separator: &str, user: &str) -> String {
    windows_raw(drive, separator, "Users", separator, user)
}

fn described(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|finding| format!("{}:{}:{}", finding.file, finding.line, finding.rule.id()))
        .collect()
}

#[test]
fn lines_are_cut_the_way_python_cuts_them() {
    assert_eq!(audit::split_lines(""), Vec::<&str>::new());
    assert_eq!(audit::split_lines("a"), vec!["a"]);
    assert_eq!(audit::split_lines("a\n"), vec!["a"]);
    assert_eq!(audit::split_lines("a\n\n"), vec!["a", ""]);
    assert_eq!(audit::split_lines("\n"), vec![""]);
    assert_eq!(audit::split_lines("a\r\nb"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\rb"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\r\n\r\nb"), vec!["a", "", "b"]);
    assert_eq!(audit::split_lines("a\u{0b}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{0c}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{1c}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{1d}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{1e}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{85}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{2028}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{2029}b"), vec!["a", "b"]);
    assert_eq!(audit::split_lines("a\u{0b}"), vec!["a"]);
}

#[test]
fn invalid_bytes_are_dropped_and_the_bom_stays() {
    assert_eq!(audit::decode_utf8_ignore(b"plain"), "plain");
    assert_eq!(audit::decode_utf8_ignore(b"a\xffb"), "ab");
    assert_eq!(audit::decode_utf8_ignore(b"a\xe2\x82b"), "ab");
    assert_eq!(audit::decode_utf8_ignore(b"\xc3"), "");
    assert_eq!(audit::decode_utf8_ignore("äö".as_bytes()), "äö");
    assert_eq!(audit::decode_utf8_ignore(b"\xef\xbb\xbfx"), "\u{feff}x");
}

#[test]
fn a_token_needs_its_prefix_its_length_and_both_boundaries() {
    for prefix in [
        "sk-",
        "sk-or-",
        "sk-proj-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "AIzaSy",
        "xai-",
    ] {
        let long = format!("token = {}", token(prefix, &body(20, 'a')));
        assert!(audit::has_api_key_or_token(&long), "{prefix} with 20");
        let empty = format!("token = {}", token(prefix, ""));
        assert!(
            !audit::has_api_key_or_token(&empty),
            "{prefix} without a body"
        );
    }

    // One character short of the minimum. The two longer prefixes of `sk-` are
    // left out here: the short alternative already covers them.
    for prefix in [
        "sk-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "AIzaSy",
        "xai-",
    ] {
        let short = format!("token = {}", token(prefix, &body(19, 'a')));
        assert!(!audit::has_api_key_or_token(&short), "{prefix} with 19");
    }
    let covered = format!("token = {}", token("sk-or-", &body(19, 'a')));
    assert!(audit::has_api_key_or_token(&covered), "sk- covers sk-or-");
    let covered = format!("token = {}", token("sk-proj-", &body(19, 'a')));
    assert!(audit::has_api_key_or_token(&covered), "sk- covers sk-proj-");
    let uncovered = format!("token = {}", token("sk-or-", &body(16, 'a')));
    assert!(!audit::has_api_key_or_token(&uncovered), "sk-or- with 16");

    // The word boundary in front of the prefix.
    let glued = format!("x{}", token("sk-", &body(20, 'a')));
    assert!(!audit::has_api_key_or_token(&glued));

    // The two identifiers with an exact length.
    assert!(audit::has_api_key_or_token(&token("AKIA", &body(16, 'A'))));
    assert!(audit::has_api_key_or_token(&token("ASIA", &body(16, '9'))));
    assert!(!audit::has_api_key_or_token(&token("AKIA", &body(15, 'A'))));
    assert!(!audit::has_api_key_or_token(&token("AKIA", &body(17, 'A'))));
    assert!(!audit::has_api_key_or_token(&token("AKIA", &body(16, 'a'))));

    // The word boundary behind the run: a run that ends in a dash.
    let dash_end = token("sk-", &format!("{}{}", body(19, 'a'), '-'));
    assert!(!audit::has_api_key_or_token(&dash_end));
    let two_dashes = token("sk-", &format!("{}{}{}", body(19, 'a'), '-', '-'));
    assert!(!audit::has_api_key_or_token(&two_dashes));
    let dash_behind = token("sk-", &format!("{}{}", body(20, 'a'), '-'));
    assert!(audit::has_api_key_or_token(&dash_behind));

    // A word character behind the run is not a boundary.
    let accented = format!("{}é", token("sk-", &body(20, 'a')));
    assert!(!audit::has_api_key_or_token(&accented));
    let space_behind = format!("{} ", token("sk-", &body(20, 'a')));
    assert!(audit::has_api_key_or_token(&space_behind));
}

#[test]
fn the_private_key_header_needs_its_parts() {
    assert!(audit::has_private_key_block(&key_header("")));
    for kind in ["RSA ", "EC ", "OPENSSH ", "DSA ", "PGP "] {
        assert!(audit::has_private_key_block(&key_header(kind)), "{kind}");
    }
    assert!(!audit::has_private_key_block(&key_header("XYZ ")));
    assert!(!audit::has_private_key_block("-----BEGIN PUBLIC KEY-----"));
    assert!(!audit::has_private_key_block("BEGIN PRIVATE KEY-----"));
    assert!(audit::has_private_key_block(&format!(
        "before {} after",
        key_header("")
    )));
}

#[test]
fn a_database_url_needs_a_user_a_password_and_the_host() {
    for scheme in ["postgres", "postgresql", "mongodb", "redis", "mysql"] {
        let line = db_uri(scheme, "user:pass@host");
        assert!(audit::has_credentialed_db_uri(&line), "{scheme}");
    }
    assert!(!audit::has_credentialed_db_uri(&db_uri(
        "postgres",
        "user@host"
    )));
    assert!(!audit::has_credentialed_db_uri(&db_uri(
        "postgres",
        ":pass@host"
    )));
    assert!(!audit::has_credentialed_db_uri(&db_uri(
        "postgres",
        "user:@host"
    )));
    assert!(!audit::has_credentialed_db_uri(&db_uri(
        "postgres", "ab:c d@e"
    )));
    assert!(!audit::has_credentialed_db_uri(&db_uri(
        "http",
        "user:pass@host"
    )));
    assert!(!audit::has_credentialed_db_uri(&db_uri(
        "postgres", "a b:c@d"
    )));

    // The password may cross a quote, the user may not.
    assert!(audit::has_credentialed_db_uri(&db_uri(
        "postgres", "a:\"b@"
    )));
    // A second colon is fine.
    assert!(audit::has_credentialed_db_uri(&db_uri(
        "postgres",
        "a:b:c@host"
    )));
    // There is no boundary in front of the scheme.
    assert!(audit::has_credentialed_db_uri(&format!(
        "x{}",
        db_uri("postgres", "a:b@c")
    )));
    // The line separators of Python count as a space.
    assert!(!audit::has_credentialed_db_uri(&db_uri(
        "postgres",
        "a\u{1c}b:c@d"
    )));
}

#[test]
fn the_user_of_a_personal_path_is_the_first_segment() {
    for separator in ["\\", "\\\\", "/"] {
        assert_eq!(
            audit::user_segments(&windows("C", separator, "zoe"), Rule::WindowsUserPath),
            vec!["zoe"],
            "{separator}"
        );
        assert_eq!(
            audit::user_segments(&windows("c", separator, "zoe"), Rule::WindowsUserPath),
            vec!["zoe"]
        );
    }
    assert_eq!(
        audit::user_segments(
            &windows_raw("C", "\\", "users", "\\", "zoe"),
            Rule::WindowsUserPath
        ),
        vec!["zoe"]
    );
    assert!(
        audit::user_segments(
            &windows_raw("C", "\\", "Users", "\\", ""),
            Rule::WindowsUserPath
        )
        .is_empty()
    );
    assert_eq!(
        audit::user_segments(
            &windows_raw("C", "\\", "Users", "\\", "zoe)"),
            Rule::WindowsUserPath
        ),
        vec!["zoe"]
    );
    assert_eq!(
        audit::user_segments(
            &windows_raw("C", "\\", "Users", "\\", "zoe\\x"),
            Rule::WindowsUserPath
        ),
        vec!["zoe"]
    );
    // There is no lookbehind in front of the drive letter.
    assert_eq!(
        audit::user_segments(
            &format!("x{}", windows("C", "\\", "zoe")),
            Rule::WindowsUserPath
        ),
        vec!["zoe"]
    );

    assert_eq!(
        audit::user_segments(&macos("zoe"), Rule::MacosUserPath),
        vec!["zoe"]
    );
    assert_eq!(
        audit::user_segments(&format!(" {}", macos("zoe")), Rule::MacosUserPath),
        vec!["zoe"]
    );
    for glued in ["x", ":", "_", "1"] {
        assert!(
            audit::user_segments(&format!("{glued}{}", macos("zoe")), Rule::MacosUserPath)
                .is_empty(),
            "{glued}"
        );
    }
    let lower = {
        let mut path = String::from("/users");
        path.push('/');
        path.push_str("zoe");
        path
    };
    assert!(audit::user_segments(&lower, Rule::MacosUserPath).is_empty());
    assert!(audit::user_segments(&macos("zoe"), Rule::LinuxUserPath).is_empty());

    assert_eq!(
        audit::user_segments(&linux("zoe"), Rule::LinuxUserPath),
        vec!["zoe"]
    );
    for glued in ["x", "_", "1"] {
        assert!(
            audit::user_segments(&format!("{glued}{}", linux("zoe")), Rule::LinuxUserPath)
                .is_empty(),
            "{glued}"
        );
    }
    // The colon is not excluded in front of the Linux rule.
    assert_eq!(
        audit::user_segments(&format!(":{}", linux("zoe")), Rule::LinuxUserPath),
        vec!["zoe"]
    );

    // Two matches in one line, in order.
    assert_eq!(
        audit::user_segments(
            &format!("{} and {}", macos("zoe"), macos("max")),
            Rule::MacosUserPath
        ),
        vec!["zoe", "max"]
    );
    // The segment stops at a slash, and it takes every other character with it.
    assert_eq!(
        audit::user_segments(&format!("{}/x", macos("zoe")), Rule::MacosUserPath),
        vec!["zoe"]
    );
    assert_eq!(
        audit::user_segments(&format!("{}x", macos("zoe")), Rule::MacosUserPath),
        vec!["zoex"]
    );
}

#[test]
fn placeholders_are_not_reported() {
    for user in [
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
        "<whatever>",
    ] {
        assert!(audit::is_allowed_user(user), "{user}");
    }
    // The dots of the placeholder are stripped before the comparison, so the
    // entry of the Python set is unreachable and the segment is reported.
    assert!(!audit::is_allowed_user("..."));
    assert!(!audit::is_allowed_user(".."));
    assert!(audit::is_allowed_user("Alice"));
    assert!(audit::is_allowed_user("alice."));
    assert!(audit::is_allowed_user(" alice "));
    assert!(audit::is_allowed_user("alice,;:"));
    assert!(!audit::is_allowed_user("zoe"));
    assert!(!audit::is_allowed_user(""));
}

#[test]
fn a_line_is_reported_once_per_rule_in_the_order_of_the_rules() {
    let line = format!(
        "{} {} {}",
        token("ghp_", &body(20, 'a')),
        key_header(""),
        macos("zoe")
    );
    let text = format!("first\n{line}\nlast\n");
    let findings = audit::scan_text(&text, "src/app.js");
    assert_eq!(
        described(&findings),
        vec![
            "src/app.js:2:api_key_or_token",
            "src/app.js:2:private_key_block",
            "src/app.js:2:hardcoded_macos_user_path",
        ]
    );
}

#[test]
fn an_allowed_user_does_not_hide_the_next_match() {
    let text = format!("{} {}", macos("alice"), macos("zoe"));
    let findings = audit::scan_text(&text, "a.txt");
    assert_eq!(
        described(&findings),
        vec!["a.txt:1:hardcoded_macos_user_path"]
    );
}

#[test]
fn one_finding_per_rule_and_line_is_enough() {
    let text = format!("{} {}", macos("zoe"), macos("max"));
    let findings = audit::scan_text(&text, "a.txt");
    assert_eq!(
        described(&findings),
        vec!["a.txt:1:hardcoded_macos_user_path"]
    );
}

#[test]
fn the_report_matches_the_python_tool() {
    let findings = vec![
        Finding {
            file: "src/app.js".to_string(),
            line: 12,
            rule: Rule::ApiKeyOrToken,
        },
        Finding {
            file: "docs/a.md".to_string(),
            line: 3,
            rule: Rule::MacosUserPath,
        },
    ];
    assert_eq!(
        audit::render(&findings, false),
        "SECURITY AUDIT FAILED (2 finding(s)):\n  \
         [api_key_or_token (API key or access token)] src/app.js:12\n  \
         [hardcoded_macos_user_path] docs/a.md:3\n\
         The matched text is not shown: open each file at that line to review it.\n"
    );
    assert_eq!(
        audit::render(&[], false),
        "SECURITY AUDIT PASSED: 0 secrets, private keys, or hardcoded user paths found.\n"
    );
    assert_eq!(audit::render(&[], true), "");
    assert_eq!(audit::exit_code(&findings), 1);
    assert_eq!(audit::exit_code(&[]), 0);
    assert_eq!(
        audit::format_finding(&findings[1]),
        "  [hardcoded_macos_user_path] docs/a.md:3"
    );
}

#[test]
fn the_labels_of_the_rules_are_the_python_labels() {
    assert_eq!(Rule::ApiKeyOrToken.id(), "api_key_or_token");
    assert_eq!(
        Rule::ApiKeyOrToken.label(),
        "api_key_or_token (API key or access token)"
    );
    assert_eq!(Rule::PrivateKeyBlock.id(), "private_key_block");
    assert_eq!(
        Rule::PrivateKeyBlock.label(),
        "private_key_block (PEM private key)"
    );
    assert_eq!(Rule::CredentialedDbUri.id(), "credentialed_db_uri");
    assert_eq!(
        Rule::CredentialedDbUri.label(),
        "credentialed_db_uri (database URL with a password)"
    );
    assert_eq!(Rule::WindowsUserPath.id(), "hardcoded_windows_user_path");
    assert_eq!(Rule::WindowsUserPath.label(), "hardcoded_windows_user_path");
    assert_eq!(Rule::MacosUserPath.id(), "hardcoded_macos_user_path");
    assert_eq!(Rule::MacosUserPath.label(), "hardcoded_macos_user_path");
    assert_eq!(Rule::LinuxUserPath.id(), "hardcoded_linux_user_path");
    assert_eq!(Rule::LinuxUserPath.label(), "hardcoded_linux_user_path");
}

#[test]
fn the_scan_skips_directories_extensions_and_its_python_twin() {
    let root = TempRoot::new("skips");
    let secret = token("ghp_", &body(20, 'a'));
    root.write("src/dirty.txt", &format!("token = {secret}\n"));
    root.write("src/clean.txt", "port = 8080\n");
    root.write("dist/dirty.txt", &format!("token = {secret}\n"));
    root.write("node_modules/dirty.txt", &format!("token = {secret}\n"));
    root.write("qa_screenshots/dirty.txt", &format!("token = {secret}\n"));
    root.write("picture.png", &format!("token = {secret}\n"));
    root.write("notes.md", &format!("{}\n", macos("zoe")));
    root.write("tools/security_audit.py", &format!("{}\n", macos("zoe")));
    fs::create_dir_all(root.path().join("src/folder")).expect("directory");

    let list = |root: &Path| -> Vec<PathBuf> {
        [
            "src/dirty.txt",
            "src/clean.txt",
            "dist/dirty.txt",
            "node_modules/dirty.txt",
            "qa_screenshots/dirty.txt",
            "picture.png",
            "notes.md",
            "tools/security_audit.py",
            "src/folder",
            "missing.txt",
        ]
        .iter()
        .map(|relative| root.join(relative))
        .collect()
    };

    let findings = audit::scan_with(root.path(), &list);
    assert_eq!(
        described(&findings),
        vec![
            "src/dirty.txt:1:api_key_or_token",
            "notes.md:1:hardcoded_macos_user_path",
        ]
    );
}

#[test]
fn a_file_outside_the_root_is_ignored() {
    let root = TempRoot::new("outside");
    let other = TempRoot::new("other");
    other.write("dirty.txt", &format!("{}\n", macos("zoe")));
    let list = |_: &Path| vec![other.path().join("dirty.txt")];
    assert!(audit::scan_with(root.path(), &list).is_empty());
}

#[test]
fn without_a_repository_every_file_of_the_tree_is_scanned() {
    let root = TempRoot::new("walk");
    root.write("a/b/dirty.txt", &format!("{}\n", linux("zoe")));
    root.write("a/clean.txt", "nothing\n");
    let findings = audit::scan(root.path());
    assert_eq!(
        described(&findings),
        vec!["a/b/dirty.txt:1:hardcoded_linux_user_path"]
    );
}

#[test]
fn the_marker_check_keeps_every_match() {
    /* Assembled at run time: a literal path in a tracked file would be a
    finding of the audit itself. */
    let windows_path =
        |drive: &str, colon: &str, first: &str, users: &str, second: &str, user: &str| {
            format!("{drive}{colon}{first}{users}{second}{user}")
        };
    let slash_path =
        |first: &str, name: &str, second: &str, user: &str| format!("{first}{name}{second}{user}");
    let backslash = "\\";
    for line in [
        windows_path("C", ":", backslash, "Users", backslash, "zoe"),
        windows_path("c", ":", backslash, "users", backslash, "zoe"),
        windows_path("C", ":", backslash, "USERS", backslash, "zoe"),
        windows_path("C", ":", backslash, "uSeRs", backslash, "zoe"),
        windows_path("C", ":", "/", "Users", "/", "zoe"),
        format!(
            "prefix {} suffix",
            windows_path("C", ":", backslash, "Users", backslash, "zoe")
        ),
        format!(
            "the users: {}",
            windows_path("C", ":", backslash, "Users", backslash, "zoe")
        ),
        format!(
            "uuusers {}",
            windows_path("C", ":", backslash, "Users", backslash, "zoe")
        ),
    ] {
        assert_eq!(
            audit::user_segments(&line, Rule::WindowsUserPath),
            vec!["zoe"],
            "{line}"
        );
    }
    /* Without a colon or without `users` the Windows rule cannot match. */
    assert!(
        audit::user_segments(
            &windows_path("C", "", backslash, "Users", backslash, "zoe"),
            Rule::WindowsUserPath
        )
        .is_empty()
    );
    assert!(audit::user_segments("users", Rule::WindowsUserPath).is_empty());
    assert!(
        audit::user_segments(
            &windows_path("C", ":", backslash, "Program", backslash, "zoe"),
            Rule::WindowsUserPath
        )
        .is_empty()
    );
    /* A line that is not ASCII is left to the exact matcher. */
    let accented = format!(
        "gr\u{00fc}\u{00df}e {}",
        windows_path("C", ":", backslash, "Users", backslash, "zoe")
    );
    assert_eq!(
        audit::user_segments(&accented, Rule::WindowsUserPath),
        vec!["zoe"]
    );
    for rule in [
        Rule::WindowsUserPath,
        Rule::MacosUserPath,
        Rule::LinuxUserPath,
    ] {
        assert!(
            audit::user_segments("gr\u{00fc}\u{00df}e ohne Pfad", rule).is_empty(),
            "{rule:?}"
        );
    }
    /* The markers of the other two rules are case-sensitive. */
    assert!(
        audit::user_segments(&slash_path("/", "users", "/", "zoe"), Rule::MacosUserPath).is_empty()
    );
    assert!(
        audit::user_segments(&slash_path("/", "Home", "/", "zoe"), Rule::LinuxUserPath).is_empty()
    );
    assert_eq!(
        audit::user_segments(&slash_path("/", "Users", "/", "zoe"), Rule::MacosUserPath),
        vec!["zoe"]
    );
    assert_eq!(
        audit::user_segments(&slash_path("/", "home", "/", "zoe"), Rule::LinuxUserPath),
        vec!["zoe"]
    );
}

#[test]
fn the_console_text_uses_the_platform_line_endings() {
    let findings = vec![Finding {
        file: "a.txt".to_string(),
        line: 1,
        rule: Rule::MacosUserPath,
    }];
    let plain = audit::render(&findings, false);
    let text = audit::render_text(&findings, false);
    if cfg!(windows) {
        assert_eq!(text, plain.replace('\n', "\r\n"));
    } else {
        assert_eq!(text, plain);
    }
    assert_eq!(audit::render_text(&[], true), "");
}

/// The token rule of the first port, position by position. It stays the
/// oracle of the differential test below.
fn reference_has_api_key_or_token(line: &str) -> bool {
    fn is_word(character: char) -> bool {
        character.is_alphanumeric() || character == '_'
    }
    fn is_boundary(chars: &[char], index: usize) -> bool {
        let before = index > 0 && is_word(chars[index - 1]);
        let after = index < chars.len() && is_word(chars[index]);
        before != after
    }
    fn starts_with_at(chars: &[char], start: usize, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(offset, wanted)| chars.get(start + offset) == Some(&wanted))
    }
    fn in_class(class: u8, character: char) -> bool {
        match class {
            0 => character.is_ascii_alphanumeric() || character == '_' || character == '-',
            1 => character.is_ascii_alphanumeric() || character == '_',
            _ => character.is_ascii_uppercase() || character.is_ascii_digit(),
        }
    }
    const SHAPES: [(&str, u8, usize, bool); 13] = [
        ("sk-", 0, 20, false),
        ("sk-or-", 0, 20, false),
        ("sk-proj-", 0, 20, false),
        ("ghp_", 1, 20, false),
        ("gho_", 1, 20, false),
        ("ghu_", 1, 20, false),
        ("ghs_", 1, 20, false),
        ("ghr_", 1, 20, false),
        ("github_pat_", 1, 20, false),
        ("AIzaSy", 0, 20, false),
        ("xai-", 0, 20, false),
        ("AKIA", 2, 16, true),
        ("ASIA", 2, 16, true),
    ];
    let chars: Vec<char> = line.chars().collect();
    for (prefix, class, minimum, exact) in SHAPES {
        let prefix_len = prefix.chars().count();
        for start in 0..chars.len() {
            if !starts_with_at(&chars, start, prefix) || !is_boundary(&chars, start) {
                continue;
            }
            let body_start = start + prefix_len;
            let mut run = body_start;
            while run < chars.len() && in_class(class, chars[run]) {
                run += 1;
            }
            let longest = run - body_start;
            if exact {
                if longest >= minimum && is_boundary(&chars, body_start + minimum) {
                    return true;
                }
            } else {
                for length in (minimum..=longest).rev() {
                    if is_boundary(&chars, body_start + length) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// A reproducible sequence of numbers for the generated lines.
struct Sequence(u64);

impl Sequence {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u32) as usize
    }
}

#[test]
fn the_token_rule_agrees_with_the_position_by_position_reference() {
    /* The lines that the two implementations could tell apart. */
    let fixed = [
        String::from("AKIAKIAKIAKIA"),
        String::from("AKIAKIAKIAKIAKIAKIA"),
        format!("AKIA{}", body(16, 'A')),
        format!("AKIA{}", body(17, 'A')),
        format!("AKIA{}", body(15, 'A')),
        format!(" {} ", token("AKIA", &body(16, 'A'))),
        format!("{}é", token("AKIA", &body(16, 'A'))),
        format!("é{}", token("AKIA", &body(16, 'A'))),
        token("AKIA", &body(16, 'A')),
        token("ASIA", &body(16, '9')),
        token("ASIA", &body(15, '9')),
        token("sk-", &body(20, 'a')),
        token("sk-", &body(19, 'a')),
        token("sk-", &format!("{}-", body(19, 'a'))),
        token("sk-", &format!("{}-{}", body(19, 'a'), body(1, 'a'))),
        format!("x{}", token("sk-", &body(20, 'a'))),
        token("github_pat_", &body(20, 'a')),
        token("AIzaSy", &body(20, 'a')),
        token("xai-", &body(20, 'a')),
        String::new(),
    ];
    for line in &fixed {
        assert_eq!(
            audit::has_api_key_or_token(line),
            reference_has_api_key_or_token(line),
            "{line:?}"
        );
    }

    /* Generated lines: the alphabet holds every character of every prefix,
    the separators of the runs and two letters outside ASCII. */
    const ALPHABET: [char; 32] = [
        's', 'k', '-', 'g', 'h', 'p', 'o', 'u', 'r', 'j', 'i', 't', 'b', '_', 'A', 'I', 'z', 'a',
        'S', 'y', 'x', 'K', '9', '0', ' ', '/', '+', '=', 'é', 'ü', 'Z', 'P',
    ];
    const PREFIXES: [&str; 13] = [
        "sk-",
        "sk-or-",
        "sk-proj-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "AIzaSy",
        "xai-",
        "AKIA",
        "ASIA",
    ];
    let mut sequence = Sequence(20_261_223);
    for round in 0..6000 {
        let length = if round < 5000 {
            sequence.below(64)
        } else {
            200 + sequence.below(400)
        };
        let mut line = String::new();
        while line.chars().count() < length {
            if sequence.below(6) == 0 {
                line.push_str(PREFIXES[sequence.below(PREFIXES.len())]);
            } else {
                line.push(ALPHABET[sequence.below(ALPHABET.len())]);
            }
        }
        assert_eq!(
            audit::has_api_key_or_token(&line),
            reference_has_api_key_or_token(&line),
            "round {round}: {line:?}"
        );
    }
}

#[test]
fn a_line_of_many_megabytes_is_scanned_like_a_short_one() {
    /* The single-file build holds its payload in one line; the rule has to
    reach the same verdict there as on a short line. */
    const CHUNK: &str = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo0NTY3ODkw";
    let payload: String = std::iter::repeat_n(CHUNK, 20_000).collect();
    assert!(!audit::has_api_key_or_token(&payload));
    let short: String = std::iter::repeat_n(CHUNK, 2_000).collect();
    /* Assembled at run time: a literal identifier in a tracked file would be
    a finding of the audit itself. */
    let identifier = token("AKIA", "0123456789ABCDEF");
    let planted = format!("{short} {identifier} {short}");
    assert!(audit::has_api_key_or_token(&planted));
    assert_eq!(
        audit::has_api_key_or_token(&planted),
        reference_has_api_key_or_token(&planted)
    );
    let glued = format!("{short}{identifier}{short}");
    assert!(!audit::has_api_key_or_token(&glued));
    assert_eq!(
        audit::has_api_key_or_token(&glued),
        reference_has_api_key_or_token(&glued)
    );
}
