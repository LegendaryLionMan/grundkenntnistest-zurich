//! Chrome DevTools Protocol client with the standard library only.
//!
//! The browser checks of `tools/check-cards.mjs` and `tools/check-align.mjs`
//! drive a Chrome with remote debugging. This module does the same without
//! Node: it finds the page target over the HTTP endpoint of the browser and
//! sends commands over the WebSocket of [`crate::ws`].

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use gkt_core::json::{self, Value};

use crate::ws::{self, Connection, Message};

/// Port of a Chrome started with `--remote-debugging-port=9222`.
pub const DEFAULT_PORT: u16 = 9222;
/// How often the page target is looked for.
pub const TARGET_ATTEMPTS: usize = 60;
/// Pause between two attempts.
pub const TARGET_PAUSE: Duration = Duration::from_millis(500);
/// How long one command may take. Fitting and measuring the whole deck is
/// slow, so this is generous.
pub const TIMEOUT: Duration = Duration::from_secs(120);

/// Looks up a header by name, case-insensitively.
pub fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Splits the head of an HTTP answer into status code and headers.
pub fn parse_head(head: &str) -> Result<(u16, Vec<(String, String)>), String> {
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/") {
        return Err(format!("no HTTP status line: {status_line:?}"));
    }
    let status = parts
        .next()
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("no status code in {status_line:?}"))?;
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    Ok((status, headers))
}

/// The WebSocket URL of the first page target in a `/json/list` answer.
pub fn page_target(body: &str) -> Result<String, String> {
    let value = json::parse(body).map_err(|error| format!("/json/list is not JSON: {error}"))?;
    let Some(items) = value.as_array() else {
        return Err("/json/list is not a list".to_string());
    };
    for item in items {
        if item.get("type").and_then(Value::as_str) != Some("page") {
            continue;
        }
        if let Some(url) = item.get("webSocketDebuggerUrl").and_then(Value::as_str) {
            if !url.is_empty() {
                return Ok(url.to_string());
            }
        }
    }
    Err("no page target in /json/list".to_string())
}

/// Reads `path` from the DevTools HTTP endpoint on `127.0.0.1:port`.
pub fn http_get(port: u16, path: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|error| format!("cannot reach the DevTools endpoint on port {port}: {error}"))?;
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    let request = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Accept: application/json\r\n\
         Connection: close\r\n\
         \r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("cannot ask the DevTools endpoint on port {port}: {error}"))?;

    let mut raw: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(position) = ws::find(&raw, b"\r\n\r\n") {
            break position + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                return Err(
                    "the DevTools endpoint closed before the headers were complete".to_string(),
                );
            }
            Ok(count) => raw.extend_from_slice(&chunk[..count]),
            Err(error) => {
                return Err(format!(
                    "reading from the DevTools endpoint failed: {error}"
                ));
            }
        }
    };
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let (status, headers) = parse_head(&head)?;
    if status != 200 {
        return Err(format!(
            "the DevTools endpoint answered {path} with status {status}"
        ));
    }

    let mut body = raw[head_end..].to_vec();
    let length =
        header_value(&headers, "content-length").and_then(|value| value.parse::<usize>().ok());
    match length {
        Some(length) => {
            while body.len() < length {
                match stream.read(&mut chunk) {
                    Ok(0) => {
                        return Err("the DevTools endpoint closed inside the body".to_string());
                    }
                    Ok(count) => body.extend_from_slice(&chunk[..count]),
                    Err(error) => return Err(format!("reading the body failed: {error}")),
                }
            }
            body.truncate(length);
        }
        None => {
            // Without a length the answer ends when the connection closes.
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => body.extend_from_slice(&chunk[..count]),
                    Err(error) => return Err(format!("reading the body failed: {error}")),
                }
            }
        }
    }
    String::from_utf8(body)
        .map_err(|error| format!("the answer of the DevTools endpoint is not UTF-8: {error}"))
}

/// Looks for a page target, `attempts` times with `pause` between them.
pub fn find_page_target_with(
    port: u16,
    attempts: usize,
    pause: Duration,
) -> Result<String, String> {
    let mut last = String::from("the endpoint did not answer");
    for _ in 0..attempts {
        match http_get(port, "/json/list").and_then(|body| page_target(&body)) {
            Ok(url) => return Ok(url),
            Err(message) => last = message,
        }
        std::thread::sleep(pause);
    }
    Err(format!("no CDP target on port {port}: {last}"))
}

/// Looks for a page target with the patience of the Node tools.
pub fn find_page_target(port: u16) -> Result<String, String> {
    find_page_target_with(port, TARGET_ATTEMPTS, TARGET_PAUSE)
}

/// A connection to one page target.
#[derive(Debug)]
pub struct Session {
    connection: Connection,
    next_id: u64,
}

impl Session {
    /// Connects to the page target of a Chrome on `port`.
    pub fn connect(port: u16) -> Result<Session, String> {
        Session::connect_with(port, TARGET_ATTEMPTS, TARGET_PAUSE)
    }

    /// Connects with an explicit patience for the target lookup.
    pub fn connect_with(port: u16, attempts: usize, pause: Duration) -> Result<Session, String> {
        let url = find_page_target_with(port, attempts, pause)?;
        let connection = Connection::connect(&url, TIMEOUT)?;
        Ok(Session {
            connection,
            next_id: 0,
        })
    }

    /// Sends one command and waits for its answer.
    ///
    /// Events of the browser and answers to earlier commands are skipped; a
    /// protocol error becomes an `Err`.
    pub fn send(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let request = json::to_string(&Value::Object(vec![
            ("id".to_string(), Value::Number(id as f64)),
            ("method".to_string(), Value::String(method.to_string())),
            ("params".to_string(), params),
        ]));
        self.connection.send_text(&request)?;
        loop {
            match self.connection.read_message()? {
                Message::Text(text) => {
                    let message = json::parse(&text)
                        .map_err(|error| format!("the browser sent invalid JSON: {error}"))?;
                    let Some(answer) = message.get("id").and_then(Value::as_usize) else {
                        continue; // an event of the browser
                    };
                    if answer != id as usize {
                        continue; // the answer to an earlier command
                    }
                    if let Some(error) = message.get("error") {
                        return Err(format!("{method}: {}", json::to_string(error)));
                    }
                    return Ok(message.get("result").cloned().unwrap_or(Value::Null));
                }
                Message::Binary(_) => continue,
                Message::Close => {
                    return Err(format!(
                        "the browser closed the connection while waiting for {method}"
                    ));
                }
            }
        }
    }

    /// Runs an expression in the page and returns the `result` of the answer
    /// (what the Node tools read as `r.result`). An exception in the page
    /// becomes an `Err`.
    pub fn evaluate(&mut self, expression: &str) -> Result<Value, String> {
        self.evaluate_with(expression, false)
    }

    /// Runs an expression in the page, optionally waiting for a promise.
    pub fn evaluate_with(
        &mut self,
        expression: &str,
        await_promise: bool,
    ) -> Result<Value, String> {
        let mut params = vec![
            (
                "expression".to_string(),
                Value::String(expression.to_string()),
            ),
            ("returnByValue".to_string(), Value::Bool(true)),
        ];
        if await_promise {
            params.push(("awaitPromise".to_string(), Value::Bool(true)));
        }
        let answer = self.send("Runtime.evaluate", Value::Object(params))?;
        if let Some(details) = answer.get("exceptionDetails") {
            return Err(format!(
                "the page threw an exception: {}",
                json::to_string(details)
            ));
        }
        Ok(answer.get("result").cloned().unwrap_or(Value::Null))
    }

    /// The `value` of [`Session::evaluate`], `null` when there is none.
    pub fn evaluate_value(&mut self, expression: &str) -> Result<Value, String> {
        let result = self.evaluate(expression)?;
        Ok(result.get("value").cloned().unwrap_or(Value::Null))
    }

    /// Runs an expression that returns a promise and waits for its result.
    pub fn evaluate_awaiting(&mut self, expression: &str) -> Result<Value, String> {
        self.evaluate_with(expression, true)
    }

    /// The `value` of [`Session::evaluate_awaiting`] parsed as JSON.
    pub fn evaluate_json_awaiting(&mut self, expression: &str) -> Result<Value, String> {
        let result = self.evaluate_awaiting(expression)?;
        let value = result.get("value").cloned().unwrap_or(Value::Null);
        let Some(text) = value.as_str() else {
            return Err("the measurement of the page is not a string".to_string());
        };
        json::parse(text)
            .map_err(|error| format!("the measurement of the page is not JSON: {error}"))
    }

    /// The `value` of [`Session::evaluate`] parsed as JSON. The measurements of
    /// the page return their report as a JSON string.
    pub fn evaluate_json(&mut self, expression: &str) -> Result<Value, String> {
        let value = self.evaluate_value(expression)?;
        let Some(text) = value.as_str() else {
            return Err("the measurement of the page is not a string".to_string());
        };
        json::parse(text)
            .map_err(|error| format!("the measurement of the page is not JSON: {error}"))
    }

    /// Closes the connection.
    pub fn close(&mut self) {
        let _ = self.connection.send_close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_of_an_http_answer_is_parsed() {
        let head =
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n";
        let (status, headers) = parse_head(head).expect("head");
        assert_eq!(status, 200);
        assert_eq!(header_value(&headers, "content-length"), Some("12"));
        assert_eq!(
            header_value(&headers, "Content-Type"),
            Some("application/json")
        );
        assert_eq!(header_value(&headers, "missing"), None);

        assert!(parse_head("garbage").is_err());
        assert!(parse_head("HTTP/1.1 abc OK\r\n\r\n").is_err());
        assert!(parse_head("").is_err());
    }

    #[test]
    fn the_first_page_target_is_used() {
        let body = r#"[
            {"type": "service_worker", "webSocketDebuggerUrl": "ws://127.0.0.1:1/w"},
            {"type": "page", "webSocketDebuggerUrl": "ws://127.0.0.1:2/p"},
            {"type": "page", "webSocketDebuggerUrl": "ws://127.0.0.1:3/p2"}
        ]"#;
        assert_eq!(page_target(body).expect("target"), "ws://127.0.0.1:2/p");
    }

    #[test]
    fn a_list_without_a_usable_page_target_is_an_error() {
        assert!(page_target("[]").is_err());
        assert!(page_target(r#"[{"type": "page"}]"#).is_err());
        assert!(page_target(r#"[{"type": "page", "webSocketDebuggerUrl": ""}]"#).is_err());
        assert!(page_target(r#"[{"type": "browser", "webSocketDebuggerUrl": "ws://x"}]"#).is_err());
        assert!(page_target("{}").is_err());
        assert!(page_target("not json").is_err());
    }
}
