//! Native verification tools of the project.
//!
//! The crate provides the two browser-free checks of the repository:
//!
//! * [`verify`] compares the card deck word for word against the official
//!   question catalogue and checks the answer images of the picture questions
//!   (the native equivalent of `extract_source.py` + `verify_cards.py`).
//! * [`content`] checks the background texts, banners, answer images and
//!   service worker precache list (the native equivalent of
//!   `tools/check-content.mjs`).
//!
//! Everything is built with the Rust standard library only. The card data stays
//! verbatim: no text is trimmed, sorted or normalised for comparison.

#![forbid(unsafe_code)]

pub mod cli;
pub mod content;
pub mod deck;
pub mod sha256;
pub mod text;
pub mod verify;
