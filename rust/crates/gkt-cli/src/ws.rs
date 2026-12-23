//! WebSocket handshake and frame codec (RFC 6455), standard library only.
//!
//! The browser checks talk to Chrome over the DevTools protocol, and that is a
//! WebSocket. This module holds the parts that need no socket: the handshake
//! and the frames. [`crate::cdp`] adds the socket and the request/response
//! loop.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::base64;
use crate::sha1;

/// The magic string of RFC 6455, section 1.3.
pub const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

pub const OPCODE_CONTINUATION: u8 = 0x0;
pub const OPCODE_TEXT: u8 = 0x1;
pub const OPCODE_BINARY: u8 = 0x2;
pub const OPCODE_CLOSE: u8 = 0x8;
pub const OPCODE_PING: u8 = 0x9;
pub const OPCODE_PONG: u8 = 0xA;

/// Largest payload accepted from the browser (64 MiB).
///
/// A card report of the whole deck is a few hundred kilobytes; the limit only
/// keeps a broken or foreign server from allocating without end.
pub const MAX_PAYLOAD: u64 = 64 * 1024 * 1024;

/// A decoded WebSocket frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// `true` when this frame ends the message.
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/// The `Sec-WebSocket-Accept` value that belongs to a `Sec-WebSocket-Key`.
pub fn accept_key(key: &str) -> String {
    let mut input = String::with_capacity(key.len() + GUID.len());
    input.push_str(key);
    input.push_str(GUID);
    base64::encode(&sha1::digest(input.as_bytes()))
}

/// The HTTP request that opens the WebSocket connection.
///
/// No `Origin` header: Chrome refuses an upgrade from a page origin unless it
/// is explicitly allowed, and a command line tool has none.
pub fn handshake_request(host: &str, path: &str, key: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {host}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\n\
         Sec-WebSocket-Version: 13\r\n\
         \r\n"
    )
}

/// Checks the answer of the server: status `101` and the accept value that
/// belongs to `key`. Header names are compared case-insensitively.
pub fn check_handshake_response(head: &str, key: &str) -> Result<(), String> {
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or_default();
    let status = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/") {
        return Err(format!(
            "the browser did not answer with HTTP: {status_line:?}"
        ));
    }
    if status != "101" {
        return Err(format!(
            "the browser refused the WebSocket upgrade (status {status})"
        ));
    }
    let expected = accept_key(key);
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("sec-websocket-accept") {
            if value.trim() == expected {
                return Ok(());
            }
            return Err("the browser answered with a wrong Sec-WebSocket-Accept".to_string());
        }
    }
    Err("the answer of the browser has no Sec-WebSocket-Accept header".to_string())
}

/// Encodes one client frame. Client frames are always masked.
pub fn encode_frame(opcode: u8, payload: &[u8], mask: [u8; 4], fin: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(if fin { 0x80 } else { 0x00 } | (opcode & 0x0F));
    let length = payload.len();
    if length < 126 {
        out.push(0x80 | length as u8);
    } else if length <= usize::from(u16::MAX) {
        out.push(0x80 | 126);
        out.extend_from_slice(&(length as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(length as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    for (index, byte) in payload.iter().enumerate() {
        out.push(byte ^ mask[index % 4]);
    }
    out
}

/// Decodes the frame at the front of `buffer`.
///
/// Returns `Ok(None)` when the buffer does not hold a complete frame yet, and
/// `Ok(Some((frame, used)))` with the number of bytes the frame occupies.
pub fn decode_frame(buffer: &[u8]) -> Result<Option<(Frame, usize)>, String> {
    let Some(&first) = buffer.first() else {
        return Ok(None);
    };
    let Some(&second) = buffer.get(1) else {
        return Ok(None);
    };
    if first & 0x70 != 0 {
        return Err("reserved WebSocket bits are set without a negotiated extension".to_string());
    }
    let fin = first & 0x80 != 0;
    let opcode = first & 0x0F;
    let masked = second & 0x80 != 0;
    let short = second & 0x7F;

    let (length, mut offset) = match short {
        126 => {
            let Some(bytes) = buffer.get(2..4) else {
                return Ok(None);
            };
            (u64::from(u16::from_be_bytes([bytes[0], bytes[1]])), 4usize)
        }
        127 => {
            let Some(bytes) = buffer.get(2..10) else {
                return Ok(None);
            };
            let mut raw = [0u8; 8];
            raw.copy_from_slice(bytes);
            (u64::from_be_bytes(raw), 10usize)
        }
        other => (u64::from(other), 2usize),
    };
    if length > MAX_PAYLOAD {
        return Err(format!(
            "a frame of {length} bytes is larger than the limit of {MAX_PAYLOAD} bytes"
        ));
    }

    let mut mask = [0u8; 4];
    if masked {
        let Some(bytes) = buffer.get(offset..offset + 4) else {
            return Ok(None);
        };
        mask.copy_from_slice(bytes);
        offset += 4;
    }
    let length = length as usize;
    let Some(payload) = buffer.get(offset..offset + length) else {
        return Ok(None);
    };
    let payload = if masked {
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4])
            .collect()
    } else {
        payload.to_vec()
    };
    Ok(Some((
        Frame {
            fin,
            opcode,
            payload,
        },
        offset + length,
    )))
}

/// A message from the browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
    /// The browser closed the connection.
    Close,
}

/// Splits a `ws://` URL into host, port and path.
///
/// The DevTools endpoint of a local Chrome is plain `ws`; `wss` (TLS) is not
/// supported, because nothing here terminates TLS.
pub fn split_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("ws://")
        .ok_or_else(|| format!("only ws:// URLs are supported, not {url:?}"))?;
    let (authority, path) = match rest.find('/') {
        Some(position) => (&rest[..position], &rest[position..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(format!("{url:?} has no host"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => {
            let port = port
                .parse::<u16>()
                .map_err(|_| format!("{url:?} has no valid port"))?;
            (host, port)
        }
        None => (authority, 80),
    };
    if host.is_empty() {
        return Err(format!("{url:?} has no host"));
    }
    Ok((host.to_string(), port, path.to_string()))
}

/// The `Sec-WebSocket-Key` of one handshake: 16 bytes that differ per call.
///
/// `RandomState` is seeded by the operating system, so the key is not
/// predictable; it only has to be unique per connection.
fn handshake_key() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or_default();
    let mut bytes = [0u8; 16];
    for (index, chunk) in bytes.chunks_exact_mut(8).enumerate() {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(index as u64);
        hasher.write_u64(nanos);
        hasher.write_u64(u64::from(std::process::id()));
        chunk.copy_from_slice(&hasher.finish().to_be_bytes());
    }
    base64::encode(&bytes)
}

/// Position of `needle` in `haystack`.
pub(crate) fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// A WebSocket connection over a TCP socket.
#[derive(Debug)]
pub struct Connection {
    stream: TcpStream,
    buffer: Vec<u8>,
    hasher: RandomState,
    counter: u64,
}

impl Connection {
    /// Opens the connection to a `ws://` URL and performs the handshake.
    pub fn connect(url: &str, timeout: Duration) -> Result<Connection, String> {
        let (host, port, path) = split_url(url)?;
        let mut stream = TcpStream::connect((host.as_str(), port))
            .map_err(|error| format!("cannot reach {host}:{port}: {error}"))?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|error| format!("cannot set the read timeout: {error}"))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|error| format!("cannot set the write timeout: {error}"))?;
        let key = handshake_key();
        let request = handshake_request(&format!("{host}:{port}"), &path, &key);
        stream
            .write_all(request.as_bytes())
            .map_err(|error| format!("cannot send the WebSocket handshake: {error}"))?;

        let mut connection = Connection {
            stream,
            buffer: Vec::new(),
            hasher: RandomState::new(),
            counter: 0,
        };
        let head = connection.read_head()?;
        check_handshake_response(&head, &key)?;
        Ok(connection)
    }

    /// Sends one text message.
    pub fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.send_frame(OPCODE_TEXT, text.as_bytes())
    }

    /// Answers a ping of the browser.
    pub fn send_pong(&mut self, payload: &[u8]) -> Result<(), String> {
        self.send_frame(OPCODE_PONG, payload)
    }

    /// Sends a close frame. Errors are not interesting any more at that point.
    pub fn send_close(&mut self) -> Result<(), String> {
        self.send_frame(OPCODE_CLOSE, &[])
    }

    /// Reads the next message. Ping and pong frames are handled here; a close
    /// frame ends the connection with [`Message::Close`].
    pub fn read_message(&mut self) -> Result<Message, String> {
        let mut payload: Vec<u8> = Vec::new();
        let mut opcode: Option<u8> = None;
        loop {
            let frame = self.read_frame()?;
            match frame.opcode {
                OPCODE_CONTINUATION => {
                    if opcode.is_none() {
                        return Err("the browser sent a continuation without a message".to_string());
                    }
                    payload.extend_from_slice(&frame.payload);
                }
                OPCODE_TEXT | OPCODE_BINARY => {
                    if opcode.is_some() {
                        return Err(
                            "the browser started a second message before the first ended"
                                .to_string(),
                        );
                    }
                    opcode = Some(frame.opcode);
                    payload.extend_from_slice(&frame.payload);
                }
                OPCODE_CLOSE => return Ok(Message::Close),
                OPCODE_PING => {
                    self.send_frame(OPCODE_PONG, &frame.payload)?;
                    continue;
                }
                OPCODE_PONG => continue,
                other => {
                    return Err(format!("the browser used the unsupported opcode {other}"));
                }
            }
            if frame.fin {
                return match opcode {
                    Some(OPCODE_TEXT) => String::from_utf8(payload)
                        .map(Message::Text)
                        .map_err(|error| format!("the browser sent invalid UTF-8: {error}")),
                    Some(OPCODE_BINARY) => Ok(Message::Binary(payload)),
                    _ => Err("the browser sent an empty message".to_string()),
                };
            }
        }
    }

    /// Reads the head of the handshake answer; the rest stays in the buffer.
    fn read_head(&mut self) -> Result<String, String> {
        loop {
            if let Some(position) = find(&self.buffer, b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&self.buffer[..position + 4]).into_owned();
                self.buffer.drain(..position + 4);
                return Ok(head);
            }
            self.fill()?;
        }
    }

    fn read_frame(&mut self) -> Result<Frame, String> {
        loop {
            if let Some((frame, used)) = decode_frame(&self.buffer)? {
                self.buffer.drain(..used);
                return Ok(frame);
            }
            self.fill()?;
        }
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
        let mask = self.mask_key();
        let bytes = encode_frame(opcode, payload, mask, true);
        self.stream
            .write_all(&bytes)
            .map_err(|error| format!("writing to the browser failed: {error}"))
    }

    /// A fresh masking key: a client must not reuse one inside a connection.
    fn mask_key(&mut self) -> [u8; 4] {
        self.counter = self.counter.wrapping_add(1);
        let mut hasher = self.hasher.build_hasher();
        hasher.write_u64(self.counter);
        hasher.write_u64(u64::from(std::process::id()));
        let value = hasher.finish();
        [
            (value >> 24) as u8,
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
        ]
    }

    /// Reads more bytes into the buffer.
    fn fill(&mut self) -> Result<(), String> {
        let mut chunk = [0u8; 8192];
        match self.stream.read(&mut chunk) {
            Ok(0) => Err("the browser closed the connection".to_string()),
            Ok(count) => {
                self.buffer.extend_from_slice(&chunk[..count]);
                Ok(())
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => Ok(()),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                Err("timed out waiting for the browser".to_string())
            }
            Err(error) => Err(format!("reading from the browser failed: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(status: &str, accept: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Accept: {accept}\r\n\
             \r\n"
        )
    }

    #[test]
    fn accept_key_matches_the_rfc_example() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn handshake_request_asks_for_the_upgrade() {
        let request = handshake_request("127.0.0.1:9222", "/devtools/page/ABC", "KEY==");
        assert!(request.starts_with("GET /devtools/page/ABC HTTP/1.1\r\n"));
        assert!(request.contains("Host: 127.0.0.1:9222\r\n"));
        assert!(request.contains("Upgrade: websocket\r\n"));
        assert!(request.contains("Connection: Upgrade\r\n"));
        assert!(request.contains("Sec-WebSocket-Key: KEY==\r\n"));
        assert!(request.contains("Sec-WebSocket-Version: 13\r\n"));
        assert!(request.ends_with("\r\n\r\n"));
        assert!(!request.to_lowercase().contains("origin:"));
    }

    #[test]
    fn handshake_response_is_checked_against_the_key() {
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let good = response("101 Switching Protocols", &accept_key(key));
        assert_eq!(check_handshake_response(&good, key), Ok(()));
        // Header names are case-insensitive.
        let lower = good.replace("Sec-WebSocket-Accept", "sec-websocket-accept");
        assert_eq!(check_handshake_response(&lower, key), Ok(()));

        assert!(
            check_handshake_response(&response("101 Switching Protocols", "wrong"), key).is_err()
        );
        assert!(
            check_handshake_response(&response("403 Forbidden", &accept_key(key)), key).is_err()
        );
        assert!(check_handshake_response("HTTP/1.1 101 Switching Protocols\r\n\r\n", key).is_err());
        assert!(check_handshake_response("garbage", key).is_err());
        assert!(check_handshake_response("", key).is_err());
    }

    #[test]
    fn text_frames_round_trip_through_encode_and_decode() {
        let mask = [0x01, 0x02, 0x03, 0x04];
        let payload = b"{\"id\":1,\"method\":\"Page.enable\"}";
        let bytes = encode_frame(OPCODE_TEXT, payload, mask, true);
        // A client frame is masked and marked as final.
        assert_eq!(bytes[0], 0x81);
        assert_eq!(bytes[1], 0x80 | payload.len() as u8);
        let (frame, used) = decode_frame(&bytes)
            .expect("decode")
            .expect("complete frame");
        assert_eq!(used, bytes.len());
        assert_eq!(
            frame,
            Frame {
                fin: true,
                opcode: OPCODE_TEXT,
                payload: payload.to_vec(),
            }
        );
    }

    #[test]
    fn decode_frame_reports_that_it_needs_more_bytes() {
        let bytes = encode_frame(OPCODE_TEXT, b"hello", [1, 2, 3, 4], true);
        for cut in 0..bytes.len() {
            assert_eq!(decode_frame(&bytes[..cut]), Ok(None), "cut at {cut}");
        }
        assert!(decode_frame(&bytes).expect("decode").is_some());
    }

    #[test]
    fn decode_frame_reads_the_extended_payload_lengths() {
        // 126: the length follows in 16 bits.
        let payload = vec![b'x'; 300];
        let bytes = encode_frame(OPCODE_BINARY, &payload, [9, 9, 9, 9], true);
        assert_eq!(bytes[1], 0x80 | 126);
        let (frame, used) = decode_frame(&bytes).expect("decode").expect("frame");
        assert_eq!(used, bytes.len());
        assert_eq!(frame.payload, payload);

        // 127: the length follows in 64 bits.
        let payload = vec![b'y'; 70_000];
        let bytes = encode_frame(OPCODE_BINARY, &payload, [7, 7, 7, 7], true);
        assert_eq!(bytes[1], 0x80 | 127);
        let (frame, used) = decode_frame(&bytes).expect("decode").expect("frame");
        assert_eq!(used, bytes.len());
        assert_eq!(frame.payload.len(), 70_000);
    }

    #[test]
    fn unmasked_server_frames_are_decoded() {
        // The browser never masks: a frame without the mask bit is the normal case.
        let mut bytes = vec![0x81, 0x05];
        bytes.extend_from_slice(b"hello");
        let (frame, used) = decode_frame(&bytes).expect("decode").expect("frame");
        assert_eq!(used, 7);
        assert_eq!(
            frame,
            Frame {
                fin: true,
                opcode: OPCODE_TEXT,
                payload: b"hello".to_vec(),
            }
        );
    }

    #[test]
    fn decode_frame_rejects_reserved_bits_and_oversized_payloads() {
        let mut bytes = vec![0x81, 0x05];
        bytes.extend_from_slice(b"hello");
        bytes[0] |= 0x40; // RSV1 without a negotiated extension
        assert!(decode_frame(&bytes).is_err());

        // A 64-bit length beyond the limit is refused before anything is allocated.
        let mut huge = vec![0x82, 0x7F];
        huge.extend_from_slice(&(MAX_PAYLOAD + 1).to_be_bytes());
        assert!(decode_frame(&huge).is_err());
    }

    #[test]
    fn a_websocket_url_is_split_into_host_port_and_path() {
        assert_eq!(
            split_url("ws://127.0.0.1:9222/devtools/page/AB").expect("url"),
            (
                "127.0.0.1".to_string(),
                9222,
                "/devtools/page/AB".to_string()
            )
        );
        // Without a port the default of the scheme applies, without a path "/".
        assert_eq!(
            split_url("ws://localhost/x").expect("url"),
            ("localhost".to_string(), 80, "/x".to_string())
        );
        assert_eq!(
            split_url("ws://localhost").expect("url"),
            ("localhost".to_string(), 80, "/".to_string())
        );
        assert!(split_url("http://127.0.0.1:9222/x").is_err());
        assert!(split_url("wss://127.0.0.1:9222/x").is_err());
        assert!(split_url("ws:///x").is_err());
        assert!(split_url("ws://127.0.0.1:port/x").is_err());
    }
}
