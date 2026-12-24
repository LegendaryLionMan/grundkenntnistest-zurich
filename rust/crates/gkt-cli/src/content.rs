//! Content check without a browser (port of `tools/check-content.mjs`).
//!
//! Checks that every card has a background text or is declared in
//! `EXPLAIN_SKIP`, that every background text is used, that every banner entry
//! exists on disk, that the twelve answer images of the picture questions are
//! complete PNG files with a description, and that the service worker
//! precaches them and the shipped fonts.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use gkt_core::data::{Banners, DataError, EXPECTED_CARD_COUNT, Explain, ImgDesc, parse_data_file};

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const LETTERS: [&str; 4] = ["a", "b", "c", "d"];
const FONTS: [&str; 4] = [
    "Poppins-600",
    "Poppins-800",
    "ZenKakuGothicNew-500",
    "ZenKakuGothicNew-700",
];

/// Result of one content check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentReport {
    pub deck_count: usize,
    pub with_text: usize,
    pub skip_count: usize,
    pub explain_count: usize,
    pub used_count: usize,
    pub unused_count: usize,
    pub banner_count: usize,
    pub pictures: Vec<usize>,
    pub answer_images: usize,
    pub problems: Vec<String>,
}

impl ContentReport {
    /// `0` when there are no problems, `1` otherwise.
    pub fn exit_code(&self) -> i32 {
        if self.problems.is_empty() { 0 } else { 1 }
    }

    /// The four summary lines of `check-content.mjs`, ending in a newline.
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "Cards: {}, with background text: {}, without (declared): {}\n",
            self.deck_count, self.with_text, self.skip_count
        ));
        out.push_str(&format!(
            "Background texts: {}, used: {}, unused: {}\n",
            self.explain_count, self.used_count, self.unused_count
        ));
        out.push_str(&format!(
            "Banners: {} of {}\n",
            self.banner_count, self.deck_count
        ));
        let picture_list = self
            .pictures
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!(
            "Picture questions: {picture_list} ({} answer images)\n",
            self.answer_images
        ));
        out
    }
}

/// Runs all content checks below `root` (the repository root).
pub fn check(root: &Path) -> Result<ContentReport, String> {
    let src_dir = root.join("src");
    let data_dir = src_dir.join("data");

    let rows = load_deck_rows(&data_dir)?;
    let explain_source = read_text(&src_dir.join("explain.js"))?;
    let banners_source = read_text(&src_dir.join("banners.js"))?;
    let img_desc_source = read_text(&src_dir.join("img-desc.js"))?;
    let sw_path = root.join("play").join("sw.js");
    let sw = read_text(&sw_path)?;

    let explain = parse_explain(&explain_source)?;
    let banners = parse_banners(&banners_source)?;

    let mut problems = Vec::new();
    let img_desc = match parse_img_desc(&img_desc_source)? {
        ImgDescResult::Parsed(desc) => Some(desc),
        ImgDescResult::MissingDescription { card, option } => {
            problems.push(format!(
                "Card {card}: no description for option {option} in img-desc.js"
            ));
            None
        }
    };

    let deck_count = rows.len();
    if deck_count != EXPECTED_CARD_COUNT {
        problems.push(format!(
            "Deck has {deck_count} cards, expected {EXPECTED_CARD_COUNT}"
        ));
    }

    // Background texts: complete coverage, every text used.
    let skip_set: BTreeSet<u32> = explain.skip.iter().copied().collect();
    let mut skip_order: Vec<u32> = Vec::new();
    for &id in &explain.skip {
        if !skip_order.contains(&id) {
            skip_order.push(id);
        }
    }
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut with_text = 0usize;
    for id in 1..=deck_count {
        let key = card_key(id);
        match explain.card_map.get(&key) {
            None => {
                if !skip_set.contains(&key) {
                    problems.push(format!(
                        "Card {id}: no background text and not listed in EXPLAIN_SKIP"
                    ));
                }
            }
            Some(&index) => {
                if skip_set.contains(&key) {
                    problems.push(format!(
                        "Card {id}: listed in EXPLAIN_SKIP but has a background text"
                    ));
                }
                with_text += 1;
                if index >= explain.texts.len() {
                    let last = explain.texts.len() as i64 - 1;
                    problems.push(format!(
                        "Card {id}: background text index {index} points to nothing (0..{last})"
                    ));
                    continue;
                }
                if explain.texts[index].trim().is_empty() {
                    problems.push(format!("Card {id}: background text {index} is empty"));
                }
                used.insert(index);
            }
        }
    }
    for &id in &skip_order {
        if id < 1 || id as usize > deck_count {
            problems.push(format!("EXPLAIN_SKIP lists an unknown card: {id}"));
        }
    }
    let unused: Vec<usize> = (0..explain.texts.len())
        .filter(|index| !used.contains(index))
        .collect();
    if !unused.is_empty() {
        let list = unused
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        problems.push(format!("Background texts that no card uses: {list}"));
    }

    // Banners.
    let mut banner_count = 0usize;
    for id in 1..=deck_count {
        match banners.for_card(card_key(id)) {
            Some(path) if !path.is_empty() => {
                banner_count += 1;
                if !src_dir.join(path).exists() {
                    problems.push(format!("Card {id}: banner file missing: {path}"));
                }
            }
            _ => problems.push(format!("Card {id}: no entry in banners.js")),
        }
    }

    // Picture questions: four complete images each, described and precached.
    let pictures: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.split('|').nth(8) == Some("img"))
        .map(|(index, _)| index + 1)
        .collect();
    let assets_source = src_dir.join("assets").join("source");
    let mut want: Vec<String> = Vec::new();
    for &n in &pictures {
        let set = img_desc
            .as_ref()
            .and_then(|desc| desc.for_card(card_key(n)));
        for (slot, letter) in LETTERS.iter().enumerate() {
            let name = format!("q{n:03}_{letter}.png");
            want.push(name.clone());
            let file = assets_source.join(&name);
            if !file.exists() {
                problems.push(format!("Card {n}: answer image missing: {name}"));
                continue;
            }
            let data = read_bytes(&file)?;
            if !is_complete_png(&data) {
                problems.push(format!("Card {n}: {name} is not a complete PNG file"));
            }
            if !sw.contains(&format!("'assets/source/{name}'")) {
                problems.push(format!("Service worker does not precache {name}"));
            }
            if img_desc.is_some() {
                let described = set
                    .and_then(|options| options.get(slot))
                    .is_some_and(|text| !text.trim().is_empty());
                if !described {
                    problems.push(format!(
                        "Card {n}: no description for option {letter} in img-desc.js"
                    ));
                }
            }
        }
    }

    let entries = fs::read_dir(&assets_source).map_err(|error| {
        format!(
            "cannot read answer image directory {}: {error}",
            assets_source.display()
        )
    })?;
    let mut have: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "cannot read answer image directory {}: {error}",
                assets_source.display()
            )
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().ends_with(".png") {
            have.push(name);
        }
    }
    have.sort();
    let extra: Vec<String> = have
        .into_iter()
        .filter(|name| !want.contains(name))
        .collect();
    if !extra.is_empty() {
        problems.push(format!(
            "Unexpected files in src/assets/source: {}",
            extra.join(", ")
        ));
    }

    for font in FONTS {
        if !sw.contains(&format!("'assets/fonts/{font}.woff2'")) {
            problems.push(format!("Service worker does not precache the font {font}"));
        }
    }
    if !sw.contains("'img-desc.js'") {
        problems.push("Service worker does not precache img-desc.js".to_string());
    }

    Ok(ContentReport {
        deck_count,
        with_text,
        skip_count: skip_set.len(),
        explain_count: explain.texts.len(),
        used_count: used.len(),
        unused_count: unused.len(),
        banner_count,
        pictures,
        answer_images: want.len(),
        problems,
    })
}

fn load_deck_rows(data_dir: &Path) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(data_dir)
        .map_err(|error| format!("cannot read data directory {}: {error}", data_dir.display()))?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!("cannot read data directory {}: {error}", data_dir.display())
        })?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.ends_with(".js") {
            names.push(name);
        }
    }
    names.sort();
    let mut rows = Vec::new();
    for name in names {
        let path = data_dir.join(&name);
        let source = read_text(&path)?;
        rows.extend(parse_data_file(&source));
    }
    Ok(rows)
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn card_key(id: usize) -> u32 {
    u32::try_from(id).unwrap_or(u32::MAX)
}

fn is_complete_png(data: &[u8]) -> bool {
    if data.get(..8) != Some(PNG_SIGNATURE.as_slice()) {
        return false;
    }
    let Some(start) = data.len().checked_sub(8) else {
        return false;
    };
    data.get(start..start + 4) == Some(b"IEND".as_slice())
}

fn parse_explain(source: &str) -> Result<Explain, String> {
    let mut patched = source.to_string();
    for _ in 0..3 {
        match Explain::parse(&patched) {
            Ok(explain) => return Ok(explain),
            Err(DataError::MissingAssignment { name }) => {
                let default = match name {
                    "window.EXPLAIN" => "[]",
                    "window.EXPLAIN_CARD" => "{}",
                    "window.EXPLAIN_SKIP" => "[]",
                    _ => {
                        return Err(format!(
                            "cannot parse explain.js: source does not assign {name}"
                        ));
                    }
                };
                patched.push_str(&format!("\n{name} = {default};\n"));
            }
            Err(error) => return Err(format!("cannot parse explain.js: {error}")),
        }
    }
    Err("cannot parse explain.js: missing assignments".to_string())
}

fn parse_banners(source: &str) -> Result<Banners, String> {
    let mut patched = source.to_string();
    for _ in 0..2 {
        match Banners::parse(&patched) {
            Ok(banners) => return Ok(banners),
            Err(DataError::MissingAssignment { name }) => {
                if name != "window.BANNERS" {
                    return Err(format!(
                        "cannot parse banners.js: source does not assign {name}"
                    ));
                }
                patched.push_str("\nwindow.BANNERS = {};\n");
            }
            Err(error) => return Err(format!("cannot parse banners.js: {error}")),
        }
    }
    Err("cannot parse banners.js: missing assignment".to_string())
}

enum ImgDescResult {
    Parsed(ImgDesc),
    MissingDescription { card: u32, option: &'static str },
}

fn parse_img_desc(source: &str) -> Result<ImgDescResult, String> {
    let mut patched = source.to_string();
    for _ in 0..2 {
        match ImgDesc::parse(&patched) {
            Ok(desc) => return Ok(ImgDescResult::Parsed(desc)),
            Err(DataError::MissingAssignment { name }) => {
                if name != "window.IMG_DESC" {
                    return Err(format!(
                        "cannot parse img-desc.js: source does not assign {name}"
                    ));
                }
                patched.push_str("\nwindow.IMG_DESC = {};\n");
            }
            Err(DataError::MissingImageDescription { card, option }) => {
                return Ok(ImgDescResult::MissingDescription { card, option });
            }
            Err(error) => return Err(format!("cannot parse img-desc.js: {error}")),
        }
    }
    Err("cannot parse img-desc.js: missing assignment".to_string())
}

#[cfg(test)]
mod tests {
    use super::is_complete_png;

    #[test]
    fn complete_png_needs_signature_and_iend_trailer() {
        let mut data = Vec::new();
        data.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        data.extend_from_slice(b"payload");
        data.extend_from_slice(b"IEND");
        data.extend_from_slice(b"\x00\x00\x00\x00");
        assert!(is_complete_png(&data));
        data.truncate(data.len() - 4);
        assert!(!is_complete_png(&data));
        assert!(!is_complete_png(b"short"));
    }
}
