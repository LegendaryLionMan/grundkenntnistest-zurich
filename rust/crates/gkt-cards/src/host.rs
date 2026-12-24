//! Browser-independent host abstraction and a recording test double.
//!
//! [`Host`] exposes the few DOM primitives the card renderer needs: creating
//! and hanging the built card nodes, writing numbers, setting the autofit
//! factor, measuring overflow, and writing the page shell. The browser
//! bindings in `gkt-cards-wasm` implement the trait with `src/host.js`; tests
//! use [`RecordingHost`].

use std::collections::{BTreeMap, VecDeque};

/// The four kinds of built card nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NodeKind {
    /// The instruction card (`00`).
    Rules,
    /// The front face of a question card.
    Front,
    /// The back face of a question card.
    Back,
    /// The back of the instruction card.
    RulesBack,
}

impl NodeKind {
    /// Numeric value used at the WebAssembly boundary.
    pub fn as_u32(self) -> u32 {
        match self {
            NodeKind::Rules => 0,
            NodeKind::Front => 1,
            NodeKind::Back => 2,
            NodeKind::RulesBack => 3,
        }
    }

    /// Parses the numeric value used at the WebAssembly boundary.
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(NodeKind::Rules),
            1 => Some(NodeKind::Front),
            2 => Some(NodeKind::Back),
            3 => Some(NodeKind::RulesBack),
            _ => None,
        }
    }
}

/// Identifies one built card node: its kind and (for question cards) id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeKey {
    pub kind: NodeKind,
    pub id: u32,
}

impl NodeKey {
    pub fn new(kind: NodeKind, id: u32) -> Self {
        NodeKey { kind, id }
    }
}

/// The page primitives the card renderer may call.
pub trait Host {
    /// Creates a DOM node from `html` and keeps it under `(kind, id)`.
    fn node(&mut self, kind: NodeKind, id: u32, html: &str);

    /// Clears the sheet element (`#sheet`).
    fn sheet_clear(&mut self);

    /// Appends the stored node `(kind, id)` to the sheet.
    fn sheet_append(&mut self, kind: NodeKind, id: u32);

    /// Writes the current number and denominator into a stored card node.
    fn number(&mut self, kind: NodeKind, id: u32, number: u32, total: u32);

    /// Sets the custom property `--fit` on one face of a stored card node.
    fn set_fit(&mut self, kind: NodeKind, id: u32, face: usize, value: &str);

    /// Number of `.face` elements in a stored card node.
    fn face_count(&mut self, kind: NodeKind, id: u32) -> usize;

    /// Whether one face of a stored card node overflows at its current factor.
    fn overflows(&mut self, kind: NodeKind, id: u32, face: usize) -> bool;

    /// Sets or removes an attribute on a stored card node.
    fn card_attr(&mut self, kind: NodeKind, id: u32, name: &str, value: Option<&str>);

    /// Sets or removes an attribute on the first element matching `selector`.
    fn attr(&mut self, selector: &str, name: &str, value: Option<&str>);

    /// Toggles a class on the first element matching `selector`.
    fn class(&mut self, selector: &str, name: &str, on: bool);

    /// Sets the text content of the first element matching `selector`.
    fn text(&mut self, selector: &str, text: &str);

    /// Appends one option to the section filter (`#filterSection`).
    fn option(&mut self, value: &str);

    /// Sets the print state text and the disabled state of the print button.
    fn print_state(&mut self, text: &str, ready: bool);

    /// Clears the font metrics cache of the glyph measurement (`INK.reset()`).
    fn ink_reset(&mut self);

    /// Writes a diagnostic message to the host's console.
    fn log(&mut self, message: &str);
}

/// One command emitted through a [`Host`], in call order.
///
/// Queries (`face_count`, `overflows`) are not commands; the recording host
/// counts the measurements separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Node {
        kind: NodeKind,
        id: u32,
        html: String,
    },
    SheetClear,
    SheetAppend {
        kind: NodeKind,
        id: u32,
    },
    Number {
        kind: NodeKind,
        id: u32,
        number: u32,
        total: u32,
    },
    SetFit {
        kind: NodeKind,
        id: u32,
        face: usize,
        value: String,
    },
    CardAttr {
        kind: NodeKind,
        id: u32,
        name: String,
        value: Option<String>,
    },
    Attr {
        selector: String,
        name: String,
        value: Option<String>,
    },
    Class {
        selector: String,
        name: String,
        on: bool,
    },
    Text {
        selector: String,
        text: String,
    },
    Option {
        value: String,
    },
    PrintState {
        text: String,
        ready: bool,
    },
    InkReset,
    Log {
        message: String,
    },
}

/// A [`Host`] test double that records every emitted command in order.
///
/// Every stored card node has one face by default; [`RecordingHost::set_faces`]
/// changes that. Overflow measurements answer `false` unless a script was set
/// with [`RecordingHost::script_overflow`], which is consumed in call order.
#[derive(Debug, Clone, Default)]
pub struct RecordingHost {
    commands: Vec<Command>,
    faces: BTreeMap<NodeKey, usize>,
    overflow: BTreeMap<(NodeKey, usize), VecDeque<bool>>,
    measurements: Vec<(NodeKey, usize)>,
}

impl RecordingHost {
    /// Creates an empty recording host.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the recorded commands in call order.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Consumes the host and returns the recorded commands in call order.
    pub fn into_commands(self) -> Vec<Command> {
        self.commands
    }

    /// Returns every overflow measurement in call order.
    pub fn measurements(&self) -> &[(NodeKey, usize)] {
        &self.measurements
    }

    /// Sets how many `.face` elements a stored node has (default one).
    pub fn set_faces(&mut self, key: NodeKey, count: usize) {
        self.faces.insert(key, count);
    }

    /// Sets the answers of [`Host::overflows`] for one face, in call order.
    pub fn script_overflow(&mut self, key: NodeKey, face: usize, answers: &[bool]) {
        self.overflow
            .insert((key, face), answers.iter().copied().collect());
    }

    fn push(&mut self, command: Command) {
        self.commands.push(command);
    }
}

impl Host for RecordingHost {
    fn node(&mut self, kind: NodeKind, id: u32, html: &str) {
        self.push(Command::Node {
            kind,
            id,
            html: html.to_string(),
        });
    }

    fn sheet_clear(&mut self) {
        self.push(Command::SheetClear);
    }

    fn sheet_append(&mut self, kind: NodeKind, id: u32) {
        self.push(Command::SheetAppend { kind, id });
    }

    fn number(&mut self, kind: NodeKind, id: u32, number: u32, total: u32) {
        self.push(Command::Number {
            kind,
            id,
            number,
            total,
        });
    }

    fn set_fit(&mut self, kind: NodeKind, id: u32, face: usize, value: &str) {
        self.push(Command::SetFit {
            kind,
            id,
            face,
            value: value.to_string(),
        });
    }

    fn face_count(&mut self, kind: NodeKind, id: u32) -> usize {
        self.faces
            .get(&NodeKey::new(kind, id))
            .copied()
            .unwrap_or(1)
    }

    fn overflows(&mut self, kind: NodeKind, id: u32, face: usize) -> bool {
        let key = NodeKey::new(kind, id);
        self.measurements.push((key, face));
        self.overflow
            .get_mut(&(key, face))
            .and_then(VecDeque::pop_front)
            .unwrap_or(false)
    }

    fn card_attr(&mut self, kind: NodeKind, id: u32, name: &str, value: Option<&str>) {
        self.push(Command::CardAttr {
            kind,
            id,
            name: name.to_string(),
            value: value.map(str::to_string),
        });
    }

    fn attr(&mut self, selector: &str, name: &str, value: Option<&str>) {
        self.push(Command::Attr {
            selector: selector.to_string(),
            name: name.to_string(),
            value: value.map(str::to_string),
        });
    }

    fn class(&mut self, selector: &str, name: &str, on: bool) {
        self.push(Command::Class {
            selector: selector.to_string(),
            name: name.to_string(),
            on,
        });
    }

    fn text(&mut self, selector: &str, text: &str) {
        self.push(Command::Text {
            selector: selector.to_string(),
            text: text.to_string(),
        });
    }

    fn option(&mut self, value: &str) {
        self.push(Command::Option {
            value: value.to_string(),
        });
    }

    fn print_state(&mut self, text: &str, ready: bool) {
        self.push(Command::PrintState {
            text: text.to_string(),
            ready,
        });
    }

    fn ink_reset(&mut self) {
        self.push(Command::InkReset);
    }

    fn log(&mut self, message: &str) {
        self.push(Command::Log {
            message: message.to_string(),
        });
    }
}
