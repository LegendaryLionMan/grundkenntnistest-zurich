//! Card renderer of the Grundkenntnistest Zürich card page.
//!
//! The crate is a Rust port of the former `src/deck.js`: it parses the deck,
//! builds the markup of every card face and of the instruction card, decides
//! which cards are shown in which order with which numbers, and owns the
//! autofit policy (step, minimum, guard and unfit marking). It is
//! browser-independent: every DOM operation goes through [`host::Host`], so
//! the decisions can be tested without a browser. The glyph measurement and
//! the DOM itself live in `src/host.js`; the browser bindings live in
//! `gkt-cards-wasm`.
//!
//! # ABI and commands
//!
//! [`App::start`] builds every card node once through [`Host::node`], writes
//! the initial sheet through [`Host::sheet_clear`] and [`Host::sheet_append`],
//! numbers the cards and runs the autofit. A later filter change only re-hangs
//! the finished nodes and numbers them again; cards that already carry
//! `data-fit` are not measured again. [`App::handle`] applies the events sent
//! by the browser bridge: filter changes, the bleed and crop mark toggles and
//! the completion of fonts and images.
//!
//! # Deliberate fidelity notes
//!
//! - `src/deck.js` gave every `.card` node exactly one `.face`, so the front
//!   and the back of a card are fitted independently. The autofit still keeps
//!   the JS loop over all faces of one card node, so a node with several faces
//!   shares one factor.
//! - The factor stepping uses the exact JavaScript arithmetic
//!   `Math.round((fit - 0.025) * 100) / 100`; this yields steps of two and
//!   three hundredths and a lowest reachable factor of `0.57`.

#![forbid(unsafe_code)]

pub mod app;
pub mod event;
pub mod host;
pub mod markup;
pub mod query;

#[cfg(test)]
mod tests;

pub use app::{App, InitError, PageState};
pub use event::{Event, EventError};
pub use host::{Command, Host, NodeKey, NodeKind, RecordingHost};
