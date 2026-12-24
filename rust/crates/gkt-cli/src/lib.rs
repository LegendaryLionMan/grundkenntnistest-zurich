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
//! * [`build`] builds the two web versions of the quiz, the single file and
//!   the site folder (the native equivalent of `tools/build-quiz.py`).
//! * [`ws`] and [`cdp`] speak the DevTools protocol of a Chrome with remote
//!   debugging, so that the browser checks run without Node.
//! * [`pdf`] checks the reduced print PDF against the card data (the native
//!   equivalent of `tools/pdfchk.py`).
//! * [`docs`] checks documentation links, anchors, Mermaid text equivalents
//!   and the offline HTML surfaces (the native equivalent of
//!   `tools/check_documentation.py`).
//! * [`deps`] checks dependency health, licences and the cooldown policy and
//!   applies safe updates (the native equivalent of `tools/deps_check.py`).
//! * [`release`] bumps the version from the merged pull requests, guards
//!   against version changes, checks release tags and prints CHANGELOG
//!   sections (the native equivalent of `tools/auto_release.py`), using the
//!   small [`regex`] engine for the patterns of `tools/release.json`.
//!
//! Everything is built with the Rust standard library only. The card data stays
//! verbatim: no text is trimmed, sorted or normalised for comparison.

#![forbid(unsafe_code)]

pub mod align;
pub mod audit;
pub mod base64;
pub mod build;
pub mod cards;
pub mod cdp;
pub mod cli;
pub mod content;
pub mod contrast;
pub mod deck;
pub mod deps;
pub mod docs;
pub mod gate;
pub mod page;
pub mod pdf;
pub mod regex;
pub mod release;
pub mod sha1;
pub mod sha256;
pub mod text;
pub mod verify;
pub mod ws;
