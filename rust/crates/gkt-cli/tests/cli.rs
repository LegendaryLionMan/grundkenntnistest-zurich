//! Integration tests for `gkt verify` and `gkt content`.
//!
//! The negative tests copy the deck into a temporary root, break exactly one
//! thing and assert that the verification reports it and returns a non-zero
//! exit code.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}

fn repo_path(relative: &str) -> PathBuf {
    repo_root().join(relative)
}

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gkt-cli-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary root");
        TempRoot { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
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

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn copy_deck(root: &Path) -> PathBuf {
    let source = repo_path("src/data");
    let destination = root.join("src").join("data");
    fs::create_dir_all(&destination).expect("create deck directory");
    for entry in fs::read_dir(&source).expect("read deck directory") {
        let entry = entry.expect("deck entry");
        if entry.file_name().to_string_lossy().ends_with(".js") {
            fs::copy(entry.path(), destination.join(entry.file_name())).expect("copy deck file");
        }
    }
    destination
}

fn deck_files(deck_dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(deck_dir)
        .expect("read deck directory")
        .map(|entry| entry.expect("deck entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "js"))
        .collect();
    files.sort();
    files
}

/// Arguments for a verification run whose PDF, answer images and hash list
/// stay in the real repository while the deck comes from `root`.
fn verify_args(root: &Path) -> Vec<OsString> {
    vec![
        OsString::from("verify"),
        OsString::from("--root"),
        root.as_os_str().to_os_string(),
        OsString::from("--pdf"),
        repo_path("source/grundkenntnistest-fragen.pdf").into_os_string(),
        OsString::from("--images"),
        repo_path("src/assets/source").into_os_string(),
        OsString::from("--image-hashes"),
        repo_path("04. Documentation/source-images.sha256").into_os_string(),
    ]
}

fn first_file_with_rows(deck_dir: &Path) -> (PathBuf, String) {
    for path in deck_files(deck_dir) {
        let content = fs::read_to_string(&path).expect("read deck file");
        if content
            .lines()
            .any(|line| line.trim_start().starts_with('"'))
        {
            return (path, content);
        }
    }
    panic!("no deck file with rows");
}

fn last_file_with_rows(deck_dir: &Path) -> (PathBuf, String) {
    for path in deck_files(deck_dir).into_iter().rev() {
        let content = fs::read_to_string(&path).expect("read deck file");
        if content
            .lines()
            .any(|line| line.trim_start().starts_with('"'))
        {
            return (path, content);
        }
    }
    panic!("no deck file with rows");
}

fn row_position(lines: &[String]) -> usize {
    lines
        .iter()
        .position(|line| line.trim_start().starts_with('"'))
        .expect("row line")
}

fn join_lines(lines: &[String], original: &str) -> String {
    let mut out = lines.join("\n");
    if original.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn mutate_first_row(content: &str) -> (String, char, char) {
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    let position = row_position(&lines);
    let line = lines[position].trim().to_string();
    let has_comma = line.ends_with(',');
    let body = line.strip_suffix(',').unwrap_or(&line);
    let body = body.strip_prefix('"').unwrap_or(body);
    let body = body.strip_suffix('"').unwrap_or(body);
    let mut fields: Vec<String> = body.split('|').map(str::to_string).collect();
    assert!(fields.len() >= 8, "row has too few fields");
    let old_index: usize = fields[7].trim().parse().expect("correct index");
    let old_letter = "abcd".chars().nth(old_index).expect("valid index");
    let new_index = (old_index + 1) % 4;
    let new_letter = "abcd".chars().nth(new_index).expect("valid index");
    fields[7] = new_index.to_string();
    lines[position] = format!(
        "\"{}\"{}",
        fields.join("|"),
        if has_comma { "," } else { "" }
    );
    (join_lines(&lines, content), old_letter, new_letter)
}

fn remove_last_row(content: &str) -> String {
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    let position = lines
        .iter()
        .rposition(|line| line.trim_start().starts_with('"'))
        .expect("row line");
    lines.remove(position);
    join_lines(&lines, content)
}

fn duplicate_last_row(content: &str) -> String {
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    let position = lines
        .iter()
        .rposition(|line| line.trim_start().starts_with('"'))
        .expect("row line");
    let row = lines[position].trim().trim_end_matches(',').to_string();
    lines[position] = format!("{row},");
    lines.insert(position + 1, row);
    join_lines(&lines, content)
}

// ---------------------------------------------------------------------------
// gkt verify
// ---------------------------------------------------------------------------

#[test]
fn real_repository_passes_verification() {
    let root = repo_root();
    let output = run_gkt(["verify", "--root", root.to_str().expect("repo root")]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    let expected = "Original : 350 records\n\
         Cards   : 350 rows\n\
         Mode    : strict, position by position\n\
         matched: 350/350\n\
         Deviations: 0  Notes: 0\n";
    /* The Python tool prints with the line endings of the platform. */
    let expected = if cfg!(windows) {
        expected.replace('\n', "\r\n")
    } else {
        expected.to_string()
    };
    assert_eq!(stdout_of(&output), expected);
}

#[test]
fn the_report_text_uses_the_platform_line_endings() {
    let report = gkt_cli::verify::VerifyReport {
        original: 350,
        deck: 350,
        unparsable: 0,
        matched: 350,
        issues: Vec::new(),
        notes: Vec::new(),
    };
    let plain = report.render();
    assert!(plain.ends_with('\n'));
    let text = report.render_text();
    if cfg!(windows) {
        assert_eq!(text, plain.replace('\n', "\r\n"));
    } else {
        assert_eq!(text, plain);
    }
}

#[test]
fn changing_one_answer_is_reported() {
    let temp = TempRoot::new("change");
    let deck_dir = copy_deck(temp.path());
    let (path, content) = first_file_with_rows(&deck_dir);
    let (mutated, old_letter, new_letter) = mutate_first_row(&content);
    fs::write(&path, mutated).expect("write mutated deck file");

    let output = run_gkt(verify_args(temp.path()));
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}",
        stdout_of(&output)
    );
    let text = stdout_of(&output);
    assert!(text.contains("matched: 350/350"), "{text}");
    assert!(text.contains("Deviations: 1  Notes: 0"), "{text}");
    assert!(
        text.contains(&format!(
            "[correct] Card 1: Card {new_letter} != Original {old_letter}"
        )),
        "{text}"
    );
}

#[test]
fn removing_one_row_is_reported() {
    let temp = TempRoot::new("remove");
    let deck_dir = copy_deck(temp.path());
    let (path, content) = last_file_with_rows(&deck_dir);
    let mutated = remove_last_row(&content);
    fs::write(&path, mutated).expect("write mutated deck file");

    let output = run_gkt(verify_args(temp.path()));
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}",
        stdout_of(&output)
    );
    let text = stdout_of(&output);
    assert!(text.contains("Cards   : 349 rows"), "{text}");
    assert!(text.contains("matched: 349/349"), "{text}");
    assert!(text.contains("Deviations: 2  Notes: 0"), "{text}");
    assert!(
        text.contains("[count] expected 350 records on both sides, original 350, cards 349"),
        "{text}"
    );
    assert!(text.contains("[MISSING - Original no. 350]"), "{text}");
}

#[test]
fn duplicating_one_row_is_reported() {
    let temp = TempRoot::new("duplicate");
    let deck_dir = copy_deck(temp.path());
    let (path, content) = last_file_with_rows(&deck_dir);
    let mutated = duplicate_last_row(&content);
    fs::write(&path, mutated).expect("write mutated deck file");

    let output = run_gkt(verify_args(temp.path()));
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}",
        stdout_of(&output)
    );
    let text = stdout_of(&output);
    assert!(text.contains("Cards   : 351 rows"), "{text}");
    assert!(text.contains("matched: 350/350"), "{text}");
    assert!(text.contains("Deviations: 2  Notes: 0"), "{text}");
    assert!(
        text.contains("[count] expected 350 records on both sides, original 350, cards 351"),
        "{text}"
    );
    assert!(text.contains("[extra] Card 351: "), "{text}");
}

#[test]
fn wrong_image_hash_is_reported() {
    let temp = TempRoot::new("hash");
    let hash_source = repo_path("04. Documentation/source-images.sha256");
    let contents = fs::read_to_string(hash_source).expect("read hash file");
    let approved = "3dd942f8b7f171e804428f7b0fd530356b14257ce32920b6a97d45e46e3e6859";
    let changed = contents.replace(approved, &"0".repeat(64));
    assert_ne!(contents, changed, "hash entry not found");
    let hash_file = temp.path().join("hashes.sha256");
    fs::write(&hash_file, changed).expect("write hash file");

    let root = repo_root();
    let output = run_gkt([
        OsString::from("verify"),
        OsString::from("--root"),
        root.as_os_str().to_os_string(),
        OsString::from("--image-hashes"),
        hash_file.into_os_string(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}",
        stdout_of(&output)
    );
    let text = stdout_of(&output);
    assert!(text.contains("Deviations: 1  Notes: 0"), "{text}");
    assert!(
        text.contains("q055_a.png differs from the approved file (sha256 "),
        "{text}"
    );
}

// ---------------------------------------------------------------------------
// gkt content
// ---------------------------------------------------------------------------

#[test]
fn real_repository_passes_content_check() {
    let root = repo_root();
    let output = run_gkt(["content", "--root", root.to_str().expect("repo root")]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(
        stdout_of(&output),
        "Cards: 350, with background text: 350, without (declared): 0\n\
         Background texts: 207, used: 207, unused: 0\n\
         Banners: 350 of 350\n\
         Picture questions: 55, 110, 289 (12 answer images)\n\
         ok\n"
    );
}

fn build_content_root(root: &Path) {
    let source = repo_path("src");
    let destination = root.join("src");
    fs::create_dir_all(destination.join("data")).expect("create data directory");
    for entry in fs::read_dir(source.join("data")).expect("read data directory") {
        let entry = entry.expect("data entry");
        if entry.file_name().to_string_lossy().ends_with(".js") {
            fs::copy(
                entry.path(),
                destination.join("data").join(entry.file_name()),
            )
            .expect("copy data file");
        }
    }
    for name in ["explain.js", "img-desc.js"] {
        fs::copy(source.join(name), destination.join(name)).expect("copy source file");
    }
    let images = destination.join("assets").join("source");
    fs::create_dir_all(&images).expect("create image directory");
    for entry in fs::read_dir(source.join("assets").join("source")).expect("read image directory") {
        let entry = entry.expect("image entry");
        fs::copy(entry.path(), images.join(entry.file_name())).expect("copy image");
    }
    let banners = destination.join("assets").join("banners");
    fs::create_dir_all(&banners).expect("create banner directory");
    fs::copy(
        source.join("assets").join("banners").join("banner-001.jpg"),
        banners.join("banner-001.jpg"),
    )
    .expect("copy banner");

    let mut map = String::from("window.BANNERS = {\n");
    for id in 1..=350 {
        let comma = if id == 350 { "" } else { "," };
        map.push_str(&format!(
            "  \"{id}\": \"assets/banners/banner-001.jpg\"{comma}\n"
        ));
    }
    map.push_str("};\n");
    fs::write(destination.join("banners.js"), map).expect("write banner map");

    fs::create_dir_all(root.join("play")).expect("create play directory");
    fs::copy(
        repo_path("play").join("sw.js"),
        root.join("play").join("sw.js"),
    )
    .expect("copy service worker");
}

#[test]
fn content_check_uses_the_given_root_and_reports_problems() {
    let temp = TempRoot::new("content");
    build_content_root(temp.path());

    let output = run_gkt([
        "content",
        "--root",
        temp.path().to_str().expect("temp root"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert!(stdout_of(&output).ends_with("ok\n"));

    let sw_path = temp.path().join("play").join("sw.js");
    let sw = fs::read_to_string(&sw_path).expect("read service worker");
    let mutated = sw.replace(
        "'assets/source/q055_a.png'",
        "'assets/source/q055_missing.png'",
    );
    assert_ne!(sw, mutated, "service worker entry not found");
    fs::write(&sw_path, mutated).expect("write mutated service worker");

    let output = run_gkt([
        "content",
        "--root",
        temp.path().to_str().expect("temp root"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}",
        stdout_of(&output)
    );
    assert!(stdout_of(&output).contains("Picture questions: 55, 110, 289 (12 answer images)"));
    assert!(
        stderr_of(&output).contains(" - Service worker does not precache q055_a.png"),
        "stderr: {}",
        stderr_of(&output)
    );
}
