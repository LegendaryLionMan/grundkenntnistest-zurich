//! The contract of `gkt gate`, the port of `tools/security_gate.py`.
//!
//! Every fixture is assembled at run time in a throwaway directory; the real
//! repository is never written. Secret-shaped values are built from parts so
//! the test source itself never carries a literal credential.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use gkt_cli::gate::{self, GateOptions, Profile, Severity};
use gkt_core::json::{Value, parse};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

const GITIGNORE: &str = "\
.env
.env.*
*.pem
*.key
*.p12
*.pfx
credentials*.json
*service-account*.json
secrets.json
.pypirc
.npmrc
id_rsa
id_ed25519
.tmp/
__pycache__/
*.log
.venv/
dist/
*.db
*.sqlite
*.sqlite3
.meta/
node_modules/
";

const STOPWATCH_GITIGNORE: &str = "\
.env
.env.*
*.pem
*.key
*.p12
*.pfx
credentials*.json
*service-account*.json
secrets.json
.pypirc
.npmrc
id_rsa
id_ed25519
watch_config.h
secrets.h
.tmp/
__pycache__/
*.log
.venv/
.pio/
*.bin
*.elf
*.uf2
node_modules/
";

/// A throwaway directory below Cargo's temporary directory.
struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gkt-gate-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary root");
        TempRoot(path)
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

fn clean_root(label: &str) -> TempRoot {
    let root = TempRoot::new(label);
    root.write(".gitignore", GITIGNORE);
    root.write("README.md", "# Fixture\n");
    root.write("src/app.js", "console.log(\"ok\");\n");
    root
}

fn options(root: &Path) -> GateOptions {
    GateOptions {
        root: root.to_path_buf(),
        profile: Profile::Webapp,
        fail_on: Severity::High,
        offline: true,
        out: None,
        json_out: None,
        sbom_out: None,
        release_version: None,
        commit: None,
        validate_sbom: false,
    }
}

fn read_report(path: &Path) -> Value {
    let text = fs::read_to_string(path).expect("read JSON report");
    parse(&text).expect("parse JSON report")
}

fn run_with_json(
    root: &Path,
    configure: impl FnOnce(&mut GateOptions),
) -> (gate::GateOutcome, Value) {
    let out = TempRoot::new("report");
    let json_path = out.path().join("report.json");
    let mut gate_options = options(root);
    gate_options.json_out = Some(json_path.clone());
    configure(&mut gate_options);
    let outcome = gate::run(&gate_options);
    let report = read_report(&json_path);
    (outcome, report)
}

fn pairs(items: &[(&str, Option<u64>)]) -> Vec<(String, Option<u64>)> {
    items
        .iter()
        .map(|(rule, line)| ((*rule).to_string(), *line))
        .collect()
}

fn findings_for(report: &Value, path: &str) -> Vec<(String, Option<u64>)> {
    report
        .get("findings")
        .and_then(Value::as_array)
        .expect("findings array")
        .iter()
        .filter(|item| item.get("path").and_then(Value::as_str) == Some(path))
        .map(|item| {
            (
                item.get("rule")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                item.get("line")
                    .and_then(Value::as_f64)
                    .map(|line| line as u64),
            )
        })
        .collect()
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn gkt(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_gkt"))
        .args(args)
        .output()
        .expect("run gkt")
}

#[test]
fn profile_and_threshold_choices_match_the_python_tool() {
    assert_eq!(Profile::parse("webapp"), Some(Profile::Webapp));
    assert_eq!(Profile::parse("stopwatch"), Some(Profile::Stopwatch));
    assert_eq!(Profile::parse("desktop"), None);
    assert_eq!(Profile::Webapp.as_str(), "webapp");
    assert_eq!(Profile::Stopwatch.as_str(), "stopwatch");

    let expected = [
        (Severity::Critical, "critical", "CRITICAL"),
        (Severity::High, "high", "HIGH"),
        (Severity::Medium, "medium", "MEDIUM"),
        (Severity::Low, "low", "LOW"),
    ];
    assert_eq!(Severity::ALL.len(), expected.len());
    for (rank, (severity, name, upper)) in expected.into_iter().enumerate() {
        assert_eq!(Severity::ALL[rank], severity);
        assert_eq!(severity.as_str(), name);
        assert_eq!(severity.upper(), upper);
        assert_eq!(severity.rank(), rank);
        assert_eq!(Severity::parse(name), Some(severity));
    }
    assert_eq!(Severity::parse("moderate"), None);
    assert_eq!(Severity::parse(""), None);
}

#[test]
fn a_clean_webapp_passes_with_the_python_console_line() {
    let root = clean_root("clean");
    let outcome = gate::run(&options(root.path()));
    assert_eq!(outcome.exit_code, 0);
    assert_eq!(
        outcome.stdout,
        "SECURITY GATE PASSED [webapp]: critical=0 high=0 medium=0 low=0 waived=0\n"
    );
    assert_eq!(outcome.stderr, "");
    let ending = if cfg!(windows) { "\r\n" } else { "\n" };
    assert_eq!(
        outcome.stdout_text(),
        format!("SECURITY GATE PASSED [webapp]: critical=0 high=0 medium=0 low=0 waived=0{ending}")
    );
    assert_eq!(outcome.stderr_text(), "");

    let output = Command::new(env!("CARGO_BIN_EXE_gkt"))
        .arg("gate")
        .arg("--root")
        .arg(root.path())
        .args(["--profile", "webapp", "--offline", "--fail-on", "high"])
        .output()
        .expect("run gkt gate");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        outcome.stdout_text()
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn the_command_line_defaults_to_the_current_directory_and_reports_bad_flags() {
    let root = clean_root("cli");
    let output = Command::new(env!("CARGO_BIN_EXE_gkt"))
        .current_dir(root.path())
        .args(["gate", "--offline"])
        .output()
        .expect("run gkt gate");
    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&output.stdout).starts_with(
            "SECURITY GATE PASSED [webapp]: critical=0 high=0 medium=0 low=0 waived=0"
        )
    );
    assert!(output.stderr.is_empty());

    let output = gkt(&["gate", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("Usage:\n"));
    assert!(stdout.contains("gkt gate [--root <dir>] [--profile webapp|stopwatch]"));
    assert!(output.stderr.is_empty());

    let cases: [(&[&str], &str); 5] = [
        (
            &["gate", "--profile", "desktop"],
            "gkt: invalid value for --profile: 'desktop' (expected webapp or stopwatch)\n",
        ),
        (
            &["gate", "--fail-on", "severe"],
            "gkt: invalid value for --fail-on: 'severe' (expected critical, high, medium or low)\n",
        ),
        (
            &["gate", "--unknown"],
            "gkt: unknown option '--unknown' for gate\n",
        ),
        (
            &["gate", "--offline=true"],
            "gkt: option '--offline' takes no value\n",
        ),
        (
            &["gate", "--validate-sbom=1"],
            "gkt: option '--validate-sbom' takes no value\n",
        ),
    ];
    for (args, prefix) in cases {
        let output = gkt(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.starts_with(prefix), "{args:?}: {stderr}");
        assert!(stderr.contains("Usage:\n"), "{args:?}");
    }
}

#[test]
fn missing_or_incomplete_gitignore_fails_with_the_python_summary() {
    let missing = TempRoot::new("missing-gitignore");
    missing.write("README.md", "# Fixture\n");
    let outcome = gate::run(&options(missing.path()));
    assert_eq!(outcome.exit_code, 1);
    assert_eq!(
        outcome.stdout,
        "SECURITY GATE FAILED [webapp]: critical=0 high=1 medium=0 low=0 waived=0\n  \
         [HIGH] gitignore.missing_file (.gitignore)\n"
    );
    assert_eq!(outcome.stderr, "");

    let partial = clean_root("partial-gitignore");
    partial.write(".gitignore", ".env\n");
    let (outcome, report) = run_with_json(partial.path(), |_| {});
    assert_eq!(outcome.exit_code, 1);
    assert_eq!(
        outcome.stdout.lines().next(),
        Some("SECURITY GATE FAILED [webapp]: critical=0 high=12 medium=10 low=0 waived=0")
    );
    assert_eq!(outcome.stdout.lines().count(), 13);
    assert!(!outcome.stdout.contains("gitignore.missing_runtime_pattern"));
    assert_eq!(report.get("passed").and_then(Value::as_bool), Some(false));
    assert_eq!(
        report
            .get("blocking_count")
            .and_then(Value::as_f64)
            .map(|count| count as u64),
        Some(12)
    );
    let gitignore = report.get("gitignore").expect("gitignore summary");
    assert_eq!(gitignore.get("exists").and_then(Value::as_bool), Some(true));
    let secret_patterns = strings(gitignore.get("missing_secret_patterns"));
    let runtime_patterns = strings(gitignore.get("missing_runtime_patterns"));
    assert_eq!(secret_patterns.len(), 12);
    assert_eq!(runtime_patterns.len(), 10);
    assert!(!secret_patterns.contains(&".env".to_string()));
    for expected in [".env.*", "*.pem", "id_ed25519"] {
        assert!(
            secret_patterns.contains(&expected.to_string()),
            "{expected}"
        );
    }
    for expected in ["dist/", ".venv/", "node_modules/"] {
        assert!(
            runtime_patterns.contains(&expected.to_string()),
            "{expected}"
        );
    }
    assert_eq!(
        findings_for(&report, ".gitignore")
            .into_iter()
            .filter(|(rule, _)| rule == "gitignore.missing_secret_pattern")
            .count(),
        12
    );
}

#[test]
fn credentials_audit_and_python_findings_follow_the_python_order() {
    let root = clean_root("credentials");
    let assignment = format!(
        "const {} = \"{}\";\n",
        concat!("API", "_KEY"),
        "abcdefghijklmnop"
    );
    root.write(
        "src/app.js",
        &format!("{assignment}fetch(\"https://user:pass1234@example.com/api\");\n"),
    );
    let token = format!("ghp_{}", "a".repeat(20));
    root.write("src/secret.txt", &format!("token: {token}\n"));
    root.write("secrets.json", "{}\n");
    root.write(
        "tools/danger.py",
        concat!(
            "def run(cmd, blob, code, x):\n",
            "    data = eval(x)\n",
            "    other = exec(code)\n",
            "    parsed = pickle.loads(blob)\n",
            "    subprocess.run(cmd, shell=True)\n",
            "    safe = eval(x)  # nosec\n",
            "    host = \"0.0.0.0\"\n",
        ),
    );

    let (outcome, report) = run_with_json(root.path(), |_| {});
    assert_eq!(outcome.exit_code, 1);
    assert_eq!(outcome.stderr, "");
    assert_eq!(
        outcome.stdout.lines().next(),
        Some("SECURITY GATE FAILED [webapp]: critical=4 high=5 medium=0 low=0 waived=0")
    );
    for expected in [
        "  [CRITICAL] audit.api_key_or_token (src/secret.txt:1)\n",
        "  [CRITICAL] credentials.forbidden_file (secrets.json)\n",
        "  [CRITICAL] credentials.hardcoded_assignment (src/app.js:1)\n",
        "  [CRITICAL] credentials.http_basic_auth_uri (src/app.js:2)\n",
        "  [HIGH] static.python.eval (tools/danger.py:2)\n",
        "  [HIGH] static.python.exec (tools/danger.py:3)\n",
        "  [HIGH] static.python.pickle_loads (tools/danger.py:4)\n",
        "  [HIGH] static.python.shell_true (tools/danger.py:5)\n",
        "  [HIGH] static.python.zero_bind (tools/danger.py:7)\n",
    ] {
        assert!(
            outcome.stdout.contains(expected),
            "missing {expected:?} in {:?}",
            outcome.stdout
        );
    }
    assert!(!outcome.stdout.contains("tools/danger.py:6"));

    assert_eq!(
        findings_for(&report, "src/app.js"),
        pairs(&[
            ("credentials.hardcoded_assignment", Some(1)),
            ("credentials.http_basic_auth_uri", Some(2)),
        ])
    );
    assert_eq!(
        findings_for(&report, "src/secret.txt"),
        pairs(&[("audit.api_key_or_token", Some(1))])
    );
    assert_eq!(
        findings_for(&report, "secrets.json"),
        pairs(&[("credentials.forbidden_file", None)])
    );
    assert_eq!(
        findings_for(&report, "tools/danger.py"),
        pairs(&[
            ("static.python.eval", Some(2)),
            ("static.python.exec", Some(3)),
            ("static.python.pickle_loads", Some(4)),
            ("static.python.shell_true", Some(5)),
            ("static.python.zero_bind", Some(7)),
        ])
    );
}

#[test]
fn python_ast_covers_nested_multiline_nosec_fstrings_and_syntax_errors() {
    let root = clean_root("python-ast");
    root.write(
        "tools/edges.py",
        concat!(
            "import subprocess\n",
            "\n",
            "exec(eval(x))\n",
            "subprocess.run(\n",
            "    \"cmd\",\n",
            "    shell=True,\n",
            ")\n",
            "eval(\n",
            "    x\n",
            ")  # nosec\n",
            "eval(x)  # nosec\n",
            "parser.eval(x)\n",
            "obj.exec(x)\n",
            "f\"{eval(f'{exec(x)}')} {subprocess.run('cmd', shell=True)}\"\n",
        ),
    );
    root.write("tools/broken.py", "def broken(:\n    host = \"0.0.0.0\"\n");
    root.write(
        "tools/unclosed.py",
        "x = \"unterminated\nhost = \"0.0.0.0\"\n",
    );

    let (outcome, report) = run_with_json(root.path(), |_| {});
    assert_eq!(outcome.exit_code, 1);
    assert_eq!(
        outcome.stdout.lines().next(),
        Some("SECURITY GATE FAILED [webapp]: critical=0 high=9 medium=0 low=0 waived=0")
    );
    assert_eq!(
        findings_for(&report, "tools/edges.py"),
        pairs(&[
            ("static.python.exec", Some(3)),
            ("static.python.shell_true", Some(4)),
            ("static.python.eval", Some(8)),
            ("static.python.eval", Some(12)),
            ("static.python.exec", Some(13)),
            ("static.python.eval", Some(3)),
            ("static.python.eval", Some(14)),
            ("static.python.shell_true", Some(14)),
            ("static.python.exec", Some(14)),
        ])
    );
    assert!(findings_for(&report, "tools/broken.py").is_empty());
    assert!(findings_for(&report, "tools/unclosed.py").is_empty());
}

#[test]
fn waivers_remove_findings_and_their_errors_are_reported() {
    let root = clean_root("waivers");
    root.write("site/app.js", "document.write(\"x\");\n");
    root.write(
        ".security-ignore.json",
        concat!(
            "[\n",
            "  {\"rule\": \"static.js.document_write\", \"path\": \"site/app.js\", ",
            "\"reason\": \"accepted\", \"expires_at\": \"2999-12-31\"},\n",
            "  {\"reason\": \"missing date\"},\n",
            "  {\"rule\": \"x\", \"expires_at\": \"not-a-date\", \"reason\": \"bad\"},\n",
            "  {\"rule\": \"never.matches\", \"reason\": \"info\", \"expires_at\": \"2000-01-01\"}\n",
            "]\n",
        ),
    );
    let out = TempRoot::new("waivers-out");
    let markdown = out.path().join("report.md");
    let json = out.path().join("report.json");
    let mut gate_options = options(root.path());
    gate_options.out = Some(markdown.clone());
    gate_options.json_out = Some(json.clone());
    let outcome = gate::run(&gate_options);

    assert_eq!(outcome.exit_code, 1);
    assert_eq!(outcome.stderr, "");
    assert_eq!(
        outcome.stdout,
        "SECURITY GATE FAILED [webapp]: critical=0 high=3 medium=0 low=0 waived=1\n  \
         [HIGH] waiver.missing_fields (.security-ignore.json)\n  \
         [HIGH] waiver.bad_date (.security-ignore.json)\n  \
         [HIGH] expired_security_waiver (.security-ignore.json)\n"
    );
    let report = read_report(&json);
    assert_eq!(
        report
            .get("findings")
            .and_then(Value::as_array)
            .map(|items| items.len()),
        Some(3)
    );
    let rules: Vec<String> = report
        .get("findings")
        .and_then(Value::as_array)
        .expect("findings")
        .iter()
        .map(|item| {
            item.get("rule")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    assert_eq!(
        rules,
        vec![
            "waiver.missing_fields",
            "waiver.bad_date",
            "expired_security_waiver",
        ]
    );
    let waived = report
        .get("waived")
        .and_then(Value::as_array)
        .expect("waived array");
    assert_eq!(waived.len(), 1);
    assert_eq!(
        waived[0].get("rule").and_then(Value::as_str),
        Some("static.js.document_write")
    );
    assert_eq!(
        waived[0].get("waiver_reason").and_then(Value::as_str),
        Some("accepted")
    );
    assert_eq!(
        waived[0].get("expires_at").and_then(Value::as_str),
        Some("2999-12-31")
    );
    let markdown_text = fs::read_to_string(&markdown).expect("markdown report");
    assert!(markdown_text.contains("## Waived Findings (`.security-ignore.json`)\n"));
    assert!(
        markdown_text.contains(
            "- `static.js.document_write:site/app.js:1` (expires `2999-12-31`): accepted\n"
        )
    );

    let shape = clean_root("waiver-shape");
    shape.write(".security-ignore.json", "{}\n");
    let (_, shape_report) = run_with_json(shape.path(), |_| {});
    assert_eq!(
        findings_for(&shape_report, ".security-ignore.json"),
        pairs(&[("waiver.invalid_shape", None)])
    );

    let broken = clean_root("waiver-json");
    broken.write(".security-ignore.json", "{");
    let (broken_outcome, broken_report) = run_with_json(broken.path(), |_| {});
    assert_eq!(broken_outcome.exit_code, 1);
    let finding = broken_report
        .get("findings")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .expect("waiver JSON finding");
    assert_eq!(
        finding.get("rule").and_then(Value::as_str),
        Some("waiver.invalid_json")
    );
    assert!(
        finding
            .get("message")
            .and_then(Value::as_str)
            .is_some_and(|message| message.contains(
                "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)"
            ))
    );
}

#[test]
fn sbom_is_written_validated_and_fails_on_an_incomplete_project() {
    let root = clean_root("sbom");
    root.write(
        "project-status.json",
        "{\"slug\": \"demo-app\", \"version\": \"v1.2.3\"}\n",
    );
    root.write(
        "package.json",
        "{\"dependencies\": {\"plain\": \"^2.0.0\"}}\n",
    );
    let out = TempRoot::new("sbom-out");
    let sbom_path = out.path().join("sbom.cdx.json");
    let mut gate_options = options(root.path());
    gate_options.sbom_out = Some(sbom_path.clone());
    gate_options.validate_sbom = true;
    gate_options.release_version = Some("v2.0.0".to_string());
    gate_options.commit = Some("deadbeef".to_string());
    let outcome = gate::run(&gate_options);

    assert_eq!(outcome.exit_code, 0);
    assert_eq!(outcome.stderr, "");
    assert_eq!(
        outcome.stdout,
        "SECURITY GATE PASSED [webapp]: critical=0 high=0 medium=0 low=0 waived=0\n"
    );
    let sbom = read_report(&sbom_path);
    assert_eq!(
        sbom.get("bomFormat").and_then(Value::as_str),
        Some("CycloneDX")
    );
    assert_eq!(sbom.get("specVersion").and_then(Value::as_str), Some("1.5"));
    assert!(
        sbom.get("serialNumber")
            .and_then(Value::as_str)
            .is_some_and(|serial| serial.starts_with("urn:uuid:"))
    );
    let component = sbom
        .get("metadata")
        .and_then(|metadata| metadata.get("component"))
        .expect("metadata component");
    assert_eq!(
        component.get("name").and_then(Value::as_str),
        Some("demo-app")
    );
    assert_eq!(
        component.get("version").and_then(Value::as_str),
        Some("2.0.0")
    );
    let properties: Vec<(&str, &str)> = component
        .get("properties")
        .and_then(Value::as_array)
        .expect("properties")
        .iter()
        .map(|property| {
            (
                property
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                property
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        properties,
        vec![
            ("webapp:profile", "webapp"),
            ("webapp:commit_sha", "deadbeef"),
            ("webapp:release_tag", "v2.0.0"),
        ]
    );
    let components = sbom
        .get("components")
        .and_then(Value::as_array)
        .expect("components");
    assert_eq!(components.len(), 1);
    assert_eq!(
        components[0].get("name").and_then(Value::as_str),
        Some("plain")
    );
    assert_eq!(
        components[0].get("version").and_then(Value::as_str),
        Some("^2.0.0")
    );
    assert_eq!(
        components[0].get("purl").and_then(Value::as_str),
        Some("pkg:npm/plain@2.0.0")
    );

    let incomplete = clean_root("sbom-incomplete");
    let invalid_out = TempRoot::new("sbom-invalid-out");
    let markdown = invalid_out.path().join("report.md");
    let json = invalid_out.path().join("report.json");
    let rejected_sbom = invalid_out.path().join("sbom.cdx.json");
    let mut invalid_options = options(incomplete.path());
    invalid_options.out = Some(markdown.clone());
    invalid_options.json_out = Some(json.clone());
    invalid_options.sbom_out = Some(rejected_sbom.clone());
    invalid_options.validate_sbom = true;
    let invalid = gate::run(&invalid_options);
    assert_eq!(invalid.exit_code, 1);
    assert_eq!(invalid.stdout, "");
    assert_eq!(
        invalid.stderr,
        "SBOM VALIDATION FAILED: metadata.component.version must be real release version, \
         got '0.0.0'; SBOM components list must be non-empty\n"
    );
    assert!(markdown.is_file());
    assert!(json.is_file());
    assert!(!rejected_sbom.exists());
    let report = read_report(&json);
    assert_eq!(report.get("passed").and_then(Value::as_bool), Some(true));
}

#[test]
fn workflow_and_stopwatch_profiles_produce_the_python_findings() {
    let webapp = clean_root("workflows");
    webapp.write(
        ".github/workflows/bad.yml",
        concat!(
            "name: Bad\n",
            "on:\n",
            "  pull_request_target:\n",
            "jobs:\n",
            "  test:\n",
            "    steps:\n",
            "      - run: echo \"${{ github.event.issue.title }}\"\n",
            "      - uses: actions/checkout@v4\n",
            "        with:\n",
            "          ref: ${{ github.event.pull_request.head.sha }}\n",
        ),
    );
    let (outcome, report) = run_with_json(webapp.path(), |_| {});
    assert_eq!(outcome.exit_code, 1);
    assert_eq!(
        outcome.stdout.lines().next(),
        Some("SECURITY GATE FAILED [webapp]: critical=1 high=1 medium=1 low=0 waived=0")
    );
    assert_eq!(
        findings_for(&report, ".github/workflows/bad.yml"),
        pairs(&[
            ("workflows.missing_permissions", None),
            ("workflows.pwn_request", None),
            ("workflows.script_injection", Some(7)),
        ])
    );
    assert!(
        outcome
            .stdout
            .contains("  [CRITICAL] workflows.pwn_request (.github/workflows/bad.yml)\n")
    );
    assert!(
        outcome
            .stdout
            .contains("  [HIGH] workflows.script_injection (.github/workflows/bad.yml:7)\n")
    );
    assert!(!outcome.stdout.contains("workflows.missing_permissions"));

    let stopwatch = TempRoot::new("stopwatch");
    stopwatch.write(".gitignore", STOPWATCH_GITIGNORE);
    stopwatch.write("README.md", "# Fixture\n");
    stopwatch.write(
        "02. Implementation/firmware/src/main.cpp",
        concat!(
            "#include <WebServer.h>\n",
            "void setup(WebServer &server) {\n",
            "  char buf[8];\n",
            "  strcpy(buf, \"x\");\n",
            "  server.on(\"/api/status\", [](){});\n",
            "  deserializeJson(doc, body);\n",
            "  doc[\"wifi_pass\"], buffer;\n",
            "}\n",
        ),
    );
    stopwatch.write(
        "quick-reference.html",
        "<html>\n<script src=\"https://cdn.example.com/app.js\"></script>\n</html>\n",
    );
    stopwatch.write(
        "companion/index.html",
        "<link href=\"http://127.0.0.1/x.css\" rel=\"stylesheet\">\n",
    );
    let (stopwatch_outcome, stopwatch_report) = run_with_json(stopwatch.path(), |options| {
        options.profile = Profile::Stopwatch;
    });
    assert_eq!(stopwatch_outcome.exit_code, 1);
    assert_eq!(
        stopwatch_outcome.stdout.lines().next(),
        Some("SECURITY GATE FAILED [stopwatch]: critical=0 high=5 medium=0 low=0 waived=0")
    );
    assert_eq!(
        findings_for(
            &stopwatch_report,
            "02. Implementation/firmware/src/main.cpp"
        ),
        pairs(&[
            ("static.c.unsafe_string_fn", Some(4)),
            ("static.stopwatch.unauthenticated_api", None),
            ("static.stopwatch.json_nesting_limit", None),
        ])
    );
    assert_eq!(
        findings_for(&stopwatch_report, "quick-reference.html"),
        pairs(&[("static.stopwatch.external_cdn_in_offline_ui", Some(2))])
    );
    assert_eq!(
        findings_for(&stopwatch_report, "companion/index.html"),
        pairs(&[("static.stopwatch.external_cdn_in_offline_ui", Some(1))])
    );
}

#[test]
fn webapp_static_js_and_bundle_checks_match_the_python_rules() {
    let root = clean_root("static-webapp");
    root.write(
        "site/app.js",
        concat!(
            "document.write(\"<b>x</b>\");\n",
            "el.innerHTML = `<b>${value}</b>`;\n",
            "document.write(\"plain\");\n",
        ),
    );
    root.write(
        "dist/bundle.html",
        concat!(
            "<html>\n",
            "<script src=\"https://cdn.example.com/x.js\"></script>\n",
            "<link href=\"http://cdn.example.com/y.css\">\n",
        ),
    );
    root.write(
        "dist/local.html",
        "<script src=\"http://127.0.0.1/x.js\"></script>\n",
    );

    let (outcome, report) = run_with_json(root.path(), |options| {
        options.fail_on = Severity::Low;
    });
    assert_eq!(outcome.exit_code, 1);
    assert_eq!(
        outcome.stdout.lines().next(),
        Some("SECURITY GATE FAILED [webapp]: critical=0 high=1 medium=3 low=0 waived=0")
    );
    assert_eq!(
        findings_for(&report, "site/app.js"),
        pairs(&[
            ("static.js.document_write", Some(1)),
            ("static.js.template_innerhtml", Some(2)),
            ("static.js.document_write", Some(3)),
        ])
    );
    assert_eq!(
        findings_for(&report, "dist/bundle.html"),
        pairs(&[("static.bundle.external_asset", Some(2))])
    );
    assert!(findings_for(&report, "dist/local.html").is_empty());
}

#[test]
fn markdown_and_json_reports_match_the_python_format() {
    let root = clean_root("report");
    root.write("site/app.js", "document.write(\"x\");\n");
    let out = TempRoot::new("report-out");
    let markdown = out.path().join("report.md");
    let json = out.path().join("report.json");
    let mut gate_options = options(root.path());
    gate_options.out = Some(markdown.clone());
    gate_options.json_out = Some(json.clone());
    let outcome = gate::run(&gate_options);

    assert_eq!(outcome.exit_code, 0);
    assert_eq!(
        outcome.stdout,
        "SECURITY GATE PASSED [webapp]: critical=0 high=0 medium=1 low=0 waived=0\n"
    );
    assert_eq!(outcome.stderr, "");

    let expected_markdown = concat!(
        "# Security Gate Report (PASSED)\n",
        "\n",
        "- **Profile**: `webapp` | **Fail threshold**: `high+` | **Mode**: `offline`\n",
        "- **Unwaived findings**: Critical `0` \u{b7} High `0` \u{b7} Medium `1` \u{b7} Low `0` (Waived: `0`)\n",
        "- **Credentials check**: `PASSED`\n",
        "- **`.gitignore` completeness & tracked-ignored verification**: `PASSED`\n",
        "\n",
        "## Findings\n",
        "\n",
        "| Severity | Rule | Location | Message | Remediation |\n",
        "| :--- | :--- | :--- | :--- | :--- |\n",
        "| **MEDIUM** | `static.js.document_write` | `site/app.js:1` | `document.write(...)` is unsafe DOM injection. | Use `textContent` or `createElement`. |\n",
    );
    assert_eq!(
        fs::read_to_string(&markdown).expect("markdown report"),
        expected_markdown
    );
    let expected_json = r#"{
  "profile": "webapp",
  "fail_on": "high",
  "offline": true,
  "passed": true,
  "counts": {
    "critical": 0,
    "high": 0,
    "medium": 1,
    "low": 0
  },
  "blocking_count": 0,
  "waived_count": 0,
  "gitignore": {
    "exists": true,
    "missing_secret_patterns": [],
    "missing_runtime_patterns": [],
    "tracked_ignored_files": []
  },
  "findings": [
    {
      "id": "static.js.document_write:site/app.js:1",
      "rule": "static.js.document_write",
      "severity": "medium",
      "path": "site/app.js",
      "line": 1,
      "message": "`document.write(...)` is unsafe DOM injection.",
      "remediation": "Use `textContent` or `createElement`."
    }
  ],
  "waived": []
}
"#;
    assert_eq!(
        fs::read_to_string(&json).expect("JSON report"),
        expected_json
    );
}

#[test]
fn credentials_password_class_matches_the_python_regex() {
    let root = clean_root("cred-class");
    root.write("app/angle.txt", "url = https://user:abcd<x@y.z\n");
    root.write("app/plain.txt", "url = https://user:abcdefgh@y.z\n");
    let (_, report) = run_with_json(root.path(), |_| {});
    assert_eq!(findings_for(&report, "app/angle.txt"), pairs(&[]));
    assert_eq!(
        findings_for(&report, "app/plain.txt"),
        pairs(&[("credentials.http_basic_auth_uri", Some(1))])
    );
}

#[test]
fn credentials_fallback_skips_the_directories_of_the_python_reference() {
    let root = clean_root("cred-skip-dirs");
    let uri = "url = https://user:abcdefgh@y.z\n";
    root.write("__pycache__/leak.txt", uri);
    root.write(".venv/leak.txt", uri);
    root.write("app/keep.txt", uri);
    let (_, report) = run_with_json(root.path(), |_| {});
    assert_eq!(findings_for(&report, "__pycache__/leak.txt"), pairs(&[]));
    assert_eq!(findings_for(&report, ".venv/leak.txt"), pairs(&[]));
    assert_eq!(
        findings_for(&report, "app/keep.txt"),
        pairs(&[("credentials.http_basic_auth_uri", Some(1))])
    );
}

#[test]
fn credentials_skip_files_that_resolve_outside_the_root() {
    let root = clean_root("cred-symlink");
    let outside = TempRoot::new("cred-symlink-outside");
    outside.write("leak.txt", "url = https://user:abcdefgh@y.z\n");
    let link = root.path().join("app/link.txt");
    fs::create_dir_all(link.parent().expect("link parent")).expect("parent directory");
    #[cfg(windows)]
    let created = std::os::windows::fs::symlink_file(outside.path().join("leak.txt"), &link);
    #[cfg(not(windows))]
    let created = std::os::unix::fs::symlink(outside.path().join("leak.txt"), &link);
    if created.is_err() {
        eprintln!("no symlink privilege on this machine; the case is not exercised here");
        return;
    }
    let (_, report) = run_with_json(root.path(), |_| {});
    assert_eq!(findings_for(&report, "app/link.txt"), pairs(&[]));
}
