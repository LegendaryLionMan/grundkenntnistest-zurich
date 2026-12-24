//! The contract of `gkt docs`, the port of `tools/check_documentation.py`.
//!
//! Every fixture is assembled at run time in a temporary directory outside the
//! repository. The expected output was captured from the Python reference on
//! the same fixture.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use gkt_cli::docs;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gkt-docs-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary root");
        TempRoot { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, relative: &str, content: &str) {
        self.write_bytes(relative, content.as_bytes());
    }

    fn write_bytes(&self, relative: &str, content: &[u8]) {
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

/// The platform line endings of Python's `print()` on the same system.
fn platform_text(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

fn run_gkt<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    Command::new(env!("CARGO_BIN_EXE_gkt"))
        .args(args)
        .output()
        .expect("run gkt")
}

fn run_docs(root: &Path, flags: &[&str]) -> Output {
    let mut args: Vec<OsString> = vec![
        OsString::from("docs"),
        OsString::from("--root"),
        root.as_os_str().to_os_string(),
    ];
    args.extend(flags.iter().map(OsString::from));
    run_gkt(args)
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The failing report of the deterministic check, as Python prints it.
fn failed(errors: &[&str]) -> String {
    let mut out = format!("DOCUMENTATION CHECK FAILED ({} error(s)):\n", errors.len());
    for error in errors {
        out.push_str(&format!("  - {error}\n"));
    }
    platform_text(&out)
}

/// The JSON report of the deterministic check, as `json.dumps(..., indent=2)` prints it.
fn errors_json(errors: &[&str]) -> String {
    let mut out = String::from("{\n  \"errors\": [");
    if errors.is_empty() {
        out.push_str("]\n}\n");
        return platform_text(&out);
    }
    out.push('\n');
    let items: Vec<String> = errors
        .iter()
        .map(|error| format!("    \"{error}\""))
        .collect();
    out.push_str(&items.join(",\n"));
    out.push_str("\n  ]\n}\n");
    platform_text(&out)
}

const PASS_MESSAGE: &str = "DOCUMENTATION CHECK PASSED: 0 broken links/anchors, missing text equivalents, or external offline assets.\n";

const GUIDE: &str = r#"# Target Title

## Foo

### Foo

## Heading with `code` and [link](https://example.com) and <b>tag</b>

## Übung & Größe (Test): 100%

## C#

## Grüße – Test

```md
# Not A Heading
```
"#;

const README: &str = r#"# Readme

## Links

[ok](GUIDE.md)
[missing](NOPE.md)
[bad anchor](GUIDE.md#missing-section)
[valid](GUIDE.md#foo-1)
[case](GUIDE.md#Foo)
[self](#links)
[dist](dist/nope.md)
[.tmp](.tmp/nope.md)
[title](GUIDE.md "Title")
[bad title](GUIDE.md 'Title')
[outer [inner](GUIDE.md)](missing-outer.md)
`[code](missing-code.md)` and [real](missing-real.md)
[sub](sub/other.md#other)
[sub bad](sub/other.md#nope)
[unicode](GUIDE.md#grüße--test)
[encoded](missing%20file.md)

## Images

![ok](img.png)
![](img.png)
![alt](missing.png)
![alt](missing b.png)
![alt](missing.png "title")
![alt](missing.png 'title')
![alt](http://example.com/x.png)
![alt](<img.png>)
![a'b](no-such.png)
![ä](fehlend.png)

## HTML images

<img src="img.png" alt="ok">
<img src="img.png">
<img alt="ok" src="missing.png">
<IMG ALT="" SRC=unquoted.png>
<img src="img.png" alt="x">
<img src="img.png" alt="a &amp; b">
"#;

const OTHER: &str = r#"# Other

[back](../README.md#links)
[broken](../missing.md)
"#;

const DUP: &str = r#"## Dup
## Dup
### Dup

[A](#dup) [B](#dup-1) [C](#dup-2) [D](#dup-3)
"#;

fn links_fixture() -> TempRoot {
    let temp = TempRoot::new("links");
    temp.write("GUIDE.md", GUIDE);
    temp.write("README.md", README);
    temp.write("sub/other.md", OTHER);
    temp.write("dup.md", DUP);
    temp.write("crlf.md", "# CRLF\r\n\r\n[bad](nope.md)\r\n");
    temp.write_bytes("badutf.md", b"# Bad \xff\n\n![x](nope.png)\n");
    temp.write("UPPER.MD", "[upper](nope.md)\n");
    temp.write_bytes("img.png", b"PNG");
    temp.write("dist/ignored.md", "[x](missing.md)\n");
    temp.write("node_modules/skip.md", "[x](missing.md)\n");
    temp
}

#[test]
fn broken_links_images_and_anchors_match_python() {
    let temp = links_fixture();
    let output = run_docs(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");

    // Python sorts `Path` objects with `PurePath._str_normcase`: lower-cased on
    // Windows and case-sensitive elsewhere.
    let readme_errors = [
        "README.md:6 -> missing NOPE.md",
        "README.md:7 -> missing anchor #missing-section in GUIDE.md",
        "README.md:9 -> missing anchor #Foo in GUIDE.md",
        "README.md:16 -> missing missing-real.md",
        "README.md:18 -> missing anchor #nope in other.md",
        "README.md:20 -> missing missing%20file.md",
        "README.md:25: image 'img.png' is missing alt text.",
        "README.md:26: missing local image missing.png",
        "README.md:28: missing local image missing.png",
        "README.md:31: HTML <img> (no src) is missing non-empty alt text.",
        "README.md:32: missing local image no-such.png",
        "README.md:33: missing local image fehlend.png",
        "README.md:38: HTML <img> img.png is missing non-empty alt text.",
        "README.md:39: missing local HTML image missing.png",
        "README.md:40: HTML <img> (no src) is missing non-empty alt text.",
    ];
    let short_errors = [
        "badutf.md:3: missing local image nope.png",
        "crlf.md:3 -> missing nope.md",
        "dup.md:5 -> missing anchor #dup-3 in dup.md",
    ];
    let other_errors = ["sub/other.md:4 -> missing ../missing.md"];
    let mut errors: Vec<&str> = if cfg!(windows) {
        short_errors
            .iter()
            .chain(readme_errors.iter())
            .chain(other_errors.iter())
            .copied()
            .collect()
    } else {
        readme_errors
            .iter()
            .chain(short_errors.iter())
            .chain(other_errors.iter())
            .copied()
            .collect()
    };
    // `Path.rglob("*.md")` matches the extension case-insensitively on Windows.
    if cfg!(windows) {
        errors.push("UPPER.MD:1 -> missing nope.md");
    }
    assert_eq!(stderr_of(&output), failed(&errors));

    let output = run_docs(temp.path(), &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr_of(&output), "");
    assert_eq!(stdout_of(&output), errors_json(&errors));
}

const MERMAID_BAD: &str = r#"# Flow

```mermaid
flowchart LR
  A --> B
```

## Next
"#;

const MERMAID_GOOD: &str = r#"## Diagram

```mermaid
graph TD
  A --> B
```

| A | B |
|---|---|
| x | y |

## Next
"#;

const MERMAID_FILTERED: &str = r#"## Only

```mermaid
graph TD
  A --> B
```

<!-- a comment -->

|---|---|

### Next
"#;

const MERMAID_TWO: &str = r#"# One

```mermaid
graph TD
A
```

# Two

```mermaid
graph TD
B
```

Step text.

## End
"#;

const MERMAID_UNCLOSED: &str = r#"# Open

```mermaid
graph TD
A
"#;

const MERMAID_PLAIN: &str = r#"# Plain

```text
not a mermaid block
```

Text.
"#;

const MERMAID_AFTER: &str = r#"## Section

```mermaid
graph TD
A
```
Text right after the fence.
"#;

const MERMAID_QUIRK: &str = r#"# Quirk

```text
```mermaid
graph TD
A
```
```
"#;

#[test]
fn mermaid_blocks_need_a_written_text_equivalent() {
    let temp = TempRoot::new("mermaid");
    temp.write("bad.md", MERMAID_BAD);
    temp.write("good.md", MERMAID_GOOD);
    temp.write("filtered.md", MERMAID_FILTERED);
    temp.write("twoblocks.md", MERMAID_TWO);
    temp.write("unclosed.md", MERMAID_UNCLOSED);
    temp.write("plain.md", MERMAID_PLAIN);
    temp.write("after-fence.md", MERMAID_AFTER);
    temp.write("non-mermaid-fence-quirk.md", MERMAID_QUIRK);

    let output = run_docs(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        failed(&[
            "bad.md:3: Mermaid block lacks a nearby written text equivalent.",
            "filtered.md:3: Mermaid block lacks a nearby written text equivalent.",
            "non-mermaid-fence-quirk.md:4: Mermaid block lacks a nearby written text equivalent.",
            "twoblocks.md:3: Mermaid block lacks a nearby written text equivalent.",
        ])
    );
}

const HTML_INDEX: &str = r#"<!doctype html>
<html lang="de-CH">
<head>
<link rel="stylesheet" href="https://cdn.example.com/a.css">
<link rel="stylesheet" href="game.css">
<style>
  .x { background: url("missing-bg.png"); }
</style>
<script src="https://cdn.example.com/app.js"></script>
<script>
  var markup = "<img src='inside-script.png'>";
</script>
</head>
<body>
<a href="https://github.com/example/repo">External link is fine</a>
<a href="page.html#section">Page</a>
<a href="//cdn.example.com/also.css">Protocol relative link</a>
<img src="assets/logo.png" alt="Logo">
<img src="assets/logo.png">
<IMG SRC="assets/missing.png" ALT="">
<img src="data:image/png;base64,AAAA" alt="Inline">
<img src="https://cdn.example.com/pic.png" alt="Remote">
<img src="//cdn.example.com/pic2.png" alt="Remote protocol relative">
<img src="assets/logo%20space.png" alt="Encoded">
<img src=assets/unquoted.png alt=Unquoted>
<img alt="x" src="assets/logo.png"
     data-note="multi-line tag">
<svg viewBox="0 0 10 10"></svg>
<svg aria-label="Logo" viewBox="0 0 10 10"><rect/></svg>
<svg aria-labelledby="t"><title id="t">T</title></svg>
<svg aria-hidden="true"><circle/></svg>
<span aria-hidden="true"><svg></svg></span>
<div role="presentation"><svg></svg></div>
<figure><figcaption>Caption</figcaption><svg></svg></figure>
<figure><svg></svg></figure>
<figure><figcaption>Caption</figcaption></figure><svg></svg>
<svg><title>Named title</title></svg>
<svg><title>   </title></svg>
<!-- <img src="commented.png"> -->
<!--> <img src="after-abrupt-comment.png"> -->
<textarea><img src="in-textarea.png"></textarea>
<img src="assets/after-textarea.png" alt="After">
<link rel="icon" href="assets/missing-icon.png">
<a href="C:/drive.png">Drive</a>
<img src="C:/drive-image.png" alt="Drive image">
<svg><title>&#32;</title></svg>
<svg aria-hidden="&#116;rue"><rect/></svg>
</body>
</html>
"#;

const HTML_PAGE: &str = r#"<html><body>
<img src="assets/logo.png" alt="ok">
<img src="assets/missing.png" alt="ok">
<a href="page.html">Self</a>
</body></html>
"#;

const HTML_INNER: &str = r#"<html><body>
<img src="../assets/logo.png" alt="ok">
<img src="../assets/not-there.png" alt="missing">
<img src="assets/root.png" alt="root fallback">
<a href="missing-doc.html">missing doc</a>
</body></html>
"#;

#[test]
fn site_html_checks_match_python() {
    let temp = TempRoot::new("html");
    temp.write("site/index.html", HTML_INDEX);
    temp.write("site/game.css", "body { color: #000; }\n");
    temp.write_bytes("site/assets/logo.png", b"PNGLOGO");
    temp.write_bytes("site/assets/logo space.png", b"PNGSPACE");
    temp.write("site/page.html", HTML_PAGE);
    temp.write("site/sub/inner.html", HTML_INNER);
    temp.write_bytes("assets/root.png", b"PNGROOT");
    temp.write("site/node_modules/skip.html", "<img src=\"nope.png\">\n");

    let output = run_docs(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        failed(&[
            "site/index.html:19: <img> is missing non-empty alt text.",
            "site/index.html:20: <img> is missing non-empty alt text.",
            "site/index.html:28: <svg> needs aria-label, aria-labelledby, <title>, aria-hidden, or <figcaption>.",
            "site/index.html:35: <svg> needs aria-label, aria-labelledby, <title>, aria-hidden, or <figcaption>.",
            "site/index.html:36: <svg> needs aria-label, aria-labelledby, <title>, aria-hidden, or <figcaption>.",
            "site/index.html:38: <svg> needs aria-label, aria-labelledby, <title>, aria-hidden, or <figcaption>.",
            "site/index.html:46: <svg> needs aria-label, aria-labelledby, <title>, aria-hidden, or <figcaption>.",
            "site/index.html:4: external asset forbidden in offline HTML: https://cdn.example.com/a.css",
            "site/index.html:9: external asset forbidden in offline HTML: https://cdn.example.com/app.js",
            "site/index.html:20: missing referenced local file assets/missing.png",
            "site/index.html:22: external asset forbidden in offline HTML: https://cdn.example.com/pic.png",
            "site/index.html:23: external asset forbidden in offline HTML: //cdn.example.com/pic2.png",
            "site/index.html:25: missing referenced local file assets/unquoted.png",
            "site/index.html:42: missing referenced local file assets/after-textarea.png",
            "site/index.html:43: missing referenced local file assets/missing-icon.png",
            "site/index.html:45: external asset forbidden in offline HTML: C:/drive-image.png",
            "site/page.html:3: missing referenced local file assets/missing.png",
            "site/sub/inner.html:3: missing referenced local file ../assets/not-there.png",
            "site/sub/inner.html:5: missing referenced local file missing-doc.html",
        ])
    );
}

fn advisory_fixture() -> TempRoot {
    let temp = TempRoot::new("advisory");
    temp.write(
        "GUIDE.md",
        &format!(
            "---\nname: guide\ndescription: {}.\n---\n\n{}",
            "word ".repeat(35),
            r#"# Guide

This is a short paragraph with seven sentences. It has ten words every time. Another sentence follows here. This one is also quite short. And one more sentence now. The sixth sentence ends here. The seventh sentence finishes it.

This paragraph contains one sentence that is deliberately long with many extra words inserted again and again and again and again and again and again and again and again and again and again and again and again and again now.

1. First step with many stepword tokens EXTRA_STEP
2. Short step.
3. Short step.
4. Short step.
5. Short step.
6. Short step.
7. Extra step.

- A bullet item that is written by the tool.
* Another bullet that is used by the system.

The report is written by the script.

## Table

| Column | Value |
|---|---|
| a | b |

```text
The file is written by the tool inside a fence.
```

A link with `inline code` and [a link text](https://example.com/path) and <span>html tag</span> and **bold** text is being written by the tool.

<!-- project-bug-log -->
This line after the marker is written by the tool and must be ignored.
"#
        )
        .replace("EXTRA_STEP", &format!("{}extra.", "stepword ".repeat(22))),
    );
    temp.write(
        "CHANGELOG.md",
        "# Changelog\n\nThe file is written by the tool.\n",
    );
    temp.write(
        "steps.md",
        r#"# Steps

1. Short step.
2. Short step.

3. Short step.
4. Short step.
5. Short step.
6. Short step.
7. Short step.

| a | b |
|---|---|
| 1 | 2 |

8. Short step.
9. Short step.

Paragraph breaks the streak.

1. Short step.
2. Short step.
3. Short step.
4. Short step.
5. Short step.
6. Short step.

- Bullet breaks the streak.
1. Short step.
"#,
    );
    temp.write(
        "inline.md",
        r#"# Inline

The `code span with many words that is very long indeed and keeps going on and on` is tokenised here.

The [linked text that is very long and keeps going on and on and on and on and on and on and on and on and on](https://example.com) ends here.

The **bold** _italic_ ~~strike~~ text is short.
"#,
    );
    temp.write(
        "sub/deep/notes.md",
        "# Notes\n\nThe file is written by the tool.\n",
    );
    temp
}

#[test]
fn advisory_review_matches_python() {
    let temp = advisory_fixture();
    let output = run_docs(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout_of(&output), platform_text(PASS_MESSAGE));
    assert_eq!(stderr_of(&output), "");

    let output = run_docs(temp.path(), &["--advisory"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr_of(&output), "");
    let expected = platform_text(
        "### Documentation Advisory Review (10 suggestion(s))\n\
         - `GUIDE.md:8` (`advisory.paragraph_too_long`): Paragraph has 7 sentences / 39 words (target <= 6 sentences, <= 90 words).\n\
         - `GUIDE.md:10` (`advisory.sentence_too_long`): Descriptive sentence has 40 words (target <= 25).\n\
         - `GUIDE.md:12` (`advisory.step_too_long`): Instruction step has 29 words (target <= 20).\n\
         - `GUIDE.md:12` (`advisory.procedure_too_long`): Numbered procedure has 7 consecutive steps (target <= 6).\n\
         - `GUIDE.md:20` (`advisory.passive_voice`): Consider active voice.\n\
         - `GUIDE.md:21` (`advisory.passive_voice`): Consider active voice.\n\
         - `GUIDE.md:23` (`advisory.passive_voice`): Consider active voice.\n\
         - `inline.md:5` (`advisory.sentence_too_long`): Descriptive sentence has 30 words (target <= 25).\n\
         - `steps.md:3` (`advisory.procedure_too_long`): Numbered procedure has 9 consecutive steps (target <= 6).\n\
         - `sub/deep/notes.md:3` (`advisory.passive_voice`): Consider active voice.\n",
    );
    assert_eq!(stdout_of(&output), expected);

    let output = run_docs(temp.path(), &["--advisory", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr_of(&output), "");
    let expected = platform_text(
        r#"{
  "advisory": [
    {
      "path": "GUIDE.md",
      "line": 8,
      "rule": "advisory.paragraph_too_long",
      "message": "Paragraph has 7 sentences / 39 words (target <= 6 sentences, <= 90 words)."
    },
    {
      "path": "GUIDE.md",
      "line": 10,
      "rule": "advisory.sentence_too_long",
      "message": "Descriptive sentence has 40 words (target <= 25)."
    },
    {
      "path": "GUIDE.md",
      "line": 12,
      "rule": "advisory.step_too_long",
      "message": "Instruction step has 29 words (target <= 20)."
    },
    {
      "path": "GUIDE.md",
      "line": 12,
      "rule": "advisory.procedure_too_long",
      "message": "Numbered procedure has 7 consecutive steps (target <= 6)."
    },
    {
      "path": "GUIDE.md",
      "line": 20,
      "rule": "advisory.passive_voice",
      "message": "Consider active voice."
    },
    {
      "path": "GUIDE.md",
      "line": 21,
      "rule": "advisory.passive_voice",
      "message": "Consider active voice."
    },
    {
      "path": "GUIDE.md",
      "line": 23,
      "rule": "advisory.passive_voice",
      "message": "Consider active voice."
    },
    {
      "path": "inline.md",
      "line": 5,
      "rule": "advisory.sentence_too_long",
      "message": "Descriptive sentence has 30 words (target <= 25)."
    },
    {
      "path": "steps.md",
      "line": 3,
      "rule": "advisory.procedure_too_long",
      "message": "Numbered procedure has 9 consecutive steps (target <= 6)."
    },
    {
      "path": "sub/deep/notes.md",
      "line": 3,
      "rule": "advisory.passive_voice",
      "message": "Consider active voice."
    }
  ]
}
"#,
    );
    assert_eq!(stdout_of(&output), expected);
}

#[test]
fn advisory_output_is_truncated_after_sixty() {
    let temp = TempRoot::new("truncation");
    let mut many = String::new();
    for index in 1..=65 {
        many.push_str(&format!("- Item {index} is written by the tool.\n"));
    }
    temp.write("many.md", &many);

    let output = run_docs(temp.path(), &["--advisory"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr_of(&output), "");
    let mut expected = String::from("### Documentation Advisory Review (65 suggestion(s))\n");
    for index in 1..=60 {
        expected.push_str(&format!(
            "- `many.md:{index}` (`advisory.passive_voice`): Consider active voice.\n"
        ));
    }
    expected.push_str("- ... and 5 more suggestion(s).\n");
    assert_eq!(stdout_of(&output), platform_text(&expected));
}

#[test]
fn empty_root_modes_match_python() {
    let temp = TempRoot::new("empty");

    let output = run_docs(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout_of(&output), platform_text(PASS_MESSAGE));
    assert_eq!(stderr_of(&output), "");

    let output = run_docs(temp.path(), &["--json"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout_of(&output), errors_json(&[]));
    assert_eq!(stderr_of(&output), "");

    let output = run_docs(temp.path(), &["--advisory"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text("### Documentation Advisory Review (0 suggestion(s))\n")
    );
    assert_eq!(stderr_of(&output), "");

    let output = run_docs(temp.path(), &["--advisory", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout_of(&output),
        platform_text("{\n  \"advisory\": []\n}\n")
    );
    assert_eq!(stderr_of(&output), "");
}

#[test]
fn real_repository_passes_the_documentation_check() {
    let root = repo_root();
    let output = run_docs(&root, &[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(stdout_of(&output), platform_text(PASS_MESSAGE));
    assert_eq!(stderr_of(&output), "");

    let output = run_docs(&root, &["--json"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout_of(&output), errors_json(&[]));
    assert_eq!(stderr_of(&output), "");

    let output = run_docs(&root, &["--advisory"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr_of(&output), "");
    assert!(
        stdout_of(&output).starts_with("### Documentation Advisory Review ("),
        "stdout: {}",
        stdout_of(&output)
    );
}

#[test]
fn anchor_slugs_follow_github() {
    let slugs = docs::github_anchor_slugs(
        "# Title #\n# C#\n## Heading with `code` and [link](x.md) and <b>tag</b>\n\
         ## Übung & Größe (Test): 100%\n## Foo\n## Foo\n### Foo\n\
         ```md\n# Not A Heading\n```\n#\tTabbed\n####### Seven\n# \n",
    );
    for expected in [
        "title",
        "c",
        "heading-with-code-and-link-and-tag",
        "übung--größe-test-100",
        "foo",
        "foo-1",
        "foo-2",
        "tabbed",
    ] {
        assert!(slugs.contains(expected), "missing slug {expected}");
    }
    assert!(!slugs.contains("not-a-heading"));
    assert!(!slugs.contains("seven"));
    assert_eq!(slugs.len(), 8);
}

#[test]
fn command_line_help_and_bad_flags() {
    let output = run_gkt(["docs", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = stdout_of(&output);
    assert!(stdout.contains("gkt docs [--root <dir>] [--advisory] [--json]"));
    assert_eq!(stderr_of(&output), "");

    let cases: [(&[&str], &str); 5] = [
        (
            &["docs", "--unknown"],
            "gkt: unknown option '--unknown' for docs\n",
        ),
        (
            &["docs", "--advisory=true"],
            "gkt: option '--advisory' takes no value\n",
        ),
        (
            &["docs", "--json=1"],
            "gkt: option '--json' takes no value\n",
        ),
        (&["docs", "--root"], "gkt: missing value for --root\n"),
        (
            &["docs", "positional"],
            "gkt: unexpected argument 'positional'\n",
        ),
    ];
    for (args, prefix) in cases {
        let output = run_gkt(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(stdout_of(&output), "", "{args:?}");
        let stderr = stderr_of(&output);
        assert!(stderr.starts_with(prefix), "{args:?}: {stderr}");
    }
}
