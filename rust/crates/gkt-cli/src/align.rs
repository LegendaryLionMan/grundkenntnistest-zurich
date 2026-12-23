//! Height of header and footer on both card sides (port of
//! `tools/check-align.mjs`).
//!
//! `.hd` and `.ft` must not scale with the autofit (`AGENTS.md`, rule 5), so
//! the lines sit at the same height on the front and on the back of a card. The
//! measurement runs in the page — the JavaScript of the Node tool, kept
//! verbatim in `js/` — and this module drives it and builds the report.

use std::fs;
use std::path::{Path, PathBuf};

use gkt_core::json::{self, Value};

use crate::cdp::Session;
use crate::page;

/// The measurement of all cards; it returns its report as a JSON string.
const MEASURE: &str = include_str!("../js/measure-align.js");

/// Default report file. Generated reports never land in the root.
pub const DEFAULT_OUT: &str = "tools/.demo/align.json";

/// Options of `gkt align`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignOptions {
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
    /// Where the report is written.
    pub out: PathBuf,
}

/// One measured variant.
#[derive(Debug, Clone, PartialEq)]
pub struct AlignResult {
    pub variant: String,
    pub ready: bool,
    pub payload: Value,
}

/// The report of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct AlignReport {
    pub results: Vec<AlignResult>,
    /// Variants that were not ready or that have a header/footer offset.
    pub findings: usize,
}

impl AlignReport {
    /// The payload of the run: the measurement alone for a single variant, a
    /// list of `{ v, ready, ... }` for several.
    pub fn payload(&self) -> Value {
        if self.results.len() == 1 {
            return self.results[0].payload.clone();
        }
        Value::Array(
            self.results
                .iter()
                .map(|result| entry(&result.variant, result.ready, &result.payload))
                .collect(),
        )
    }

    /// The payload as indented JSON, the shape of `check-align.mjs`.
    pub fn render(&self) -> String {
        json::to_string_pretty(&self.payload(), 1)
    }

    /// Writes the report; a missing folder is created.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
            }
        }
        fs::write(path, self.render())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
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
            "Findings: {} variant(s) not ready or with a header/footer offset.",
            self.findings
        )
    }
}

/// The entry of one variant in a list of several variants.
pub fn entry(variant: &str, ready: bool, payload: &Value) -> Value {
    let mut entries = vec![
        ("v".to_string(), Value::String(variant.to_string())),
        ("ready".to_string(), Value::Bool(ready)),
    ];
    if let Some(fields) = payload.as_object() {
        entries.extend(fields.iter().cloned());
    }
    Value::Object(entries)
}

/// `true` when the measurement reports a card whose lines are off.
pub fn has_offset(payload: &Value) -> bool {
    payload
        .get("bad")
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty())
}

/// Measures every variant in a Chrome with remote debugging.
pub fn check(options: &AlignOptions) -> Result<AlignReport, String> {
    let mut session = Session::connect(options.port)?;
    session.send("Page.enable", Value::Object(Vec::new()))?;
    session.send("Runtime.enable", Value::Object(Vec::new()))?;
    session.send("Emulation.setDeviceMetricsOverride", page::viewport())?;

    let mut results = Vec::new();
    let mut findings = 0;
    for variant in &options.variants {
        let ready = page::open_fitted(&mut session, &options.url, variant, options.cards)?;
        let payload = session.evaluate_json(MEASURE)?;
        if payload.as_object().is_none() {
            return Err("the measurement of the page is not an object".to_string());
        }
        if !ready || has_offset(&payload) {
            findings += 1;
        }
        results.push(AlignResult {
            variant: variant.clone(),
            ready,
            payload,
        });
    }
    session.close();
    Ok(AlignReport { results, findings })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(text: &str) -> Value {
        json::parse(text).expect("payload")
    }

    fn result(variant: &str, ready: bool, text: &str) -> AlignResult {
        AlignResult {
            variant: variant.to_string(),
            ready,
            payload: payload(text),
        }
    }

    #[test]
    fn a_single_variant_keeps_the_shape_of_the_measurement() {
        let measured = payload("{\"total\":350,\"bad\":[],\"maxDeltaHd\":0,\"maxDeltaFt\":0.4}");
        let report = AlignReport {
            results: vec![AlignResult {
                variant: "58".to_string(),
                ready: true,
                payload: measured.clone(),
            }],
            findings: 0,
        };
        assert_eq!(report.payload(), measured);
        assert_eq!(report.render(), json::to_string_pretty(&measured, 1));
    }

    #[test]
    fn several_variants_carry_variant_and_readiness() {
        let report = AlignReport {
            results: vec![
                result("58", true, "{\"total\":350,\"bad\":[]}"),
                result("0", false, "{\"total\":350,\"bad\":[]}"),
            ],
            findings: 1,
        };
        let Value::Array(items) = report.payload() else {
            panic!("a list of variants");
        };
        assert_eq!(items.len(), 2);
        let keys: Vec<&str> = items[0]
            .as_object()
            .expect("object")
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        assert_eq!(keys, ["v", "ready", "total", "bad"]);
        assert_eq!(items[1].get("v"), Some(&Value::String("0".to_string())));
        assert_eq!(items[1].get("ready"), Some(&Value::Bool(false)));
    }

    #[test]
    fn an_offset_is_a_finding() {
        assert!(!has_offset(&payload("{\"total\":1,\"bad\":[]}")));
        assert!(has_offset(&payload("{\"total\":1,\"bad\":[{\"i\":7}]}")));
        assert!(!has_offset(&payload("{\"total\":1}")));

        let report = AlignReport {
            results: Vec::new(),
            findings: 0,
        };
        assert_eq!(report.exit_code(false), 0);
        let report = AlignReport {
            results: Vec::new(),
            findings: 2,
        };
        assert_eq!(report.exit_code(false), 1);
        assert_eq!(report.exit_code(true), 0);
        assert_eq!(
            report.message(),
            "Findings: 2 variant(s) not ready or with a header/footer offset."
        );
    }

    #[test]
    fn the_report_file_is_written_with_its_folder() {
        let dir = std::env::temp_dir().join(format!("gkt-align-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("tools").join(".demo").join("align.json");
        let report = AlignReport {
            results: vec![result("58", true, "{\"total\":1,\"bad\":[]}")],
            findings: 0,
        };
        report.write(&path).expect("write");
        assert_eq!(
            fs::read_to_string(&path).expect("read"),
            report.render(),
            "the file holds the report without a trailing newline"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
