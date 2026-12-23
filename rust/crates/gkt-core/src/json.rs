//! Minimal, dependency-free JSON reader and writer.
//!
//! JSON is the wire format between the browser host and the Wasm module, so
//! the reader treats its input as untrusted: malformed documents return a
//! [`JsonError`] and never panic, and nesting deeper than [`MAX_DEPTH`] is
//! rejected before the recursive descent can exhaust the stack. The writer is
//! iterative for the same reason and renders non-finite numbers as `null`.

use std::fmt;

/// Maximum number of nested arrays and objects accepted by [`parse`].
///
/// A document with 65 nested arrays or objects is rejected with
/// [`JsonError::DepthLimit`]; 64 levels are accepted.
pub const MAX_DEPTH: usize = 64;

/// A parsed JSON value.
///
/// Objects keep their entries in source order. When a key appears more than
/// once, [`Value::get`] returns the last occurrence.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// Looks up a key in an object. Returns `None` for non-objects and missing
    /// keys.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries
                .iter()
                .rev()
                .find(|(entry_key, _)| entry_key == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Returns the string behind a [`Value::String`].
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// Returns the boolean behind a [`Value::Bool`].
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns the number behind a [`Value::Number`].
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns the items behind a [`Value::Array`].
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Returns the entries behind a [`Value::Object`].
    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(entries) => Some(entries),
            _ => None,
        }
    }

    /// Returns a non-negative integer that fits into a `u32`.
    ///
    /// Fractional, negative, non-finite and out-of-range numbers return `None`.
    pub fn as_u32(&self) -> Option<u32> {
        let number = self.as_f64()?;
        if number.is_finite()
            && number >= 0.0
            && number.fract() == 0.0
            && number <= f64::from(u32::MAX)
        {
            Some(number as u32)
        } else {
            None
        }
    }

    /// Returns a non-negative integer that fits into a `usize`.
    ///
    /// Fractional, negative, non-finite and out-of-range numbers return `None`.
    pub fn as_usize(&self) -> Option<usize> {
        let number = self.as_f64()?;
        if number.is_finite()
            && number >= 0.0
            && number.fract() == 0.0
            && number < usize::MAX as f64
        {
            Some(number as usize)
        } else {
            None
        }
    }

    /// Returns `true` for [`Value::Null`].
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
}

/// Everything that can go wrong while reading JSON.
///
/// Offsets are byte offsets into the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonError {
    /// The input ended in the middle of a value, string, number or container.
    UnexpectedEnd,
    /// A byte appeared where the JSON grammar does not allow it.
    UnexpectedByte { offset: usize, byte: u8 },
    /// Extra non-whitespace data followed the top-level value.
    TrailingData { offset: usize },
    /// A raw control character (`U+0000` to `U+001F`) appeared inside a string.
    ControlCharacter { offset: usize },
    /// A backslash was followed by an unknown escape character.
    InvalidEscape { offset: usize },
    /// A `\u` escape did not contain four hexadecimal digits.
    InvalidUnicodeEscape { offset: usize },
    /// A surrogate code unit was not part of a valid surrogate pair.
    UnpairedSurrogate { offset: usize },
    /// A number did not match the JSON number grammar.
    InvalidNumber { offset: usize },
    /// A number overflowed the range of `f64`.
    NumberOutOfRange { offset: usize },
    /// Arrays or objects were nested deeper than [`MAX_DEPTH`].
    DepthLimit { limit: usize },
    /// A string slice did not fall on UTF-8 character boundaries.
    ///
    /// This is defensive: the input is a `&str`, so the condition cannot occur
    /// for any well-formed caller.
    InvalidUtf8 { offset: usize },
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonError::UnexpectedEnd => write!(f, "unexpected end of JSON input"),
            JsonError::UnexpectedByte { offset, byte } => {
                write!(f, "unexpected byte 0x{byte:02X} at offset {offset}")
            }
            JsonError::TrailingData { offset } => {
                write!(f, "unexpected trailing data at offset {offset}")
            }
            JsonError::ControlCharacter { offset } => {
                write!(f, "unescaped control character at offset {offset}")
            }
            JsonError::InvalidEscape { offset } => {
                write!(f, "invalid escape sequence at offset {offset}")
            }
            JsonError::InvalidUnicodeEscape { offset } => {
                write!(f, "invalid \\u escape at offset {offset}")
            }
            JsonError::UnpairedSurrogate { offset } => {
                write!(f, "unpaired surrogate at offset {offset}")
            }
            JsonError::InvalidNumber { offset } => {
                write!(f, "invalid number at offset {offset}")
            }
            JsonError::NumberOutOfRange { offset } => {
                write!(f, "number out of range at offset {offset}")
            }
            JsonError::DepthLimit { limit } => {
                write!(f, "nesting deeper than {limit} is not allowed")
            }
            JsonError::InvalidUtf8 { offset } => {
                write!(f, "invalid UTF-8 at offset {offset}")
            }
        }
    }
}

impl std::error::Error for JsonError {}

/// Parses a complete JSON document.
///
/// Leading and trailing JSON whitespace is allowed. Any other trailing data is
/// an error. The parser enforces [`MAX_DEPTH`] and returns a [`JsonError`] for
/// every malformed input; it never panics.
pub fn parse(input: &str) -> Result<Value, JsonError> {
    let mut parser = Parser {
        input,
        bytes: input.as_bytes(),
        pos: 0,
    };
    let value = parser.parse_value(0)?;
    parser.skip_whitespace();
    if parser.pos != parser.bytes.len() {
        return Err(JsonError::TrailingData { offset: parser.pos });
    }
    Ok(value)
}

/// Serialises a value as compact JSON.
///
/// Strings are written as UTF-8 with only the mandatory escapes (`"`, `\` and
/// control characters), so umlauts and other non-ASCII text stay readable.
/// Non-finite numbers (which have no JSON representation) are written as
/// `null`. The writer uses an explicit stack, so even deeply nested values
/// cannot overflow the call stack.
pub fn to_string(value: &Value) -> String {
    let mut out = String::new();
    let mut stack = vec![Task::Value(value)];
    while let Some(task) = stack.pop() {
        match task {
            Task::Value(Value::Null) => out.push_str("null"),
            Task::Value(Value::Bool(true)) => out.push_str("true"),
            Task::Value(Value::Bool(false)) => out.push_str("false"),
            Task::Value(Value::Number(number)) => write_number(*number, &mut out),
            Task::Value(Value::String(text)) => write_string(text, &mut out),
            Task::Value(Value::Array(items)) => {
                out.push('[');
                stack.push(Task::Punctuation("]"));
                for (index, item) in items.iter().enumerate().rev() {
                    stack.push(Task::Value(item));
                    if index > 0 {
                        stack.push(Task::Punctuation(","));
                    }
                }
            }
            Task::Value(Value::Object(entries)) => {
                out.push('{');
                stack.push(Task::Punctuation("}"));
                for (index, (key, item)) in entries.iter().enumerate().rev() {
                    stack.push(Task::Value(item));
                    stack.push(Task::Key(key));
                    if index > 0 {
                        stack.push(Task::Punctuation(","));
                    }
                }
            }
            Task::Key(key) => {
                write_string(key, &mut out);
                out.push(':');
            }
            Task::Punctuation(text) => out.push_str(text),
        }
    }
    out
}

/// Serialises a value as indented JSON, like
/// `JSON.stringify(value, null, indent)` in the browser.
///
/// One entry per line, `": "` between a key and its value, empty objects and
/// arrays stay on one line (`{}`, `[]`). Keys keep their order and the numbers
/// and strings are written exactly as in [`to_string`]. The writer uses an
/// explicit stack, so even deeply nested values cannot overflow the call stack.
pub fn to_string_pretty(value: &Value, indent: usize) -> String {
    let mut out = String::new();
    let mut stack = vec![PrettyTask::Value(value, 0)];
    while let Some(task) = stack.pop() {
        match task {
            PrettyTask::Value(Value::Null, _) => out.push_str("null"),
            PrettyTask::Value(Value::Bool(true), _) => out.push_str("true"),
            PrettyTask::Value(Value::Bool(false), _) => out.push_str("false"),
            PrettyTask::Value(Value::Number(number), _) => write_number(*number, &mut out),
            PrettyTask::Value(Value::String(text), _) => write_string(text, &mut out),
            PrettyTask::Value(Value::Array(items), depth) => {
                if items.is_empty() {
                    out.push_str("[]");
                    continue;
                }
                out.push('[');
                let child = depth + 1;
                stack.push(PrettyTask::Close("]", depth));
                for (index, item) in items.iter().enumerate().rev() {
                    stack.push(PrettyTask::Value(item, child));
                    stack.push(PrettyTask::Break {
                        comma: index > 0,
                        depth: child,
                    });
                }
            }
            PrettyTask::Value(Value::Object(entries), depth) => {
                if entries.is_empty() {
                    out.push_str("{}");
                    continue;
                }
                out.push('{');
                let child = depth + 1;
                stack.push(PrettyTask::Close("}", depth));
                for (index, (key, item)) in entries.iter().enumerate().rev() {
                    stack.push(PrettyTask::Value(item, child));
                    stack.push(PrettyTask::Key(key));
                    stack.push(PrettyTask::Break {
                        comma: index > 0,
                        depth: child,
                    });
                }
            }
            PrettyTask::Key(key) => {
                write_string(key, &mut out);
                out.push_str(": ");
            }
            PrettyTask::Break { comma, depth } => {
                if comma {
                    out.push(',');
                }
                out.push('\n');
                push_indent(&mut out, depth, indent);
            }
            PrettyTask::Close(text, depth) => {
                out.push('\n');
                push_indent(&mut out, depth, indent);
                out.push_str(text);
            }
        }
    }
    out
}

fn push_indent(out: &mut String, depth: usize, indent: usize) {
    for _ in 0..depth * indent {
        out.push(' ');
    }
}

enum PrettyTask<'a> {
    Value(&'a Value, usize),
    Key(&'a str),
    Break { comma: bool, depth: usize },
    Close(&'static str, usize),
}

enum Task<'a> {
    Value(&'a Value),
    Key(&'a str),
    Punctuation(&'static str),
}

fn write_number(number: f64, out: &mut String) {
    if !number.is_finite() {
        out.push_str("null");
    } else if number == 0.0 {
        out.push('0');
    } else if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        // Integer in the exact range of f64: print without a fraction.
        out.push_str(&(number as i64).to_string());
    } else if number.abs() >= 1e16 || number.abs() < 1e-6 {
        out.push_str(&format!("{number:e}"));
    } else {
        out.push_str(&number.to_string());
    }
}

fn write_string(text: &str, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                let code = control as usize;
                out.push_str("\\u00");
                out.push(HEX[(code >> 4) & 0x0F] as char);
                out.push(HEX[code & 0x0F] as char);
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn slice(&self, start: usize, end: usize) -> Result<&'a str, JsonError> {
        self.input
            .get(start..end)
            .ok_or(JsonError::InvalidUtf8 { offset: start })
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Value, JsonError> {
        self.skip_whitespace();
        let byte = match self.peek() {
            Some(byte) => byte,
            None => return Err(JsonError::UnexpectedEnd),
        };
        match byte {
            b'{' => self.parse_object(depth),
            b'[' => self.parse_array(depth),
            b'"' => self.parse_string().map(Value::String),
            b't' => self.parse_literal(b"true", Value::Bool(true)),
            b'f' => self.parse_literal(b"false", Value::Bool(false)),
            b'n' => self.parse_literal(b"null", Value::Null),
            b'-' | b'0'..=b'9' => self.parse_number().map(Value::Number),
            other => Err(JsonError::UnexpectedByte {
                offset: self.pos,
                byte: other,
            }),
        }
    }

    fn parse_literal(&mut self, literal: &[u8], value: Value) -> Result<Value, JsonError> {
        let end = self
            .pos
            .checked_add(literal.len())
            .ok_or(JsonError::UnexpectedEnd)?;
        if self.bytes.get(self.pos..end) != Some(literal) {
            let byte = self.peek().unwrap_or(0);
            return Err(JsonError::UnexpectedByte {
                offset: self.pos,
                byte,
            });
        }
        self.pos = end;
        Ok(value)
    }

    fn parse_array(&mut self, depth: usize) -> Result<Value, JsonError> {
        let child_depth = depth + 1;
        if child_depth > MAX_DEPTH {
            return Err(JsonError::DepthLimit { limit: MAX_DEPTH });
        }
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.parse_value(child_depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                Some(byte) => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos,
                        byte,
                    });
                }
                None => return Err(JsonError::UnexpectedEnd),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Value, JsonError> {
        let child_depth = depth + 1;
        if child_depth > MAX_DEPTH {
            return Err(JsonError::DepthLimit { limit: MAX_DEPTH });
        }
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Object(entries));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            match self.peek() {
                Some(b':') => self.pos += 1,
                Some(byte) => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos,
                        byte,
                    });
                }
                None => return Err(JsonError::UnexpectedEnd),
            }
            let value = self.parse_value(child_depth)?;
            entries.push((key, value));
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(entries));
                }
                Some(byte) => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos,
                        byte,
                    });
                }
                None => return Err(JsonError::UnexpectedEnd),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        if self.peek() != Some(b'"') {
            return Err(match self.peek() {
                Some(byte) => JsonError::UnexpectedByte {
                    offset: self.pos,
                    byte,
                },
                None => JsonError::UnexpectedEnd,
            });
        }
        self.pos += 1;
        let mut out = String::new();
        let mut segment_start = self.pos;
        loop {
            let Some(byte) = self.peek() else {
                return Err(JsonError::UnexpectedEnd);
            };
            match byte {
                b'"' => {
                    out.push_str(self.slice(segment_start, self.pos)?);
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    out.push_str(self.slice(segment_start, self.pos)?);
                    let escape_offset = self.pos;
                    self.pos += 1;
                    let escape = self.peek().ok_or(JsonError::UnexpectedEnd)?;
                    self.pos += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let unit =
                                self.parse_hex4()
                                    .map_err(|_| JsonError::InvalidUnicodeEscape {
                                        offset: escape_offset,
                                    })?;
                            let ch = if (0xD800..=0xDBFF).contains(&unit) {
                                let follow = self.pos;
                                if self.peek() != Some(b'\\') {
                                    return Err(JsonError::UnpairedSurrogate { offset: follow });
                                }
                                self.pos += 1;
                                if self.peek() != Some(b'u') {
                                    return Err(JsonError::UnpairedSurrogate { offset: follow });
                                }
                                self.pos += 1;
                                let low = self
                                    .parse_hex4()
                                    .map_err(|_| JsonError::UnpairedSurrogate { offset: follow })?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(JsonError::UnpairedSurrogate { offset: follow });
                                }
                                let code = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                                char::from_u32(code).ok_or(JsonError::InvalidUnicodeEscape {
                                    offset: escape_offset,
                                })?
                            } else if (0xDC00..=0xDFFF).contains(&unit) {
                                return Err(JsonError::UnpairedSurrogate {
                                    offset: escape_offset,
                                });
                            } else {
                                char::from_u32(unit).ok_or(JsonError::InvalidUnicodeEscape {
                                    offset: escape_offset,
                                })?
                            };
                            out.push(ch);
                        }
                        _ => {
                            return Err(JsonError::InvalidEscape {
                                offset: escape_offset,
                            });
                        }
                    }
                    segment_start = self.pos;
                }
                0x00..=0x1F => {
                    return Err(JsonError::ControlCharacter { offset: self.pos });
                }
                _ => self.pos += 1,
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u32, JsonError> {
        let start = self.pos;
        let mut value = 0u32;
        for _ in 0..4 {
            let byte = self.peek().ok_or(JsonError::UnexpectedEnd)?;
            let digit = match byte {
                b'0'..=b'9' => u32::from(byte - b'0'),
                b'a'..=b'f' => u32::from(byte - b'a') + 10,
                b'A'..=b'F' => u32::from(byte - b'A') + 10,
                _ => return Err(JsonError::InvalidUnicodeEscape { offset: start }),
            };
            value = (value << 4) | digit;
            self.pos += 1;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<f64, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(JsonError::InvalidNumber { offset: start });
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(JsonError::InvalidNumber { offset: start }),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = self.slice(start, self.pos)?;
        let number: f64 = text
            .parse()
            .map_err(|_| JsonError::InvalidNumber { offset: start })?;
        if !number.is_finite() {
            return Err(JsonError::NumberOutOfRange { offset: start });
        }
        Ok(number)
    }
}
