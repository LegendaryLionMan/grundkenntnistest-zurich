//! Integration tests for `gkt pdf` (the native port of `tools/pdfchk.py`).
//!
//! Synthetic PDFs keep the negative fixtures self-contained; the repository
//! print PDF is checked as well, both without images/render and with the full
//! checks.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

const PAGE_WIDTH: f64 = 197.04;
const PAGE_HEIGHT: f64 = 269.04;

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
            .join(format!("gkt-pdf-{label}-{}-{id}", std::process::id()));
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

fn run_gkt_in<I, S>(directory: &Path, args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    Command::new(env!("CARGO_BIN_EXE_gkt"))
        .current_dir(directory)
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

fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n")
}

const CARDS: usize = 350;

fn write_fixture_data(root: &Path) {
    let deck = root.join("src").join("data");
    fs::create_dir_all(&deck).expect("create deck directory");
    let mut lines = String::new();
    for number in 1..=CARDS {
        lines.push_str(&format!("\"1.1|BUND|Frage {number}?|a|b|c|d|0\",\n"));
    }
    fs::write(deck.join("01.js"), lines).expect("write deck");
    fs::write(
        root.join("src").join("explain.js"),
        "window.EXPLAIN = [\n/* 0 */ \"Wissen\"\n];\nwindow.EXPLAIN_CARD = {\n  1: 0\n};\n",
    )
    .expect("write explain");
}

fn pdf_string(line: &str) -> String {
    let mut out = String::new();
    for ch in line.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if (c as u32) >= 0x20 && (c as u32) <= 0x7e => out.push(c),
            c if (c as u32) < 0x100 => out.push_str(&format!("\\{:03o}", c as u32)),
            _ => out.push('?'),
        }
    }
    out
}

/// Builds a small classic-xref PDF with one text page per entry.
fn build_pdf(pages: &[(f64, f64, Vec<String>)]) -> Vec<u8> {
    build_pdf_with_extras(pages, &[])
}

/// Builds the small PDF with optional content appended to each page stream.
fn build_pdf_with_extras(pages: &[(f64, f64, Vec<String>)], extras: &[&str]) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(Vec::new()); // placeholder for the page tree
    let widths: Vec<String> = (32..=255).map(|_| "500".to_string()).collect();
    objects.push(
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
             /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 255 \
             /Widths [{}] >>",
            widths.join(" ")
        )
        .into_bytes(),
    );
    let mut kids = Vec::new();
    for (page_index, (width, height, lines)) in pages.iter().enumerate() {
        let page_id = objects.len() + 1;
        let content_id = page_id + 1;
        kids.push(format!("{page_id} 0 R"));
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .into_bytes(),
        );
        let mut content = String::new();
        for (index, line) in lines.iter().enumerate() {
            let y = height - 20.0 - index as f64 * 12.0;
            let escaped = pdf_string(line);
            content.push_str(&format!(
                "BT /F1 8 Tf 1 0 0 1 10 {y:.2} Tm ({escaped}) Tj ET\n"
            ));
        }
        if let Some(extra) = extras.get(page_index) {
            content.push_str(extra);
        }
        objects.push(
            format!(
                "<< /Length {} >>\nstream\n{content}endstream",
                content.len()
            )
            .into_bytes(),
        );
    }
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    )
    .into_bytes();

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = vec![0usize; objects.len() + 1];
    for (index, body) in objects.iter().enumerate() {
        offsets[index + 1] = out.len();
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn rules_page() -> Vec<String> {
    vec![
        "00".to_string(),
        "Spielanleitung".to_string(),
        "Kurz erklärt".to_string(),
        "Spielablauf".to_string(),
        "Karten mischen".to_string(),
        "Frage vorlesen".to_string(),
        "Umdrehen, prüfen".to_string(),
        "Richtig = 1 Punkt".to_string(),
        "Modi".to_string(),
        "Bereiche".to_string(),
    ]
}

fn front_page(number: usize) -> Vec<String> {
    vec![
        format!("{number:02} /{CARDS}"),
        "1.1".to_string(),
        "BUND".to_string(),
        format!("Frage {number}?"),
        "a".to_string(),
        "b".to_string(),
        "c".to_string(),
        "d".to_string(),
        "Grundkenntnistest".to_string(),
        "FRAGE".to_string(),
    ]
}

fn back_page(number: usize) -> Vec<String> {
    vec![
        format!("{number:02} /{CARDS}"),
        "1.1".to_string(),
        "BUND".to_string(),
        "a".to_string(),
        "Richtige Antwort".to_string(),
        "a".to_string(),
        "Hintergrund".to_string(),
        "Wissen".to_string(),
        "Grundkenntnistest".to_string(),
        "ANTWORT".to_string(),
    ]
}

fn rulesback_page() -> Vec<String> {
    vec![
        "Grundkenntnistest".to_string(),
        "Zürich".to_string(),
        "Kanton Zürich".to_string(),
        "Einbürgerungsverfahren".to_string(),
        format!("{CARDS} Fragen"),
    ]
}

fn standard_pages() -> Vec<(f64, f64, Vec<String>)> {
    let mut pages = vec![(PAGE_WIDTH, PAGE_HEIGHT, rules_page())];
    for number in 1..=CARDS {
        pages.push((PAGE_WIDTH, PAGE_HEIGHT, front_page(number)));
    }
    for number in 1..=CARDS {
        pages.push((PAGE_WIDTH, PAGE_HEIGHT, back_page(number)));
    }
    pages.push((PAGE_WIDTH, PAGE_HEIGHT, rulesback_page()));
    pages
}

fn write_pdf(root: &Path, name: &str, pages: &[(f64, f64, Vec<String>)]) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, build_pdf(pages)).expect("write pdf");
    path
}

fn report_text(path: &Path) -> String {
    fs::read_to_string(path).expect("read report")
}

#[test]
fn help_lists_the_pdf_command() {
    let output = run_gkt(["help"]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout_of(&output);
    assert!(text.contains("gkt pdf [pdf] [report.txt]"), "{text}");
    assert!(text.contains("pdf      Check the print PDF"), "{text}");
}

#[test]
fn synthetic_valid_pdf_matches_the_report_format() {
    let root = TempRoot::new("valid");
    write_fixture_data(root.path());
    write_pdf(root.path(), "deck.pdf", &standard_pages());

    let output = run_gkt_in(
        root.path(),
        ["pdf", "deck.pdf", "report.txt", "--root", "."],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stdout_of(&output));
    assert_eq!(stderr_of(&output), "");
    let report = normalized(&report_text(&root.path().join("report.txt")));
    let expected = "file: deck.pdf\n\
                    cards in src/data: 350\n\
                    pages: 702 (expected 702)\n\
                    page formats: 69.51 x 94.91 mm\n\
                    pages checked: 702\n\
                    ok\n";
    assert_eq!(report, expected);
    assert_eq!(normalized(&stdout_of(&output)), "written: report.txt\nok\n");
}

#[test]
fn wrong_page_size_is_reported() {
    let root = TempRoot::new("size");
    write_fixture_data(root.path());
    let mut pages = standard_pages();
    pages[1].0 = 200.0;
    pages[1].1 = 300.0;
    write_pdf(root.path(), "deck.pdf", &pages);

    let output = run_gkt_in(
        root.path(),
        [
            "pdf",
            "deck.pdf",
            "report.txt",
            "--root",
            ".",
            "--no-render",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr_of(&output), "");
    let report = normalized(&report_text(&root.path().join("report.txt")));
    assert!(
        report.contains("page 2 (front 1): format 70.56 x 105.83 mm instead of 69.5 x 94.9 mm"),
        "{report}"
    );
    assert!(
        report.contains("page formats: 69.51 x 94.91 mm, 70.56 x 105.83 mm"),
        "{report}"
    );
    assert!(report.contains("pages checked: 702\n"));
    let stdout = normalized(&stdout_of(&output));
    assert!(
        stdout.contains("PROBLEMS: 1 (see report.txt)\n"),
        "{stdout}"
    );
    assert!(
        stdout.contains(" - page 2 (front 1): format 70.56 x 105.83 mm instead of 69.5 x 94.9 mm"),
        "{stdout}"
    );
}

#[test]
fn missing_page_is_reported_and_only_the_plan_pages_are_checked() {
    let root = TempRoot::new("missing");
    write_fixture_data(root.path());
    let mut pages = standard_pages();
    pages.remove(2); // remove the back
    write_pdf(root.path(), "deck.pdf", &pages);

    let output = run_gkt_in(
        root.path(),
        [
            "pdf",
            "deck.pdf",
            "report.txt",
            "--root",
            ".",
            "--no-render",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let report = normalized(&report_text(&root.path().join("report.txt")));
    assert!(report.contains("pages: 701 (expected 702)\n"), "{report}");
    assert!(
        report.contains("Page count 701 instead of 702\n"),
        "{report}"
    );
    assert!(report.contains("pages checked: 701\n"), "{report}");
}

#[test]
fn blank_back_is_reported() {
    let root = TempRoot::new("blank");
    write_fixture_data(root.path());
    let mut pages = standard_pages();
    pages[351].2 = Vec::new();
    write_pdf(root.path(), "deck.pdf", &pages);

    let output = run_gkt_in(
        root.path(),
        [
            "pdf",
            "deck.pdf",
            "report.txt",
            "--root",
            ".",
            "--no-render",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let report = normalized(&report_text(&root.path().join("report.txt")));
    assert!(
        report.contains("page 352 (back 1): no card number in the first line\n"),
        "{report}"
    );
    assert!(
        report.contains("page 352 (back 1): footer GRUNDKENNTNISTEST missing\n"),
        "{report}"
    );
    assert!(
        report.contains("page 352 (back 1): side marker '' instead of ANTWORT\n"),
        "{report}"
    );
    assert!(
        report.contains("page 352 (back 1): correct letter a not found\n"),
        "{report}"
    );
    assert!(
        report.contains("page 352 (back 1): label missing: Richtige Antwort\n"),
        "{report}"
    );
    assert!(
        report.contains("page 352 (back 1): background text missing: Hintergrund\n"),
        "{report}"
    );
    assert!(
        report.contains("page 352 (back 1): background text missing: Wissen\n"),
        "{report}"
    );
}

#[test]
fn changed_text_and_wrong_marker_are_reported() {
    let root = TempRoot::new("changed");
    write_fixture_data(root.path());
    let mut pages = standard_pages();
    let front = &mut pages[1].2;
    let position = front
        .iter()
        .position(|line| line == "FRAGE")
        .expect("marker");
    front[position] = "ANTWORT".to_string();
    let option = front.iter().position(|line| line == "c").expect("option c");
    front[option] = "x".to_string();
    write_pdf(root.path(), "deck.pdf", &pages);

    let output = run_gkt_in(
        root.path(),
        [
            "pdf",
            "deck.pdf",
            "report.txt",
            "--root",
            ".",
            "--no-render",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let report = normalized(&report_text(&root.path().join("report.txt")));
    assert!(
        report.contains("page 2 (front 1): side marker 'ANTWORT' instead of FRAGE\n"),
        "{report}"
    );
    assert!(
        report.contains("page 2 (front 1): option letters ['a', 'b', 'd']\n"),
        "{report}"
    );
    assert!(
        report.contains("page 2 (front 1): option missing: c\n"),
        "{report}"
    );
}

#[test]
fn covered_text_is_reported_by_the_render_check() {
    let root = TempRoot::new("covered");
    write_fixture_data(root.path());
    let pages = standard_pages();
    // A white full-page fill appended after the text of page 1.
    let extras = ["1 1 1 rg 0 0 197.04 269.04 re f\n"];
    fs::write(
        root.path().join("deck.pdf"),
        build_pdf_with_extras(&pages, &extras),
    )
    .expect("write pdf");

    let output = run_gkt_in(
        root.path(),
        ["pdf", "deck.pdf", "report.txt", "--root", "."],
    );
    assert_eq!(output.status.code(), Some(1));
    let report = normalized(&report_text(&root.path().join("report.txt")));
    assert!(
        report.contains("pages with invisible text: 1\n"),
        "{report}"
    );
    assert!(
        report.contains("page 1: text without contrast (luminance range 0)\n"),
        "{report}"
    );
    assert!(
        report.contains("PROBLEMS:\n - page 1: text without contrast (luminance range 0)\n"),
        "{report}"
    );
}

#[test]
fn nested_report_directories_are_created() {
    let root = TempRoot::new("nested");
    write_fixture_data(root.path());
    write_pdf(root.path(), "deck.pdf", &standard_pages());
    let output = run_gkt_in(
        root.path(),
        [
            "pdf",
            "deck.pdf",
            "out/sub/report.txt",
            "--root",
            ".",
            "--no-render",
        ],
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(root.path().join("out/sub/report.txt").is_file());
}

#[test]
fn missing_pdf_fails_with_a_message_on_stderr() {
    let root = TempRoot::new("missing-pdf");
    write_fixture_data(root.path());
    let output = run_gkt_in(root.path(), ["pdf", "nope.pdf", "report.txt"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).starts_with("gkt pdf: "),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(stdout_of(&output), "");
}

#[test]
fn unknown_option_is_rejected() {
    let output = run_gkt(["pdf", "--bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).contains("unknown option '--bogus' for pdf"));
}

#[test]
fn default_report_goes_to_temp_and_default_pdf_is_used() {
    let root = TempRoot::new("defaults");
    let temp = root.path().join("temp");
    fs::create_dir_all(&temp).expect("create temp");
    let output = Command::new(env!("CARGO_BIN_EXE_gkt"))
        .current_dir(repo_root())
        .env("TEMP", &temp)
        .args(["pdf", "--no-images", "--no-render"])
        .output()
        .expect("run gkt");
    assert_eq!(output.status.code(), Some(0), "{}", stdout_of(&output));
    assert_eq!(stderr_of(&output), "");
    let report = temp.join("pdfchk.txt");
    assert!(report.is_file());
    let text = normalized(&report_text(&report));
    assert!(text.starts_with("file: print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf\n"));
    assert!(text.ends_with("pages checked: 702\nok\n"), "{text}");
    let written = format!("written: {}\nok\n", report.display());
    assert_eq!(normalized(&stdout_of(&output)), written);
}

fn run_real_pdf(extra: &[&str]) -> (TempRoot, Output, PathBuf) {
    let root = TempRoot::new("real");
    let report = root.path().join("report.txt");
    let mut args: Vec<OsString> = vec![
        OsString::from("pdf"),
        OsString::from("print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf"),
        report.clone().into_os_string(),
        OsString::from("--root"),
        repo_root().into_os_string(),
    ];
    for flag in extra {
        args.push(OsString::from(flag));
    }
    let output = Command::new(env!("CARGO_BIN_EXE_gkt"))
        .current_dir(repo_root())
        .args(&args)
        .output()
        .expect("run gkt pdf");
    (root, output, report)
}

#[test]
fn repository_pdf_passes_without_images_and_render() {
    let (_root, output, report) = run_real_pdf(&["--no-images", "--no-render"]);
    assert_eq!(output.status.code(), Some(0), "{}", stdout_of(&output));
    assert_eq!(stderr_of(&output), "");
    let text = normalized(&report_text(&report));
    let expected = "file: print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf\n\
                    cards in src/data: 350\n\
                    pages: 702 (expected 702)\n\
                    page formats: 69.51 x 94.91 mm\n\
                    pages checked: 702\n\
                    ok\n";
    assert_eq!(text, expected);
    let stdout = normalized(&stdout_of(&output));
    let written = format!("written: {}\nok\n", report.display());
    assert_eq!(stdout, written);
}

#[test]
fn repository_pdf_passes_with_images_and_render() {
    let (_root, output, report) = run_real_pdf(&[]);
    assert_eq!(output.status.code(), Some(0), "{}", stdout_of(&output));
    assert_eq!(stderr_of(&output), "");
    let text = normalized(&report_text(&report));
    assert!(text.ends_with("pages checked: 702\nok\n"), "{text}");
    assert!(!text.contains("pages with invisible text"), "{text}");
}
