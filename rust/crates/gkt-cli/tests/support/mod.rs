//! A fake Chrome with remote debugging for the tests.
//!
//! It speaks the two things the browser checks need: `GET /json/list` over HTTP
//! and a WebSocket that answers the DevTools commands. The frames are read and
//! written by hand, so the tests do not depend on the codec they exercise; only
//! the handshake digest and the JSON of the answers come from the crate.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use gkt_cli::base64;
use gkt_cli::sha1;
use gkt_cli::ws;
use gkt_core::json::{self, Value};

/// What `/json/list` answers.
#[derive(Debug, Clone)]
pub enum Targets {
    /// A page target plus a target of another type, which has to be skipped.
    Page,
    /// An empty list.
    None,
    /// A body that is sent unchanged.
    Custom(String),
}

/// What the fake browser answers.
#[derive(Debug, Clone)]
pub struct Scenario {
    pub targets: Targets,
    /// Answers of the "is the page fitted" question; the last one repeats.
    pub ready: Vec<bool>,
    /// The `result` of the measurement expression.
    pub measure: Value,
    /// The `result` of the injection of `window.__inkOverflow`.
    pub inject: Value,
    /// The `result` of the probe of the text positions.
    pub probe: Value,
    /// The `result` of the pixel measurement.
    pub stats: Value,
    /// The `data` of a screenshot; `None` answers without data.
    pub screenshot: Option<String>,
    /// Answer with an error when the pixel measurement does not await its
    /// promise.
    pub await_promise: bool,
    /// Commands that answer with a protocol error.
    pub errors: Vec<String>,
    /// Send an event before the first answer.
    pub events: bool,
    /// Send a ping before the first answer.
    pub ping: bool,
    /// Send every answer in two frames.
    pub fragment: bool,
    /// The measurement throws in the page.
    pub exception: bool,
}

impl Scenario {
    /// A page target that is fitted at once and answers the measurement with
    /// `measure`.
    pub fn page(measure: Value) -> Scenario {
        Scenario {
            targets: Targets::Page,
            ready: vec![true],
            measure,
            inject: Value::Object(vec![("value".to_string(), Value::Null)]),
            probe: measure_result("{\"items\":[],\"cards\":{}}"),
            stats: measure_result("[]"),
            screenshot: Some("iVBORw0KGgo=".to_string()),
            await_promise: false,
            errors: Vec::new(),
            events: false,
            ping: false,
            fragment: false,
            exception: false,
        }
    }
}

/// The `result` of a measurement that returns `report` as a JSON string, the
/// way the page does.
pub fn measure_result(report: &str) -> Value {
    Value::Object(vec![(
        "value".to_string(),
        Value::String(report.to_string()),
    )])
}

/// A fake browser on a free port of the loopback interface.
pub struct FakeChrome {
    pub port: u16,
    stop: Arc<AtomicBool>,
}

impl FakeChrome {
    pub fn start(scenario: Scenario) -> FakeChrome {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the fake browser");
        let port = listener
            .local_addr()
            .expect("address of the fake browser")
            .port();
        listener
            .set_nonblocking(true)
            .expect("non-blocking listener");
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
                        serve(stream, &scenario, port);
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        FakeChrome { port, stop }
    }
}

impl Drop for FakeChrome {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn serve(mut stream: TcpStream, scenario: &Scenario, port: u16) {
    let mut buffer: Vec<u8> = Vec::new();
    let Some(head) = read_head(&mut stream, &mut buffer) else {
        return;
    };
    if head.to_ascii_lowercase().contains("upgrade: websocket") {
        serve_websocket(stream, buffer, &head, scenario);
    } else {
        let body = targets_body(scenario, port);
        let response = format!(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: application/json; charset=UTF-8\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\
             \r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    }
}

fn targets_body(scenario: &Scenario, port: u16) -> String {
    match &scenario.targets {
        Targets::Page => {
            let entry = |kind: &str, path: &str| {
                Value::Object(vec![
                    ("type".to_string(), Value::String(kind.to_string())),
                    ("title".to_string(), Value::String("Karten".to_string())),
                    (
                        "webSocketDebuggerUrl".to_string(),
                        Value::String(format!("ws://127.0.0.1:{port}{path}")),
                    ),
                ])
            };
            json::to_string(&Value::Array(vec![
                entry("service_worker", "/devtools/worker/2"),
                entry("page", "/devtools/page/1"),
            ]))
        }
        Targets::None => "[]".to_string(),
        Targets::Custom(body) => body.clone(),
    }
}

fn serve_websocket(mut stream: TcpStream, mut buffer: Vec<u8>, head: &str, scenario: &Scenario) {
    let Some(key) = header(head, "sec-websocket-key") else {
        return;
    };
    let accept = base64::encode(&sha1::digest(format!("{key}{}", ws::GUID).as_bytes()));
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\
         \r\n"
    );
    if stream.write_all(response.as_bytes()).is_err() {
        return;
    }

    let mut ready_index = 0usize;
    let mut greeted = false;
    loop {
        let Some(frame) = read_frame(&mut stream, &mut buffer) else {
            return;
        };
        if frame.opcode == 0x8 {
            return;
        }
        let Ok(text) = String::from_utf8(frame.payload) else {
            return;
        };
        let Ok(request) = json::parse(&text) else {
            return;
        };
        let id = request
            .get("id")
            .and_then(Value::as_usize)
            .unwrap_or_default();
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let expression = request
            .get("params")
            .and_then(|params| params.get("expression"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();

        if !greeted {
            greeted = true;
            if scenario.events {
                let event = json::to_string(&Value::Object(vec![
                    (
                        "method".to_string(),
                        Value::String("Page.loadEventFired".to_string()),
                    ),
                    ("params".to_string(), Value::Object(Vec::new())),
                ]));
                if write_frame(&mut stream, 0x1, event.as_bytes(), true).is_err() {
                    return;
                }
            }
            if scenario.ping && write_frame(&mut stream, 0x9, b"ping", true).is_err() {
                return;
            }
        }

        let missing_await = scenario.await_promise
            && expression.contains("willReadFrequently")
            && request
                .get("params")
                .and_then(|params| params.get("awaitPromise"))
                .and_then(Value::as_bool)
                != Some(true);

        let answer = if scenario.errors.contains(&method) || missing_await {
            let message = if missing_await {
                format!("{method} was sent without awaitPromise")
            } else {
                format!("{method} is not available")
            };
            json::to_string(&Value::Object(vec![
                ("id".to_string(), Value::Number(id as f64)),
                (
                    "error".to_string(),
                    Value::Object(vec![
                        ("code".to_string(), Value::Number(-32000.0)),
                        ("message".to_string(), Value::String(message)),
                    ]),
                ),
            ]))
        } else {
            json::to_string(&Value::Object(vec![
                ("id".to_string(), Value::Number(id as f64)),
                (
                    "result".to_string(),
                    result_for(&method, &expression, scenario, &mut ready_index),
                ),
            ]))
        };
        if write_answer(&mut stream, answer.as_bytes(), scenario.fragment).is_err() {
            return;
        }
    }
}

/// The `result` object of a DevTools answer.
fn result_for(
    method: &str,
    expression: &str,
    scenario: &Scenario,
    ready_index: &mut usize,
) -> Value {
    if method == "Page.captureScreenshot" {
        // The result of the command is the data itself, without a nested
        // `result` like the one of `Runtime.evaluate`.
        return match &scenario.screenshot {
            Some(data) => Value::Object(vec![("data".to_string(), Value::String(data.clone()))]),
            None => Value::Object(Vec::new()),
        };
    }
    if method != "Runtime.evaluate" {
        return Value::Object(Vec::new());
    }
    if expression.contains("data-fitted") {
        let answer = scenario
            .ready
            .get(*ready_index)
            .copied()
            .unwrap_or_else(|| scenario.ready.last().copied().unwrap_or(false));
        *ready_index += 1;
        return Value::Object(vec![(
            "result".to_string(),
            Value::Object(vec![("value".to_string(), Value::Bool(answer))]),
        )]);
    }
    if expression.contains("__inkOverflow =") {
        return Value::Object(vec![("result".to_string(), scenario.inject.clone())]);
    }
    if expression.contains("__ccEls") {
        return Value::Object(vec![("result".to_string(), scenario.probe.clone())]);
    }
    if expression.contains("willReadFrequently") {
        let mut outer = vec![("result".to_string(), scenario.stats.clone())];
        if scenario.exception {
            outer.push((
                "exceptionDetails".to_string(),
                Value::Object(vec![(
                    "text".to_string(),
                    Value::String("Uncaught".to_string()),
                )]),
            ));
        }
        return Value::Object(outer);
    }
    if expression.contains("maxDeltaHd") || expression.contains("metricOverflow") {
        let mut outer = vec![("result".to_string(), scenario.measure.clone())];
        if scenario.exception {
            outer.push((
                "exceptionDetails".to_string(),
                Value::Object(vec![(
                    "text".to_string(),
                    Value::String("Uncaught".to_string()),
                )]),
            ));
        }
        return Value::Object(outer);
    }
    Value::Object(vec![(
        "result".to_string(),
        Value::Object(vec![("value".to_string(), Value::Null)]),
    )])
}

struct RawFrame {
    opcode: u8,
    payload: Vec<u8>,
}

fn read_head(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Option<String> {
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(position) = find(buffer, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buffer[..position + 4]).into_owned();
            buffer.drain(..position + 4);
            return Some(head);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(_) => return None,
        }
    }
}

fn read_frame(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Option<RawFrame> {
    let mut chunk = [0u8; 4096];
    loop {
        if let Some((frame, used)) = decode(buffer) {
            buffer.drain(..used);
            return Some(frame);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(_) => return None,
        }
    }
}

/// Decodes one client frame. The client masks, so the payload is unmasked here.
fn decode(buffer: &[u8]) -> Option<(RawFrame, usize)> {
    if buffer.len() < 2 {
        return None;
    }
    let opcode = buffer[0] & 0x0F;
    let masked = buffer[1] & 0x80 != 0;
    let short = buffer[1] & 0x7F;
    let (length, mut offset) = match short {
        126 => {
            if buffer.len() < 4 {
                return None;
            }
            (usize::from(u16::from_be_bytes([buffer[2], buffer[3]])), 4)
        }
        127 => {
            if buffer.len() < 10 {
                return None;
            }
            let mut raw = [0u8; 8];
            raw.copy_from_slice(&buffer[2..10]);
            (u64::from_be_bytes(raw) as usize, 10)
        }
        other => (usize::from(other), 2),
    };
    let mut mask = [0u8; 4];
    if masked {
        if buffer.len() < offset + 4 {
            return None;
        }
        mask.copy_from_slice(&buffer[offset..offset + 4]);
        offset += 4;
    }
    if buffer.len() < offset + length {
        return None;
    }
    let payload = buffer[offset..offset + length]
        .iter()
        .enumerate()
        .map(|(index, byte)| {
            if masked {
                byte ^ mask[index % 4]
            } else {
                *byte
            }
        })
        .collect();
    Some((RawFrame { opcode, payload }, offset + length))
}

/// Writes one server frame. Server frames are never masked.
fn write_frame(
    stream: &mut TcpStream,
    opcode: u8,
    payload: &[u8],
    fin: bool,
) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(payload.len() + 10);
    out.push(if fin { 0x80 } else { 0x00 } | opcode);
    let length = payload.len();
    if length < 126 {
        out.push(length as u8);
    } else if length <= usize::from(u16::MAX) {
        out.push(126);
        out.extend_from_slice(&(length as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(length as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    stream.write_all(&out)
}

fn write_answer(stream: &mut TcpStream, payload: &[u8], fragment: bool) -> std::io::Result<()> {
    if !fragment {
        return write_frame(stream, 0x1, payload, true);
    }
    let cut = payload.len() / 2;
    write_frame(stream, 0x1, &payload[..cut], false)?;
    write_frame(stream, 0x0, &payload[cut..], true)
}

fn header(head: &str, name: &str) -> Option<String> {
    head.split("\r\n").find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.trim().eq_ignore_ascii_case(name) {
            Some(value.trim().to_string())
        } else {
            None
        }
    })
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
