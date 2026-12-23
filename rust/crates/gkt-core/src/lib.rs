//! Testable application core of the Grundkenntnistest Zürich card game and quiz.
//!
//! The crate provides the card data model, parsers and validation (`data`), a
//! dependency-free JSON wire format (`json`) and the browser-independent
//! [`host::Host`] abstraction (`host`). It never touches a browser, a file
//! system or a network: the browser bindings live in `gkt-wasm`, the native
//! tools in `gkt-cli`.

#![forbid(unsafe_code)]

pub mod data;
pub mod host;
pub mod json;

#[cfg(test)]
mod tests;
