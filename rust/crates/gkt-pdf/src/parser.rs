//! Byte-level parser for PDF objects and content stream operands.

use crate::error::{PdfError, Result};
use crate::object::{Dict, ObjId, Object};

const MAX_DEPTH: usize = 64;

/// True for PDF whitespace bytes (NUL, tab, LF, FF, CR, space).
pub(crate) fn is_whitespace(byte: u8) -> bool {
    matches!(byte, 0 | 9 | 10 | 12 | 13 | 32)
}

/// True for PDF delimiter bytes.
pub(crate) fn is_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

/// True for bytes that terminate a regular token.
fn is_token_end(byte: u8) -> bool {
    is_whitespace(byte) || is_delimiter(byte)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// A cursor over a PDF byte slice.
pub(crate) struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    /// Creates a parser positioned at `pos`.
    pub(crate) fn new(data: &'a [u8], pos: usize) -> Self {
        Parser {
            data,
            pos: pos.min(data.len()),
            depth: 0,
        }
    }

    /// Returns the current byte offset.
    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    /// Returns the remaining bytes.
    pub(crate) fn remaining(&self) -> &'a [u8] {
        self.data.get(self.pos..).unwrap_or(&[])
    }

    /// True at end of input.
    pub(crate) fn is_eof(&self) -> bool {
        self.pos >= self.data.len()
    }

    /// Returns the current byte, if any.
    pub(crate) fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    /// Returns the byte after the current one, if any.
    pub(crate) fn peek2(&self) -> Option<u8> {
        self.data.get(self.pos + 1).copied()
    }

    /// Advances by one byte.
    pub(crate) fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    /// Skips whitespace and `%` comments.
    pub(crate) fn skip_ws(&mut self) {
        loop {
            while let Some(byte) = self.peek() {
                if is_whitespace(byte) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'%') {
                while let Some(byte) = self.peek() {
                    if byte == b'\n' || byte == b'\r' {
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    /// Returns true if the remaining bytes start with `keyword` at a token boundary.
    pub(crate) fn keyword_ahead(&mut self, keyword: &[u8]) -> bool {
        self.skip_ws();
        let rest = self.remaining();
        if !rest.starts_with(keyword) {
            return false;
        }
        match rest.get(keyword.len()) {
            None => true,
            Some(&byte) => is_token_end(byte),
        }
    }

    /// Consumes `keyword` if it is present at a token boundary.
    pub(crate) fn consume_keyword(&mut self, keyword: &[u8]) -> bool {
        if self.keyword_ahead(keyword) {
            self.pos += keyword.len();
            true
        } else {
            false
        }
    }

    /// Requires `keyword` to be present at a token boundary.
    pub(crate) fn expect_keyword(&mut self, keyword: &str) -> Result<()> {
        if self.consume_keyword(keyword.as_bytes()) {
            Ok(())
        } else {
            Err(PdfError::Parse(format!(
                "expected keyword '{keyword}' at byte {}",
                self.pos
            )))
        }
    }

    /// Reads a regular token (operator or keyword) until whitespace or delimiter.
    pub(crate) fn parse_keyword(&mut self) -> Result<String> {
        self.skip_ws();
        let start = self.pos;
        while let Some(byte) = self.peek() {
            if is_token_end(byte) {
                break;
            }
            self.pos += 1;
        }
        if self.pos == start {
            return Err(PdfError::Parse(format!(
                "expected token at byte {}",
                self.pos
            )));
        }
        let token = self.data.get(start..self.pos).unwrap_or(&[]);
        Ok(String::from_utf8_lossy(token).into_owned())
    }

    /// Reads an unsigned decimal integer token.
    pub(crate) fn parse_uint(&mut self) -> Result<u64> {
        self.skip_ws();
        let start = self.pos;
        let mut value: u64 = 0;
        while let Some(byte) = self.peek() {
            if !byte.is_ascii_digit() {
                break;
            }
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add(u64::from(byte - b'0')))
                .ok_or_else(|| PdfError::Parse("integer overflow".to_string()))?;
            self.pos += 1;
        }
        if self.pos == start {
            return Err(PdfError::Parse(format!(
                "expected unsigned integer at byte {}",
                self.pos
            )));
        }
        Ok(value)
    }

    fn try_uint(&mut self) -> Option<u64> {
        let save = self.pos;
        match self.parse_uint() {
            Ok(value) => Some(value),
            Err(_) => {
                self.pos = save;
                None
            }
        }
    }

    /// Parses a number and returns `(value, is_integer, integer_value)`.
    fn parse_number_parts(&mut self) -> Result<NumberParts> {
        self.skip_ws();
        let start = self.pos;
        let mut negative = false;
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
            }
            Some(b'-') => {
                negative = true;
                self.pos += 1;
            }
            _ => {}
        }

        let mut digits_before = 0usize;
        while let Some(byte) = self.peek() {
            if byte.is_ascii_digit() {
                digits_before += 1;
                self.pos += 1;
            } else {
                break;
            }
        }

        let mut has_dot = false;
        let mut digits_after = 0usize;
        if self.peek() == Some(b'.') {
            has_dot = true;
            self.pos += 1;
            while let Some(byte) = self.peek() {
                if byte.is_ascii_digit() {
                    digits_after += 1;
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        if digits_before == 0 && digits_after == 0 {
            self.pos = start;
            return Err(PdfError::Parse(format!("expected number at byte {start}")));
        }

        let text = self
            .data
            .get(start..self.pos)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .ok_or_else(|| PdfError::Parse(format!("invalid number at byte {start}")))?;
        let value = text
            .parse::<f64>()
            .map_err(|_| PdfError::Parse(format!("invalid number '{text}' at byte {start}")))?;
        if !value.is_finite() {
            return Err(PdfError::Parse(format!(
                "non-finite number at byte {start}"
            )));
        }

        let is_int = !has_dot;
        let int_value = if is_int {
            text.parse::<i64>().ok()
        } else {
            None
        };
        Ok(NumberParts {
            value,
            is_int,
            int_value,
            negative,
        })
    }

    /// Parses a standalone number (used by content streams and widths arrays).
    pub(crate) fn parse_number(&mut self) -> Result<Object> {
        self.skip_ws();
        let parts = self.parse_number_parts()?;
        if let Some(value) = parts.int_value {
            Ok(Object::Int(value))
        } else {
            Ok(Object::Real(parts.value))
        }
    }

    /// Parses a name including its leading slash.
    pub(crate) fn parse_name(&mut self) -> Result<String> {
        self.skip_ws();
        if self.peek() != Some(b'/') {
            return Err(PdfError::Parse(format!(
                "expected name at byte {}",
                self.pos
            )));
        }
        self.pos += 1;
        let mut bytes: Vec<u8> = Vec::new();
        while let Some(byte) = self.peek() {
            if is_token_end(byte) {
                break;
            }
            self.pos += 1;
            if byte == b'#' {
                let hi = self.peek().and_then(hex_value);
                let lo = self.peek2().and_then(hex_value);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    self.pos += 2;
                    bytes.push((hi << 4) | lo);
                } else {
                    bytes.push(byte);
                }
            } else {
                bytes.push(byte);
            }
        }
        // Names are byte strings; map bytes one-to-one to Unicode scalar values.
        Ok(bytes.into_iter().map(char::from).collect())
    }

    /// Parses a literal string including the parentheses.
    pub(crate) fn parse_literal_string(&mut self) -> Result<Vec<u8>> {
        self.skip_ws();
        if self.peek() != Some(b'(') {
            return Err(PdfError::Parse(format!(
                "expected string at byte {}",
                self.pos
            )));
        }
        self.pos += 1;
        let mut out: Vec<u8> = Vec::new();
        let mut depth = 1usize;
        while let Some(byte) = self.bump() {
            match byte {
                b'\\' => {
                    let Some(escaped) = self.bump() else {
                        return Err(PdfError::Parse(
                            "unterminated escape in literal string".to_string(),
                        ));
                    };
                    match escaped {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'(' => out.push(b'('),
                        b')' => out.push(b')'),
                        b'\\' => out.push(b'\\'),
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut value = u32::from(escaped - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(next @ b'0'..=b'7') => {
                                        value = value * 8 + u32::from(next - b'0');
                                        self.pos += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push((value & 0xFF) as u8);
                        }
                        other => out.push(other),
                    }
                }
                b'(' => {
                    depth += 1;
                    out.push(b'(');
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(out);
                    }
                    out.push(b')');
                }
                other => out.push(other),
            }
        }
        Err(PdfError::Parse("unterminated literal string".to_string()))
    }

    /// Parses a hexadecimal string including the angle brackets.
    pub(crate) fn parse_hex_string(&mut self) -> Result<Vec<u8>> {
        self.skip_ws();
        if self.peek() != Some(b'<') {
            return Err(PdfError::Parse(format!(
                "expected hex string at byte {}",
                self.pos
            )));
        }
        self.pos += 1;
        let mut out: Vec<u8> = Vec::new();
        let mut high: Option<u8> = None;
        while let Some(byte) = self.bump() {
            if byte == b'>' {
                if let Some(hi) = high {
                    out.push(hi << 4);
                }
                return Ok(out);
            }
            if is_whitespace(byte) {
                continue;
            }
            let digit = hex_value(byte).ok_or_else(|| {
                PdfError::Parse(format!("invalid hex digit in string at byte {}", self.pos))
            })?;
            match high.take() {
                Some(hi) => out.push((hi << 4) | digit),
                None => high = Some(digit),
            }
        }
        Err(PdfError::Parse(
            "unterminated hexadecimal string".to_string(),
        ))
    }

    /// Parses a dictionary including `<<` and `>>`.
    pub(crate) fn parse_dict(&mut self) -> Result<Dict> {
        self.skip_ws();
        if self.remaining().get(..2) != Some(b"<<") {
            return Err(PdfError::Parse(format!(
                "expected dictionary at byte {}",
                self.pos
            )));
        }
        self.pos += 2;
        let mut dict = Dict::new();
        loop {
            self.skip_ws();
            if self.remaining().get(..2) == Some(b">>") {
                self.pos += 2;
                return Ok(dict);
            }
            if self.is_eof() {
                return Err(PdfError::Parse("unterminated dictionary".to_string()));
            }
            let key = self.parse_name()?;
            let value = self.parse_object(true)?;
            dict.insert(key, value);
        }
    }

    /// Parses an array including `[` and `]`.
    pub(crate) fn parse_array(&mut self) -> Result<Vec<Object>> {
        self.skip_ws();
        if self.peek() != Some(b'[') {
            return Err(PdfError::Parse(format!(
                "expected array at byte {}",
                self.pos
            )));
        }
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(items);
            }
            if self.is_eof() {
                return Err(PdfError::Parse("unterminated array".to_string()));
            }
            items.push(self.parse_object(true)?);
        }
    }

    /// Parses a direct PDF object. When `allow_ref` is true, `n g R` is recognised.
    pub(crate) fn parse_object(&mut self, allow_ref: bool) -> Result<Object> {
        if self.depth >= MAX_DEPTH {
            return Err(PdfError::Parse("object nesting is too deep".to_string()));
        }
        self.depth += 1;
        let result = self.parse_object_inner(allow_ref);
        self.depth -= 1;
        result
    }

    fn parse_object_inner(&mut self, allow_ref: bool) -> Result<Object> {
        self.skip_ws();
        let Some(byte) = self.peek() else {
            return Err(PdfError::Parse(
                "unexpected end of input while parsing object".to_string(),
            ));
        };
        match byte {
            b'/' => Ok(Object::Name(self.parse_name()?)),
            b'(' => Ok(Object::String(self.parse_literal_string()?)),
            b'[' => Ok(Object::Array(self.parse_array()?)),
            b'<' => {
                if self.peek2() == Some(b'<') {
                    Ok(Object::Dict(self.parse_dict()?))
                } else {
                    Ok(Object::String(self.parse_hex_string()?))
                }
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let parts = self.parse_number_parts()?;
                if allow_ref && parts.is_int && !parts.negative {
                    if let Some(first) = parts.int_value {
                        if let Ok(num) = u32::try_from(first) {
                            let save = self.pos;
                            if let Some(generation) = self.try_uint() {
                                if let Ok(generation) = u16::try_from(generation) {
                                    if self.consume_keyword(b"R") {
                                        return Ok(Object::Ref(ObjId { num, generation }));
                                    }
                                }
                            }
                            self.pos = save;
                        }
                    }
                }
                if let Some(value) = parts.int_value {
                    Ok(Object::Int(value))
                } else {
                    Ok(Object::Real(parts.value))
                }
            }
            _ => {
                let word = self.parse_keyword()?;
                match word.as_str() {
                    "true" => Ok(Object::Bool(true)),
                    "false" => Ok(Object::Bool(false)),
                    "null" => Ok(Object::Null),
                    other => Err(PdfError::Parse(format!(
                        "unexpected keyword '{other}' at byte {}",
                        self.pos
                    ))),
                }
            }
        }
    }

    /// Skips an inline image (`BI ... ID ... EI`) in a content stream.
    pub(crate) fn skip_inline_image(&mut self) -> Result<()> {
        let data = self.data;
        let mut index = self.pos;
        while index + 2 <= data.len() {
            if data.get(index) == Some(&b'E') && data.get(index + 1) == Some(&b'I') {
                let before_ok = index == 0
                    || data
                        .get(index.wrapping_sub(1))
                        .is_some_and(|&b| is_token_end(b));
                let after_ok = index + 2 >= data.len()
                    || data.get(index + 2).is_some_and(|&b| is_token_end(b));
                if before_ok && after_ok {
                    self.pos = index + 2;
                    return Ok(());
                }
            }
            index += 1;
        }
        Err(PdfError::Parse(
            "unterminated inline image in content stream".to_string(),
        ))
    }
}

struct NumberParts {
    value: f64,
    is_int: bool,
    int_value: Option<i64>,
    negative: bool,
}
