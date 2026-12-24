//! Canonical text comparison (port of the normalisation helpers of
//! `verify_cards.py`).
//!
//! Only purely typographic differences are normalised: Unicode NFC, quote and
//! hyphen variants, the non-breaking space, the ellipsis, a soft hyphen and
//! repeated whitespace. The card data itself is never changed.

/// A word-level difference between the original and the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    /// Zero-based word position where the two sides first differ.
    pub pos: usize,
    /// Original word (or the next up to four words at the end).
    pub src: String,
    /// Deck word (or the next up to four words at the end).
    pub deck: String,
}

/// Brings a text into canonical form, mirroring `canon()` of `verify_cards.py`.
pub fn canon(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let normalized = nfc(s);
    let mut replaced = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            // typographic apostrophe
            '\u{2018}' | '\u{2019}' | '\u{02BC}' | '\u{00B4}' => replaced.push('\''),
            // quotation marks
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' | '\u{00AB}' | '\u{00BB}' => {
                replaced.push('"');
            }
            // hyphen variants
            '\u{2010}'..='\u{2015}' => replaced.push('-'),
            '\u{00A0}' => replaced.push(' '),
            '\u{2026}' => replaced.push_str("..."),
            // soft hyphen
            '\u{00AD}' => {}
            other => replaced.push(other),
        }
    }
    let ellipsis = collapse_ellipsis(&replaced);
    collapse_whitespace(&ellipsis)
}

/// Condensed comparison key: canonical text, lower case, without separators.
pub fn key(s: &str) -> String {
    canon(s)
        .to_lowercase()
        .chars()
        .filter(|ch| matches!(ch, '\'' | '.' | ',' | '%' | '_') || ch.is_alphanumeric())
        .collect()
}

/// Splits canonical text into lowercase words for the word-for-word diff.
pub fn words(s: &str) -> Vec<String> {
    let lowered = canon(s).to_lowercase();
    let mut cleaned = String::with_capacity(lowered.len());
    for ch in lowered.chars() {
        if ch.is_ascii_lowercase()
            || ch.is_ascii_digit()
            || matches!(ch, 'ä' | 'ö' | 'ü' | 'ß' | '\'')
        {
            cleaned.push(ch);
        } else {
            cleaned.push(' ');
        }
    }
    cleaned
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// Returns the first differing word pair, or `None` when both lists are equal.
pub fn first_diff(expected: &[String], got: &[String]) -> Option<Diff> {
    if expected == got {
        return None;
    }
    let common = expected.len().min(got.len());
    for index in 0..common {
        if expected[index] != got[index] {
            return Some(Diff {
                pos: index,
                src: expected[index].clone(),
                deck: got[index].clone(),
            });
        }
    }
    Some(Diff {
        pos: common,
        src: tail_words(expected, common),
        deck: tail_words(got, common),
    })
}

fn tail_words(list: &[String], start: usize) -> String {
    let joined = list
        .get(start..)
        .unwrap_or(&[])
        .iter()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    if joined.is_empty() {
        "<Ende>".to_string()
    } else {
        joined
    }
}

/// Soft hyphen removal is done before this; mirrors
/// `re.sub(r"\s*\.\s*\.\s*\.", "...", s)`.
fn collapse_ellipsis(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0usize;
    while index < chars.len() {
        match ellipsis_match(&chars, index) {
            Some(end) => {
                out.push_str("...");
                index = end;
            }
            None => {
                out.push(chars[index]);
                index += 1;
            }
        }
    }
    out
}

fn ellipsis_match(chars: &[char], start: usize) -> Option<usize> {
    let mut index = start;
    skip_whitespace(chars, &mut index);
    if chars.get(index) != Some(&'.') {
        return None;
    }
    index += 1;
    skip_whitespace(chars, &mut index);
    if chars.get(index) != Some(&'.') {
        return None;
    }
    index += 1;
    skip_whitespace(chars, &mut index);
    if chars.get(index) != Some(&'.') {
        return None;
    }
    Some(index + 1)
}

fn skip_whitespace(chars: &[char], index: &mut usize) {
    while chars.get(*index).is_some_and(|ch| ch.is_whitespace()) {
        *index += 1;
    }
}

/// Mirrors `re.sub(r"\s+", " ", s).strip()`.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Unicode NFC normalisation for the Latin script.
///
/// The project data is already NFC (verified by the Python reference), so the
/// composition table covers the Latin letters and combining marks that can
/// occur in German, French and Italian text. Precomposed characters stay
/// unchanged and decomposed pairs such as `a` + combining diaeresis become
/// `ä`. Canonical reordering of multiple stacked marks is not implemented.
pub fn nfc(text: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(text.len());
    for ch in text.chars() {
        if is_combining_mark(ch) {
            if let Some(&last) = out.last() {
                if let Some(composed) = compose(last, ch) {
                    out.pop();
                    out.push(composed);
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out.into_iter().collect()
}

fn is_combining_mark(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    )
}

fn compose(base: char, mark: char) -> Option<char> {
    let pair = match mark {
        '\u{0300}' => match base {
            'A' => 'À',
            'E' => 'È',
            'I' => 'Ì',
            'O' => 'Ò',
            'U' => 'Ù',
            'a' => 'à',
            'e' => 'è',
            'i' => 'ì',
            'o' => 'ò',
            'u' => 'ù',
            _ => return None,
        },
        '\u{0301}' => match base {
            'A' => 'Á',
            'C' => 'Ć',
            'E' => 'É',
            'I' => 'Í',
            'N' => 'Ń',
            'O' => 'Ó',
            'S' => 'Ś',
            'U' => 'Ú',
            'Y' => 'Ý',
            'Z' => 'Ź',
            'a' => 'á',
            'c' => 'ć',
            'e' => 'é',
            'i' => 'í',
            'n' => 'ń',
            'o' => 'ó',
            's' => 'ś',
            'u' => 'ú',
            'y' => 'ý',
            'z' => 'ź',
            _ => return None,
        },
        '\u{0302}' => match base {
            'A' => 'Â',
            'C' => 'Ĉ',
            'E' => 'Ê',
            'G' => 'Ĝ',
            'H' => 'Ĥ',
            'I' => 'Î',
            'J' => 'Ĵ',
            'O' => 'Ô',
            'S' => 'Ŝ',
            'U' => 'Û',
            'W' => 'Ŵ',
            'Y' => 'Ŷ',
            'a' => 'â',
            'c' => 'ĉ',
            'e' => 'ê',
            'g' => 'ĝ',
            'h' => 'ĥ',
            'i' => 'î',
            'j' => 'ĵ',
            'o' => 'ô',
            's' => 'ŝ',
            'u' => 'û',
            'w' => 'ŵ',
            'y' => 'ŷ',
            _ => return None,
        },
        '\u{0303}' => match base {
            'A' => 'Ã',
            'N' => 'Ñ',
            'O' => 'Õ',
            'a' => 'ã',
            'n' => 'ñ',
            'o' => 'õ',
            _ => return None,
        },
        '\u{0304}' => match base {
            'A' => 'Ā',
            'E' => 'Ē',
            'I' => 'Ī',
            'O' => 'Ō',
            'U' => 'Ū',
            'a' => 'ā',
            'e' => 'ē',
            'i' => 'ī',
            'o' => 'ō',
            'u' => 'ū',
            _ => return None,
        },
        '\u{0306}' => match base {
            'A' => 'Ă',
            'G' => 'Ğ',
            'U' => 'Ŭ',
            'a' => 'ă',
            'g' => 'ğ',
            'u' => 'ŭ',
            _ => return None,
        },
        '\u{0307}' => match base {
            'C' => 'Ċ',
            'E' => 'Ė',
            'G' => 'Ġ',
            'I' => 'İ',
            'Z' => 'Ż',
            'c' => 'ċ',
            'e' => 'ė',
            'g' => 'ġ',
            'z' => 'ż',
            _ => return None,
        },
        '\u{0308}' => match base {
            'A' => 'Ä',
            'E' => 'Ë',
            'I' => 'Ï',
            'O' => 'Ö',
            'U' => 'Ü',
            'Y' => 'Ÿ',
            'a' => 'ä',
            'e' => 'ë',
            'i' => 'ï',
            'o' => 'ö',
            'u' => 'ü',
            'y' => 'ÿ',
            _ => return None,
        },
        '\u{030A}' => match base {
            'A' => 'Å',
            'U' => 'Ů',
            'a' => 'å',
            'u' => 'ů',
            _ => return None,
        },
        '\u{030B}' => match base {
            'O' => 'Ő',
            'U' => 'Ű',
            'o' => 'ő',
            'u' => 'ű',
            _ => return None,
        },
        '\u{030C}' => match base {
            'C' => 'Č',
            'D' => 'Ď',
            'E' => 'Ě',
            'N' => 'Ň',
            'R' => 'Ř',
            'S' => 'Š',
            'T' => 'Ť',
            'Z' => 'Ž',
            'c' => 'č',
            'd' => 'ď',
            'e' => 'ě',
            'n' => 'ň',
            'r' => 'ř',
            's' => 'š',
            't' => 'ť',
            'z' => 'ž',
            _ => return None,
        },
        '\u{0327}' => match base {
            'C' => 'Ç',
            'S' => 'Ş',
            'T' => 'Ţ',
            'c' => 'ç',
            's' => 'ş',
            't' => 'ţ',
            _ => return None,
        },
        '\u{0328}' => match base {
            'A' => 'Ą',
            'E' => 'Ę',
            'I' => 'Į',
            'U' => 'Ų',
            'a' => 'ą',
            'e' => 'ę',
            'i' => 'į',
            'u' => 'ų',
            _ => return None,
        },
        _ => return None,
    };
    Some(pair)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_hyphen_is_removed() {
        assert_eq!(
            canon("Kollegialit\u{00E4}tsprin\u{00AD}zip"),
            "Kollegialitätsprinzip"
        );
    }

    #[test]
    fn typographic_characters_are_normalised() {
        assert_eq!(canon("«Ja» – nein…"), "\"Ja\" - nein...");
        assert_eq!(canon("a\u{0308}"), "ä");
        assert_eq!(canon("a\u{00A0} b"), "a b");
    }

    #[test]
    fn spaced_ellipsis_becomes_three_dots() {
        assert_eq!(canon("Was heisst das . . . ?"), "Was heisst das... ?");
        assert_eq!(canon("a  .  .  . b"), "a... b");
    }

    #[test]
    fn whitespace_is_collapsed_and_trimmed() {
        assert_eq!(canon("  ein \t zwei  \n drei "), "ein zwei drei");
        assert_eq!(canon(""), "");
    }

    #[test]
    fn key_ignores_case_and_separators() {
        assert_eq!(key("Ja - mit einem Referendum!"), "jamiteinemreferendum");
        assert_eq!(key("«Ständemehr»"), "ständemehr");
        assert_eq!(key("50'000 Franken"), "50'000franken");
    }

    #[test]
    fn words_are_lowercase_and_split() {
        assert_eq!(
            words("Die Schweiz ist neutral. Was heisst das?"),
            vec!["die", "schweiz", "ist", "neutral", "was", "heisst", "das"]
        );
    }

    #[test]
    fn first_diff_reports_word_position_and_tail() {
        let expected = words("der Arbeitgeber zahlt");
        let got = words("den Arbeitgeber zahlt");
        let diff = first_diff(&expected, &got).expect("difference");
        assert_eq!(diff.pos, 0);
        assert_eq!(diff.src, "der");
        assert_eq!(diff.deck, "den");

        let shorter = words("der Arbeitgeber");
        let longer = words("der Arbeitgeber zahlt");
        let diff = first_diff(&expected, &shorter).expect("difference");
        assert_eq!(diff.pos, 2);
        assert_eq!(diff.src, "zahlt");
        assert_eq!(diff.deck, "<Ende>");
        assert!(first_diff(&expected, &expected).is_none());
        assert!(first_diff(&longer, &longer).is_none());
    }
}
