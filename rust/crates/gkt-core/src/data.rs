//! Card data, background texts, banners and image descriptions.
//!
//! The deck rows, background texts and all German strings are kept verbatim:
//! nothing is trimmed, sorted or normalised, and source order is the card
//! identity. Two constructors fill [`Dataset`], one from the JavaScript
//! sources and one from the JSON wire format, and both build the same model.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::json::{self, Value};

/// Number of cards in the complete deck (cards 1 to 350).
pub const EXPECTED_CARD_COUNT: usize = 350;

/// Required number of cards per level.
pub const EXPECTED_LEVEL_COUNTS: [(&str, usize); 3] =
    [("BUND", 274), ("KANTON", 56), ("GEMEINDE", 20)];

/// Card numbers of the picture questions, in order.
pub const PICTURE_CARDS: [u32; 3] = [55, 110, 289];

/// A single quiz card.
///
/// `id` is the 1-based card number across the concatenated deck files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: u32,
    pub section: String,
    pub level: String,
    pub question: String,
    pub options: [String; 4],
    pub correct: usize,
    pub is_image: bool,
}

/// A background text table, the card-to-text mapping and the deliberate
/// exceptions.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Explain {
    pub texts: Vec<String>,
    pub card_map: BTreeMap<u32, usize>,
    pub skip: Vec<u32>,
}

impl Explain {
    /// Parses `window.EXPLAIN`, `window.EXPLAIN_CARD` and
    /// `window.EXPLAIN_SKIP` from `explain.js`.
    ///
    /// A mapping value of `null` is treated like a missing mapping, matching
    /// `window.explainForCard` in the browser.
    pub fn parse(source: &str) -> Result<Self, DataError> {
        let texts = parse_assignment(source, "window.EXPLAIN")?;
        let card_map = parse_assignment(source, "window.EXPLAIN_CARD")?;
        let skip = parse_assignment(source, "window.EXPLAIN_SKIP")?;
        Self::from_values(&texts, &card_map, &skip)
    }

    fn from_values(
        texts_value: &Value,
        card_map_value: &Value,
        skip_value: &Value,
    ) -> Result<Self, DataError> {
        let texts = as_string_array(texts_value, "explain")?;
        let entries = card_map_value.as_object().ok_or(DataError::InvalidType {
            field: "explainCard",
            expected: "object mapping card numbers to text indices",
        })?;
        let mut card_map = BTreeMap::new();
        for (key, value) in entries {
            let id = key
                .parse::<u32>()
                .map_err(|_| DataError::InvalidCardNumber { key: key.clone() })?;
            if matches!(value, Value::Null) {
                continue;
            }
            let index = value
                .as_usize()
                .ok_or(DataError::InvalidTextIndex { card: id })?;
            card_map.insert(id, index);
        }
        let skip = as_u32_array(skip_value, "explainSkip")?;
        Ok(Explain {
            texts,
            card_map,
            skip,
        })
    }

    /// Returns the background text for a card.
    ///
    /// Unmapped cards and mappings whose index points past the text table
    /// return `None`.
    pub fn for_card(&self, id: u32) -> Option<&str> {
        self.card_map
            .get(&id)
            .and_then(|index| self.texts.get(*index))
            .map(String::as_str)
    }
}

/// Banner image path per card number.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Banners {
    pub map: BTreeMap<u32, String>,
}

impl Banners {
    /// Parses `window.BANNERS` from `banners.js`.
    pub fn parse(source: &str) -> Result<Self, DataError> {
        let value = parse_assignment(source, "window.BANNERS")?;
        Self::from_value(&value)
    }

    fn from_value(value: &Value) -> Result<Self, DataError> {
        let entries = value.as_object().ok_or(DataError::InvalidType {
            field: "banners",
            expected: "object mapping card numbers to image paths",
        })?;
        let mut map = BTreeMap::new();
        for (key, value) in entries {
            let id = key
                .parse::<u32>()
                .map_err(|_| DataError::InvalidCardNumber { key: key.clone() })?;
            let path = value.as_str().ok_or(DataError::InvalidType {
                field: "banners",
                expected: "object mapping card numbers to image paths",
            })?;
            map.insert(id, path.to_string());
        }
        Ok(Banners { map })
    }

    /// Returns the banner path for a card.
    pub fn for_card(&self, id: u32) -> Option<&str> {
        self.map.get(&id).map(String::as_str)
    }
}

/// German descriptions of the four answer images of a picture question.
///
/// The array is ordered `a`, `b`, `c`, `d`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImgDesc {
    pub map: BTreeMap<u32, [String; 4]>,
}

impl ImgDesc {
    /// Parses `window.IMG_DESC` from `img-desc.js`.
    pub fn parse(source: &str) -> Result<Self, DataError> {
        let value = parse_assignment(source, "window.IMG_DESC")?;
        Self::from_value(&value)
    }

    fn from_value(value: &Value) -> Result<Self, DataError> {
        let entries = value.as_object().ok_or(DataError::InvalidType {
            field: "imgDesc",
            expected: "object mapping card numbers to {a, b, c, d} descriptions",
        })?;
        let mut map = BTreeMap::new();
        for (key, value) in entries {
            let id = key
                .parse::<u32>()
                .map_err(|_| DataError::InvalidCardNumber { key: key.clone() })?;
            let fields = value.as_object().ok_or(DataError::InvalidType {
                field: "imgDesc",
                expected: "object mapping card numbers to {a, b, c, d} descriptions",
            })?;
            let mut options: [String; 4] = Default::default();
            for (slot, name) in options.iter_mut().zip(["a", "b", "c", "d"]) {
                let text = fields
                    .iter()
                    .rev()
                    .find(|(field_name, _)| field_name == name)
                    .and_then(|(_, field_value)| field_value.as_str())
                    .ok_or(DataError::MissingImageDescription {
                        card: id,
                        option: name,
                    })?;
                *slot = text.to_string();
            }
            map.insert(id, options);
        }
        Ok(ImgDesc { map })
    }

    /// Returns the four descriptions for a picture question.
    pub fn for_card(&self, id: u32) -> Option<&[String; 4]> {
        self.map.get(&id)
    }
}

/// The complete application data set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dataset {
    pub deck: Vec<Card>,
    pub explain: Explain,
    pub banners: Banners,
    pub img_desc: ImgDesc,
}

impl Dataset {
    /// Builds the data set from the JavaScript sources in the given order.
    ///
    /// Every `(name, text)` entry is one deck file; rows are numbered 1-based
    /// across the concatenation of all files. `name` is informational only.
    pub fn from_sources(
        data_files: &[(&str, &str)],
        explain_js: &str,
        banners_js: &str,
        img_desc_js: &str,
    ) -> Result<Self, DataError> {
        let mut deck = Vec::new();
        for (_, text) in data_files {
            for row in parse_data_file(text) {
                let id = card_id_for_index(deck.len())?;
                deck.push(parse_row(&row, id)?);
            }
        }
        Ok(Dataset {
            deck,
            explain: Explain::parse(explain_js)?,
            banners: Banners::parse(banners_js)?,
            img_desc: ImgDesc::parse(img_desc_js)?,
        })
    }

    /// Builds the data set from the browser wire format.
    ///
    /// The document is an object with the fields `deck` (array of raw rows),
    /// `explain` (array of strings), `explainCard` (card number to zero-based
    /// text index), `explainSkip` (array of card numbers), `banners` (card
    /// number to path) and `imgDesc` (card number to `{a, b, c, d}`).
    pub fn from_json(source: &str) -> Result<Self, DataError> {
        let root = json::parse(source)?;
        if root.as_object().is_none() {
            return Err(DataError::InvalidType {
                field: "dataset",
                expected: "JSON object",
            });
        }
        let deck_value = required_field(&root, "deck")?;
        let explain_value = required_field(&root, "explain")?;
        let explain_card_value = required_field(&root, "explainCard")?;
        let explain_skip_value = required_field(&root, "explainSkip")?;
        let banners_value = required_field(&root, "banners")?;
        let img_desc_value = required_field(&root, "imgDesc")?;

        let rows = as_string_array(deck_value, "deck")?;
        let mut deck = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let id = card_id_for_index(index)?;
            deck.push(parse_row(row, id)?);
        }
        Ok(Dataset {
            deck,
            explain: Explain::from_values(explain_value, explain_card_value, explain_skip_value)?,
            banners: Banners::from_value(banners_value)?,
            img_desc: ImgDesc::from_value(img_desc_value)?,
        })
    }

    /// Checks the deck, the background texts, the banners and the picture
    /// questions. All problems are collected and returned together.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut problems = Vec::new();

        if self.deck.len() != EXPECTED_CARD_COUNT {
            problems.push(format!(
                "Deck has {} cards, expected {EXPECTED_CARD_COUNT}",
                self.deck.len()
            ));
        }

        let mut level_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for card in &self.deck {
            *level_counts.entry(card.level.as_str()).or_insert(0) += 1;
        }
        for (level, expected) in EXPECTED_LEVEL_COUNTS {
            let actual = level_counts.remove(level).unwrap_or(0);
            if actual != expected {
                problems.push(format!(
                    "Level {level}: {actual} cards, expected {expected}"
                ));
            }
        }
        for (level, actual) in level_counts {
            if actual != 0 {
                problems.push(format!("Level {level}: {actual} cards, expected 0"));
            }
        }

        let known_ids: BTreeSet<u32> = self.deck.iter().map(|card| card.id).collect();
        let skipped: BTreeSet<u32> = self.explain.skip.iter().copied().collect();
        let mut used_texts = BTreeSet::new();
        for card in &self.deck {
            match self.explain.card_map.get(&card.id) {
                Some(&index) => {
                    if skipped.contains(&card.id) {
                        problems.push(format!(
                            "Card {}: listed in EXPLAIN_SKIP but has a background text",
                            card.id
                        ));
                    }
                    match self.explain.texts.get(index) {
                        Some(text) if !text.trim().is_empty() => {
                            used_texts.insert(index);
                        }
                        Some(_) => problems.push(format!(
                            "Card {}: background text {index} is empty",
                            card.id
                        )),
                        None => {
                            let range = if self.explain.texts.is_empty() {
                                "the text table is empty".to_string()
                            } else {
                                format!("0..={}", self.explain.texts.len() - 1)
                            };
                            problems.push(format!(
                                "Card {}: background text index {index} points to nothing ({range})",
                                card.id
                            ));
                        }
                    }
                }
                None => {
                    if !skipped.contains(&card.id) {
                        problems.push(format!(
                            "Card {}: no background text and not listed in EXPLAIN_SKIP",
                            card.id
                        ));
                    }
                }
            }
        }
        for &id in &self.explain.skip {
            if !known_ids.contains(&id) {
                problems.push(format!("EXPLAIN_SKIP lists unknown card: {id}"));
            }
        }
        let unused: Vec<String> = self
            .explain
            .texts
            .iter()
            .enumerate()
            .filter(|(index, _)| !used_texts.contains(index))
            .map(|(index, _)| index.to_string())
            .collect();
        if !unused.is_empty() {
            problems.push(format!(
                "Background texts that no card uses: {}",
                unused.join(", ")
            ));
        }

        for card in &self.deck {
            match self.banners.for_card(card.id) {
                Some(path) if !path.is_empty() => {}
                _ => problems.push(format!("Card {}: no entry in banners.js", card.id)),
            }
        }

        let mut pictures = Vec::new();
        for card in &self.deck {
            if card.is_image {
                pictures.push(card.id);
                if card.options.iter().any(|option| !option.is_empty()) {
                    problems.push(format!(
                        "Card {}: picture question must have four empty option texts",
                        card.id
                    ));
                }
            }
        }
        if pictures.as_slice() != PICTURE_CARDS.as_slice() {
            let actual = pictures
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let expected = PICTURE_CARDS
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            problems.push(format!(
                "Picture questions are [{actual}], expected [{expected}]"
            ));
        }

        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }
}

/// Everything that can go wrong while reading the data sources or the wire
/// format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataError {
    /// The JSON document was malformed.
    Json(json::JsonError),
    /// A deck row did not have 8 or 9 pipe-separated fields.
    RowFieldCount { id: u32, fields: usize },
    /// The correct-answer index was not one of `0`, `1`, `2`, `3`.
    InvalidCorrectIndex { id: u32, value: String },
    /// The optional ninth field was present but not exactly `img`.
    InvalidImageMarker { id: u32, value: String },
    /// The deck has more rows than a `u32` id can represent.
    TooManyCards,
    /// A `window.*` assignment was not found in the JavaScript source.
    MissingAssignment { name: &'static str },
    /// A JavaScript literal in a source file did not parse.
    JavaScriptSyntax { offset: usize, detail: &'static str },
    /// A required field was missing from the JSON wire document.
    MissingField(&'static str),
    /// A field had the wrong type or shape.
    InvalidType {
        field: &'static str,
        expected: &'static str,
    },
    /// A mapping key was not a card number.
    InvalidCardNumber { key: String },
    /// A background-text index was not a non-negative integer.
    InvalidTextIndex { card: u32 },
    /// One of the four image descriptions was missing or not a string.
    MissingImageDescription { card: u32, option: &'static str },
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataError::Json(error) => write!(f, "invalid JSON: {error}"),
            DataError::RowFieldCount { id, fields } => {
                write!(f, "card {id}: row has {fields} fields, expected 8 or 9")
            }
            DataError::InvalidCorrectIndex { id, value } => {
                write!(
                    f,
                    "card {id}: correct answer index {value:?} is not one of 0, 1, 2, 3"
                )
            }
            DataError::InvalidImageMarker { id, value } => {
                write!(f, "card {id}: ninth field {value:?} is not \"img\"")
            }
            DataError::TooManyCards => {
                write!(f, "deck has more cards than a u32 id can hold")
            }
            DataError::MissingAssignment { name } => {
                write!(f, "source does not assign {name}")
            }
            DataError::JavaScriptSyntax { offset, detail } => {
                write!(f, "JavaScript literal at offset {offset}: {detail}")
            }
            DataError::MissingField(field) => {
                write!(f, "dataset JSON is missing the field {field:?}")
            }
            DataError::InvalidType { field, expected } => {
                write!(f, "field {field:?} must be {expected}")
            }
            DataError::InvalidCardNumber { key } => {
                write!(f, "invalid card number {key:?}")
            }
            DataError::InvalidTextIndex { card } => {
                write!(
                    f,
                    "card {card}: background text index is not a non-negative integer"
                )
            }
            DataError::MissingImageDescription { card, option } => {
                write!(
                    f,
                    "card {card}: image description for option {option:?} is missing or not a string"
                )
            }
        }
    }
}

impl std::error::Error for DataError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DataError::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<json::JsonError> for DataError {
    fn from(error: json::JsonError) -> Self {
        DataError::Json(error)
    }
}

/// Extracts the double-quoted row strings of a deck data file in source order.
///
/// Comments and all code outside string literals are ignored, so the quoted
/// format hint in `00-core.js` does not become a row. The current data files
/// contain no escapes; `\"` and `\\` (and `\'`) are decoded defensively so an
/// escaped quote cannot split a row or desynchronise the scanner. Any other
/// backslash sequence is kept verbatim. An unterminated string ends the scan
/// and returns the rows collected so far.
pub fn parse_data_file(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut rows = Vec::new();
    let mut pos = 0usize;
    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b'/' if bytes.get(pos + 1) == Some(&b'/') => {
                pos += 2;
                while let Some(&current) = bytes.get(pos) {
                    pos += 1;
                    if current == b'\n' {
                        break;
                    }
                }
            }
            b'/' if bytes.get(pos + 1) == Some(&b'*') => {
                pos += 2;
                while let Some(&current) = bytes.get(pos) {
                    if current == b'*' && bytes.get(pos + 1) == Some(&b'/') {
                        pos += 2;
                        break;
                    }
                    pos += 1;
                }
            }
            b'"' => match scan_js_string(text, pos) {
                Some((row, next)) => {
                    rows.push(row);
                    pos = next;
                }
                None => break,
            },
            _ => pos += 1,
        }
    }
    rows
}

/// Parses one deck row into a card.
///
/// The format is `section|level|question|a|b|c|d|correctIndex[|img]`. Fields
/// are split literally on `|` and kept verbatim; a row must have 8 fields, or
/// 9 fields whose last field is exactly `img`. `correctIndex` must be `0`, `1`,
/// `2` or `3`.
pub fn parse_row(row: &str, id: u32) -> Result<Card, DataError> {
    let fields: Vec<&str> = row.split('|').collect();
    if fields.len() != 8 && fields.len() != 9 {
        return Err(DataError::RowFieldCount {
            id,
            fields: fields.len(),
        });
    }
    let is_image = if fields.len() == 9 {
        if fields[8] != "img" {
            return Err(DataError::InvalidImageMarker {
                id,
                value: fields[8].to_string(),
            });
        }
        true
    } else {
        false
    };
    let correct = match fields[7] {
        "0" => 0,
        "1" => 1,
        "2" => 2,
        "3" => 3,
        other => {
            return Err(DataError::InvalidCorrectIndex {
                id,
                value: other.to_string(),
            });
        }
    };
    Ok(Card {
        id,
        section: fields[0].to_string(),
        level: fields[1].to_string(),
        question: fields[2].to_string(),
        options: [
            fields[3].to_string(),
            fields[4].to_string(),
            fields[5].to_string(),
            fields[6].to_string(),
        ],
        correct,
        is_image,
    })
}

fn card_id_for_index(index: usize) -> Result<u32, DataError> {
    let one_based = index.checked_add(1).ok_or(DataError::TooManyCards)?;
    u32::try_from(one_based).map_err(|_| DataError::TooManyCards)
}

fn required_field<'a>(root: &'a Value, name: &'static str) -> Result<&'a Value, DataError> {
    root.get(name).ok_or(DataError::MissingField(name))
}

fn as_string_array(value: &Value, field: &'static str) -> Result<Vec<String>, DataError> {
    let items = value.as_array().ok_or(DataError::InvalidType {
        field,
        expected: "array of strings",
    })?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let text = item.as_str().ok_or(DataError::InvalidType {
            field,
            expected: "array of strings",
        })?;
        out.push(text.to_string());
    }
    Ok(out)
}

fn as_u32_array(value: &Value, field: &'static str) -> Result<Vec<u32>, DataError> {
    let items = value.as_array().ok_or(DataError::InvalidType {
        field,
        expected: "array of non-negative integers",
    })?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let number = item.as_u32().ok_or(DataError::InvalidType {
            field,
            expected: "array of non-negative integers",
        })?;
        out.push(number);
    }
    Ok(out)
}

fn js_syntax(offset: usize, detail: &'static str) -> DataError {
    DataError::JavaScriptSyntax { offset, detail }
}

fn is_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

fn find_assignment(source: &str, name: &'static str) -> Result<usize, DataError> {
    let bytes = source.as_bytes();
    let mut from = 0usize;
    while let Some(relative) = source.get(from..).and_then(|rest| rest.find(name)) {
        let at = from + relative;
        let before_ok = at == 0
            || bytes
                .get(at - 1)
                .is_none_or(|byte| !is_identifier_byte(*byte));
        let after = at + name.len();
        let after_ok = bytes
            .get(after)
            .is_none_or(|byte| !is_identifier_byte(*byte) && *byte != b'.');
        if before_ok && after_ok {
            let candidate = skip_js_trivia(source, after);
            if let Some(next) = candidate.checked_add(1) {
                if bytes.get(candidate) == Some(&b'=') && bytes.get(next) != Some(&b'=') {
                    return Ok(next);
                }
            }
        }
        from = after;
    }
    Err(DataError::MissingAssignment { name })
}

fn parse_assignment(source: &str, name: &'static str) -> Result<Value, DataError> {
    let pos = find_assignment(source, name)?;
    let mut parser = JsParser::new(source, pos);
    parser.parse_value(0)
}

fn skip_js_trivia(source: &str, mut pos: usize) -> usize {
    let bytes = source.as_bytes();
    loop {
        match bytes.get(pos) {
            Some(byte) if byte.is_ascii_whitespace() => {
                pos += 1;
            }
            Some(b'/') if bytes.get(pos + 1) == Some(&b'/') => {
                pos += 2;
                while let Some(&byte) = bytes.get(pos) {
                    pos += 1;
                    if byte == b'\n' {
                        break;
                    }
                }
            }
            Some(b'/') if bytes.get(pos + 1) == Some(&b'*') => {
                pos += 2;
                loop {
                    match bytes.get(pos) {
                        Some(b'*') if bytes.get(pos + 1) == Some(&b'/') => {
                            pos += 2;
                            break;
                        }
                        Some(_) => pos += 1,
                        None => break,
                    }
                }
            }
            _ => return pos,
        }
    }
}

/// Scans a single- or double-quoted JavaScript string starting at `start`.
///
/// Returns the decoded text and the index just after the closing quote, or
/// `None` when the string is unterminated or starts on something other than a
/// quote. Only `\"`, `\'` and `\\` are decoded; other escapes stay verbatim.
fn scan_js_string(source: &str, start: usize) -> Option<(String, usize)> {
    let bytes = source.as_bytes();
    let quote = *bytes.get(start)?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let mut pos = start + 1;
    let mut segment_start = pos;
    let mut out = String::new();
    while let Some(&byte) = bytes.get(pos) {
        if byte == quote {
            out.push_str(source.get(segment_start..pos)?);
            return Some((out, pos + 1));
        }
        if byte == b'\\' {
            out.push_str(source.get(segment_start..pos)?);
            let escaped = source.get(pos + 1..)?.chars().next()?;
            match escaped {
                '"' | '\'' | '\\' => {
                    out.push(escaped);
                    pos += 1 + escaped.len_utf8();
                }
                _ => {
                    // Keep the backslash; the next loop copies the character
                    // behind it verbatim.
                    out.push('\\');
                    pos += 1;
                }
            }
            segment_start = pos;
            continue;
        }
        pos += 1;
    }
    None
}

struct JsParser<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsParser<'a> {
    fn new(source: &'a str, pos: usize) -> Self {
        JsParser {
            source,
            bytes: source.as_bytes(),
            pos,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_trivia(&mut self) {
        self.pos = skip_js_trivia(self.source, self.pos);
    }

    fn parse_value(&mut self, depth: usize) -> Result<Value, DataError> {
        self.skip_trivia();
        let byte = match self.peek() {
            Some(byte) => byte,
            None => return Err(js_syntax(self.pos, "unexpected end of literal")),
        };
        match byte {
            b'{' => self.parse_object(depth),
            b'[' => self.parse_array(depth),
            b'"' | b'\'' => self.parse_string().map(Value::String),
            b'-' | b'0'..=b'9' => self.parse_number().map(Value::Number),
            b't' if self.consume_word("true") => Ok(Value::Bool(true)),
            b'f' if self.consume_word("false") => Ok(Value::Bool(false)),
            b'n' if self.consume_word("null") => Ok(Value::Null),
            _ => Err(js_syntax(self.pos, "unexpected token in literal")),
        }
    }

    fn consume_word(&mut self, word: &str) -> bool {
        let bytes = word.as_bytes();
        let Some(end) = self.pos.checked_add(bytes.len()) else {
            return false;
        };
        if self.bytes.get(self.pos..end) == Some(bytes) {
            self.pos = end;
            true
        } else {
            false
        }
    }

    fn parse_string(&mut self) -> Result<String, DataError> {
        let start = self.pos;
        match scan_js_string(self.source, start) {
            Some((value, next)) => {
                self.pos = next;
                Ok(value)
            }
            None => Err(js_syntax(start, "unterminated string")),
        }
    }

    fn parse_number(&mut self) -> Result<f64, DataError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return Err(js_syntax(start, "invalid number"));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let fraction_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == fraction_start {
                return Err(js_syntax(start, "invalid number"));
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            let exponent_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exponent_start {
                return Err(js_syntax(start, "invalid number"));
            }
        }
        let text = self
            .source
            .get(start..self.pos)
            .ok_or_else(|| js_syntax(start, "invalid number"))?;
        let number: f64 = text
            .parse()
            .map_err(|_| js_syntax(start, "invalid number"))?;
        if !number.is_finite() {
            return Err(js_syntax(start, "number out of range"));
        }
        Ok(number)
    }

    fn parse_array(&mut self, depth: usize) -> Result<Value, DataError> {
        let child_depth = depth + 1;
        if child_depth > json::MAX_DEPTH {
            return Err(js_syntax(self.pos, "nesting too deep"));
        }
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_trivia();
            match self.peek() {
                None => return Err(js_syntax(self.pos, "unterminated array")),
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                Some(_) => {}
            }
            items.push(self.parse_value(child_depth)?);
            self.skip_trivia();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                None => return Err(js_syntax(self.pos, "unterminated array")),
                Some(_) => return Err(js_syntax(self.pos, "expected ',' or ']'")),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Value, DataError> {
        let child_depth = depth + 1;
        if child_depth > json::MAX_DEPTH {
            return Err(js_syntax(self.pos, "nesting too deep"));
        }
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        loop {
            self.skip_trivia();
            match self.peek() {
                None => return Err(js_syntax(self.pos, "unterminated object")),
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(entries));
                }
                Some(_) => {}
            }
            let key = self.parse_object_key()?;
            self.skip_trivia();
            match self.peek() {
                Some(b':') => self.pos += 1,
                None => return Err(js_syntax(self.pos, "expected ':'")),
                Some(_) => return Err(js_syntax(self.pos, "expected ':'")),
            }
            let value = self.parse_value(child_depth)?;
            entries.push((key, value));
            self.skip_trivia();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(entries));
                }
                None => return Err(js_syntax(self.pos, "unterminated object")),
                Some(_) => return Err(js_syntax(self.pos, "expected ',' or '}'")),
            }
        }
    }

    fn parse_object_key(&mut self) -> Result<String, DataError> {
        self.skip_trivia();
        match self.peek() {
            Some(b'"') | Some(b'\'') => self.parse_string(),
            Some(_) => {
                let start = self.pos;
                while let Some(byte) = self.peek() {
                    if byte.is_ascii_whitespace() || byte == b':' {
                        break;
                    }
                    if matches!(byte, b',' | b'}' | b']' | b'[' | b'{' | b'(' | b')') {
                        return Err(js_syntax(start, "expected object key"));
                    }
                    self.pos += 1;
                }
                if self.pos == start {
                    return Err(js_syntax(start, "expected object key"));
                }
                match self.source.get(start..self.pos) {
                    Some(key) => Ok(key.to_string()),
                    None => Err(js_syntax(start, "invalid object key")),
                }
            }
            None => Err(js_syntax(self.pos, "unexpected end of literal")),
        }
    }
}
