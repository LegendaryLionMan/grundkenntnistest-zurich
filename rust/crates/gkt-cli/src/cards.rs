//! Overflow check of the cards in the browser (port of `tools/check-cards.mjs`).
//!
//! The page is measured in Chrome, because only the browser knows the layout.
//! The measurement decides on the **glyphs** of a text box, the same criterion
//! as the autofit in `src/deck.js` (`AGENTS.md`, rule 5). The JavaScript of the
//! measurement is the code of the Node tool, kept verbatim in `js/`; this
//! module drives it and builds the report.

use gkt_core::json::{self, Value};

use crate::cdp::Session;
use crate::page;

/// The glyph measurement, injected into the page as `window.__inkOverflow`.
const INK_OVERFLOW: &str = include_str!("../js/ink-overflow.js");
/// The measurement of all cards; it returns its report as a JSON string.
const MEASURE: &str = include_str!("../js/measure-cards.js");

/// Options of `gkt cards`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardsOptions {
    /// URL of the card page.
    pub url: String,
    /// DevTools port of the Chrome.
    pub port: u16,
    /// Design variants to measure.
    pub variants: Vec<String>,
    /// Number of cards the page shows.
    pub cards: u32,
    /// Report, but never fail.
    pub report_only: bool,
}

/// The report of a run: one entry per variant.
#[derive(Debug, Clone, PartialEq)]
pub struct CardsReport {
    pub entries: Vec<Value>,
    /// Variants that were not ready or that have an overflow.
    pub findings: usize,
}

impl CardsReport {
    /// The report as indented JSON, the shape of `check-cards.mjs`.
    pub fn render(&self) -> String {
        json::to_string_pretty(&Value::Array(self.entries.clone()), 1)
    }

    /// `1` when there are findings and they count, `0` otherwise.
    pub fn exit_code(&self, report_only: bool) -> i32 {
        if self.findings > 0 && !report_only {
            1
        } else {
            0
        }
    }

    /// The message on stderr when there are findings.
    pub fn message(&self) -> String {
        format!(
            "Findings: {} variant(s) not ready or with overflow.",
            self.findings
        )
    }
}

/// The entry of one variant: `v` and `ready` in front of the measurement.
pub fn entry(variant: &str, ready: bool, payload: &[(String, Value)]) -> Value {
    let mut entries = Vec::with_capacity(payload.len() + 2);
    entries.push(("v".to_string(), Value::String(variant.to_string())));
    entries.push(("ready".to_string(), Value::Bool(ready)));
    entries.extend(payload.iter().cloned());
    Value::Object(entries)
}

/// `true` when the entry reports an overflow.
pub fn has_overflow(entry: &Value) -> bool {
    entry
        .get("overflow")
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty())
}

/// Measures every variant in a Chrome with remote debugging.
pub fn check(options: &CardsOptions) -> Result<CardsReport, String> {
    let mut session = Session::connect(options.port)?;
    session.send("Page.enable", Value::Object(Vec::new()))?;
    session.send("Runtime.enable", Value::Object(Vec::new()))?;
    session.send("Emulation.setDeviceMetricsOverride", page::viewport())?;

    let mut entries = Vec::new();
    let mut findings = 0;
    for variant in &options.variants {
        let ready = page::open_fitted(&mut session, &options.url, variant, options.cards)?;
        session.evaluate(&format!("window.__inkOverflow = {INK_OVERFLOW}"))?;
        let payload = session.evaluate_json(MEASURE)?;
        let Some(fields) = payload.as_object() else {
            return Err("the measurement of the page is not an object".to_string());
        };
        let value = entry(variant, ready, fields);
        if !ready || has_overflow(&value) {
            findings += 1;
        }
        entries.push(value);
    }
    session.close();
    Ok(CardsReport { entries, findings })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> Vec<(String, Value)> {
        vec![
            ("dataV".to_string(), Value::String("58".to_string())),
            ("cards".to_string(), Value::Number(6.0)),
            ("overflow".to_string(), Value::Array(Vec::new())),
        ]
    }

    #[test]
    fn an_entry_puts_variant_and_readiness_in_front() {
        let value = entry("58", true, &payload());
        let keys: Vec<&str> = value
            .as_object()
            .expect("object")
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        assert_eq!(keys, ["v", "ready", "dataV", "cards", "overflow"]);
        assert_eq!(value.get("v"), Some(&Value::String("58".to_string())));
        assert_eq!(value.get("ready"), Some(&Value::Bool(true)));
    }

    #[test]
    fn an_overflow_is_a_finding_and_an_empty_list_is_not() {
        let clean = entry("58", true, &payload());
        assert!(!has_overflow(&clean));

        let mut fields = payload();
        fields[2].1 = Value::Array(vec![Value::Object(vec![(
            "i".to_string(),
            Value::Number(3.0),
        )])]);
        let overflowing = entry("58", true, &fields);
        assert!(has_overflow(&overflowing));

        let without = entry("58", true, &[("cards".to_string(), Value::Number(6.0))]);
        assert!(!has_overflow(&without));
    }

    #[test]
    fn findings_decide_the_exit_code() {
        let report = CardsReport {
            entries: vec![entry("58", true, &payload())],
            findings: 0,
        };
        assert_eq!(report.exit_code(false), 0);
        assert_eq!(report.exit_code(true), 0);

        let report = CardsReport {
            entries: Vec::new(),
            findings: 2,
        };
        assert_eq!(report.exit_code(false), 1);
        // REPORT_ONLY keeps the old behaviour: the report is printed, the exit
        // code stays 0.
        assert_eq!(report.exit_code(true), 0);
        assert_eq!(
            report.message(),
            "Findings: 2 variant(s) not ready or with overflow."
        );
    }

    #[test]
    fn the_report_is_the_indented_list_of_the_entries() {
        let report = CardsReport {
            entries: vec![entry(
                "58",
                true,
                &[("cards".to_string(), Value::Number(6.0))],
            )],
            findings: 0,
        };
        assert_eq!(
            report.render(),
            "[\n {\n  \"v\": \"58\",\n  \"ready\": true,\n  \"cards\": 6\n }\n]"
        );
    }
}
