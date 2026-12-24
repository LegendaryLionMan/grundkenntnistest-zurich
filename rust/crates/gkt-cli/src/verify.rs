//! Card verification against the official catalogue (port of
//! `verify_cards.py` and the extraction step of `extract_source.py`).
//!
//! The comparison is strict and position by position: every field of every
//! record is checked, nothing may move, and both sides must have the expected
//! number of records. The report uses the same wording as the Python tool.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gkt_pdf::{Document, Record, extract_source};

use crate::deck::{DeckRow, load_rows, parse_row};
use crate::sha256;
use crate::text::{Diff, canon, first_diff, key, words};

/// Number of records the verification expects on both sides by default.
pub const DEFAULT_EXPECT: usize = 350;
/// Default catalogue PDF, relative to the root directory.
pub const DEFAULT_PDF: &str = "source/grundkenntnistest-fragen.pdf";
/// Default deck directory, relative to the root directory.
pub const DEFAULT_DECK: &str = "src/data";
/// Default folder of the answer images, relative to the root directory.
pub const DEFAULT_IMAGES: &str = "src/assets/source";
/// Default approved SHA-256 list, relative to the root directory.
pub const DEFAULT_IMAGE_HASHES: &str = "04. Documentation/source-images.sha256";

const LETTERS: [char; 4] = ['a', 'b', 'c', 'd'];
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Paths and settings of one verification run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyOptions {
    /// The official question catalogue.
    pub pdf: PathBuf,
    /// Folder with the card data (`src/data`).
    pub deck: PathBuf,
    /// Number of records both sides must have; `0` only requires equal counts.
    pub expect: usize,
    /// Folder with the answer images of the picture questions.
    pub images: Option<PathBuf>,
    /// File with the approved SHA-256 values of those images.
    pub image_hashes: Option<PathBuf>,
}

impl VerifyOptions {
    /// The defaults of the repository, resolved below `root`.
    pub fn with_root(root: &Path) -> Self {
        VerifyOptions {
            pdf: root.join(DEFAULT_PDF),
            deck: root.join(DEFAULT_DECK),
            expect: DEFAULT_EXPECT,
            images: Some(root.join(DEFAULT_IMAGES)),
            image_hashes: Some(root.join(DEFAULT_IMAGE_HASHES)),
        }
    }
}

/// One deviation between the original and the card deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// A field differs (question/option text or punctuation-only difference).
    Field {
        /// `"text"` or `"format"`.
        kind: &'static str,
        card: usize,
        field: String,
        original: String,
        deck: String,
        diff: Option<Diff>,
    },
    /// An original record has no counterpart in the deck.
    Missing {
        source_n: usize,
        detail: String,
        opts: [String; 4],
        correct: Option<usize>,
    },
    /// Any other deviation: count, section, level, correct letter, image flag,
    /// extra row, image problem or unparsable row.
    Simple {
        kind: &'static str,
        card: usize,
        detail: String,
    },
}

impl Issue {
    /// Short kind label used in the report.
    pub fn kind(&self) -> &'static str {
        match self {
            Issue::Field { kind, .. } | Issue::Simple { kind, .. } => kind,
            Issue::Missing { .. } => "missing",
        }
    }

    /// Renders the issue exactly like the Python report (leading blank line,
    /// trailing newline).
    pub fn render(&self) -> String {
        match self {
            Issue::Field {
                card,
                field,
                original,
                deck,
                diff,
                ..
            } => {
                let mut out = format!(
                    "\n[Card {card}] {field}\n  Original : {original}\n  Card    : {deck}\n"
                );
                if let Some(diff) = diff {
                    out.push_str(&format!(
                        "  at pos {}: '{}' vs '{}'\n",
                        diff.pos, diff.src, diff.deck
                    ));
                }
                out
            }
            Issue::Missing {
                source_n,
                detail,
                opts,
                correct,
            } => {
                let mut out = format!("\n[MISSING - Original no. {source_n}] {detail}\n");
                for (index, option) in opts.iter().enumerate() {
                    if !option.is_empty() {
                        let letter = LETTERS.get(index).copied().unwrap_or('?');
                        out.push_str(&format!("    {letter}) {option}\n"));
                    }
                }
                out.push_str(&format!("    -> correct: {}\n", source_letter(*correct)));
                out
            }
            Issue::Simple { kind, card, detail } => {
                if *card == 0 {
                    format!("\n[{kind}] {detail}\n")
                } else {
                    format!("\n[{kind}] Card {card}: {detail}\n")
                }
            }
        }
    }
}

/// A picture-question option text that exists only on the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub card: usize,
    pub field: String,
    pub detail: String,
}

impl Note {
    /// Renders the note exactly like the Python report.
    pub fn render(&self) -> String {
        format!(
            "\n[NOTE Card {}] {}: in the original there is only an image here, no text.\n  Card addition: {}\n",
            self.card, self.field, self.detail
        )
    }
}

/// Result of one verification run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    pub original: usize,
    pub deck: usize,
    pub unparsable: usize,
    pub matched: usize,
    pub issues: Vec<Issue>,
    pub notes: Vec<Note>,
}

impl VerifyReport {
    /// `0` when there are no deviations, `1` otherwise.
    pub fn exit_code(&self) -> i32 {
        if self.issues.is_empty() { 0 } else { 1 }
    }

    /// Full report text in the shape of `verify_cards.py`, ending in a newline.
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("Original : {} records\n", self.original));
        if self.unparsable > 0 {
            out.push_str(&format!(
                "Cards   : {} rows  ({} unparsable)\n",
                self.deck, self.unparsable
            ));
        } else {
            out.push_str(&format!("Cards   : {} rows\n", self.deck));
        }
        out.push_str("Mode    : strict, position by position\n");
        out.push_str(&format!(
            "matched: {}/{}\n",
            self.matched,
            self.original.min(self.deck)
        ));
        out.push_str(&format!(
            "Deviations: {}  Notes: {}\n",
            self.issues.len(),
            self.notes.len()
        ));
        for issue in &self.issues {
            out.push_str(&issue.render());
        }
        for note in &self.notes {
            out.push_str(&note.render());
        }
        out
    }

    /// The console text of the report, with the platform line endings of
    /// Python's `print()`.
    pub fn render_text(&self) -> String {
        let text = self.render();
        if cfg!(windows) {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    }
}

/// Runs the catalogue extraction and the strict card comparison.
pub fn verify(options: &VerifyOptions) -> Result<VerifyReport, String> {
    let document = Document::open(&options.pdf).map_err(|error| {
        format!(
            "cannot open catalogue PDF {}: {error}",
            options.pdf.display()
        )
    })?;
    let source = extract_source(&document).map_err(|error| {
        format!(
            "cannot extract records from {}: {error}",
            options.pdf.display()
        )
    })?;
    let rows = load_rows(&options.deck)?;
    let deck: Vec<Option<DeckRow>> = rows.iter().map(|row| parse_row(row)).collect();
    let unparsable = deck.iter().filter(|row| row.is_none()).count();

    let mut issues = Vec::new();
    let mut notes = Vec::new();
    let mut matched = 0usize;

    if options.expect != 0 && (source.len() != options.expect || deck.len() != options.expect) {
        issues.push(Issue::Simple {
            kind: "count",
            card: 0,
            detail: format!(
                "expected {} records on both sides, original {}, cards {}",
                options.expect,
                source.len(),
                deck.len()
            ),
        });
    } else if source.len() != deck.len() {
        issues.push(Issue::Simple {
            kind: "count",
            card: 0,
            detail: format!(
                "original {} records, cards {} rows",
                source.len(),
                deck.len()
            ),
        });
    }

    let common = source.len().min(deck.len());
    for index in 0..common {
        compare(
            &source[index],
            deck[index].as_ref(),
            index + 1,
            &mut matched,
            &mut issues,
            &mut notes,
        );
    }
    for record in source.iter().skip(deck.len()) {
        issues.push(missing_issue(record));
    }
    for (index, row) in deck.iter().enumerate().skip(source.len()) {
        match row.as_ref() {
            Some(row) => issues.push(Issue::Simple {
                kind: "extra",
                card: index + 1,
                detail: canon(&row.question),
            }),
            None => issues.push(Issue::Simple {
                kind: "unparsable",
                card: index + 1,
                detail: "row is not parsable".to_string(),
            }),
        }
    }

    if let Some(images) = &options.images {
        issues.extend(check_images(
            images,
            options.image_hashes.as_deref(),
            &source,
        )?);
    }

    Ok(VerifyReport {
        original: source.len(),
        deck: deck.len(),
        unparsable,
        matched,
        issues,
        notes,
    })
}

fn compare(
    source: &Record,
    deck: Option<&DeckRow>,
    card: usize,
    matched: &mut usize,
    issues: &mut Vec<Issue>,
    notes: &mut Vec<Note>,
) {
    *matched += 1;
    let Some(deck) = deck else {
        issues.push(Issue::Simple {
            kind: "unparsable",
            card,
            detail: "row is not parsable".to_string(),
        });
        return;
    };

    if source.section != deck.section {
        issues.push(Issue::Simple {
            kind: "section",
            card,
            detail: format!("{} != Original {}", deck.section, source.section),
        });
    }
    if source.level != deck.level {
        issues.push(Issue::Simple {
            kind: "level",
            card,
            detail: format!("{} != Original {}", deck.level, source.level),
        });
    }
    let same_correct = match source.correct {
        Some(index) => i64::try_from(index).ok() == Some(deck.correct),
        None => false,
    };
    if !same_correct {
        let got = deck_letter(deck.correct);
        let want = source_letter(source.correct);
        issues.push(Issue::Simple {
            kind: "correct",
            card,
            detail: format!("Card {got} != Original {want}"),
        });
    }
    if source.img != deck.img {
        issues.push(Issue::Simple {
            kind: "imgflag",
            card,
            detail: format!(
                "Image question={}, Original={}",
                python_bool(deck.img),
                python_bool(source.img)
            ),
        });
    }
    // The question is checked for every card, picture questions included.
    check_field(issues, "Question", &source.q, &deck.question, card);
    if source.img {
        // Picture question: the original has no option text. Text the card
        // adds is only noted down.
        for (index, option) in deck.options.iter().enumerate() {
            if option.is_empty() {
                continue;
            }
            let canonical = canon(option);
            if !canonical.is_empty() {
                notes.push(Note {
                    card,
                    field: format!("Option {}", LETTERS[index]),
                    detail: canonical,
                });
            }
        }
        return;
    }
    for (index, letter) in LETTERS.iter().enumerate() {
        check_field(
            issues,
            &format!("Option {letter}"),
            &source.opts[index],
            &deck.options[index],
            card,
        );
    }
}

fn check_field(issues: &mut Vec<Issue>, label: &str, expected: &str, got: &str, card: usize) {
    if key(expected) == key(got) {
        // Words identical. Punctuation or formatting differences are still
        // reported: the assignment is word for word.
        let expected_canon = canon(expected);
        let got_canon = canon(got);
        if expected_canon != got_canon {
            issues.push(Issue::Field {
                kind: "format",
                card,
                field: label.to_string(),
                original: expected_canon,
                deck: got_canon,
                diff: None,
            });
        }
        return;
    }
    let expected_words = words(expected);
    let got_words = words(got);
    let diff = first_diff(&expected_words, &got_words);
    issues.push(Issue::Field {
        kind: "text",
        card,
        field: label.to_string(),
        original: canon(expected),
        deck: canon(got),
        diff,
    });
}

fn missing_issue(source: &Record) -> Issue {
    Issue::Missing {
        source_n: source.n,
        detail: canon(&source.q),
        opts: [
            canon(&source.opts[0]),
            canon(&source.opts[1]),
            canon(&source.opts[2]),
            canon(&source.opts[3]),
        ],
        correct: source.correct,
    }
}

fn check_images(
    folder: &Path,
    image_hashes: Option<&Path>,
    source: &[Record],
) -> Result<Vec<Issue>, String> {
    let mut approved: BTreeMap<String, String> = BTreeMap::new();
    if let Some(path) = image_hashes {
        let contents = fs::read_to_string(path)
            .map_err(|error| format!("cannot read image hash file {}: {error}", path.display()))?;
        for line in contents.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, digest) = match line.find(' ') {
                Some(position) => (&line[..position], &line[position + 1..]),
                None => (line, ""),
            };
            approved.insert(name.trim().to_string(), digest.trim().to_string());
        }
    }

    let mut issues = Vec::new();
    for record in source {
        if !record.img {
            continue;
        }
        let card = record.n;
        for letter in LETTERS {
            let name = format!("q{card:03}_{letter}.png");
            let path = folder.join(&name);
            if !path.exists() {
                issues.push(Issue::Simple {
                    kind: "image",
                    card,
                    detail: format!("answer image missing: {name}"),
                });
                continue;
            }
            let data = fs::read(&path)
                .map_err(|error| format!("cannot read answer image {}: {error}", path.display()))?;
            if data.get(..8) != Some(PNG_SIGNATURE.as_slice()) {
                issues.push(Issue::Simple {
                    kind: "image",
                    card,
                    detail: format!("{name} is not a PNG file"),
                });
                continue;
            }
            if !approved.is_empty() {
                let digest = sha256::digest_hex(&data);
                if approved.get(&name) != Some(&digest) {
                    issues.push(Issue::Simple {
                        kind: "image",
                        card,
                        detail: format!("{name} differs from the approved file (sha256 {digest})"),
                    });
                }
            }
        }
    }
    Ok(issues)
}

fn source_letter(index: Option<usize>) -> char {
    match index {
        Some(value) => LETTERS.get(value).copied().unwrap_or('?'),
        None => '?',
    }
}

fn deck_letter(index: i64) -> char {
    usize::try_from(index)
        .ok()
        .and_then(|value| LETTERS.get(value).copied())
        .unwrap_or('?')
}

fn python_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}
