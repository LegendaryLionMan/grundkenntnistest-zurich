use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use gkt_core::data::{Banners, Card, Dataset, Explain, ImgDesc};
use gkt_core::host::{Command, RecordingHost};

use crate::app::{Mode, build_round, deck_order, official_list, selected_pool};
use crate::rng::Rng;
use crate::{App, Event, EventError};

const SEED: u64 = 42;
const REDUCED: &str = "(prefers-reduced-motion: reduce)";
const LETTERS: [&str; 4] = ["a", "b", "c", "d"];

const DATA_FILES: [(&str, &str); 8] = [
    (
        "00-core.js",
        include_str!("../../../../src/data/00-core.js"),
    ),
    (
        "01-demokratie-bund.js",
        include_str!("../../../../src/data/01-demokratie-bund.js"),
    ),
    (
        "02-demokratie-kanton.js",
        include_str!("../../../../src/data/02-demokratie-kanton.js"),
    ),
    (
        "04-sozialstaat-bund-a.js",
        include_str!("../../../../src/data/04-sozialstaat-bund-a.js"),
    ),
    (
        "05-sozialstaat-bund-b.js",
        include_str!("../../../../src/data/05-sozialstaat-bund-b.js"),
    ),
    (
        "08-geschichte-bund-b-kanton.js",
        include_str!("../../../../src/data/08-geschichte-bund-b-kanton.js"),
    ),
    (
        "09-geografie-bund.js",
        include_str!("../../../../src/data/09-geografie-bund.js"),
    ),
    (
        "11-kultur-bund.js",
        include_str!("../../../../src/data/11-kultur-bund.js"),
    ),
];

const EXPLAIN_JS: &str = include_str!("../../../../src/explain.js");
const BANNERS_JS: &str = include_str!("../../../../src/banners.js");
const IMG_DESC_JS: &str = include_str!("../../../../src/img-desc.js");

const REGIONS: [&str; 3] = ["body > header", "body > main", "body > footer"];

fn real_dataset() -> Dataset {
    Dataset::from_sources(&DATA_FILES, EXPLAIN_JS, BANNERS_JS, IMG_DESC_JS)
        .expect("repository data must parse")
}

fn correct_for(id: u32) -> usize {
    (id as usize - 1) % 4
}

fn letter(index: usize) -> &'static str {
    LETTERS.get(index).copied().unwrap_or("")
}

fn card(id: u32, section: &str, level: &str) -> Card {
    Card {
        id,
        section: section.to_string(),
        level: level.to_string(),
        question: format!("Frage {id}?"),
        options: [
            format!("Antwort {id} a"),
            format!("Antwort {id} b"),
            format!("Antwort {id} c"),
            format!("Antwort {id} d"),
        ],
        correct: correct_for(id),
        is_image: false,
    }
}

fn image_card(id: u32, section: &str, level: &str) -> Card {
    Card {
        id,
        section: section.to_string(),
        level: level.to_string(),
        question: format!("Bildfrage {id}?"),
        options: [String::new(), String::new(), String::new(), String::new()],
        correct: correct_for(id),
        is_image: true,
    }
}

fn dataset_from_cards(cards: Vec<Card>) -> Dataset {
    let mut texts = Vec::with_capacity(cards.len());
    let mut card_map = BTreeMap::new();
    let mut banners = BTreeMap::new();
    let mut descriptions = BTreeMap::new();
    for card in &cards {
        card_map.insert(card.id, texts.len());
        texts.push(format!("Hintergrund {}", card.id));
        banners.insert(card.id, format!("assets/banners/banner-{:03}.jpg", card.id));
        if card.is_image {
            descriptions.insert(
                card.id,
                [
                    format!("Bild {} a", card.id),
                    format!("Bild {} b", card.id),
                    format!("Bild {} c", card.id),
                    format!("Bild {} d", card.id),
                ],
            );
        }
    }
    Dataset {
        deck: cards,
        explain: Explain {
            texts,
            card_map,
            skip: Vec::new(),
        },
        banners: Banners { map: banners },
        img_desc: ImgDesc { map: descriptions },
    }
}

fn simple_dataset(count: u32) -> Dataset {
    dataset_from_cards((1..=count).map(|id| card(id, "1.1", "BUND")).collect())
}

fn mixed_dataset() -> Dataset {
    let specs = [
        ("1.1", "BUND"),
        ("1.2", "KANTON"),
        ("2.1", "BUND"),
        ("2.2", "KANTON"),
        ("3.1", "BUND"),
        ("3.2", "KANTON"),
        ("4.1", "BUND"),
        ("4.2", "KANTON"),
        ("5.1", "BUND"),
        ("5.2", "KANTON"),
    ];
    dataset_from_cards(
        specs
            .iter()
            .enumerate()
            .map(|(index, (section, level))| card(index as u32 + 1, section, level))
            .collect(),
    )
}

fn level_dataset(bund: u32, kanton: u32, gemeinde: u32) -> Dataset {
    let mut cards = Vec::new();
    let mut id = 1;
    for _ in 0..bund {
        cards.push(card(id, "1.1", "BUND"));
        id += 1;
    }
    for _ in 0..kanton {
        cards.push(card(id, "1.1", "KANTON"));
        id += 1;
    }
    for _ in 0..gemeinde {
        cards.push(card(id, "1.1", "GEMEINDE"));
        id += 1;
    }
    dataset_from_cards(cards)
}

fn click(action: &str) -> Event {
    click_full(action, None, None, false)
}

fn click_i(action: &str, index: i64) -> Event {
    click_full(action, Some(index), None, false)
}

fn click_id(action: &str, id: &str) -> Event {
    click_full(action, None, Some(id), false)
}

fn click_self(action: &str, self_hit: bool) -> Event {
    click_full(action, None, None, self_hit)
}

fn click_full(action: &str, index: Option<i64>, id: Option<&str>, self_hit: bool) -> Event {
    Event::Click {
        action: action.to_string(),
        index,
        id: id.map(str::to_string),
        tag: String::new(),
        self_hit,
        dialog_open: false,
    }
}

fn key(key: &str, tag: &str) -> Event {
    key_full(key, false, false, false, tag, false, false)
}

fn key_full(
    key: &str,
    ctrl: bool,
    alt: bool,
    meta: bool,
    tag: &str,
    prevented: bool,
    dialog_open: bool,
) -> Event {
    Event::Key {
        key: key.to_string(),
        ctrl,
        alt,
        meta,
        tag: tag.to_string(),
        prevented,
        dialog_open,
    }
}

fn timeouts(host: &RecordingHost, from: usize) -> Vec<(u32, u32)> {
    host.commands()[from..]
        .iter()
        .filter_map(|command| match command {
            Command::Timeout { ms, token } => Some((*ms, *token)),
            _ => None,
        })
        .collect()
}

fn preloads_from(host: &RecordingHost, from: usize) -> Vec<(u32, Vec<String>)> {
    host.commands()[from..]
        .iter()
        .filter_map(|command| match command {
            Command::Preload { token, urls } => Some((*token, urls.clone())),
            _ => None,
        })
        .collect()
}

fn last_text(host: &RecordingHost, selector: &str) -> Option<String> {
    host.commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Text {
                selector: target,
                text,
            } if target == selector => Some(text.clone()),
            _ => None,
        })
}

fn last_html(host: &RecordingHost, selector: &str) -> Option<String> {
    host.commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Html {
                selector: target,
                html,
            } if target == selector => Some(html.clone()),
            _ => None,
        })
}

fn last_style(host: &RecordingHost, selector: &str, property: &str) -> Option<String> {
    host.commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Style {
                selector: target,
                property: prop,
                value,
            } if target == selector && prop == property => Some(value.clone()),
            _ => None,
        })
}

fn attr_value(host: &RecordingHost, selector: &str, name: &str) -> Option<Option<String>> {
    host.commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Attr {
                selector: target,
                name: attr,
                value,
            } if target == selector && attr == name => Some(value.clone()),
            _ => None,
        })
}

fn assert_attr(host: &RecordingHost, selector: &str, name: &str, expected: Option<&str>) {
    let actual = attr_value(host, selector, name).flatten();
    assert_eq!(
        actual.as_deref(),
        expected,
        "attribute {name} on {selector}"
    );
}

fn class_is(host: &RecordingHost, selector: &str, name: &str) -> bool {
    host.commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Class {
                selector: target,
                name: class,
                on,
            } if target == selector && class == name => Some(*on),
            _ => None,
        })
        .unwrap_or(false)
}

fn last_focus(host: &RecordingHost) -> Option<String> {
    host.commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Focus { selector } => Some(selector.clone()),
            _ => None,
        })
}

fn boot_app(dataset: Dataset, host: &mut RecordingHost, reduced: bool) -> App {
    if reduced {
        host.set_media(REDUCED, true);
    }
    let mark = host.commands().len();
    let mut app = App::new(dataset, host);
    let show = timeouts(host, mark)
        .first()
        .copied()
        .expect("splash show timeout");
    assert_eq!(show.0, 3000);
    let mark_fade = host.commands().len();
    app.handle(host, Event::Timeout { token: show.1 });
    let fade = timeouts(host, mark_fade)
        .first()
        .copied()
        .expect("splash fade timeout");
    if reduced {
        assert_eq!(fade.0, 0);
    } else {
        assert_eq!(fade.0, 600);
    }
    app.handle(host, Event::Timeout { token: fade.1 });
    app
}

fn start_simple(seed: u64, count: u32, reduced: bool) -> (App, RecordingHost) {
    let mut host = RecordingHost::with_seed(seed);
    let mut app = boot_app(simple_dataset(count), &mut host, reduced);
    app.handle(&mut host, click("start"));
    (app, host)
}

fn official_order(dataset: &Dataset, seed: u64) -> Vec<Card> {
    let mut rng = Rng::new(seed);
    let pool = selected_pool(&dataset.deck, &[true; 5]);
    let mixed = official_list(&pool, &mut rng);
    rng.shuffle(&mixed)
}

fn front_card_id(html: &str) -> Option<u32> {
    let marker = "<div class=\"num\">";
    let start = html.find(marker)? + marker.len();
    let digits: String = html[start..]
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn drive_count_up(app: &mut App, host: &mut RecordingHost) -> Vec<String> {
    let mut cursor = host
        .commands()
        .iter()
        .rposition(|command| matches!(command, Command::Timeout { ms: 16, .. }))
        .unwrap_or(host.commands().len());
    let mut values = Vec::new();
    for _ in 0..200 {
        let token = host.commands()[cursor..]
            .iter()
            .find_map(|command| match command {
                Command::Timeout { ms: 16, token } => Some(*token),
                _ => None,
            });
        let Some(token) = token else {
            return values;
        };
        let before = host.commands().len();
        app.handle(host, Event::Timeout { token });
        cursor = before;
        for command in &host.commands()[cursor..] {
            if let Command::Text { selector, text } = command {
                if selector == "#verdictPct" {
                    values.push(text.clone());
                }
            }
        }
    }
    panic!("count-up did not finish");
}

// ---------------------------------------------------------------------------
// Fixtures (DOM snapshots of the JavaScript implementation, taken before the
// port; they live in `tests/fixtures` and are compared field by field)
// ---------------------------------------------------------------------------

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read the fixture {}: {error}", path.display()))
}

fn inner_by_id(html: &str, id: &str) -> Option<String> {
    let marker = format!("id=\"{id}\"");
    let id_at = html.find(&marker)?;
    let tag_start = html[..id_at].rfind('<')?;
    let name_end = html[tag_start + 1..]
        .find(|character: char| character.is_whitespace() || character == '>' || character == '/')
        .map(|offset| tag_start + 1 + offset)?;
    let tag_name = &html[tag_start + 1..name_end];
    let open_prefix = format!("<{tag_name}");
    let close_prefix = format!("</{tag_name}");
    let content_start = html[id_at + marker.len()..].find('>')? + id_at + marker.len() + 1;
    let mut cursor = content_start;
    let mut depth = 1usize;
    loop {
        let next = html[cursor..].find('<')? + cursor;
        if html[next..].starts_with("<!--") {
            cursor = html[next..].find("-->")? + next + 3;
            continue;
        }
        if html[next..].starts_with(&close_prefix) {
            let after = html[next + close_prefix.len()..].chars().next();
            if matches!(after, Some(character) if character.is_whitespace() || character == '>') {
                depth -= 1;
                if depth == 0 {
                    return Some(html[content_start..next].to_string());
                }
            }
            cursor = html[next + close_prefix.len()..].find('>')? + next + close_prefix.len() + 1;
            continue;
        }
        if html[next..].starts_with(&open_prefix) {
            let after = html[next + open_prefix.len()..].chars().next();
            if matches!(after, Some(character) if character.is_whitespace() || character == '>' || character == '/')
            {
                let tag_end = html[next..].find('>')? + next;
                let self_closing = html[next..tag_end].trim_end().ends_with('/');
                if !self_closing {
                    depth += 1;
                }
                cursor = tag_end + 1;
                continue;
            }
        }
        cursor = html[next..].find('>')? + next + 1;
    }
}

fn normalize_bools(html: &str) -> String {
    html.replace(" checked=\"\"", " checked")
        .replace(" disabled=\"\"", " disabled")
        .replace(" hidden=\"\"", " hidden")
        .replace(" inert=\"\"", " inert")
}

fn strip_attr(html: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(position) = rest.find(prefix) {
        out.push_str(&rest[..position]);
        let after = &rest[position + prefix.len()..];
        let Some(end) = after.find('"') else {
            rest = after;
            continue;
        };
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn normalize_result_row(html: &str) -> String {
    normalize_bools(&strip_attr(html, " data-action=\""))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("> <", "><")
}

// ---------------------------------------------------------------------------
// Event parsing
// ---------------------------------------------------------------------------

#[test]
fn event_from_json_parses_click_fields_and_defaults() {
    let event = Event::from_json(
        r#"{"type":"click","action":"option","i":2,"id":"seq","tag":"BUTTON","self":true,"dialog":true}"#,
    )
    .expect("valid click");
    assert_eq!(
        event,
        Event::Click {
            action: "option".to_string(),
            index: Some(2),
            id: Some("seq".to_string()),
            tag: "BUTTON".to_string(),
            self_hit: true,
            dialog_open: true,
        }
    );

    let defaults = Event::from_json(r#"{"type":"click","action":"card"}"#).expect("click defaults");
    assert_eq!(
        defaults,
        Event::Click {
            action: "card".to_string(),
            index: None,
            id: None,
            tag: String::new(),
            self_hit: false,
            dialog_open: false,
        }
    );

    let nulls = Event::from_json(
        r#"{"type":"click","i":null,"id":null,"tag":null,"self":null,"dialog":null}"#,
    )
    .expect("nullable click fields");
    assert_eq!(
        nulls,
        Event::Click {
            action: String::new(),
            index: None,
            id: None,
            tag: String::new(),
            self_hit: false,
            dialog_open: false,
        }
    );
}

#[test]
fn event_from_json_parses_keys_and_timers() {
    let key_event = Event::from_json(
        r#"{"type":"key","key":"1","ctrl":true,"alt":false,"meta":true,"tag":"INPUT","prevented":true,"dialog":true}"#,
    )
    .expect("valid key");
    assert_eq!(
        key_event,
        Event::Key {
            key: "1".to_string(),
            ctrl: true,
            alt: false,
            meta: true,
            tag: "INPUT".to_string(),
            prevented: true,
            dialog_open: true,
        }
    );

    let key_defaults = Event::from_json(r#"{"type":"key","key":"Enter"}"#).expect("key defaults");
    assert_eq!(
        key_defaults,
        Event::Key {
            key: "Enter".to_string(),
            ctrl: false,
            alt: false,
            meta: false,
            tag: String::new(),
            prevented: false,
            dialog_open: false,
        }
    );

    let timeout = Event::from_json(r#"{"type":"timeout","token":4294967295}"#).expect("timeout");
    assert_eq!(timeout, Event::Timeout { token: u32::MAX });

    let images = Event::from_json(r#"{"type":"images","token":3,"ok":true}"#).expect("images");
    assert_eq!(images, Event::Images { token: 3, ok: true });

    let images_default =
        Event::from_json(r#"{"type":"images","token":4}"#).expect("images default");
    assert_eq!(
        images_default,
        Event::Images {
            token: 4,
            ok: false
        }
    );
}

#[test]
fn event_from_json_rejects_bad_input_without_panicking() {
    assert!(matches!(Event::from_json("{"), Err(EventError::Json(_))));
    assert_eq!(Event::from_json("[]"), Err(EventError::NotObject));
    assert_eq!(Event::from_json("\"x\""), Err(EventError::NotObject));
    assert_eq!(
        Event::from_json("{}"),
        Err(EventError::MissingField("type"))
    );
    assert_eq!(
        Event::from_json(r#"{"type":5}"#),
        Err(EventError::InvalidField("type"))
    );
    assert_eq!(
        Event::from_json(r#"{"type":"bogus"}"#),
        Err(EventError::UnknownType("bogus".to_string()))
    );

    for source in [
        r#"{"type":"click","action":1}"#,
        r#"{"type":"click","action":"card","id":1}"#,
        r#"{"type":"click","action":"card","tag":1}"#,
        r#"{"type":"click","action":"card","i":"2"}"#,
        r#"{"type":"click","action":"card","i":1.5}"#,
        r#"{"type":"click","action":"card","i":true}"#,
        r#"{"type":"click","action":"card","self":"yes"}"#,
        r#"{"type":"click","action":"card","dialog":1}"#,
        r#"{"type":"key"}"#,
        r#"{"type":"key","key":1}"#,
        r#"{"type":"key","key":"Enter","ctrl":1}"#,
        r#"{"type":"key","key":"Enter","tag":false}"#,
        r#"{"type":"key","key":"Enter","prevented":"no"}"#,
        r#"{"type":"timeout"}"#,
        r#"{"type":"timeout","token":null}"#,
        r#"{"type":"timeout","token":-1}"#,
        r#"{"type":"timeout","token":4294967296}"#,
        r#"{"type":"timeout","token":1.5}"#,
        r#"{"type":"timeout","token":"1"}"#,
        r#"{"type":"images"}"#,
        r#"{"type":"images","token":"x"}"#,
        r#"{"type":"images","token":1,"ok":1}"#,
    ] {
        assert!(
            Event::from_json(source).is_err(),
            "expected error for {source}"
        );
    }

    assert_eq!(
        Event::from_json(r#"{"type":"click","action":"card","i":null}"#),
        Ok(Event::Click {
            action: "card".to_string(),
            index: None,
            id: None,
            tag: String::new(),
            self_hit: false,
            dialog_open: false,
        })
    );
}

#[test]
fn event_error_display_is_english_and_wraps_json_errors() {
    use std::error::Error;

    let not_object = Event::from_json("[]").expect_err("not an object");
    assert_eq!(not_object.to_string(), "event JSON must be an object");

    let missing = Event::from_json("{}").expect_err("missing type");
    assert_eq!(
        missing.to_string(),
        "event JSON is missing the field \"type\""
    );

    let invalid =
        Event::from_json(r#"{"type":"click","action":"card","i":"x"}"#).expect_err("invalid field");
    assert_eq!(
        invalid.to_string(),
        "event JSON field \"i\" has an invalid type or value"
    );

    let unknown = Event::from_json(r#"{"type":"bogus"}"#).expect_err("unknown type");
    assert_eq!(unknown.to_string(), "unknown event type \"bogus\"");

    let json = Event::from_json("{").expect_err("malformed JSON");
    assert!(matches!(json, EventError::Json(_)));
    assert!(json.to_string().starts_with("invalid event JSON: "));
    assert!(json.source().is_some());
    assert!(not_object.source().is_none());
}

// ---------------------------------------------------------------------------
// Deterministic RNG and pure round helpers
// ---------------------------------------------------------------------------

#[test]
fn rng_is_deterministic_and_shuffle_is_a_permutation() {
    let mut first = Rng::new(SEED);
    let mut second = Rng::new(SEED);
    let sequence_a: Vec<u64> = (0..8).map(|_| first.next_u64()).collect();
    let sequence_b: Vec<u64> = (0..8).map(|_| second.next_u64()).collect();
    assert_eq!(sequence_a, sequence_b);
    assert_ne!(sequence_a[0], Rng::new(SEED + 1).next_u64());

    let items: Vec<u32> = (0..10).collect();
    let shuffled_a = Rng::new(SEED).shuffle(&items);
    let shuffled_b = Rng::new(SEED).shuffle(&items);
    assert_eq!(shuffled_a, shuffled_b);
    let mut sorted = shuffled_a.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, items);
    assert_ne!(shuffled_a, Rng::new(SEED + 1).shuffle(&items));

    let empty: Vec<u32> = Vec::new();
    assert!(Rng::new(1).shuffle(&empty).is_empty());
    assert_eq!(Rng::new(1).shuffle(&[7]), vec![7]);
}

#[test]
fn selected_pool_filters_by_chapter() {
    let dataset = mixed_dataset();
    assert_eq!(selected_pool(&dataset.deck, &[true; 5]).len(), 10);

    let ids: Vec<u32> = selected_pool(&dataset.deck, &[false, false, true, false, true])
        .iter()
        .map(|card| card.id)
        .collect();
    assert_eq!(ids, vec![5, 6, 9, 10]);
    assert!(selected_pool(&dataset.deck, &[false; 5]).is_empty());

    let mut weird = dataset.deck.clone();
    weird.push(card(99, "X.1", "BUND"));
    assert_eq!(selected_pool(&weird, &[true; 5]).len(), 10);
}

#[test]
fn build_round_orders_truncates_and_shuffles() {
    let pool = mixed_dataset().deck;

    let seq3 = build_round(&pool, 3, Mode::Seq, &mut Rng::new(SEED));
    let ids: Vec<u32> = seq3.iter().map(|card| card.id).collect();
    assert_eq!(ids, vec![1, 2, 3]);

    let all_seq = build_round(&pool, 0, Mode::Seq, &mut Rng::new(SEED));
    assert_eq!(all_seq, pool);

    let capped = build_round(&pool, 30, Mode::Seq, &mut Rng::new(SEED));
    assert_eq!(capped.len(), 10);

    let random_a = build_round(&pool, 6, Mode::Random, &mut Rng::new(SEED));
    let random_b = build_round(&pool, 6, Mode::Random, &mut Rng::new(SEED));
    assert_eq!(random_a, random_b);
    assert_eq!(random_a.len(), 6);
    let unique: BTreeSet<u32> = random_a.iter().map(|card| card.id).collect();
    assert_eq!(unique.len(), 6);
    assert!(
        random_a
            .iter()
            .all(|card| pool.iter().any(|source| source.id == card.id))
    );
    assert_ne!(
        random_a,
        build_round(&pool, 6, Mode::Random, &mut Rng::new(SEED + 1))
    );

    let all_random = build_round(&pool, 0, Mode::Random, &mut Rng::new(SEED));
    assert_eq!(all_random.len(), 10);
    assert_ne!(all_random, pool);
}

#[test]
fn deck_order_sorts_by_card_id() {
    let deck = vec![
        card(9, "1.1", "BUND"),
        card(2, "1.1", "BUND"),
        card(5, "1.1", "BUND"),
    ];
    let ids: Vec<u32> = deck_order(deck).iter().map(|card| card.id).collect();
    assert_eq!(ids, vec![2, 5, 9]);
}

#[test]
fn official_list_takes_35_10_5_and_deduplicates() {
    let pool = level_dataset(40, 12, 8).deck;
    let list = official_list(&pool, &mut Rng::new(SEED));
    assert_eq!(list.len(), 50);
    let unique: BTreeSet<u32> = list.iter().map(|card| card.id).collect();
    assert_eq!(unique.len(), 50);
    let count = |level: &str| list.iter().filter(|card| card.level == level).count();
    assert_eq!(count("BUND"), 35);
    assert_eq!(count("KANTON"), 10);
    assert_eq!(count("GEMEINDE"), 5);
    assert!(
        list.iter()
            .all(|card| pool.iter().any(|source| source.id == card.id))
    );
    assert_eq!(list, official_list(&pool, &mut Rng::new(SEED)));
}

#[test]
fn official_list_fills_shortfalls_from_the_remaining_pool() {
    let small_pool = level_dataset(10, 6, 4).deck;
    let list = official_list(&small_pool, &mut Rng::new(SEED));
    assert_eq!(list.len(), 20);
    let ids: BTreeSet<u32> = list.iter().map(|card| card.id).collect();
    let pool_ids: BTreeSet<u32> = small_pool.iter().map(|card| card.id).collect();
    assert_eq!(ids, pool_ids);

    let partial_pool = level_dataset(40, 4, 10).deck;
    let list = official_list(&partial_pool, &mut Rng::new(SEED));
    assert_eq!(list.len(), 50);
    let unique: BTreeSet<u32> = list.iter().map(|card| card.id).collect();
    assert_eq!(unique.len(), 50);
    let count = |level: &str| list.iter().filter(|card| card.level == level).count();
    assert_eq!(count("KANTON"), 4);
    assert!(count("BUND") >= 35);
    assert!(count("GEMEINDE") >= 5);

    let empty_pool: Vec<Card> = Vec::new();
    assert!(official_list(&empty_pool, &mut Rng::new(SEED)).is_empty());
}

// ---------------------------------------------------------------------------
// Startup and splash
// ---------------------------------------------------------------------------

fn action_attr_present(commands: &[Command], selector: &str, action: &str) -> bool {
    commands.iter().any(|command| {
        matches!(
            command,
            Command::Attr {
                selector: target,
                name,
                value: Some(value),
            } if target == selector && name == "data-action" && value == action
        )
    })
}

#[test]
fn startup_wires_listeners_actions_and_splash() {
    let mut host = RecordingHost::with_seed(SEED);
    let _app = App::new(real_dataset(), &mut host);

    let listens: Vec<&str> = host
        .commands()
        .iter()
        .filter_map(|command| match command {
            Command::Listen { event } => Some(event.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(listens, vec!["click", "keydown"]);

    let expected_actions = [
        ("#btnAll", "all"),
        ("#btnNone", "none"),
        ("#btnStart", "start"),
        ("#btnResume", "resume"),
        ("#btnResumeResult", "resume"),
        ("#btnRetry", "retry"),
        ("#btnNew", "new"),
        ("#btnInfo", "info"),
        ("#infoClose", "close-info"),
        ("#infoDialog", "close-info"),
        ("#flipHint", "flip"),
        ("#btnQuit", "quit"),
        ("#btnNext", "next"),
        ("#progressWrap", "progress"),
        ("#brand", "brand"),
        ("#card", "card"),
    ];
    for (selector, action) in expected_actions {
        assert!(
            action_attr_present(host.commands(), selector, action),
            "missing data-action={action} on {selector}"
        );
    }
    for (selector, value) in [
        ("#counts .count[data-count=\"10\"]", "10"),
        ("#counts .count[data-count=\"20\"]", "20"),
        ("#counts .count[data-count=\"30\"]", "30"),
        ("#counts .count[data-count=\"0\"]", "0"),
    ] {
        assert!(action_attr_present(host.commands(), selector, "count"));
        assert!(host.commands().contains(&Command::Attr {
            selector: selector.to_string(),
            name: "data-i".to_string(),
            value: Some(value.to_string()),
        }));
    }
    assert!(action_attr_present(
        host.commands(),
        "#counts .count.official",
        "official"
    ));
    for (selector, value) in [
        ("#modes .mode[data-mode=\"seq\"]", "seq"),
        ("#modes .mode[data-mode=\"random\"]", "random"),
    ] {
        assert!(action_attr_present(host.commands(), selector, "mode"));
        assert!(host.commands().contains(&Command::Attr {
            selector: selector.to_string(),
            name: "data-id".to_string(),
            value: Some(value.to_string()),
        }));
    }

    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("350"));
    assert_eq!(last_text(&host, "#splashCount").as_deref(), Some("350"));
    assert_eq!(
        last_style(&host, "#splashArt", "background-image").as_deref(),
        Some("url(../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg)")
    );
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 350 Fragen aus 5 Kapiteln")
    );

    // The initial count/mode selection lives in the static HTML of index.html,
    // exactly as in play/game.js; the app does not rewrite it at startup.
    assert!(class_is(&host, "#btnAll", "on"));
    assert_attr(&host, "#btnAll", "aria-pressed", Some("true"));
    assert!(!class_is(&host, "#btnNone", "on"));
    assert_attr(&host, "#btnNone", "aria-pressed", Some("false"));
    assert_attr(&host, "#btnStart", "disabled", None);

    assert_attr(&host, "#screen-start", "hidden", None);
    assert_attr(&host, "#screen-play", "hidden", Some(""));
    assert_attr(&host, "#screen-result", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "disabled", None);
    assert_attr(&host, "#deckWrap", "hidden", None);
    assert_attr(&host, "#foot", "hidden", None);
    assert_attr(&host, "#btnResume", "hidden", Some(""));

    assert!(class_is(&host, "#splash", "js"));
    assert!(!class_is(&host, "#splash", "out"));
    assert_attr(&host, "#splash", "hidden", None);
    assert!(
        host.commands()
            .iter()
            .any(|command| matches!(command, Command::Timeout { ms: 3000, .. }))
    );
    for region in REGIONS {
        assert_attr(&host, region, "inert", Some(""));
    }
}

#[test]
fn splash_keeps_regions_inert_and_gates_keys_until_the_card_is_gone() {
    let mut host = RecordingHost::with_seed(SEED);
    let mark = host.commands().len();
    let mut app = App::new(simple_dataset(4), &mut host);
    let show = timeouts(&host, mark)[0];
    assert_eq!(show.0, 3000);
    assert_attr(&host, "#splash", "hidden", None);
    for region in REGIONS {
        assert_attr(&host, region, "inert", Some(""));
    }

    // An unknown timer changes nothing.
    let mark_unknown = host.commands().len();
    app.handle(
        &mut host,
        Event::Timeout {
            token: show.1.wrapping_add(999),
        },
    );
    assert_eq!(host.commands().len(), mark_unknown);

    // After 3000 ms the regions are interactive again and the card fades out.
    let before_show = host.commands().len();
    app.handle(&mut host, Event::Timeout { token: show.1 });
    assert!(class_is(&host, "#splash", "out"));
    for region in REGIONS {
        assert_attr(&host, region, "inert", None);
    }
    let fade = timeouts(&host, before_show);
    assert_eq!(fade.len(), 1);
    assert_eq!(fade[0].0, 600);
    let fade_token = fade[0].1;

    // A click during the fade is applied: the browser keeps the page inert
    // while the card is up, the core does not gate clicks.
    app.handle(&mut host, click_i("count", 10));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("4 Fragen in Reihenfolge aus 5 Kapiteln")
    );
    app.handle(&mut host, click("start"));

    // The keys still belong to the start card while it fades.
    let mark_fading = host.commands().len();
    app.handle(&mut host, key("1", "BODY"));
    assert_eq!(host.commands().len(), mark_fading);

    app.handle(&mut host, Event::Timeout { token: fade_token });
    assert_attr(&host, "#splash", "hidden", Some(""));
    assert!(class_is(&host, "#splash", "js"));

    // A timer that has already fired changes nothing.
    let mark_done = host.commands().len();
    app.handle(&mut host, Event::Timeout { token: show.1 });
    app.handle(&mut host, Event::Timeout { token: fade_token });
    assert_eq!(host.commands().len(), mark_done);

    // With the card gone the same key answers the card of the round.
    app.handle(&mut host, key("1", "BODY"));
    assert!(host.commands().len() > mark_done);
}

#[test]
fn splash_reduced_motion_skips_fade_class_and_uses_zero_timeout() {
    let mut host = RecordingHost::with_seed(SEED);
    host.set_media(REDUCED, true);
    let mark = host.commands().len();
    let mut app = App::new(simple_dataset(2), &mut host);
    let show = timeouts(&host, mark)[0];
    app.handle(&mut host, Event::Timeout { token: show.1 });
    assert!(!class_is(&host, "#splash", "out"));
    let all = timeouts(&host, mark);
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].0, 0);
    for region in REGIONS {
        assert_attr(&host, region, "inert", None);
    }
    app.handle(&mut host, Event::Timeout { token: all[1].1 });
    assert_attr(&host, "#splash", "hidden", Some(""));
    app.handle(&mut host, click_i("count", 10));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("2 Fragen in Reihenfolge aus 5 Kapiteln")
    );
}

// ---------------------------------------------------------------------------
// Fixture parity
// ---------------------------------------------------------------------------

#[test]
fn fixture_start_state_matches() {
    let html = fixture("01-start.html");
    let mut host = RecordingHost::with_seed(SEED);
    let _app = boot_app(real_dataset(), &mut host, false);

    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("350"));
    assert_eq!(last_text(&host, "#splashCount").as_deref(), Some("350"));
    assert_eq!(
        last_style(&host, "#splashArt", "background-image").as_deref(),
        Some("url(../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg)")
    );
    assert_eq!(
        last_text(&host, "#startHint"),
        inner_by_id(&html, "startHint")
    );

    let fixture_chapters =
        normalize_bools(&inner_by_id(&html, "chapters").expect("fixture chapters"));
    let our_chapters = normalize_bools(&strip_attr(
        &strip_attr(
            &last_html(&host, "#chapters").expect("chapters html"),
            " data-action=\"",
        ),
        " data-i=\"",
    ));
    assert_eq!(our_chapters, fixture_chapters);

    assert_attr(&host, "#btnStart", "disabled", None);
    assert!(class_is(&host, "#btnAll", "on"));
    assert_attr(&host, "#btnAll", "aria-pressed", Some("true"));
    assert!(!class_is(&host, "#btnNone", "on"));
    assert_attr(&host, "#btnNone", "aria-pressed", Some("false"));
    assert_attr(&host, "#screen-start", "hidden", None);
    assert_attr(&host, "#screen-play", "hidden", Some(""));
    assert_attr(&host, "#screen-result", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "hidden", Some(""));
    assert_attr(&host, "#deckWrap", "hidden", None);
    assert_attr(&host, "#foot", "hidden", None);
    assert_attr(&host, "#btnResume", "hidden", Some(""));
    assert_attr(&host, "#splash", "hidden", Some(""));
    assert!(class_is(&host, "#splash", "js"));
    assert!(class_is(&host, "#splash", "out"));
}

#[test]
fn fixture_official_selection_matches() {
    let html = fixture("02-official-selected.html");
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(real_dataset(), &mut host, false);
    app.handle(&mut host, click("official"));

    assert_eq!(
        last_text(&host, "#startHint"),
        inner_by_id(&html, "startHint")
    );
    for selector in [
        "#counts .count[data-count=\"10\"]",
        "#counts .count[data-count=\"20\"]",
        "#counts .count[data-count=\"30\"]",
        "#counts .count[data-count=\"0\"]",
    ] {
        assert!(!class_is(&host, selector, "sel"));
        assert_attr(&host, selector, "aria-pressed", Some("false"));
        assert_attr(&host, selector, "disabled", Some(""));
    }
    assert!(class_is(&host, "#counts .count.official", "sel"));
    assert_attr(
        &host,
        "#counts .count.official",
        "aria-pressed",
        Some("true"),
    );
    assert_attr(&host, "#counts .count.official", "disabled", None);

    assert!(!class_is(&host, "#modes .mode[data-mode=\"seq\"]", "sel"));
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"seq\"]",
        "aria-pressed",
        Some("false"),
    );
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"seq\"]",
        "disabled",
        Some(""),
    );
    assert!(class_is(&host, "#modes .mode[data-mode=\"random\"]", "sel"));
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"random\"]",
        "aria-pressed",
        Some("true"),
    );
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"random\"]",
        "disabled",
        Some(""),
    );
    for number in 1..=5 {
        let selector = format!("#chapters input[value=\"{number}\"]");
        assert_attr(&host, &selector, "checked", Some(""));
        assert_attr(&host, &selector, "disabled", Some(""));
    }
    assert!(class_is(&host, "#btnAll", "on"));
    assert_attr(&host, "#btnAll", "aria-pressed", Some("true"));
    assert_attr(&host, "#btnAll", "disabled", Some(""));
    assert!(!class_is(&host, "#btnNone", "on"));
    assert_attr(&host, "#btnNone", "aria-pressed", Some("false"));
    assert_attr(&host, "#btnNone", "disabled", Some(""));
    assert_attr(&host, "#btnStart", "disabled", None);
    assert_attr(&host, "#progressWrap", "hidden", Some(""));
}

#[test]
fn fixture_sequential_round_matches() {
    let html = fixture("04-round-first-card.html");
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(real_dataset(), &mut host, false);
    app.handle(&mut host, click_i("count", 10));
    app.handle(&mut host, click("start"));

    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("350"));
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 10"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Frage 1 von 10.")
    );
    assert_eq!(
        last_text(&host, "#resumeInfo"),
        inner_by_id(&html, "resumeInfo")
    );
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("0%"));
    assert_attr(&host, "#screen-start", "hidden", Some(""));
    assert_attr(&host, "#screen-play", "hidden", None);
    assert_attr(&host, "#screen-result", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "hidden", None);
    assert_attr(&host, "#progressWrap", "disabled", None);
    assert_attr(&host, "#deckWrap", "hidden", Some(""));
    assert_attr(&host, "#foot", "hidden", Some(""));
    assert_attr(&host, "#btnResume", "hidden", None);
    assert!(class_is(&host, ".cardwrap", "enter"));
    assert!(!class_is(&host, "#front", "official"));
    assert!(!class_is(&host, "#card", "turnable"));
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("block")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("none")
    );
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert_attr(&host, "#btnNext", "hidden", Some(""));
    assert_attr(&host, "#playRow", "hidden", Some(""));
    assert_attr(&host, "#flipHint", "hidden", Some(""));
    assert_attr(&host, "#btnQuit", "hidden", None);

    let our_front = strip_attr(
        &last_html(&host, "#front").expect("front html"),
        " data-action=\"",
    );
    assert_eq!(
        our_front,
        inner_by_id(&html, "front").expect("fixture front")
    );
}

#[test]
fn fixture_answered_wrong_and_interim_match() {
    let (answered, interim) = (fixture("05-answered-back.html"), fixture("06-interim.html"));
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(real_dataset(), &mut host, false);
    app.handle(&mut host, click_i("count", 10));
    app.handle(&mut host, click("start"));

    let mark_answer = host.commands().len();
    app.handle(&mut host, click_i("option", 0));

    assert_eq!(last_html(&host, "#back"), inner_by_id(&answered, "back"));
    assert_eq!(last_text(&host, "#live"), inner_by_id(&answered, "live"));
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("10%"));
    assert!(class_is(&host, "#card", "turnable"));
    assert!(class_is(&host, "#front [data-i=\"0\"]", "wrong"));
    assert!(!class_is(&host, "#front [data-i=\"0\"]", "right"));
    assert!(class_is(&host, "#front [data-i=\"2\"]", "right"));
    for position in 0..4 {
        assert_attr(
            &host,
            &format!("#front [data-i=\"{position}\"]"),
            "disabled",
            Some(""),
        );
        let selector = format!("#front [data-i=\"{position}\"]");
        assert!(host.commands()[mark_answer..].iter().any(|command| {
            matches!(
                command,
                Command::Call { selector: target, method } if *target == selector && method == "blur"
            )
        }));
    }
    assert_attr(&host, "#flipHint", "hidden", None);
    assert_attr(&host, "#playRow", "hidden", Some(""));
    assert_attr(&host, "#btnNext", "hidden", Some(""));
    assert_eq!(
        last_style(&host, "#card", "transform").as_deref(),
        Some("rotateY(-90deg)")
    );
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("block")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("none")
    );

    let timers = timeouts(&host, mark_answer);
    assert_eq!(timers.len(), 2);
    assert!(timers.iter().all(|(ms, _)| *ms == 280));
    let turn_token = timers[0].1;
    let next_token = timers[1].1;

    let mark_turn = host.commands().len();
    app.handle(&mut host, Event::Timeout { token: turn_token });
    let transforms: Vec<&str> = host.commands()[mark_turn..]
        .iter()
        .filter_map(|command| match command {
            Command::Style {
                selector,
                property,
                value,
            } if selector == "#card" && property == "transform" => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(transforms, vec!["rotateY(90deg)", "rotateY(0deg)"]);
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );
    assert_eq!(
        last_style(&host, "#card", "transform").as_deref(),
        Some("rotateY(0deg)")
    );
    assert_eq!(
        last_style(&host, "#card", "transition").as_deref(),
        Some("")
    );

    app.handle(&mut host, Event::Timeout { token: next_token });
    assert_attr(&host, "#playRow", "hidden", None);
    assert_attr(&host, "#btnNext", "hidden", None);
    assert_attr(&host, "#btnQuit", "hidden", None);
    assert_eq!(last_text(&host, "#btnNext").as_deref(), Some("Weiter"));
    assert_eq!(last_focus(&host).as_deref(), Some("#btnNext"));

    app.handle(&mut host, click("quit"));
    assert_eq!(
        last_text(&host, "#resultHeading"),
        inner_by_id(&interim, "resultHeading")
    );
    assert_eq!(
        last_html(&host, "#pctLine"),
        inner_by_id(&interim, "pctLine")
    );
    assert_eq!(last_html(&host, "#chart"), inner_by_id(&interim, "chart"));
    let our_stats = last_html(&host, "#stats").expect("stats html");
    assert_eq!(
        format!("<tbody>{our_stats}</tbody>"),
        inner_by_id(&interim, "stats").expect("fixture stats")
    );
    assert_eq!(
        normalize_result_row(&last_html(&host, "#resultRow").expect("result row")),
        normalize_result_row(&inner_by_id(&interim, "resultRow").expect("fixture row"))
    );
    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("10"));
    assert_eq!(
        last_text(&host, "#statsHint"),
        inner_by_id(&interim, "statsHint")
    );
    assert_eq!(
        last_text(&host, "#resumeInfo"),
        inner_by_id(&interim, "resumeInfo")
    );
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 10"));
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("10%"));
    assert_attr(&host, "#screen-start", "hidden", Some(""));
    assert_attr(&host, "#screen-play", "hidden", Some(""));
    assert_attr(&host, "#screen-result", "hidden", None);
    assert_attr(&host, "#btnResume", "hidden", None);
    assert_attr(&host, "#statsHeading", "hidden", None);
    assert_attr(&host, "#stats", "hidden", None);
    assert_attr(&host, "#verdict", "hidden", Some(""));
    assert_eq!(last_focus(&host).as_deref(), Some("#resultHeading"));
}

#[test]
fn fixture_final_result_matches() {
    let result = fixture("07-result.html");
    let dataset = real_dataset();
    let corrects: Vec<usize> = dataset
        .deck
        .iter()
        .take(10)
        .map(|card| card.correct)
        .collect();
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click_i("count", 10));
    app.handle(&mut host, click("start"));

    for (position, correct) in corrects.iter().enumerate() {
        let right = matches!(position, 0 | 1 | 9);
        let pick = if right { *correct } else { (*correct + 1) % 4 };
        app.handle(&mut host, click_i("option", pick as i64));
        app.handle(&mut host, click("next"));
    }

    assert_eq!(
        last_text(&host, "#resultHeading"),
        inner_by_id(&result, "resultHeading")
    );
    assert_eq!(
        last_html(&host, "#pctLine"),
        inner_by_id(&result, "pctLine")
    );
    assert_eq!(last_html(&host, "#chart"), inner_by_id(&result, "chart"));
    assert_eq!(last_html(&host, "#back"), inner_by_id(&result, "back"));
    assert_eq!(last_text(&host, "#live"), inner_by_id(&result, "live"));
    let our_stats = last_html(&host, "#stats").expect("stats html");
    assert_eq!(
        format!("<tbody>{our_stats}</tbody>"),
        inner_by_id(&result, "stats").expect("fixture stats")
    );
    assert_eq!(
        normalize_result_row(&last_html(&host, "#resultRow").expect("result row")),
        normalize_result_row(&inner_by_id(&result, "resultRow").expect("fixture row"))
    );
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("100%"));
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("10 / 10"));
    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("10"));
    assert_attr(&host, "#verdict", "hidden", Some(""));
    assert_attr(&host, "#btnResume", "hidden", Some(""));
    assert_attr(&host, "#statsHeading", "hidden", None);
    assert_attr(&host, "#stats", "hidden", None);
    assert_attr(&host, "#screen-result", "hidden", None);
    assert_attr(&host, "#screen-play", "hidden", Some(""));
    assert_attr(&host, "#screen-start", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "hidden", Some(""));
    assert_eq!(last_focus(&host).as_deref(), Some("#resultHeading"));
}

#[test]
fn fixture_official_first_card_structure_matches() {
    let html = fixture("03-official-first-card.html");
    let dataset = real_dataset();
    let order = official_order(&dataset, SEED);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, false);
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));

    assert_eq!(last_text(&host, "#live"), inner_by_id(&html, "live"));
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 50"));
    assert_eq!(
        last_text(&host, "#resumeInfo"),
        inner_by_id(&html, "resumeInfo")
    );
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("0%"));
    assert!(class_is(&host, "#front", "official"));
    assert!(!class_is(&host, "#card", "turnable"));
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("block")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#card", "transform").as_deref(),
        Some("none")
    );
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert_attr(&host, "#btnQuit", "hidden", Some(""));
    assert_attr(&host, "#btnNext", "hidden", Some(""));
    assert_attr(&host, "#playRow", "hidden", Some(""));
    assert_attr(&host, "#flipHint", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "disabled", Some(""));
    assert_attr(&host, "#progressWrap", "hidden", None);
    assert_attr(&host, "#deckWrap", "hidden", Some(""));
    assert_attr(&host, "#foot", "hidden", Some(""));
    assert_attr(&host, "#btnResume", "hidden", None);
    assert_eq!(
        front_card_id(&last_html(&host, "#front").expect("front html")),
        Some(order[0].id)
    );
}

#[test]
fn fixture_official_answered_matches() {
    let html = fixture("08-official-answered.html");
    let dataset = real_dataset();
    let images: BTreeSet<u32> = dataset
        .deck
        .iter()
        .filter(|card| card.is_image)
        .map(|card| card.id)
        .collect();
    let order = official_order(&dataset, SEED);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click("official"));
    let mark = host.commands().len();
    app.handle(&mut host, click("start"));
    if images.contains(&order[0].id) {
        let token = preloads_from(&host, mark)
            .first()
            .map(|(token, _)| *token)
            .expect("image preload");
        app.handle(&mut host, Event::Images { token, ok: true });
    }
    app.handle(&mut host, click_i("option", 0));

    assert_eq!(last_text(&host, "#live"), inner_by_id(&html, "live"));
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 50"));
    assert_eq!(
        last_text(&host, "#resumeInfo"),
        inner_by_id(&html, "resumeInfo")
    );
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("2%"));
    assert!(class_is(&host, "#front [data-i=\"0\"]", "chosen"));
    assert_attr(&host, "#front [data-i=\"0\"]", "aria-pressed", Some("true"));
    for position in 1..4 {
        let selector = format!("#front [data-i=\"{position}\"]");
        assert!(!class_is(&host, &selector, "chosen"));
        assert_attr(&host, &selector, "aria-pressed", Some("false"));
    }
    assert_attr(&host, "#playRow", "hidden", None);
    assert_attr(&host, "#btnNext", "hidden", None);
    assert_eq!(last_text(&host, "#btnNext").as_deref(), Some("Weiter"));
    assert_attr(&host, "#btnQuit", "hidden", Some(""));
    assert_eq!(last_focus(&host).as_deref(), Some("#btnNext"));
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("block")
    );
    assert!(!class_is(&host, "#card", "turnable"));
    assert_attr(&host, "#flipHint", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "disabled", Some(""));
    assert_attr(&host, "#progressWrap", "hidden", None);
    assert_attr(&host, "#deckWrap", "hidden", Some(""));
    assert_attr(&host, "#foot", "hidden", Some(""));
}

// ---------------------------------------------------------------------------
// Start screen selection, counts, modes and chapters
// ---------------------------------------------------------------------------

#[test]
fn counts_modes_chapters_and_all_none_update_the_hint() {
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(mixed_dataset(), &mut host, false);
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 10 Fragen aus 5 Kapiteln")
    );

    app.handle(&mut host, click_i("count", 10));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("10 Fragen in Reihenfolge aus 5 Kapiteln")
    );
    assert!(class_is(&host, "#counts .count[data-count=\"10\"]", "sel"));
    assert_attr(
        &host,
        "#counts .count[data-count=\"10\"]",
        "aria-pressed",
        Some("true"),
    );
    assert!(!class_is(&host, "#counts .count[data-count=\"0\"]", "sel"));
    assert_attr(
        &host,
        "#counts .count[data-count=\"0\"]",
        "aria-pressed",
        Some("false"),
    );

    app.handle(&mut host, click_i("count", 20));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("10 Fragen in Reihenfolge aus 5 Kapiteln")
    );
    assert!(class_is(&host, "#counts .count[data-count=\"20\"]", "sel"));

    app.handle(&mut host, click_i("count", 30));
    assert!(class_is(&host, "#counts .count[data-count=\"30\"]", "sel"));

    app.handle(&mut host, click_id("mode", "random"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("10 zufällige Fragen aus 5 Kapiteln")
    );
    assert!(class_is(&host, "#modes .mode[data-mode=\"random\"]", "sel"));
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"random\"]",
        "aria-pressed",
        Some("true"),
    );
    assert!(!class_is(&host, "#modes .mode[data-mode=\"seq\"]", "sel"));

    app.handle(&mut host, click_i("chapter", 1));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("8 zufällige Fragen aus 4 Kapiteln")
    );
    assert_attr(&host, "#chapters input[value=\"1\"]", "checked", None);

    for number in 2..=4 {
        app.handle(&mut host, click_i("chapter", number));
    }
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("2 zufällige Fragen aus 1 Kapitel")
    );

    app.handle(&mut host, click("none"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Bitte mindestens ein Kapitel auswählen.")
    );
    assert_attr(&host, "#btnStart", "disabled", Some(""));
    assert!(!class_is(&host, "#btnAll", "on"));
    assert_attr(&host, "#btnAll", "aria-pressed", Some("false"));
    assert!(class_is(&host, "#btnNone", "on"));
    assert_attr(&host, "#btnNone", "aria-pressed", Some("true"));
    for number in 1..=5 {
        assert_attr(
            &host,
            &format!("#chapters input[value=\"{number}\"]"),
            "checked",
            None,
        );
    }

    app.handle(&mut host, click_i("count", 0));
    app.handle(&mut host, click_i("chapter", 5));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 2 Fragen aus 1 Kapitel")
    );

    app.handle(&mut host, click("all"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 10 Fragen aus 5 Kapiteln")
    );
    assert!(class_is(&host, "#btnAll", "on"));
    assert_attr(&host, "#btnAll", "aria-pressed", Some("true"));
    assert!(!class_is(&host, "#btnNone", "on"));
    assert_attr(&host, "#btnNone", "aria-pressed", Some("false"));
    assert_attr(&host, "#btnStart", "disabled", None);
    for number in 1..=5 {
        assert_attr(
            &host,
            &format!("#chapters input[value=\"{number}\"]"),
            "checked",
            Some(""),
        );
    }

    app.handle(&mut host, click_i("count", 0));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 10 Fragen aus 5 Kapiteln")
    );
    assert!(class_is(&host, "#counts .count[data-count=\"0\"]", "sel"));
    assert_attr(
        &host,
        "#counts .count[data-count=\"0\"]",
        "aria-pressed",
        Some("true"),
    );
    assert!(!class_is(&host, "#counts .count[data-count=\"30\"]", "sel"));

    app.handle(&mut host, click_id("mode", "seq"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 10 Fragen aus 5 Kapiteln")
    );
    assert!(class_is(&host, "#modes .mode[data-mode=\"seq\"]", "sel"));
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"seq\"]",
        "aria-pressed",
        Some("true"),
    );

    let mark = host.commands().len();
    app.handle(&mut host, click_i("count", 50));
    app.handle(&mut host, click_i("count", -1));
    app.handle(&mut host, click_id("mode", "weird"));
    app.handle(&mut host, click_i("chapter", 0));
    app.handle(&mut host, click_i("chapter", 6));
    app.handle(&mut host, click("bogus"));
    assert_eq!(host.commands().len(), mark);
}

#[test]
fn official_selection_restores_previous_choices_when_toggled_off() {
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(mixed_dataset(), &mut host, false);
    app.handle(&mut host, click_id("mode", "random"));
    app.handle(&mut host, click_i("count", 20));
    app.handle(&mut host, click_i("chapter", 2));
    let before = last_text(&host, "#startHint").expect("hint before");
    assert_eq!(before, "8 zufällige Fragen aus 4 Kapiteln");

    app.handle(&mut host, click("official"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("10 Fragen (offizielle Mischung nicht möglich)")
    );
    assert!(class_is(&host, "#counts .count.official", "sel"));
    assert_attr(
        &host,
        "#counts .count.official",
        "aria-pressed",
        Some("true"),
    );
    for selector in [
        "#counts .count[data-count=\"10\"]",
        "#counts .count[data-count=\"20\"]",
        "#counts .count[data-count=\"30\"]",
        "#counts .count[data-count=\"0\"]",
    ] {
        assert!(!class_is(&host, selector, "sel"));
        assert_attr(&host, selector, "aria-pressed", Some("false"));
        assert_attr(&host, selector, "disabled", Some(""));
    }
    assert!(class_is(&host, "#modes .mode[data-mode=\"random\"]", "sel"));
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"random\"]",
        "aria-pressed",
        Some("true"),
    );
    assert!(!class_is(&host, "#modes .mode[data-mode=\"seq\"]", "sel"));
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"seq\"]",
        "disabled",
        Some(""),
    );
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"random\"]",
        "disabled",
        Some(""),
    );
    for number in 1..=5 {
        let selector = format!("#chapters input[value=\"{number}\"]");
        assert_attr(&host, &selector, "checked", Some(""));
        assert_attr(&host, &selector, "disabled", Some(""));
    }
    assert!(class_is(&host, "#btnAll", "on"));
    assert_attr(&host, "#btnAll", "aria-pressed", Some("true"));
    assert_attr(&host, "#btnAll", "disabled", Some(""));
    assert!(!class_is(&host, "#btnNone", "on"));
    assert_attr(&host, "#btnNone", "aria-pressed", Some("false"));
    assert_attr(&host, "#btnNone", "disabled", Some(""));

    let mark = host.commands().len();
    app.handle(&mut host, click_i("count", 10));
    app.handle(&mut host, click_id("mode", "seq"));
    app.handle(&mut host, click_i("chapter", 1));
    app.handle(&mut host, click("all"));
    app.handle(&mut host, click("none"));
    assert_eq!(host.commands().len(), mark);

    app.handle(&mut host, click("official"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some(before.as_str())
    );
    assert!(class_is(&host, "#counts .count[data-count=\"20\"]", "sel"));
    assert_attr(
        &host,
        "#counts .count[data-count=\"20\"]",
        "aria-pressed",
        Some("true"),
    );
    assert!(!class_is(&host, "#counts .count.official", "sel"));
    assert_attr(
        &host,
        "#counts .count.official",
        "aria-pressed",
        Some("false"),
    );
    assert_attr(&host, "#counts .count.official", "disabled", None);
    assert!(class_is(&host, "#modes .mode[data-mode=\"random\"]", "sel"));
    assert_attr(
        &host,
        "#modes .mode[data-mode=\"random\"]",
        "aria-pressed",
        Some("true"),
    );
    assert_attr(&host, "#chapters input[value=\"1\"]", "checked", Some(""));
    assert_attr(&host, "#chapters input[value=\"2\"]", "checked", None);
    for number in 1..=5 {
        let selector = format!("#chapters input[value=\"{number}\"]");
        assert_attr(&host, &selector, "disabled", None);
    }
    assert_attr(&host, "#btnAll", "disabled", None);
    assert_attr(&host, "#btnNone", "disabled", None);
    assert!(!class_is(&host, "#btnAll", "on"));
    assert_attr(&host, "#btnAll", "aria-pressed", Some("false"));

    app.handle(&mut host, click_i("count", 30));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("8 zufällige Fragen aus 4 Kapiteln")
    );
    assert!(class_is(&host, "#counts .count[data-count=\"30\"]", "sel"));
}

#[test]
fn official_round_on_a_short_deck_falls_back_to_available_cards() {
    let dataset = level_dataset(12, 8, 6);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, false);
    app.handle(&mut host, click("official"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("26 Fragen (offizielle Mischung nicht möglich)")
    );
    app.handle(&mut host, click("start"));
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 26"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Frage 1 von 26.")
    );
    assert_eq!(
        last_text(&host, "#resumeInfo").as_deref(),
        Some("Frage 1 von 26 · 0 beantwortet")
    );
    assert!(class_is(&host, "#front", "official"));
}

#[test]
fn official_round_builds_50_cards_with_35_10_5_mix() {
    let dataset = level_dataset(40, 12, 8);
    let levels: BTreeMap<u32, String> = dataset
        .deck
        .iter()
        .map(|card| (card.id, card.level.clone()))
        .collect();
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, false);
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));

    let mut seen = Vec::new();
    for position in 0..50 {
        let id = front_card_id(&last_html(&host, "#front").expect("front html"))
            .expect("card id in front html");
        seen.push(id);
        let correct = correct_for(id);
        let pick = if position % 2 == 0 {
            correct
        } else {
            (correct + 1) % 4
        };
        app.handle(&mut host, click_i("option", pick as i64));
        app.handle(&mut host, click("next"));
    }

    assert_eq!(seen.len(), 50);
    let unique: BTreeSet<u32> = seen.iter().copied().collect();
    assert_eq!(unique.len(), 50);
    let mut bund = 0;
    let mut kanton = 0;
    let mut gemeinde = 0;
    for id in &seen {
        match levels.get(id).map(String::as_str) {
            Some("BUND") => bund += 1,
            Some("KANTON") => kanton += 1,
            Some("GEMEINDE") => gemeinde += 1,
            other => panic!("unexpected level for card {id}: {other:?}"),
        }
    }
    assert_eq!((bund, kanton, gemeinde), (35, 10, 5));
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("50 / 50"));
}

// ---------------------------------------------------------------------------
// Sequential and random rounds, determinism through the App
// ---------------------------------------------------------------------------

fn run_random_commands(seed: u64) -> Vec<Command> {
    let mut host = RecordingHost::with_seed(seed);
    let mut app = boot_app(mixed_dataset(), &mut host, true);
    app.handle(&mut host, click_id("mode", "random"));
    app.handle(&mut host, click_i("count", 6));
    app.handle(&mut host, click("start"));
    host.into_commands()
}

#[test]
fn same_seed_gives_identical_command_streams_and_different_seeds_differ() {
    assert_eq!(run_random_commands(SEED), run_random_commands(SEED));
    assert_ne!(run_random_commands(SEED), run_random_commands(SEED + 1));
}

#[test]
fn random_round_visits_every_selected_card_once() {
    let dataset = mixed_dataset();
    let expected: BTreeSet<u32> = dataset.deck.iter().map(|card| card.id).collect();
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click_id("mode", "random"));
    app.handle(&mut host, click("start"));

    let mut seen = Vec::new();
    for _ in 0..10 {
        let front = last_html(&host, "#front").expect("front html");
        seen.push(front_card_id(&front).expect("card id"));
        app.handle(&mut host, click_i("option", 0));
        app.handle(&mut host, click("next"));
    }
    assert_eq!(seen.len(), 10);
    let unique: BTreeSet<u32> = seen.iter().copied().collect();
    assert_eq!(unique, expected);
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
}

#[test]
fn sequential_round_keeps_deck_order() {
    let (mut app, mut host) = start_simple(SEED, 4, true);
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(front_card_id(
            &last_html(&host, "#front").expect("front html"),
        ));
        app.handle(&mut host, click_i("option", 0));
        app.handle(&mut host, click("next"));
    }
    assert_eq!(seen, vec![Some(1), Some(2), Some(3), Some(4)]);
}

// ---------------------------------------------------------------------------
// Answering, flipping and navigation outside official rounds
// ---------------------------------------------------------------------------

#[test]
fn correct_answer_reveals_ok_back_and_updates_state() {
    let (mut app, mut host) = start_simple(SEED, 4, true);
    let mark = host.commands().len();
    app.handle(&mut host, click_i("option", 0));

    let back = last_html(&host, "#back").expect("back html");
    assert!(back.contains("<div class=\"badge ok\">✓ Richtig</div>"));
    assert!(back.contains("<div class=\"plate\"><div class=\"lbl\">Richtige Antwort</div>"));
    assert!(back.contains("<span class=\"kk\">a</span><span>Antwort 1 a</span>"));
    assert!(back.contains("<span class=\"exl\">Hintergrund</span>Hintergrund 1"));
    assert!(back.contains("<span>Antwort</span>"));
    assert!(back.contains("background-image:url(../src/assets/banners/banner-001.jpg)"));
    assert!(!back.contains("Deine Antwort"));
    assert!(!back.contains("Leider falsch"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Richtig! Richtige Antwort: Antwort 1 a")
    );
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("25%"));
    assert!(class_is(&host, "#front [data-i=\"0\"]", "right"));
    assert!(!class_is(&host, "#front [data-i=\"0\"]", "wrong"));
    for position in 0..4 {
        assert_attr(
            &host,
            &format!("#front [data-i=\"{position}\"]"),
            "disabled",
            Some(""),
        );
    }
    assert!(class_is(&host, "#card", "turnable"));
    assert_attr(&host, "#flipHint", "hidden", None);
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );
    let timers = timeouts(&host, mark);
    assert_eq!(timers.len(), 1);
    assert_eq!(timers[0].0, 0);
}

#[test]
fn wrong_answer_reveals_correct_and_your_choice() {
    let (mut app, mut host) = start_simple(SEED, 4, true);
    let correct = correct_for(1);
    let pick = (correct + 1) % 4;
    app.handle(&mut host, click_i("option", pick as i64));

    let back = last_html(&host, "#back").expect("back html");
    assert!(back.contains("<div class=\"badge bad\">✕ Leider falsch</div>"));
    assert!(back.contains("<span class=\"kk\">a</span><span>Antwort 1 a</span>"));
    assert!(back.contains("<div class=\"ex yours\"><span class=\"exl\">Deine Antwort</span>"));
    assert!(back.contains(&format!(
        "<span class=\"kk2\">{}</span><span>Antwort 1 {}</span>",
        letter(pick),
        letter(pick)
    )));
    let live = last_text(&host, "#live").expect("live");
    assert_eq!(
        live,
        format!(
            "Leider falsch. Richtige Antwort: Antwort 1 {}",
            letter(correct)
        )
    );
    assert!(class_is(&host, "#front [data-i=\"0\"]", "right"));
    assert!(class_is(
        &host,
        &format!("#front [data-i=\"{pick}\"]"),
        "wrong"
    ));
    assert!(!class_is(&host, "#front [data-i=\"0\"]", "wrong"));
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("25%"));
}

#[test]
fn answering_ignores_invalid_indices_second_choices_and_other_screens() {
    let (mut app, mut host) = start_simple(SEED, 3, true);
    let mark = host.commands().len();
    app.handle(&mut host, click_i("option", 4));
    app.handle(&mut host, click_i("option", -1));
    assert_eq!(host.commands().len(), mark);

    app.handle(&mut host, click_i("option", 0));
    let mark_after_answer = host.commands().len();
    app.handle(&mut host, click_i("option", 1));
    assert_eq!(host.commands().len(), mark_after_answer);

    app.handle(&mut host, click("brand"));
    let mark_start = host.commands().len();
    app.handle(&mut host, click_i("option", 0));
    assert_eq!(host.commands().len(), mark_start);
}

#[test]
fn flip_toggles_card_and_live_text() {
    let (mut app, mut host) = start_simple(SEED, 4, true);
    let mark = host.commands().len();
    app.handle(&mut host, click("flip"));
    app.handle(&mut host, click("card"));
    assert_eq!(host.commands().len(), mark);

    app.handle(&mut host, click_i("option", 0));
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );

    app.handle(&mut host, click("flip"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage"));
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("block")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("none")
    );

    app.handle(&mut host, click("card"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Antwort"));
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );
}

#[test]
fn flip_animates_in_full_motion() {
    let (mut app, mut host) = start_simple(SEED, 4, false);
    let mark = host.commands().len();
    app.handle(&mut host, click_i("option", 0));
    let timers = timeouts(&host, mark);
    assert_eq!(timers.len(), 2);
    app.handle(&mut host, Event::Timeout { token: timers[0].1 });
    app.handle(&mut host, Event::Timeout { token: timers[1].1 });
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );

    let mark_flip = host.commands().len();
    app.handle(&mut host, click("flip"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage"));
    assert_eq!(
        last_style(&host, "#card", "transform").as_deref(),
        Some("rotateY(-90deg)")
    );
    let flip_timers = timeouts(&host, mark_flip);
    assert_eq!(flip_timers.len(), 1);
    assert_eq!(flip_timers[0].0, 280);
    app.handle(
        &mut host,
        Event::Timeout {
            token: flip_timers[0].1,
        },
    );
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("block")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#card", "transform").as_deref(),
        Some("rotateY(0deg)")
    );
}

#[test]
fn next_requires_an_answer_and_last_card_finishes_the_round() {
    let (mut app, mut host) = start_simple(SEED, 2, true);
    let mark = host.commands().len();
    app.handle(&mut host, click("next"));
    assert_eq!(host.commands().len(), mark);
    app.handle(&mut host, key("Enter", "BODY"));
    assert_eq!(host.commands().len(), mark);

    app.handle(&mut host, click_i("option", 0));
    // On the first of two cards the next button says Weiter and quit stays visible.
    let mark_two = host.commands().len();
    app.handle(&mut host, click("next"));
    assert!(host.commands().len() > mark_two);
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 2 von 2."));

    app.handle(&mut host, click_i("option", 0));
    let mark_second = host.commands().len();
    app.handle(&mut host, click("progress"));
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Zwischenstand")
    );
    assert_attr(&host, "#btnResume", "hidden", None);
    assert_eq!(
        last_text(&host, "#resumeInfo").as_deref(),
        Some("Frage 2 von 2 · 2 beantwortet")
    );
    assert!(host.commands().len() > mark_second);

    let mark_resume = host.commands().len();
    app.handle(&mut host, click("resume"));
    assert!(host.commands().len() > mark_resume);
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Leider falsch. Richtige Antwort: Antwort 2 b")
    );
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );

    // Answering was already done for card 2, so next finishes the round.
    app.handle(&mut host, click("next"));
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("2 / 2"));
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("100%"));
}

// ---------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------

#[test]
fn keyboard_digits_answer_and_modifiers_are_ignored() {
    let (mut app, mut host) = start_simple(SEED, 4, true);
    let mark = host.commands().len();
    app.handle(
        &mut host,
        key_full("1", true, false, false, "BODY", false, false),
    );
    app.handle(
        &mut host,
        key_full("1", false, true, false, "BODY", false, false),
    );
    app.handle(
        &mut host,
        key_full("1", false, false, true, "BODY", false, false),
    );
    app.handle(&mut host, key("0", "BODY"));
    app.handle(&mut host, key("5", "BODY"));
    assert_eq!(host.commands().len(), mark);

    app.handle(&mut host, key("2", ""));
    let live = last_text(&host, "#live").expect("live");
    assert!(live.starts_with("Leider falsch. Richtige Antwort: Antwort 1 a"));
    assert!(class_is(&host, "#front [data-i=\"1\"]", "wrong"));
    assert!(class_is(&host, "#front [data-i=\"0\"]", "right"));

    let mark_answered = host.commands().len();
    app.handle(&mut host, key("3", "BODY"));
    assert_eq!(host.commands().len(), mark_answered);

    app.handle(&mut host, key("Enter", "BODY"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 2 von 4."));
    app.handle(&mut host, key("1", "INPUT"));
    assert!(class_is(&host, "#front [data-i=\"0\"]", "wrong"));
    assert!(class_is(&host, "#front [data-i=\"1\"]", "right"));

    let mark_enter = host.commands().len();
    app.handle(&mut host, key("Enter", "BUTTON"));
    app.handle(&mut host, key("Enter", "INPUT"));
    app.handle(
        &mut host,
        key_full("Enter", false, false, false, "BODY", true, false),
    );
    assert_eq!(host.commands().len(), mark_enter);

    app.handle(&mut host, key("Enter", "html"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 3 von 4."));
}

#[test]
fn keyboard_official_digits_change_the_pick_and_enter_advances() {
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(simple_dataset(4), &mut host, true);
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));
    let mark = host.commands().len();
    app.handle(
        &mut host,
        key_full("1", true, false, false, "BODY", false, false),
    );
    assert_eq!(host.commands().len(), mark);

    app.handle(&mut host, key("1", "BODY"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Antwort a gewaehlt. Die Wahl laesst sich bis zu «Weiter» aendern.")
    );
    assert!(class_is(&host, "#front [data-i=\"0\"]", "chosen"));

    app.handle(&mut host, key("3", "BODY"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Antwort c gewaehlt. Die Wahl laesst sich bis zu «Weiter» aendern.")
    );
    assert!(class_is(&host, "#front [data-i=\"2\"]", "chosen"));
    assert!(!class_is(&host, "#front [data-i=\"0\"]", "chosen"));
    assert_attr(
        &host,
        "#front [data-i=\"0\"]",
        "aria-pressed",
        Some("false"),
    );
    assert_attr(&host, "#front [data-i=\"2\"]", "aria-pressed", Some("true"));

    app.handle(&mut host, key("2", "BODY"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Antwort b gewaehlt. Die Wahl laesst sich bis zu «Weiter» aendern.")
    );
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 4"));

    let mark_button = host.commands().len();
    app.handle(&mut host, key("Enter", "BUTTON"));
    assert_eq!(host.commands().len(), mark_button);
    app.handle(&mut host, key("Enter", "BODY"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 2 von 4."));
}

#[test]
fn keyboard_enter_starts_from_the_start_screen() {
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(simple_dataset(3), &mut host, true);
    let mark = host.commands().len();
    app.handle(&mut host, key("Enter", ""));
    app.handle(&mut host, key("Enter", "BUTTON"));
    app.handle(&mut host, key("Enter", "DIV"));
    assert_eq!(host.commands().len(), mark);
    app.handle(&mut host, key("Enter", "INPUT"));
    assert!(host.commands().len() > mark);
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 1 von 3."));
    assert_attr(&host, "#screen-play", "hidden", None);

    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(simple_dataset(3), &mut host, true);
    let mark = host.commands().len();
    app.handle(&mut host, key("Enter", "body"));
    assert!(host.commands().len() > mark);
    assert_attr(&host, "#screen-play", "hidden", None);

    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(simple_dataset(3), &mut host, true);
    app.handle(&mut host, click("none"));
    let mark = host.commands().len();
    app.handle(&mut host, key("Enter", "BODY"));
    assert_eq!(host.commands().len(), mark);
    assert_attr(&host, "#screen-play", "hidden", Some(""));
}

#[test]
fn keyboard_ignored_on_result_screen_and_blocked_by_open_dialogs() {
    let (mut app, mut host) = start_simple(SEED, 1, true);
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("next"));
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    let mark_result = host.commands().len();
    app.handle(&mut host, key("1", "BODY"));
    app.handle(&mut host, key("Enter", "BODY"));
    app.handle(&mut host, key("Escape", "BODY"));
    assert_eq!(host.commands().len(), mark_result);

    let (mut app, mut host) = start_simple(SEED, 3, true);
    let mark_dialog = host.commands().len();
    app.handle(
        &mut host,
        key_full("Escape", false, false, false, "BODY", false, true),
    );
    app.handle(
        &mut host,
        key_full("1", false, false, false, "BODY", false, true),
    );
    assert_eq!(host.commands().len(), mark_dialog);

    app.handle(&mut host, click("info"));
    assert!(host.commands().iter().rev().any(|command| matches!(
        command,
        Command::Call { selector, method } if selector == "#infoDialog" && method == "showModal"
    )));
    assert_attr(&host, "#infoDialog", "open", Some(""));
    let mark_open = host.commands().len();
    app.handle(
        &mut host,
        key_full("1", false, false, false, "BODY", false, true),
    );
    app.handle(
        &mut host,
        key_full("Enter", false, false, false, "BODY", false, true),
    );
    assert_eq!(host.commands().len(), mark_open);

    app.handle(
        &mut host,
        key_full("Escape", false, false, false, "BODY", false, true),
    );
    assert!(host.commands()[mark_open..].iter().any(|command| matches!(
        command,
        Command::Call { selector, method } if selector == "#infoDialog" && method == "close"
    )));
    assert_attr(&host, "#infoDialog", "open", None);
    let mark_closed = host.commands().len();
    app.handle(
        &mut host,
        key_full("Escape", false, false, false, "BODY", false, true),
    );
    assert_eq!(host.commands().len(), mark_closed);

    app.handle(&mut host, key("1", "BODY"));
    assert!(
        last_text(&host, "#live")
            .expect("live")
            .starts_with("Richtig! Richtige Antwort:")
    );
}

#[test]
fn info_dialog_closes_only_on_a_self_hit() {
    let (mut app, mut host) = start_simple(SEED, 2, true);
    let mark = host.commands().len();
    app.handle(&mut host, click("info"));
    assert!(host.commands()[mark..].iter().any(|command| matches!(
        command,
        Command::Call { selector, method } if selector == "#infoDialog" && method == "showModal"
    )));
    assert_attr(&host, "#infoDialog", "open", Some(""));

    let mark_open = host.commands().len();
    app.handle(&mut host, click_self("close-info", false));
    assert_eq!(host.commands().len(), mark_open);

    app.handle(&mut host, click_self("close-info", true));
    assert!(host.commands()[mark_open..].iter().any(|command| matches!(
        command,
        Command::Call { selector, method } if selector == "#infoDialog" && method == "close"
    )));
    assert_attr(&host, "#infoDialog", "open", None);

    let mark_closed = host.commands().len();
    app.handle(&mut host, click("info"));
    app.handle(&mut host, click_self("close-info", true));
    assert!(host.commands().len() > mark_closed + 2);
    assert_attr(&host, "#infoDialog", "open", None);
}

#[test]
fn stale_turn_and_show_next_timers_are_ignored_after_navigation() {
    let (mut app, mut host) = start_simple(SEED, 3, false);
    let mark = host.commands().len();
    app.handle(&mut host, click_i("option", 0));
    let timers = timeouts(&host, mark);
    assert_eq!(timers.len(), 2);
    let turn_token = timers[0].1;
    let next_token = timers[1].1;

    app.handle(&mut host, click("next"));
    let mark_after_nav = host.commands().len();
    app.handle(&mut host, Event::Timeout { token: turn_token });
    app.handle(&mut host, Event::Timeout { token: next_token });
    assert_eq!(host.commands().len(), mark_after_nav);
    app.handle(&mut host, Event::Timeout { token: turn_token });
    app.handle(&mut host, Event::Timeout { token: next_token });
    assert_eq!(host.commands().len(), mark_after_nav);
}

// ---------------------------------------------------------------------------
// Interim and final results
// ---------------------------------------------------------------------------

#[test]
fn interim_result_without_answers_hides_stats_and_disables_retry() {
    let (mut app, mut host) = start_simple(SEED, 4, true);
    app.handle(&mut host, click("progress"));

    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Zwischenstand")
    );
    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>0 %</b> der Fragen richtig")
    );
    let chart = last_html(&host, "#chart").expect("chart");
    assert!(chart.contains("aria-label=\"0 richtig, 0 falsch, 4 offen von 4 Fragen\""));
    assert!(chart.contains("<i class=\"seg ok\" style=\"width:0%\"></i>"));
    assert!(chart.contains("<i class=\"seg bad\" style=\"width:0%\"></i>"));
    assert!(chart.contains("<i class=\"seg open\" style=\"width:100%\"></i>"));
    assert!(chart.contains("<p class=\"sum\"><b>0</b> von <b>4</b> Fragen beantwortet</p>"));
    assert_eq!(
        last_html(&host, "#stats").as_deref(),
        Some(
            "<tr><th>Abschnitt</th><th>Richtig</th><th>Falsch</th></tr><tr class=\"sum\"><td>Total</td><td class=\"zero\">0</td><td class=\"zero\">0</td></tr>"
        )
    );
    assert_attr(&host, "#statsHeading", "hidden", Some(""));
    assert_attr(&host, "#stats", "hidden", Some(""));
    assert_eq!(
        last_text(&host, "#statsHint").as_deref(),
        Some("Noch keine Frage beantwortet.")
    );
    assert_eq!(
        last_html(&host, "#resultRow").as_deref(),
        Some(
            "<button class=\"primary big\" id=\"btnRetry\" data-action=\"retry\" hidden disabled>Fehler wiederholen (0)</button><button class=\"ghost big\" id=\"btnNew\" data-action=\"new\">Neue Runde</button><button class=\"primary big\" id=\"btnResumeResult\" data-action=\"resume\">Runde fortsetzen</button>"
        )
    );
    assert_attr(&host, "#verdict", "hidden", Some(""));
    assert_attr(&host, "#btnResume", "hidden", None);
    assert_eq!(
        last_text(&host, "#resumeInfo").as_deref(),
        Some("Frage 1 von 4 · 0 beantwortet")
    );
    assert_attr(&host, "#screen-result", "hidden", None);
    assert_attr(&host, "#progressWrap", "hidden", Some(""));
    assert_attr(&host, "#progressWrap", "disabled", None);
    assert_attr(&host, "#deckWrap", "hidden", None);
    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("4"));
    assert_eq!(last_focus(&host).as_deref(), Some("#resultHeading"));
}

#[test]
fn interim_result_counts_right_wrong_open_and_sorts_sections() {
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(mixed_dataset(), &mut host, true);
    app.handle(&mut host, click("start"));
    // Card 1 (1.1 BUND) right, card 2 (1.2 KANTON) wrong, card 3 (2.1 BUND) right.
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("next"));
    app.handle(&mut host, click_i("option", 2));
    app.handle(&mut host, click("next"));
    app.handle(&mut host, click_i("option", 2));
    app.handle(&mut host, click("quit"));

    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Zwischenstand")
    );
    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>20 %</b> der Fragen richtig")
    );
    let chart = last_html(&host, "#chart").expect("chart");
    assert!(chart.contains("aria-label=\"2 richtig, 1 falsch, 7 offen von 10 Fragen\""));
    assert!(chart.contains("<i class=\"seg ok\" style=\"width:20%\"></i>"));
    assert!(chart.contains("<i class=\"seg bad\" style=\"width:10%\"></i>"));
    assert!(chart.contains("<i class=\"seg open\" style=\"width:70%\"></i>"));
    assert!(chart.contains("<p class=\"sum\"><b>3</b> von <b>10</b> Fragen beantwortet</p>"));
    assert_eq!(
        last_html(&host, "#stats").as_deref(),
        Some(
            "<tr><th>Abschnitt</th><th>Richtig</th><th>Falsch</th></tr><tr><td>1.1 BUND</td><td>1</td><td class=\"zero\">0</td></tr><tr><td>1.2 KANTON</td><td class=\"zero\">0</td><td>1</td></tr><tr><td>2.1 BUND</td><td>1</td><td class=\"zero\">0</td></tr><tr class=\"sum\"><td>Total</td><td>2</td><td>1</td></tr>"
        )
    );
    assert_attr(&host, "#statsHeading", "hidden", None);
    assert_attr(&host, "#stats", "hidden", None);
    assert_eq!(
        last_text(&host, "#statsHint").as_deref(),
        Some("Abschnitte wie auf den Karten")
    );
    assert_eq!(
        last_text(&host, "#resumeInfo").as_deref(),
        Some("Frage 3 von 10 · 3 beantwortet")
    );
    let row = last_html(&host, "#resultRow").expect("row");
    assert!(row.contains("Fehler wiederholen (1)"));
    assert!(row.contains("btnRetry\" data-action=\"retry\" hidden>"));
}

#[test]
fn result_share_uses_floor_division() {
    let (mut app, mut host) = start_simple(SEED, 3, true);
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("quit"));
    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>33 %</b> der Fragen richtig")
    );
    let chart = last_html(&host, "#chart").expect("chart");
    assert!(chart.contains("aria-label=\"1 richtig, 0 falsch, 2 offen von 3 Fragen\""));
    assert!(chart.contains("<p class=\"sum\"><b>1</b> von <b>3</b> Fragen beantwortet</p>"));
}

#[test]
fn stats_sort_section_numbers_numerically() {
    let cards = vec![
        card(1, "10.2", "BUND"),
        card(2, "2.1", "BUND"),
        card(3, "1.1", "BUND"),
    ];
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset_from_cards(cards), &mut host, true);
    app.handle(&mut host, click("start"));
    for _ in 0..3 {
        app.handle(&mut host, click_i("option", 0));
        app.handle(&mut host, click("next"));
    }
    let stats = last_html(&host, "#stats").expect("stats");
    let first = stats.find("<td>1.1 BUND</td>").expect("1.1 row");
    let second = stats.find("<td>2.1 BUND</td>").expect("2.1 row");
    let third = stats.find("<td>10.2 BUND</td>").expect("10.2 row");
    assert!(first < second && second < third, "stats order: {stats}");
}

#[test]
fn progress_and_quit_are_ignored_during_official_and_off_screen() {
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(simple_dataset(3), &mut host, true);
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));
    let mark = host.commands().len();
    app.handle(&mut host, click("progress"));
    app.handle(&mut host, click("quit"));
    app.handle(&mut host, click("next"));
    assert_eq!(host.commands().len(), mark);
    assert_attr(&host, "#screen-play", "hidden", None);

    let (mut app, mut host) = start_simple(SEED, 3, true);
    app.handle(&mut host, click("progress"));
    let mark_result = host.commands().len();
    app.handle(&mut host, click("progress"));
    assert_eq!(host.commands().len(), mark_result);
}

// ---------------------------------------------------------------------------
// Resume, new round, retry
// ---------------------------------------------------------------------------

#[test]
fn brand_and_resume_restore_the_round_and_reapply_answers() {
    let (mut app, mut host) = start_simple(SEED, 3, true);
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("brand"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 3 Fragen aus 5 Kapiteln")
    );
    assert_attr(&host, "#screen-start", "hidden", None);
    assert_attr(&host, "#screen-play", "hidden", Some(""));
    assert_attr(&host, "#btnResume", "hidden", None);
    assert_eq!(
        last_text(&host, "#resumeInfo").as_deref(),
        Some("Frage 1 von 3 · 1 beantwortet")
    );

    app.handle(&mut host, click("resume"));
    assert_attr(&host, "#screen-play", "hidden", None);
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 3"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Richtig! Richtige Antwort: Antwort 1 a")
    );
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("none")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );

    app.handle(&mut host, click("next"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 2 von 3."));
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert_eq!(
        last_style(&host, "#front", "display").as_deref(),
        Some("block")
    );
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("none")
    );

    app.handle(&mut host, click("brand"));
    assert_eq!(
        last_text(&host, "#resumeInfo").as_deref(),
        Some("Frage 2 von 3 · 1 beantwortet")
    );
    app.handle(&mut host, click("resume"));
    assert_eq!(
        front_card_id(&last_html(&host, "#front").expect("front html")),
        Some(2)
    );
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 2 von 3."));
    let mark_unanswered = host.commands().len();
    app.handle(&mut host, click("next"));
    assert_eq!(host.commands().len(), mark_unanswered);
}

#[test]
fn new_round_clears_the_session_and_restores_official_selection() {
    let (mut app, mut host) = start_simple(SEED, 3, true);
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("quit"));
    app.handle(&mut host, click("new"));

    assert_attr(&host, "#screen-start", "hidden", None);
    assert_attr(&host, "#screen-play", "hidden", Some(""));
    assert_attr(&host, "#screen-result", "hidden", Some(""));
    assert_attr(&host, "#btnResume", "hidden", Some(""));
    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("3"));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("Alle 3 Fragen aus 5 Kapiteln")
    );
    assert_attr(&host, "#progressWrap", "hidden", Some(""));
    assert_attr(&host, "#deckWrap", "hidden", None);
    assert_attr(&host, "#foot", "hidden", None);
    let mark = host.commands().len();
    app.handle(&mut host, click("resume"));
    assert_eq!(host.commands().len(), mark);

    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(mixed_dataset(), &mut host, false);
    app.handle(&mut host, click_id("mode", "random"));
    app.handle(&mut host, click_i("count", 10));
    app.handle(&mut host, click_i("chapter", 2));
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));
    assert_attr(&host, "#screen-play", "hidden", None);
    app.handle(&mut host, click("brand"));
    assert_attr(&host, "#btnResume", "hidden", None);
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("10 Fragen (offizielle Mischung nicht möglich)")
    );
    app.handle(&mut host, click("new"));
    assert_attr(&host, "#btnResume", "hidden", Some(""));
    assert_eq!(
        last_text(&host, "#startHint").as_deref(),
        Some("8 zufällige Fragen aus 4 Kapiteln")
    );
    assert!(class_is(&host, "#counts .count[data-count=\"10\"]", "sel"));
    assert!(class_is(&host, "#modes .mode[data-mode=\"random\"]", "sel"));
    assert_attr(&host, "#chapters input[value=\"2\"]", "checked", None);
    assert_attr(&host, "#chapters input[value=\"1\"]", "checked", Some(""));
    for number in 1..=5 {
        assert_attr(
            &host,
            &format!("#chapters input[value=\"{number}\"]"),
            "disabled",
            None,
        );
    }
    assert_attr(&host, "#btnAll", "disabled", None);
    assert_attr(&host, "#btnNone", "disabled", None);
    assert!(!class_is(&host, "#counts .count.official", "sel"));
    assert_attr(
        &host,
        "#counts .count.official",
        "aria-pressed",
        Some("false"),
    );
    assert_attr(&host, "#counts .count.official", "disabled", None);
}

#[test]
fn retry_wrong_answers_starts_a_round_with_the_failed_cards() {
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(simple_dataset(5), &mut host, true);
    app.handle(&mut host, click("start"));
    let picks = [0usize, 0, 2, 0, 0];
    for pick in picks {
        app.handle(&mut host, click_i("option", pick as i64));
        app.handle(&mut host, click("next"));
    }
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>60 %</b> der Fragen richtig")
    );
    assert!(
        last_html(&host, "#resultRow")
            .expect("row")
            .contains("Fehler wiederholen (2)")
    );

    let mut rng = Rng::new(SEED);
    let expected = rng.shuffle(&[2u32, 4u32]);
    let mark = host.commands().len();
    app.handle(&mut host, click("retry"));
    assert!(host.commands().len() > mark);
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 1 von 2."));
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 2"));
    assert!(!class_is(&host, "#front", "official"));
    assert_attr(&host, "#btnQuit", "hidden", None);
    let first = front_card_id(&last_html(&host, "#front").expect("front html")).expect("id");
    assert_eq!(first, expected[0]);
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("next"));
    let second = front_card_id(&last_html(&host, "#front").expect("front html")).expect("id");
    assert_eq!(second, expected[1]);
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 2 von 2."));
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("next"));
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("2 / 2"));
}

#[test]
fn retry_is_ignored_when_no_answers_were_wrong() {
    let (mut app, mut host) = start_simple(SEED, 2, true);
    app.handle(&mut host, click_i("option", 0));
    app.handle(&mut host, click("next"));
    app.handle(&mut host, click_i("option", 1));
    app.handle(&mut host, click("next"));
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    let row = last_html(&host, "#resultRow").expect("row");
    assert!(row.contains(
        "id=\"btnRetry\" data-action=\"retry\" disabled>Fehler wiederholen (0)</button>"
    ));
    let mark = host.commands().len();
    app.handle(&mut host, click("retry"));
    assert_eq!(host.commands().len(), mark);
    assert_attr(&host, "#screen-result", "hidden", None);
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
}

// ---------------------------------------------------------------------------
// Official result and verdict
// ---------------------------------------------------------------------------

fn run_official_round(dataset: Dataset, reduced: bool, right_count: usize) -> (App, RecordingHost) {
    let order = official_order(&dataset, SEED);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, reduced);
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));
    for (position, card) in order.iter().enumerate() {
        let pick = if position < right_count {
            card.correct
        } else {
            (card.correct + 1) % 4
        };
        app.handle(&mut host, click_i("option", pick as i64));
        app.handle(&mut host, click("next"));
    }
    (app, host)
}

#[test]
fn official_result_passes_at_30_of_50() {
    let (mut app, mut host) = run_official_round(level_dataset(50, 0, 0), true, 30);

    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>60 %</b> der Fragen richtig")
    );
    assert_eq!(last_text(&host, "#verdictPct").as_deref(), Some("60"));
    assert_eq!(
        last_text(&host, "#verdictLabel").as_deref(),
        Some("Bestanden")
    );
    assert_eq!(
        last_text(&host, "#verdictNote").as_deref(),
        Some("30 von 50 Fragen richtig · 60 % nötig")
    );
    assert_attr(&host, "#verdict", "hidden", None);
    assert!(class_is(&host, "#verdict", "pass"));
    assert!(!class_is(&host, "#verdict", "fail"));
    assert_eq!(
        last_style(&host, "#verdictArt", "background-image").as_deref(),
        Some("url(assets/tell-pass.jpg)")
    );
    assert_attr(
        &host,
        "#verdictArt",
        "aria-label",
        Some("Wilhelm Tell mit erhobener Armbrust"),
    );
    let fx = last_html(&host, "#verdictFx").expect("verdict fx");
    assert_eq!(fx.matches("class=\"cf\"").count(), 24);
    assert_eq!(fx.matches("class=\"fw\"").count(), 30);
    assert!(!fx.contains("class=\"rn\""));
    assert_eq!(
        last_html(&host, "#resultRow").as_deref(),
        Some(
            "<button class=\"primary big\" id=\"btnResumeResult\" data-action=\"resume\" hidden>Runde fortsetzen</button><button class=\"primary big\" id=\"btnRetry\" data-action=\"retry\">Fehler wiederholen (20)</button><button class=\"ghost big\" id=\"btnNew\" data-action=\"new\">Neue Runde</button>"
        )
    );
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("50 / 50"));
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("100%"));
    assert_eq!(last_text(&host, "#deckSize").as_deref(), Some("50"));
    assert_attr(&host, "#btnResume", "hidden", Some(""));
    assert_eq!(last_focus(&host).as_deref(), Some("#resultHeading"));

    let mark = host.commands().len();
    app.handle(&mut host, click("retry"));
    assert!(host.commands().len() > mark);
    assert_eq!(last_text(&host, "#counter").as_deref(), Some("1 / 20"));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Frage 1 von 20.")
    );
    assert!(!class_is(&host, "#front", "official"));
    assert_attr(&host, "#btnQuit", "hidden", None);
}

#[test]
fn official_result_fails_at_29_of_50() {
    let (_app, host) = run_official_round(level_dataset(50, 0, 0), true, 29);

    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>58 %</b> der Fragen richtig")
    );
    assert_eq!(last_text(&host, "#verdictPct").as_deref(), Some("58"));
    assert_eq!(
        last_text(&host, "#verdictLabel").as_deref(),
        Some("Nicht bestanden")
    );
    assert_eq!(
        last_text(&host, "#verdictNote").as_deref(),
        Some("29 von 50 Fragen richtig · 60 % nötig")
    );
    assert_attr(&host, "#verdict", "hidden", None);
    assert!(!class_is(&host, "#verdict", "pass"));
    assert!(class_is(&host, "#verdict", "fail"));
    assert_eq!(
        last_style(&host, "#verdictArt", "background-image").as_deref(),
        Some("url(assets/tell-fail.jpg)")
    );
    assert_attr(
        &host,
        "#verdictArt",
        "aria-label",
        Some("Wilhelm Tell, der Pfeil steckt in der Mauer neben dem Apfel"),
    );
    let fx = last_html(&host, "#verdictFx").expect("verdict fx");
    assert_eq!(fx.matches("class=\"rn\"").count(), 22);
    assert!(!fx.contains("class=\"cf\""));
    assert!(!fx.contains("class=\"fw\""));
    assert!(
        last_html(&host, "#resultRow")
            .expect("row")
            .contains("Fehler wiederholen (21)")
    );
}

#[test]
fn official_result_with_all_correct_disables_retry() {
    let (_app, host) = run_official_round(simple_dataset(2), true, 2);
    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>100 %</b> der Fragen richtig")
    );
    assert_eq!(last_text(&host, "#verdictPct").as_deref(), Some("100"));
    assert_eq!(
        last_text(&host, "#verdictLabel").as_deref(),
        Some("Bestanden")
    );
    assert_eq!(
        last_text(&host, "#verdictNote").as_deref(),
        Some("2 von 2 Fragen richtig · 60 % nötig")
    );
    assert_eq!(
        last_html(&host, "#resultRow").as_deref(),
        Some(
            "<button class=\"primary big\" id=\"btnResumeResult\" data-action=\"resume\" hidden>Runde fortsetzen</button><button class=\"primary big\" id=\"btnRetry\" data-action=\"retry\" disabled>Fehler wiederholen (0)</button><button class=\"ghost big\" id=\"btnNew\" data-action=\"new\">Neue Runde</button>"
        )
    );
}

#[test]
fn official_count_up_steps_to_the_share_value() {
    let (mut app, mut host) = run_official_round(level_dataset(50, 0, 0), false, 30);
    assert_eq!(last_text(&host, "#verdictPct"), None);
    assert_eq!(
        last_style(&host, "#verdictArt", "background-image").as_deref(),
        Some("url(assets/tell-pass.jpg)")
    );

    let values = drive_count_up(&mut app, &mut host);
    assert_eq!(values.len(), 88);
    assert_eq!(values.first().map(String::as_str), Some("2"));
    assert_eq!(values.last().map(String::as_str), Some("60"));
    let numbers: Vec<u32> = values
        .iter()
        .map(|value| value.parse::<u32>().expect("count-up value"))
        .collect();
    assert!(numbers.windows(2).all(|pair| pair[0] <= pair[1]));

    let mark = host.commands().len();
    let last_token = timeouts(&host, 0)
        .last()
        .map(|(_, token)| *token)
        .expect("count-up timeout");
    app.handle(&mut host, Event::Timeout { token: last_token });
    assert_eq!(host.commands().len(), mark);
}

// ---------------------------------------------------------------------------
// Official picking details and picture questions
// ---------------------------------------------------------------------------

#[test]
fn official_pick_updates_choice_without_revealing_and_last_label_changes() {
    let dataset = simple_dataset(2);
    let order = official_order(&dataset, SEED);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));

    let first = &order[0];
    let first_pick = (first.correct + 1) % 4;
    let final_pick = first.correct;
    app.handle(&mut host, click_i("option", first_pick as i64));
    assert_eq!(
        last_text(&host, "#live"),
        Some(format!(
            "Antwort {} gewaehlt. Die Wahl laesst sich bis zu «Weiter» aendern.",
            letter(first_pick)
        ))
    );
    assert!(class_is(
        &host,
        &format!("#front [data-i=\"{first_pick}\"]"),
        "chosen"
    ));
    assert_eq!(last_text(&host, "#btnNext").as_deref(), Some("Weiter"));
    assert_attr(&host, "#btnQuit", "hidden", Some(""));
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert!(!class_is(&host, "#card", "turnable"));
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("50%"));

    app.handle(&mut host, click_i("option", final_pick as i64));
    assert_eq!(
        last_text(&host, "#live"),
        Some(format!(
            "Antwort {} gewaehlt. Die Wahl laesst sich bis zu «Weiter» aendern.",
            letter(final_pick)
        ))
    );
    assert!(class_is(
        &host,
        &format!("#front [data-i=\"{final_pick}\"]"),
        "chosen"
    ));
    assert!(!class_is(
        &host,
        &format!("#front [data-i=\"{first_pick}\"]"),
        "chosen"
    ));
    assert_attr(
        &host,
        &format!("#front [data-i=\"{first_pick}\"]"),
        "aria-pressed",
        Some("false"),
    );
    assert_attr(
        &host,
        &format!("#front [data-i=\"{final_pick}\"]"),
        "aria-pressed",
        Some("true"),
    );
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));

    let mark_no_reveal = host.commands().len();
    app.handle(&mut host, click("flip"));
    app.handle(&mut host, click("card"));
    assert_eq!(host.commands().len(), mark_no_reveal);
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert!(!class_is(&host, "#card", "turnable"));
    assert_attr(&host, "#flipHint", "hidden", Some(""));

    app.handle(&mut host, click("next"));
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 2 von 2."));
    let second = &order[1];
    let wrong_second = (second.correct + 1) % 4;
    app.handle(&mut host, click_i("option", wrong_second as i64));
    assert_eq!(
        last_text(&host, "#btnNext").as_deref(),
        Some("Resultat anzeigen")
    );
    assert_attr(&host, "#btnQuit", "hidden", Some(""));
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));

    app.handle(&mut host, click("next"));
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
    assert_eq!(
        last_html(&host, "#pctLine").as_deref(),
        Some("<b>50 %</b> der Fragen richtig")
    );
    assert_eq!(last_text(&host, "#verdictPct").as_deref(), Some("50"));
    assert_eq!(
        last_text(&host, "#verdictLabel").as_deref(),
        Some("Nicht bestanden")
    );
}

#[test]
fn official_picture_card_hides_banner_and_never_reveals() {
    let dataset = dataset_from_cards(vec![image_card(1, "1.1", "BUND"), card(2, "1.1", "BUND")]);
    let order = official_order(&dataset, SEED);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click("official"));
    app.handle(&mut host, click("start"));

    for card in &order {
        let front = last_html(&host, "#front").expect("front html");
        assert_eq!(front_card_id(&front), Some(card.id));
        if card.is_image {
            assert!(front.contains("<div class=\"optimg\">"));
            assert!(!front.contains("<div class=\"art\""));
            assert!(!front.contains("banner-001.jpg"));
            assert!(front.contains("disabled><span class=\"k\">a</span><img"));

            let mark = host.commands().len();
            app.handle(&mut host, click_i("option", 0));
            assert_eq!(host.commands().len(), mark);

            let token = host
                .commands()
                .iter()
                .rev()
                .find_map(|command| match command {
                    Command::Preload { token, urls }
                        if urls.first().map(String::as_str)
                            == Some("../src/assets/source/q001_a.png") =>
                    {
                        Some(*token)
                    }
                    _ => None,
                })
                .expect("image preload token");
            app.handle(&mut host, Event::Images { token, ok: true });
        } else {
            assert!(front.contains(
                "<div class=\"art\" style=\"background-image:url(../src/assets/banners/banner-002.jpg)\"></div>"
            ));
            app.handle(&mut host, click_i("option", 0));
        }
        let live = last_text(&host, "#live").expect("live");
        assert!(live.starts_with("Antwort "));
        assert!(live.ends_with("Die Wahl laesst sich bis zu «Weiter» aendern."));
        assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
        assert!(!class_is(&host, "#card", "turnable"));
        assert_attr(&host, "#flipHint", "hidden", Some(""));
        app.handle(&mut host, click("next"));
    }
    assert_eq!(
        last_text(&host, "#resultHeading").as_deref(),
        Some("Resultat")
    );
}

// ---------------------------------------------------------------------------
// Picture-question preload gating
// ---------------------------------------------------------------------------

#[test]
fn image_card_gates_answers_until_preload_succeeds() {
    let dataset = dataset_from_cards(vec![image_card(1, "1.1", "BUND"), card(2, "1.1", "BUND")]);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    let mark = host.commands().len();
    app.handle(&mut host, click("start"));

    let front = last_html(&host, "#front").expect("front html");
    assert!(front.contains("<div class=\"optimg\">"));
    assert!(front.contains(
        "<button class=\"oi\" data-action=\"option\" data-i=\"0\" disabled><span class=\"k\">a</span><img src=\"../src/assets/source/q001_a.png\" alt=\"Bild 1 a\"></button>"
    ));
    assert!(front.contains(
        "<button class=\"oi\" data-action=\"option\" data-i=\"3\" disabled><span class=\"k\">d</span><img src=\"../src/assets/source/q001_d.png\" alt=\"Bild 1 d\"></button>"
    ));
    assert!(front.contains(
        "<div class=\"art\" style=\"background-image:url(../src/assets/banners/banner-001.jpg)\"></div>"
    ));
    assert_eq!(
        last_text(&host, "#imgState").as_deref(),
        Some("Antwortbilder werden geladen …")
    );
    assert_attr(&host, "#imgState", "hidden", None);

    let preloads = preloads_from(&host, mark);
    assert_eq!(preloads.len(), 2);
    let image_token = preloads[0].0;
    assert_eq!(
        preloads[0].1,
        vec![
            "../src/assets/source/q001_a.png".to_string(),
            "../src/assets/source/q001_b.png".to_string(),
            "../src/assets/source/q001_c.png".to_string(),
            "../src/assets/source/q001_d.png".to_string(),
        ]
    );
    let upcoming_token = preloads[1].0;
    assert_eq!(
        preloads[1].1,
        vec!["../src/assets/banners/banner-002.jpg".to_string()]
    );

    let mark_pick = host.commands().len();
    app.handle(&mut host, click_i("option", 1));
    app.handle(&mut host, click_i("option", 3));
    assert_eq!(host.commands().len(), mark_pick);

    app.handle(
        &mut host,
        Event::Images {
            token: upcoming_token,
            ok: true,
        },
    );
    assert_eq!(host.commands().len(), mark_pick);

    let mark_images = host.commands().len();
    app.handle(
        &mut host,
        Event::Images {
            token: image_token,
            ok: true,
        },
    );
    assert_attr(&host, "#imgState", "hidden", Some(""));
    assert_eq!(last_text(&host, "#imgState").as_deref(), Some(""));
    for position in 0..4 {
        let selector = format!("#front [data-i=\"{position}\"]");
        // Success re-enables the options, then the pending pick disables them again.
        assert!(
            host.commands()[mark_images..]
                .iter()
                .any(|command| matches!(
                    command,
                    Command::Attr {
                        selector: target,
                        name,
                        value: None
                    } if *target == selector && name == "disabled"
                ))
        );
        assert_attr(&host, &selector, "disabled", Some(""));
    }
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Leider falsch. Richtige Antwort: Variante a: Bild 1 a")
    );
    let back = last_html(&host, "#back").expect("back html");
    assert!(back.contains("<div class=\"badge bad\">✕ Leider falsch</div>"));
    assert!(back.contains(
        "<span class=\"kk\">a</span><img src=\"../src/assets/source/q001_a.png\" alt=\"Bild 1 a\">"
    ));
    assert!(back.contains(
        "<div class=\"ans wrong\"><span class=\"kk2\">d</span><img src=\"../src/assets/source/q001_d.png\" alt=\"Bild 1 d\"></div>"
    ));
    assert!(class_is(&host, "#front [data-i=\"0\"]", "right"));
    assert!(class_is(&host, "#front [data-i=\"3\"]", "wrong"));
    assert!(class_is(&host, "#card", "turnable"));
    assert_eq!(last_style(&host, "#bar", "width").as_deref(), Some("50%"));
    assert_eq!(
        last_style(&host, "#back", "display").as_deref(),
        Some("block")
    );
}

#[test]
fn image_preload_failure_offers_retry_and_resets_pending_pick() {
    let dataset = dataset_from_cards(vec![image_card(1, "1.1", "BUND"), card(2, "1.1", "BUND")]);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    let mark = host.commands().len();
    app.handle(&mut host, click("start"));
    let old_token = preloads_from(&host, mark)[0].0;

    let mark_pick = host.commands().len();
    app.handle(&mut host, click_i("option", 2));
    assert_eq!(host.commands().len(), mark_pick);

    let mark_fail = host.commands().len();
    app.handle(
        &mut host,
        Event::Images {
            token: old_token,
            ok: false,
        },
    );
    assert_eq!(
        last_html(&host, "#imgState").as_deref(),
        Some(
            "Die Antwortbilder konnten nicht geladen werden.<button type=\"button\" class=\"ghost small\" data-action=\"retry-images\">Erneut versuchen</button>"
        )
    );
    assert_attr(&host, "#imgState", "hidden", None);
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 1 von 2."));
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert!(!host.commands()[mark_fail..].iter().any(|command| matches!(
        command,
        Command::Attr {
            selector,
            name,
            value: None
        } if selector.starts_with("#front [data-i") && name == "disabled"
    )));

    let mark_retry = host.commands().len();
    app.handle(&mut host, click("retry-images"));
    assert_eq!(
        last_text(&host, "#imgState").as_deref(),
        Some("Antwortbilder werden geladen …")
    );
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    let new_preloads = preloads_from(&host, mark_retry);
    assert_eq!(new_preloads.len(), 2);
    let new_token = new_preloads[0].0;
    assert_ne!(new_token, old_token);

    let mark_stale = host.commands().len();
    app.handle(
        &mut host,
        Event::Images {
            token: old_token,
            ok: true,
        },
    );
    assert_eq!(host.commands().len(), mark_stale);

    app.handle(
        &mut host,
        Event::Images {
            token: new_token,
            ok: true,
        },
    );
    assert_eq!(last_text(&host, "#live").as_deref(), Some("Frage 1 von 2."));
    assert_eq!(last_html(&host, "#back").as_deref(), Some(""));
    assert_attr(&host, "#imgState", "hidden", Some(""));
    for position in 0..4 {
        assert_attr(
            &host,
            &format!("#front [data-i=\"{position}\"]"),
            "disabled",
            None,
        );
    }

    app.handle(&mut host, click_i("option", 0));
    assert_eq!(
        last_text(&host, "#live").as_deref(),
        Some("Richtig! Richtige Antwort: Variante a: Bild 1 a")
    );
    let back = last_html(&host, "#back").expect("back html");
    assert!(back.contains("<div class=\"badge ok\">✓ Richtig</div>"));
    assert!(class_is(&host, "#front [data-i=\"0\"]", "right"));
}

#[test]
fn image_alt_fallback_escaping_and_missing_optional_markup() {
    let mut dataset = dataset_from_cards(vec![image_card(1, "1.1", "BUND")]);
    dataset.banners.map.clear();
    dataset.explain.card_map.clear();
    dataset.img_desc.map.insert(
        1,
        [
            "Bild \"a\" <x> & y".to_string(),
            String::new(),
            "c".to_string(),
            "d".to_string(),
        ],
    );
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click("start"));

    let front = last_html(&host, "#front").expect("front html");
    assert!(!front.contains("<div class=\"art\""));
    assert!(front.contains("alt=\"Bild &quot;a&quot; &lt;x&gt; &amp; y\""));
    assert!(front.contains("alt=\"Antwortvariante b\""));
    assert!(front.contains("alt=\"c\""));
    assert!(front.contains("alt=\"d\""));

    let preloads = preloads_from(&host, 0);
    let image_token = preloads
        .iter()
        .rev()
        .find(|(_, urls)| {
            urls.first().map(String::as_str) == Some("../src/assets/source/q001_a.png")
        })
        .map(|(token, _)| *token)
        .expect("image preload");
    app.handle(
        &mut host,
        Event::Images {
            token: image_token,
            ok: true,
        },
    );
    app.handle(&mut host, click_i("option", 0));
    let back = last_html(&host, "#back").expect("back html");
    assert!(back.contains(
        "<span class=\"kk\">a</span><img src=\"../src/assets/source/q001_a.png\" alt=\"Bild &quot;a&quot; &lt;x&gt; &amp; y\">"
    ));
    assert!(!back.contains("Hintergrund"));
    assert!(!back.contains("<div class=\"art\""));

    let mut dataset = dataset_from_cards(vec![image_card(1, "1.1", "BUND")]);
    dataset.img_desc.map.clear();
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click("start"));
    let front = last_html(&host, "#front").expect("front html");
    for (position, expected) in [
        (0, "Antwortvariante a"),
        (1, "Antwortvariante b"),
        (2, "Antwortvariante c"),
        (3, "Antwortvariante d"),
    ] {
        assert!(front.contains(&format!(
            "data-i=\"{position}\" disabled><span class=\"k\">{}</span><img src=\"../src/assets/source/q001_{}.png\" alt=\"{expected}\"></button>",
            letter(position),
            letter(position)
        )));
    }
}

#[test]
fn render_card_preloads_upcoming_banners_and_image_assets() {
    let dataset = dataset_from_cards(vec![
        card(1, "1.1", "BUND"),
        image_card(2, "1.1", "BUND"),
        card(3, "1.1", "BUND"),
    ]);
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    let mark = host.commands().len();
    app.handle(&mut host, click("start"));

    let preloads = preloads_from(&host, mark);
    assert_eq!(preloads.len(), 1);
    assert_eq!(
        preloads[0].1,
        vec![
            "../src/assets/banners/banner-002.jpg".to_string(),
            "../src/assets/source/q002_a.png".to_string(),
            "../src/assets/source/q002_b.png".to_string(),
            "../src/assets/source/q002_c.png".to_string(),
            "../src/assets/source/q002_d.png".to_string(),
        ]
    );

    app.handle(&mut host, click_i("option", 0));
    let mark_next = host.commands().len();
    app.handle(&mut host, click("next"));
    let front = last_html(&host, "#front").expect("front html");
    assert!(front.contains("<img src=\"../src/assets/source/q002_a.png\" alt=\"Bild 2 a\">"));
    let preloads = preloads_from(&host, mark_next);
    assert_eq!(preloads.len(), 2);
    assert_eq!(
        preloads[0].1,
        vec![
            "../src/assets/source/q002_a.png".to_string(),
            "../src/assets/source/q002_b.png".to_string(),
            "../src/assets/source/q002_c.png".to_string(),
            "../src/assets/source/q002_d.png".to_string(),
        ]
    );
    assert_eq!(
        preloads[1].1,
        vec!["../src/assets/banners/banner-003.jpg".to_string()]
    );
}

#[test]
fn missing_banner_and_explain_omit_their_markup() {
    let mut dataset = simple_dataset(1);
    dataset.banners.map.clear();
    dataset.explain.card_map.clear();
    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    let mark = host.commands().len();
    app.handle(&mut host, click("start"));
    let front = last_html(&host, "#front").expect("front html");
    assert!(!front.contains("<div class=\"art\""));
    assert!(preloads_from(&host, mark).is_empty());

    app.handle(&mut host, click_i("option", 0));
    let back = last_html(&host, "#back").expect("back html");
    assert!(back.contains("<div class=\"badge ok\">✓ Richtig</div>"));
    assert!(!back.contains("Hintergrund"));
    assert!(!back.contains("<div class=\"art\""));
}

// ---------------------------------------------------------------------------
// HTML escaping
// ---------------------------------------------------------------------------

#[test]
fn front_back_and_stats_escape_user_visible_data() {
    let mut special = card(7, "1.1<&>", "B&\"UND");
    special.question = "Wer's <b>\"frei\" & gleich>?".to_string();
    special.options = [
        "a & b".to_string(),
        "<c>".to_string(),
        "\"d\"".to_string(),
        "e".to_string(),
    ];
    special.correct = 0;
    let mut dataset = dataset_from_cards(vec![special]);
    dataset.explain.texts[0] = "<script>alert('x') & \"y\"</script>".to_string();

    let mut host = RecordingHost::with_seed(SEED);
    let mut app = boot_app(dataset, &mut host, true);
    app.handle(&mut host, click("start"));

    let front = last_html(&host, "#front").expect("front html");
    assert!(front.contains("<div class=\"num\">07<span class=\"tot\">/1</span></div>"));
    assert!(front.contains(
        "<div class=\"tag\">1.1&lt;&amp;&gt;<span class=\"lv\">B&amp;&quot;UND</span></div>"
    ));
    assert!(
        front.contains(
            "<div class=\"qtext\">Wer's &lt;b&gt;&quot;frei&quot; &amp; gleich&gt;?</div>"
        )
    );
    assert!(front.contains("<span>a &amp; b</span>"));
    assert!(front.contains("<span>&lt;c&gt;</span>"));
    assert!(front.contains("<span>&quot;d&quot;</span>"));
    assert!(!front.contains("<b>\"frei\""));

    app.handle(&mut host, click_i("option", 0));
    let back = last_html(&host, "#back").expect("back html");
    assert!(back.contains(
        "<span class=\"exl\">Hintergrund</span>&lt;script&gt;alert('x') &amp; &quot;y&quot;&lt;/script&gt;"
    ));
    assert!(!back.contains("<script>"));

    app.handle(&mut host, click("quit"));
    let stats = last_html(&host, "#stats").expect("stats");
    assert!(stats.contains(
        "<tr><td>1.1&lt;&amp;&gt; B&amp;&quot;UND</td><td>1</td><td class=\"zero\">0</td></tr>"
    ));
}
