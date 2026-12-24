//! Application state, filters, sheet order, numbering and autofit policy.

use std::collections::BTreeSet;
use std::fmt;

use gkt_core::data::{DataError, Dataset};
use gkt_core::json::{self, JsonError, Value};

use crate::event::Event;
use crate::host::{Host, NodeKey, NodeKind};
use crate::markup;
use crate::query;

/// Smallest factor the autofit may write; below it the text is no longer
/// legible.
pub const MIN_FIT: f64 = 0.55;
/// Step subtracted from the factor before rounding to hundredths, exactly as
/// `Math.round((fit - 0.025) * 100) / 100` in `src/deck.js`.
pub const FIT_STEP: f64 = 0.025;
/// At most this many shrink steps per face.
pub const MAX_STEPS: u32 = 40;
/// Text of the print state while fonts and images are loading.
pub const INITIAL_PRINT_TEXT: &str = "Karten werden für den Druck vorbereitet …";

/// State of the page controls at start-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageState {
    /// Current `data-v` attribute of the body before the query is applied.
    pub body_variant: Option<String>,
    /// `location.search`, including the leading `?` when present.
    pub search: String,
    /// Current value of `#filterSection`.
    pub section: String,
    /// Current value of `#filterLevel`.
    pub level: String,
    /// Current checked state of `#optBacks`.
    pub backs: bool,
}

impl Default for PageState {
    fn default() -> Self {
        PageState {
            body_variant: None,
            search: String::new(),
            section: "all".to_string(),
            level: "all".to_string(),
            backs: true,
        }
    }
}

/// Everything that can go wrong while reading the initialisation document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitError {
    /// The document was not valid JSON.
    Json(JsonError),
    /// The data set was invalid.
    Data(DataError),
    /// The top-level value was not an object.
    NotObject,
    /// A page field had the wrong type.
    InvalidField(&'static str),
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InitError::Json(error) => write!(f, "invalid initialisation JSON: {error}"),
            InitError::Data(error) => write!(f, "{error}"),
            InitError::NotObject => write!(f, "initialisation JSON must be an object"),
            InitError::InvalidField(field) => {
                write!(f, "initialisation field {field:?} has an invalid type")
            }
        }
    }
}

impl std::error::Error for InitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            InitError::Json(error) => Some(error),
            InitError::Data(error) => Some(error),
            _ => None,
        }
    }
}

impl From<JsonError> for InitError {
    fn from(error: JsonError) -> Self {
        InitError::Json(error)
    }
}

impl From<DataError> for InitError {
    fn from(error: DataError) -> Self {
        InitError::Data(error)
    }
}

/// The card renderer.
#[derive(Debug)]
pub struct App {
    dataset: Dataset,
    variant: String,
    limit: Option<usize>,
    section: String,
    level: String,
    backs: bool,
    search: String,
    fitted: BTreeSet<NodeKey>,
    sheet_nodes: Vec<NodeKey>,
}

impl App {
    /// Creates the renderer from a data set and the page state.
    pub fn new(dataset: Dataset, page: PageState) -> Self {
        let variant = match query::param(&page.search, "v") {
            Some(value) if value == "0" => String::new(),
            Some(value) if !value.is_empty() => value,
            _ => page.body_variant.unwrap_or_default(),
        };
        let limit = query::parse_limit(&page.search);
        App {
            dataset,
            variant,
            limit,
            section: page.section,
            level: page.level,
            backs: page.backs,
            search: page.search,
            fitted: BTreeSet::new(),
            sheet_nodes: Vec::new(),
        }
    }

    /// Parses the initialisation document of `src/host.js`.
    ///
    /// The document holds the six data-set fields of the quiz wire format
    /// (`deck`, `explain`, `explainCard`, `explainSkip`, `banners`, `imgDesc`)
    /// and the page state (`bodyVariant`, `search`, `filterSection`,
    /// `filterLevel`, `backs`).
    pub fn from_json(source: &str) -> Result<Self, InitError> {
        let root = json::parse(source)?;
        if root.as_object().is_none() {
            return Err(InitError::NotObject);
        }
        let body_variant = match root.get("bodyVariant") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(text.clone()),
            Some(_) => return Err(InitError::InvalidField("bodyVariant")),
        };
        let search = optional_string(&root, "search")?.unwrap_or_default();
        let section = optional_string(&root, "filterSection")?.unwrap_or_else(|| "all".to_string());
        let level = optional_string(&root, "filterLevel")?.unwrap_or_else(|| "all".to_string());
        let backs = match root.get("backs") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err(InitError::InvalidField("backs")),
        };
        let dataset = Dataset::from_json(source)?;
        Ok(App::new(
            dataset,
            PageState {
                body_variant,
                search,
                section,
                level,
                backs,
            },
        ))
    }

    /// Effective design direction after applying `?v=` (`""` means no `data-v`).
    pub fn variant(&self) -> &str {
        &self.variant
    }

    /// Card limit from `?n=`, if active.
    pub fn limit(&self) -> Option<usize> {
        self.limit
    }

    /// Builds every node once, writes the initial page and renders the sheet.
    pub fn start(&mut self, host: &mut dyn Host) {
        if let Some(value) = query::param(&self.search, "v") {
            if value == "0" {
                host.attr("body", "data-v", None);
            } else if !value.is_empty() {
                host.attr("body", "data-v", Some(&value));
            }
        }

        let mut sections: Vec<String> = Vec::new();
        for card in &self.dataset.deck {
            if !sections.iter().any(|section| section == &card.section) {
                sections.push(card.section.clone());
            }
        }
        query::sort_js(&mut sections);
        for section in &sections {
            host.option(section);
        }

        host.class("body", "crop", true);

        host.node(NodeKind::Rules, 0, &markup::rules(&self.variant));
        host.node(
            NodeKind::RulesBack,
            0,
            &markup::rules_back(&self.variant, self.dataset.deck.len() as u32),
        );
        let total = self.dataset.deck.len() as u32;
        for (index, card) in self.dataset.deck.iter().enumerate() {
            let number = (index + 1) as u32;
            let front = markup::front(card, index, number, total, &self.variant, &self.dataset);
            host.node(NodeKind::Front, card.id, &front);
            let back = markup::back(card, index, number, total, &self.variant, &self.dataset);
            host.node(NodeKind::Back, card.id, &back);
        }

        self.render(host);
        host.print_state(INITIAL_PRINT_TEXT, false);
    }

    /// Applies one event coming from the page.
    pub fn handle(&mut self, host: &mut dyn Host, event: Event) {
        match event {
            Event::Change {
                section,
                level,
                backs,
            } => {
                self.section = section;
                self.level = level;
                self.backs = backs;
                self.render(host);
            }
            Event::Bleed { checked } => host.class("body", "no-bleed", !checked),
            Event::Marks { checked } => host.class("body", "crop", checked),
            Event::Settle { failed } => self.settle(host, failed),
        }
    }

    /// Re-hangs the finished card nodes for the current filter and numbers
    /// them. The markup is not built again and fitted cards are not measured
    /// again.
    pub fn render(&mut self, host: &mut dyn Host) {
        let mut list: Vec<usize> = self
            .dataset
            .deck
            .iter()
            .enumerate()
            .filter(|(_, card)| {
                let section_ok = self.section == "all" || card.section == self.section;
                let level_ok = self.level == "all" || card.level == self.level;
                section_ok && level_ok
            })
            .map(|(index, _)| index)
            .collect();
        if let Some(limit) = self.limit {
            list.truncate(limit);
        }

        let mut nodes = Vec::new();
        host.sheet_clear();
        host.sheet_append(NodeKind::Rules, 0);
        nodes.push(NodeKey::new(NodeKind::Rules, 0));
        for &index in &list {
            let id = self.dataset.deck[index].id;
            host.sheet_append(NodeKind::Front, id);
            nodes.push(NodeKey::new(NodeKind::Front, id));
        }
        if self.backs {
            for &index in &list {
                let id = self.dataset.deck[index].id;
                host.sheet_append(NodeKind::Back, id);
                nodes.push(NodeKey::new(NodeKind::Back, id));
            }
            host.sheet_append(NodeKind::RulesBack, 0);
            nodes.push(NodeKey::new(NodeKind::RulesBack, 0));
        }

        let total = list.len() as u32;
        for (position, &index) in list.iter().enumerate() {
            let id = self.dataset.deck[index].id;
            let number = (position + 1) as u32;
            host.number(NodeKind::Front, id, number, total);
            if self.backs {
                host.number(NodeKind::Back, id, number, total);
            }
        }

        host.text(
            "#count",
            &format!("{} Fragenkarten + 1 Anleitungskarte", list.len()),
        );
        host.text("#totalCards", &self.dataset.deck.len().to_string());

        self.sheet_nodes = nodes;
        self.autofit(host, true);
    }

    /// Shrinks the text of every card node that has no factor yet.
    ///
    /// Front and back of one card node share the factor of the card node; the
    /// header and footer do not scale (they are pinned to `--fit:1` in CSS).
    /// Returns the number of card nodes that were set below 1.
    pub fn autofit(&mut self, host: &mut dyn Host, skip_fitted: bool) -> usize {
        let nodes = self.sheet_nodes.clone();
        let mut tight = 0usize;
        for key in nodes {
            if skip_fitted && self.fitted.contains(&key) {
                continue;
            }
            let faces = host.face_count(key.kind, key.id);
            if faces == 0 {
                continue;
            }
            let mut unfit = 0u32;
            let mut fit = 1.0_f64;
            for face in 0..faces {
                host.set_fit(key.kind, key.id, face, "1");
                let mut guard = 0u32;
                while host.overflows(key.kind, key.id, face) && guard < MAX_STEPS {
                    let next = round_to_hundredths(fit - FIT_STEP);
                    if next < MIN_FIT {
                        break;
                    }
                    fit = next;
                    host.set_fit(key.kind, key.id, face, &number_string(fit));
                    guard += 1;
                }
                if host.overflows(key.kind, key.id, face) {
                    unfit += 1;
                }
            }
            let fit_text = number_string(fit);
            for face in 0..faces {
                host.set_fit(key.kind, key.id, face, &fit_text);
            }
            host.card_attr(key.kind, key.id, "data-fit", Some(&fit_text));
            if unfit > 0 {
                host.card_attr(key.kind, key.id, "data-unfit", Some("1"));
            } else {
                host.card_attr(key.kind, key.id, "data-unfit", None);
            }
            self.fitted.insert(key);
            if fit < 1.0 {
                tight += 1;
            }
        }
        tight
    }

    /// Re-measures every card after fonts and images have loaded.
    fn settle(&mut self, host: &mut dyn Host, failed: u32) {
        host.ink_reset();
        let nodes = self.sheet_nodes.clone();
        for key in &nodes {
            if self.fitted.remove(key) {
                host.card_attr(key.kind, key.id, "data-fit", None);
            }
        }
        self.autofit(host, false);
        if failed > 0 {
            host.print_state(
                &format!(
                    "{failed} Bild(er) konnten nicht geladen werden. Bitte die Seite neu laden."
                ),
                false,
            );
            host.attr("body", "data-fitted", Some("error"));
        } else {
            host.print_state("", true);
            host.attr("body", "data-fitted", Some("1"));
        }
    }
}

fn optional_string(root: &Value, name: &'static str) -> Result<Option<String>, InitError> {
    match root.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(InitError::InvalidField(name)),
    }
}

/// `Math.round(value * 100) / 100` for a non-negative factor.
fn round_to_hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Formats a factor the way JavaScript writes it into `--fit` and `data-fit`.
pub fn number_string(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}
