//! ToUnicode CMap parsing (`bfchar`/`bfrange` tables and codespace lengths).

use std::collections::BTreeMap;

const MAX_TOKENS: usize = 2_000_000;
const MAX_RANGE_SPAN: u32 = 65_536;

enum Token {
    Hex(Vec<u8>),
    LBracket,
    RBracket,
    Word(String),
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn is_ws(byte: u8) -> bool {
    matches!(byte, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'/' | b'<' | b'>' | b'[' | b']' | b'(' | b')' | b'{' | b'}'
    )
}

fn skip_literal(data: &[u8], mut index: usize) -> usize {
    let mut depth = 1usize;
    index += 1;
    while index < data.len() && depth > 0 {
        match data[index] {
            b'\\' => index = index.saturating_add(2),
            b'(' => {
                depth += 1;
                index += 1;
            }
            b')' => {
                depth -= 1;
                index += 1;
            }
            _ => index += 1,
        }
    }
    index.min(data.len())
}

fn tokenize(data: &[u8]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < data.len() && tokens.len() < MAX_TOKENS {
        let byte = data[index];
        if is_ws(byte) {
            index += 1;
            continue;
        }
        if byte == b'%' {
            while index < data.len() && data[index] != b'\n' && data[index] != b'\r' {
                index += 1;
            }
            continue;
        }
        match byte {
            b'(' => index = skip_literal(data, index),
            b'<' => {
                if data.get(index + 1) == Some(&b'<') {
                    tokens.push(Token::Word("<<".to_string()));
                    index += 2;
                } else {
                    index += 1;
                    let mut bytes = Vec::new();
                    let mut high: Option<u8> = None;
                    while index < data.len() {
                        let current = data[index];
                        if current == b'>' {
                            index += 1;
                            break;
                        }
                        if is_ws(current) {
                            index += 1;
                            continue;
                        }
                        let Some(digit) = hex_value(current) else {
                            break;
                        };
                        index += 1;
                        match high.take() {
                            Some(hi) => bytes.push((hi << 4) | digit),
                            None => high = Some(digit),
                        }
                    }
                    if let Some(hi) = high {
                        bytes.push(hi << 4);
                    }
                    tokens.push(Token::Hex(bytes));
                }
            }
            b'>' => {
                if data.get(index + 1) == Some(&b'>') {
                    tokens.push(Token::Word(">>".to_string()));
                    index += 2;
                } else {
                    index += 1;
                }
            }
            b'[' => {
                tokens.push(Token::LBracket);
                index += 1;
            }
            b']' => {
                tokens.push(Token::RBracket);
                index += 1;
            }
            b'/' => {
                index += 1;
                while index < data.len() && !is_ws(data[index]) && !is_delimiter(data[index]) {
                    index += 1;
                }
            }
            _ => {
                let start = index;
                while index < data.len() && !is_ws(data[index]) && !is_delimiter(data[index]) {
                    index += 1;
                }
                if index == start {
                    index += 1;
                } else {
                    tokens.push(Token::Word(
                        String::from_utf8_lossy(&data[start..index]).into_owned(),
                    ));
                }
            }
        }
    }
    tokens
}

fn code_from_bytes(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 4 {
        return None;
    }
    let mut value = 0u32;
    for &byte in bytes {
        value = (value << 8) | u32::from(byte);
    }
    Some(value)
}

/// Decodes big-endian UTF-16 bytes, replacing invalid sequences with U+FFFD.
pub(crate) fn decode_utf16be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .collect();
    let mut out = String::with_capacity(units.len());
    let mut index = 0usize;
    while index < units.len() {
        let unit = units[index];
        index += 1;
        if (0xD800..=0xDBFF).contains(&unit) {
            if index < units.len() && (0xDC00..=0xDFFF).contains(&units[index]) {
                let low = u32::from(units[index] - 0xDC00);
                index += 1;
                let code = 0x1_0000 + (u32::from(unit - 0xD800) << 10) + low;
                out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
            } else {
                out.push('\u{FFFD}');
            }
        } else {
            out.push(char::from_u32(u32::from(unit)).unwrap_or('\u{FFFD}'));
        }
    }
    out
}

fn find_word(tokens: &[Token], start: usize, word: &str) -> usize {
    let mut index = start;
    while index < tokens.len() {
        if matches!(&tokens[index], Token::Word(found) if found == word) {
            return index;
        }
        index += 1;
    }
    tokens.len()
}

fn parse_bfchar(body: &[Token], map: &mut BTreeMap<u32, String>) {
    let mut index = 0usize;
    while index + 1 < body.len() {
        if let (Token::Hex(source), Token::Hex(destination)) = (&body[index], &body[index + 1]) {
            if let Some(code) = code_from_bytes(source) {
                map.insert(code, decode_utf16be(destination));
            }
            index += 2;
        } else {
            index += 1;
        }
    }
}

fn parse_bfrange(body: &[Token], map: &mut BTreeMap<u32, String>) {
    let mut index = 0usize;
    while index + 2 < body.len() {
        let (Token::Hex(low_bytes), Token::Hex(high_bytes)) = (&body[index], &body[index + 1])
        else {
            index += 1;
            continue;
        };
        let (Some(low), Some(high)) = (code_from_bytes(low_bytes), code_from_bytes(high_bytes))
        else {
            index += 2;
            continue;
        };
        if high < low {
            index += 2;
            continue;
        }
        match &body[index + 2] {
            Token::Hex(destination) => {
                let base = decode_utf16be(destination);
                let mut chars: Vec<char> = base.chars().collect();
                if let Some(last) = chars.pop() {
                    let span = (high - low + 1).min(MAX_RANGE_SPAN);
                    for offset in 0..span {
                        let Some(value) =
                            (last as u32).checked_add(offset).and_then(char::from_u32)
                        else {
                            break;
                        };
                        let Some(code) = low.checked_add(offset) else {
                            break;
                        };
                        let mut text: String = chars.iter().collect();
                        text.push(value);
                        map.insert(code, text);
                    }
                }
                index += 3;
            }
            Token::LBracket => {
                let mut offset = 0u32;
                let mut cursor = index + 3;
                while cursor < body.len() {
                    match &body[cursor] {
                        Token::RBracket => {
                            cursor += 1;
                            break;
                        }
                        Token::Hex(destination) => {
                            if let Some(code) = low.checked_add(offset) {
                                if code <= high {
                                    map.insert(code, decode_utf16be(destination));
                                }
                            }
                            offset = offset.saturating_add(1);
                            cursor += 1;
                        }
                        _ => cursor += 1,
                    }
                }
                index = cursor;
            }
            _ => index += 3,
        }
    }
}

/// Parses a ToUnicode CMap, returning the code-space length in bytes (1 if
/// unknown) and the code-to-text mapping.
pub(crate) fn parse_cmap(data: &[u8]) -> (usize, BTreeMap<u32, String>) {
    let tokens = tokenize(data);
    let mut map = BTreeMap::new();
    let mut code_len = 0usize;
    let mut index = 0usize;
    while index < tokens.len() {
        if let Token::Word(word) = &tokens[index] {
            match word.as_str() {
                "begincodespacerange" => {
                    if code_len == 0 {
                        if let Some(Token::Hex(bytes)) = tokens.get(index + 1) {
                            if (1..=4).contains(&bytes.len()) {
                                code_len = bytes.len();
                            }
                        }
                    }
                    let end = find_word(&tokens, index + 1, "endcodespacerange");
                    index = if end < tokens.len() {
                        end + 1
                    } else {
                        tokens.len()
                    };
                }
                "beginbfchar" => {
                    let end = find_word(&tokens, index + 1, "endbfchar");
                    parse_bfchar(&tokens[index + 1..end], &mut map);
                    index = if end < tokens.len() {
                        end + 1
                    } else {
                        tokens.len()
                    };
                }
                "beginbfrange" => {
                    let end = find_word(&tokens, index + 1, "endbfrange");
                    parse_bfrange(&tokens[index + 1..end], &mut map);
                    index = if end < tokens.len() {
                        end + 1
                    } else {
                        tokens.len()
                    };
                }
                _ => index += 1,
            }
        } else {
            index += 1;
        }
    }
    if code_len == 0 {
        code_len = 1;
    }
    (code_len, map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codespace_bfchar_and_bfrange() {
        let cmap = br#"
/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CMapName /Test def
1 begincodespacerange
<0000> <FFFF>
endcodespacerange
2 beginbfchar
<0041> <005A>
<0042> <D83DDE00>
endbfchar
2 beginbfrange
<0010> <0012> <0061>
<0020> <0021> [<0078> <0079>]
endbfrange
endcmap
end
end
"#;
        let (code_len, map) = parse_cmap(cmap);
        assert_eq!(code_len, 2);
        assert_eq!(map.get(&0x41).map(String::as_str), Some("Z"));
        assert_eq!(map.get(&0x42).map(String::as_str), Some("\u{1F600}"));
        assert_eq!(map.get(&0x10).map(String::as_str), Some("a"));
        assert_eq!(map.get(&0x11).map(String::as_str), Some("b"));
        assert_eq!(map.get(&0x12).map(String::as_str), Some("c"));
        assert_eq!(map.get(&0x20).map(String::as_str), Some("x"));
        assert_eq!(map.get(&0x21).map(String::as_str), Some("y"));
        assert!(!map.contains_key(&0x13));
    }

    #[test]
    fn decodes_utf16_surrogates_and_replacement() {
        assert_eq!(decode_utf16be(&[0xFE, 0xFF]), "\u{FEFF}");
        assert_eq!(decode_utf16be(&[0x00, 0xAD]), "\u{00AD}");
        assert_eq!(decode_utf16be(&[0xD8, 0x3D, 0xDE, 0x00]), "\u{1F600}");
        assert_eq!(decode_utf16be(&[0xD8, 0x3D, 0x00, 0x41]), "\u{FFFD}A");
    }
}
