//! Query-string helpers mirroring the parts of `URLSearchParams` and
//! `parseInt(value, 10)` that `src/deck.js` used for `?v=` and `?n=`.

/// Returns the first value of `name` in a URL query string.
///
/// The decoding follows `application/x-www-form-urlencoded`: `+` becomes a
/// space and `%XX` sequences are decoded as UTF-8. Malformed escapes are kept
/// literally, as the browser does.
pub fn param(search: &str, name: &str) -> Option<String> {
    let query = search.strip_prefix('?').unwrap_or(search);
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = match part.split_once('=') {
            Some((key, value)) => (key, value),
            None => (part, ""),
        };
        if decode(key) == name {
            return Some(decode(value));
        }
    }
    None
}

/// Decodes one `application/x-www-form-urlencoded` component.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' => {
                let high = bytes.get(index + 1).and_then(|byte| hex(*byte));
                let low = bytes.get(index + 2).and_then(|byte| hex(*byte));
                match (high, low) {
                    (Some(high), Some(low)) => {
                        out.push((high << 4) | low);
                        index += 3;
                    }
                    _ => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Parses `?n=` the way `parseInt(qs.get('n'), 10)` did.
///
/// Returns `None` for missing values, `NaN`, zero, negative numbers and values
/// without a leading decimal integer; a positive value is returned saturated
/// to `usize::MAX`, which clamps a list slice like JavaScript's `slice`.
pub fn parse_limit(search: &str) -> Option<usize> {
    let value = param(search, "n")?;
    let trimmed = value.trim_start_matches(js_whitespace);
    let bytes = trimmed.as_bytes();
    let (positive, digits) = match bytes.first() {
        Some(b'+') => (true, &bytes[1..]),
        Some(b'-') => (false, &bytes[1..]),
        _ => (true, bytes),
    };
    if !positive {
        return None;
    }
    let count = digits
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if count == 0 {
        return None;
    }
    let mut value = 0usize;
    let mut overflow = false;
    for &digit in &digits[..count] {
        let digit = usize::from(digit - b'0');
        match value.checked_mul(10).and_then(|v| v.checked_add(digit)) {
            Some(next) => value = next,
            None => {
                overflow = true;
                break;
            }
        }
    }
    if overflow {
        return Some(usize::MAX);
    }
    if value == 0 { None } else { Some(value) }
}

/// JavaScript's `\s` whitespace set for the leading trim of `parseInt`.
fn js_whitespace(ch: char) -> bool {
    ch.is_whitespace() || ch == '\u{FEFF}'
}

/// Sorts strings in JavaScript's default `Array.prototype.sort()` order, which
/// compares UTF-16 code units.
pub fn sort_js(strings: &mut [String]) {
    strings.sort_by(|left, right| left.encode_utf16().cmp(right.encode_utf16()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_parameter_is_decoded_like_url_search_params() {
        assert_eq!(param("?v=58", "v").as_deref(), Some("58"));
        assert_eq!(param("v=0", "v").as_deref(), Some("0"));
        assert_eq!(param("?v=1&n=5", "n").as_deref(), Some("5"));
        assert_eq!(param("?v=1&v=2", "v").as_deref(), Some("1"));
        assert_eq!(param("?x=a+b%20c", "x").as_deref(), Some("a b c"));
        assert_eq!(param("?v", "v").as_deref(), Some(""));
        assert_eq!(param("?v=1", "missing"), None);
    }

    #[test]
    fn the_limit_follows_parse_int_with_radix_ten() {
        assert_eq!(parse_limit("?n=5"), Some(5));
        assert_eq!(parse_limit("?n=5.9"), Some(5));
        assert_eq!(parse_limit("?n=0005"), Some(5));
        assert_eq!(parse_limit("?n=%205"), Some(5));
        assert_eq!(parse_limit("?n=+5"), Some(5));
        assert_eq!(parse_limit("?n=0"), None);
        assert_eq!(parse_limit("?n=-5"), None);
        assert_eq!(parse_limit("?n=abc"), None);
        assert_eq!(parse_limit("?n="), None);
        assert_eq!(parse_limit(""), None);
        assert_eq!(
            parse_limit("?n=999999999999999999999999999999"),
            Some(usize::MAX)
        );
    }

    #[test]
    fn sections_sort_like_javascripts_default_sort() {
        let mut values = vec![
            "2.1".to_string(),
            "1.2".to_string(),
            "10".to_string(),
            "1.1".to_string(),
        ];
        sort_js(&mut values);
        assert_eq!(values, ["1.1", "1.2", "10", "2.1"]);
    }
}
