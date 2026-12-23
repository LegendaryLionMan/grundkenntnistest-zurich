//! The browser transport of `gkt cards` and `gkt align`, against a fake Chrome
//! with remote debugging.
//!
//! The fake browser answers by pattern: an expression that contains
//! `data-fitted` is the question whether the page is fitted, one that contains
//! `__inkOverflow` injects the measurement, and one that contains `maxDeltaHd`
//! or `metricOverflow` is a measurement. Nothing is evaluated, so the tests can
//! use a bare word as expression.

mod support;

use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;

use gkt_cli::cdp::Session;
use gkt_cli::page;
use gkt_core::json::{self, Value};

use support::{FakeChrome, Scenario, Targets, measure_result};

fn connect(chrome: &FakeChrome) -> Session {
    Session::connect_with(chrome.port, 20, Duration::from_millis(20)).expect("session")
}

#[test]
fn a_session_answers_commands() {
    let chrome = FakeChrome::start(Scenario::page(measure_result("{\"total\":1}")));
    let mut session = connect(&chrome);
    let result = session
        .send("Page.enable", Value::Object(Vec::new()))
        .expect("enable");
    assert_eq!(result, Value::Object(Vec::new()));
    session.close();
}

#[test]
fn an_event_before_the_answer_is_skipped() {
    let mut scenario = Scenario::page(measure_result("{\"total\":1}"));
    scenario.events = true;
    let chrome = FakeChrome::start(scenario);
    let mut session = connect(&chrome);
    let result = session
        .send("Runtime.enable", Value::Object(Vec::new()))
        .expect("enable");
    assert_eq!(result, Value::Object(Vec::new()));
    session.close();
}

#[test]
fn fragmented_answers_and_pings_are_assembled() {
    let mut scenario = Scenario::page(measure_result("{\"total\":2,\"bad\":[]}"));
    scenario.fragment = true;
    scenario.ping = true;
    scenario.events = true;
    let chrome = FakeChrome::start(scenario);
    let mut session = connect(&chrome);
    let report = session.evaluate_json("maxDeltaHd").expect("measurement");
    assert_eq!(report.get("total").and_then(Value::as_usize), Some(2));
    assert_eq!(
        report
            .get("bad")
            .and_then(Value::as_array)
            .map(<[Value]>::len),
        Some(0)
    );
    session.close();
}

#[test]
fn the_ready_question_is_polled_until_the_page_fits() {
    let mut scenario = Scenario::page(measure_result("{\"total\":1}"));
    scenario.ready = vec![false, false, true];
    let chrome = FakeChrome::start(scenario);
    let mut session = connect(&chrome);
    let ready = page::open_fitted(&mut session, "file:///cards.html", "58", 6).expect("open");
    assert!(ready);
    session.close();
}

#[test]
fn a_protocol_error_becomes_an_error() {
    let mut scenario = Scenario::page(measure_result("{}"));
    scenario.errors = vec!["Page.enable".to_string()];
    let chrome = FakeChrome::start(scenario);
    let mut session = connect(&chrome);
    let error = session
        .send("Page.enable", Value::Object(Vec::new()))
        .expect_err("protocol error");
    assert!(error.contains("Page.enable"), "{error}");
}

#[test]
fn an_exception_in_the_page_becomes_an_error() {
    let mut scenario = Scenario::page(measure_result("{}"));
    scenario.exception = true;
    let chrome = FakeChrome::start(scenario);
    let mut session = connect(&chrome);
    let error = session
        .evaluate_json("metricOverflow")
        .expect_err("exception in the page");
    assert!(error.contains("exception"), "{error}");
}

#[test]
fn a_measurement_that_is_not_json_is_an_error() {
    let chrome = FakeChrome::start(Scenario::page(measure_result("not json")));
    let mut session = connect(&chrome);
    let error = session
        .evaluate_json("metricOverflow")
        .expect_err("invalid measurement");
    assert!(error.contains("JSON"), "{error}");
    session.close();
}

#[test]
fn a_browser_without_a_page_target_is_reported() {
    let mut scenario = Scenario::page(measure_result("{}"));
    scenario.targets = Targets::None;
    let chrome = FakeChrome::start(scenario);
    let error = Session::connect_with(chrome.port, 3, Duration::from_millis(10))
        .expect_err("no page target");
    assert!(error.contains("no CDP target"), "{error}");
}

#[test]
fn a_page_target_that_cannot_be_reached_is_reported() {
    // The list announces a page on a port where nothing listens.
    let closed = TcpListener::bind("127.0.0.1:0").expect("bind");
    let closed_port = closed.local_addr().expect("address").port();
    drop(closed);
    let mut scenario = Scenario::page(measure_result("{}"));
    scenario.targets = Targets::Custom(format!(
        r#"[{{"type":"page","webSocketDebuggerUrl":"ws://127.0.0.1:{closed_port}/devtools/page/1"}}]"#
    ));
    let chrome = FakeChrome::start(scenario);
    let error = Session::connect_with(chrome.port, 20, Duration::from_millis(20))
        .expect_err("unreachable target");
    assert!(error.contains("cannot reach"), "{error}");
}

// ---------------------------------------------------------------------------
// The two commands against the fake browser
// ---------------------------------------------------------------------------

const CARDS_REPORT: &str = r#"{"dataV":"58","cards":6,"bannerCount":2,"banners":["a.webp","b.webp"],"overflow":[],"metricOverflow":1,"backBg":"rgb(255, 255, 255)","backColor":"rgb(0, 0, 0)","plateBg":"rgba(0, 0, 0, 0)"}"#;
const CARDS_OVERFLOW: &str = r#"{"dataV":"58","cards":6,"bannerCount":1,"banners":["a.webp"],"overflow":[{"i":3,"cls":"card","what":".q ink","px":1.25}],"metricOverflow":0,"backBg":null,"backColor":null,"plateBg":null}"#;
const ALIGN_CLEAN: &str = r#"{"total":350,"bad":[],"maxDeltaHd":0,"maxDeltaFt":0.25}"#;
const ALIGN_OFFSET: &str = r#"{"total":350,"bad":[{"i":7,"dHd":"0.80","dFt":"0.10","ftFront":"12.0","ftBack":"11.2"}],"maxDeltaHd":0.8,"maxDeltaFt":0.1}"#;

fn run_gkt(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_gkt"))
        .args(args)
        .output()
        .expect("run gkt")
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn keys_of(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .expect("object")
        .iter()
        .map(|(key, _)| key.as_str())
        .collect()
}

fn report_dir(label: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gkt-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn cards_prints_the_report_of_every_variant() {
    let chrome = FakeChrome::start(Scenario::page(measure_result(CARDS_REPORT)));
    let port = chrome.port.to_string();
    let output = run_gkt(&[
        "cards",
        "file:///cards.html",
        "--port",
        &port,
        "--variants",
        "58,0",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    let report = json::parse(stdout_of(&output).trim()).expect("report");
    let items = report.as_array().expect("list of variants");
    assert_eq!(items.len(), 2);
    assert_eq!(
        keys_of(&items[0]),
        [
            "v",
            "ready",
            "dataV",
            "cards",
            "bannerCount",
            "banners",
            "overflow",
            "metricOverflow",
            "backBg",
            "backColor",
            "plateBg"
        ]
    );
    assert_eq!(items[0].get("v"), Some(&Value::String("58".to_string())));
    assert_eq!(items[0].get("ready"), Some(&Value::Bool(true)));
    assert_eq!(items[0].get("cards").and_then(Value::as_usize), Some(6));
    assert_eq!(items[1].get("v"), Some(&Value::String("0".to_string())));
    assert_eq!(
        items[1].get("backBg"),
        Some(&Value::String("rgb(255, 255, 255)".to_string()))
    );
}

#[test]
fn cards_fails_when_a_box_overflows() {
    let chrome = FakeChrome::start(Scenario::page(measure_result(CARDS_OVERFLOW)));
    let port = chrome.port.to_string();
    let output = run_gkt(&["cards", "file:///cards.html", "--port", &port]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}",
        stdout_of(&output)
    );
    assert!(
        stderr_of(&output).contains("Findings: 1 variant(s) not ready or with overflow."),
        "stderr: {}",
        stderr_of(&output)
    );
}

#[test]
fn cards_can_report_without_failing() {
    let chrome = FakeChrome::start(Scenario::page(measure_result(CARDS_OVERFLOW)));
    let port = chrome.port.to_string();
    let output = run_gkt(&[
        "cards",
        "file:///cards.html",
        "--port",
        &port,
        "--report-only",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert!(!stderr_of(&output).contains("Findings"), "no findings line");
    let report = json::parse(stdout_of(&output).trim()).expect("report");
    assert_eq!(
        report.as_array().expect("list")[0]
            .get("overflow")
            .and_then(Value::as_array)
            .map(<[Value]>::len),
        Some(1)
    );
}

#[test]
fn align_writes_the_report_and_exits_zero() {
    let chrome = FakeChrome::start(Scenario::page(measure_result(ALIGN_CLEAN)));
    let port = chrome.port.to_string();
    let dir = report_dir("align-clean");
    let out = dir.join("reports").join("align.json");
    let output = run_gkt(&[
        "align",
        "file:///cards.html",
        "--port",
        &port,
        "--cards",
        "350",
        out.to_str().expect("path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    let printed = stdout_of(&output);
    assert_eq!(
        fs::read_to_string(&out).expect("report file"),
        printed.trim_end(),
        "the file holds the report that was printed"
    );
    // A single variant keeps the shape of the measurement.
    let value = json::parse(printed.trim()).expect("report");
    assert_eq!(value.get("total").and_then(Value::as_usize), Some(350));
    assert!(value.get("v").is_none());
    assert!(value.get("ready").is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn align_reports_a_header_offset() {
    let chrome = FakeChrome::start(Scenario::page(measure_result(ALIGN_OFFSET)));
    let port = chrome.port.to_string();
    let dir = report_dir("align-offset");
    let out = dir.join("align.json");
    let output = run_gkt(&[
        "align",
        "file:///cards.html",
        "--port",
        &port,
        out.to_str().expect("path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}",
        stdout_of(&output)
    );
    assert!(
        stderr_of(&output)
            .contains("Findings: 1 variant(s) not ready or with a header/footer offset."),
        "stderr: {}",
        stderr_of(&output)
    );
    // The report is written even when it holds findings.
    assert!(out.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn align_lists_several_variants_with_their_readiness() {
    let chrome = FakeChrome::start(Scenario::page(measure_result(ALIGN_CLEAN)));
    let port = chrome.port.to_string();
    let dir = report_dir("align-list");
    let out = dir.join("align.json");
    let output = run_gkt(&[
        "align",
        "file:///cards.html",
        "--port",
        &port,
        "--variants",
        "58,0",
        "--cards",
        "6",
        out.to_str().expect("path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    let report = json::parse(stdout_of(&output).trim()).expect("report");
    let items = report.as_array().expect("list of variants");
    assert_eq!(items.len(), 2);
    assert_eq!(
        keys_of(&items[0]),
        ["v", "ready", "total", "bad", "maxDeltaHd", "maxDeltaFt"]
    );
    assert_eq!(items[0].get("v"), Some(&Value::String("58".to_string())));
    assert_eq!(items[1].get("v"), Some(&Value::String("0".to_string())));
    assert_eq!(items[1].get("ready"), Some(&Value::Bool(true)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_measurement_that_is_not_an_object_is_an_error() {
    let chrome = FakeChrome::start(Scenario::page(measure_result("[1,2]")));
    let port = chrome.port.to_string();
    let output = run_gkt(&["cards", "file:///cards.html", "--port", &port]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("gkt cards:"),
        "stderr: {}",
        stderr_of(&output)
    );
}
