use std::collections::BTreeMap;

use gkt_core::data::Dataset;
use gkt_core::json::{self, Value};

use crate::app as cards_app;
use crate::app::{App, InitError, PageState};
use crate::event::{Event, EventError};
use crate::host::{Command, NodeKey, NodeKind, RecordingHost};
use crate::markup;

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
const FIXTURE_JSON: &str = include_str!("../tests/fixtures/markup.json");

fn real_dataset() -> Dataset {
    Dataset::from_sources(&DATA_FILES, EXPLAIN_JS, BANNERS_JS, IMG_DESC_JS)
        .expect("repository data must parse")
}

fn fixture() -> Value {
    json::parse(FIXTURE_JSON).expect("markup fixture must parse")
}

fn small_deck() -> Vec<&'static str> {
    vec![
        "1.1|BUND|Frage & Antwort?|a|b|c|d|2",
        "2.2|KANTON|Welche Karte?|||||1|img",
    ]
}

fn payload(deck: &[&str], search: &str, section: &str, level: &str, backs: bool) -> String {
    let root = Value::Object(vec![
        (
            "deck".to_string(),
            Value::Array(
                deck.iter()
                    .map(|row| Value::String((*row).to_string()))
                    .collect(),
            ),
        ),
        (
            "explain".to_string(),
            Value::Array(vec![Value::String("Text".to_string())]),
        ),
        (
            "explainCard".to_string(),
            Value::Object(vec![("1".to_string(), Value::Number(0.0))]),
        ),
        ("explainSkip".to_string(), Value::Array(Vec::new())),
        ("banners".to_string(), Value::Object(Vec::new())),
        ("imgDesc".to_string(), Value::Object(Vec::new())),
        ("bodyVariant".to_string(), Value::String("58".to_string())),
        ("search".to_string(), Value::String(search.to_string())),
        (
            "filterSection".to_string(),
            Value::String(section.to_string()),
        ),
        ("filterLevel".to_string(), Value::String(level.to_string())),
        ("backs".to_string(), Value::Bool(backs)),
    ]);
    json::to_string(&root)
}

fn small_app() -> App {
    let deck = small_deck();
    App::from_json(&payload(&deck, "", "all", "all", true)).expect("small init")
}

fn real_app(section: &str, level: &str, backs: bool, search: &str) -> App {
    App::new(
        real_dataset(),
        PageState {
            body_variant: Some("58".to_string()),
            search: search.to_string(),
            section: section.to_string(),
            level: level.to_string(),
            backs,
        },
    )
}

fn last_render(host: &RecordingHost) -> &[Command] {
    let start = host
        .commands()
        .iter()
        .rposition(|command| matches!(command, Command::SheetClear))
        .expect("a render");
    &host.commands()[start..]
}

fn appended(commands: &[Command]) -> Vec<(NodeKind, u32)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::SheetAppend { kind, id } => Some((*kind, *id)),
            _ => None,
        })
        .collect()
}

fn numbers(commands: &[Command]) -> Vec<(NodeKind, u32, u32, u32)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Number {
                kind,
                id,
                number,
                total,
            } => Some((*kind, *id, *number, *total)),
            _ => None,
        })
        .collect()
}

fn text_of<'a>(commands: &'a [Command], selector: &str) -> Option<&'a str> {
    commands.iter().rev().find_map(|command| match command {
        Command::Text {
            selector: name,
            text,
        } if name == selector => Some(text.as_str()),
        _ => None,
    })
}

fn fits_for(commands: &[Command], kind: NodeKind, id: u32) -> Vec<(usize, String)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::SetFit {
                kind: k,
                id: i,
                face,
                value,
            } if *k == kind && *i == id => Some((*face, value.clone())),
            _ => None,
        })
        .collect()
}

fn attr_for(commands: &[Command], kind: NodeKind, id: u32, name: &str) -> Option<Option<String>> {
    let mut found = None;
    for command in commands {
        if let Command::CardAttr {
            kind: k,
            id: i,
            name: n,
            value,
        } = command
        {
            if *k == kind && *i == id && n == name {
                found = Some(value.clone());
            }
        }
    }
    found
}

#[test]
fn escaping_and_padding_match_the_original_javascript() {
    let root = fixture();
    for (input, expected) in root
        .get("esc")
        .and_then(Value::as_object)
        .expect("esc fixture")
    {
        assert_eq!(
            markup::escape(input),
            expected.as_str().expect("escaped string"),
            "escape({input:?})"
        );
    }
    for (input, expected) in root
        .get("pad")
        .and_then(Value::as_object)
        .expect("pad fixture")
    {
        let number: u32 = input.parse().expect("pad number");
        assert_eq!(
            markup::pad(number),
            expected.as_str().expect("padded string"),
            "pad({number})"
        );
    }
}

#[test]
fn markup_matches_the_original_javascript_for_every_captured_direction() {
    let root = fixture();
    let dataset = real_dataset();
    let total = dataset.deck.len() as u32;
    let variants = root
        .get("variants")
        .and_then(Value::as_object)
        .expect("variant fixtures");
    assert_eq!(variants.len(), 11);
    for (variant, entry) in variants {
        assert_eq!(
            markup::rules(variant),
            entry.get("rules").and_then(Value::as_str).expect("rules"),
            "instruction card of direction {variant}"
        );
        assert_eq!(
            markup::rules_back(variant, total),
            entry
                .get("rulesBack")
                .and_then(Value::as_str)
                .expect("rules back"),
            "instruction back of direction {variant}"
        );
        let fronts = entry
            .get("fronts")
            .and_then(Value::as_object)
            .expect("fronts");
        let backs = entry
            .get("backs")
            .and_then(Value::as_object)
            .expect("backs");
        for (key, expected) in fronts {
            let id: u32 = key.parse().expect("card id");
            let index = (id - 1) as usize;
            let card = &dataset.deck[index];
            assert_eq!(card.id, id);
            assert_eq!(
                markup::front(card, index, id, total, variant, &dataset),
                expected.as_str().expect("front markup"),
                "front of card {id} in direction {variant}"
            );
            assert_eq!(
                markup::back(card, index, id, total, variant, &dataset),
                backs
                    .iter()
                    .find(|(back_key, _)| back_key == key)
                    .and_then(|(_, value)| value.as_str())
                    .expect("back markup"),
                "back of card {id} in direction {variant}"
            );
        }
    }
}

#[test]
fn every_design_direction_maps_to_its_graphic_set() {
    let expected = BTreeMap::from([
        ("51", "linolschnitt"),
        ("52", "aquarell"),
        ("53", "risographie"),
        ("54", "papierschnitt"),
        ("55", "bauhaus"),
        ("56", "kupferstich"),
        ("57", "scherenschnitt"),
        ("58", "mosaik"),
        ("0", "band"),
        ("1", "band"),
        ("15", "band"),
        ("", "band"),
    ]);
    for (variant, set) in expected {
        assert_eq!(markup::art_set_name(variant), set, "direction {variant}");
    }
}

#[test]
fn the_instruction_back_carries_the_band_only_for_direction_58() {
    let with_band = markup::rules_back("58", 350);
    let without_band = markup::rules_back("0", 350);
    assert!(
        with_band.contains(
            "<div class=\"art\" style=\"background-image:url(assets/explore/mosaik/explore-mosaik-querschnitt.jpg)\"></div>"
        )
    );
    assert!(!without_band.contains("<div class=\"art\""));
    assert!(without_band.starts_with("<div class=\"card back rules\">"));
    assert!(with_band.ends_with("· 350 Fragen</div></div></div></div>"));
    assert!(markup::rules_back("58", 2).contains("· 2 Fragen"));
}

#[test]
fn a_small_dataset_parses_rows_and_builds_all_nodes_once() {
    let mut app = small_app();
    assert_eq!(app.variant(), "58");
    assert_eq!(app.limit(), None);
    let mut host = RecordingHost::new();
    app.start(&mut host);
    let commands = host.commands();

    let options: Vec<&str> = commands
        .iter()
        .filter_map(|command| match command {
            Command::Option { value } => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(options, ["1.1", "2.2"]);

    let nodes: Vec<(NodeKind, u32, &str)> = commands
        .iter()
        .filter_map(|command| match command {
            Command::Node { kind, id, html } => Some((*kind, *id, html.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        nodes
            .iter()
            .map(|(kind, id, _)| (*kind, *id))
            .collect::<Vec<_>>(),
        [
            (NodeKind::Rules, 0),
            (NodeKind::RulesBack, 0),
            (NodeKind::Front, 1),
            (NodeKind::Back, 1),
            (NodeKind::Front, 2),
            (NodeKind::Back, 2),
        ]
    );

    let front1 = nodes[2].2;
    assert!(front1.contains(">Frage &amp; Antwort?</div>"));
    assert!(front1.contains("<div class=\"tag\">1.1<span class=\"lv\">BUND</span></div>"));
    assert!(front1.contains("url(assets/explore/mosaik/explore-mosaik-demokratie.jpg);"));
    let back1 = nodes[3].2;
    assert!(back1.contains("<span class=\"kk\">c</span>"));
    assert!(back1.contains("<div class=\"ex\"><span class=\"exl\">Hintergrund</span>Text</div>"));
    let front2 = nodes[4].2;
    assert!(front2.contains("<div class=\"optimg\">"));
    assert_eq!(front2.matches("<div class=\"oi\">").count(), 4);
    assert!(front2.contains("url(assets/explore/mosaik/explore-mosaik-sozialstaat.jpg);"));
    let back2 = nodes[5].2;
    assert!(back2.contains("<img class=\"ansimg\" src=\"\" alt=\"\">"));
    assert!(nodes[1].2.contains("· 2 Fragen</div>"));

    let rendered = last_render(&host);
    assert_eq!(
        appended(rendered),
        [
            (NodeKind::Rules, 0),
            (NodeKind::Front, 1),
            (NodeKind::Front, 2),
            (NodeKind::Back, 1),
            (NodeKind::Back, 2),
            (NodeKind::RulesBack, 0),
        ]
    );
    assert_eq!(
        numbers(rendered),
        [
            (NodeKind::Front, 1, 1, 2),
            (NodeKind::Back, 1, 1, 2),
            (NodeKind::Front, 2, 2, 2),
            (NodeKind::Back, 2, 2, 2),
        ]
    );
    assert_eq!(
        text_of(rendered, "#count"),
        Some("2 Fragenkarten + 1 Anleitungskarte")
    );
    assert_eq!(text_of(rendered, "#totalCards"), Some("2"));
}

#[test]
fn query_direction_and_limit_follow_the_javascript_rules() {
    let deck = small_deck();
    let app = App::from_json(&payload(&deck, "?v=0&n=1", "all", "all", true)).expect("init");
    assert_eq!(app.variant(), "");
    assert_eq!(app.limit(), Some(1));

    let mut app = app;
    let mut host = RecordingHost::new();
    app.start(&mut host);
    assert_eq!(
        host.commands()[0],
        Command::Attr {
            selector: "body".to_string(),
            name: "data-v".to_string(),
            value: None,
        }
    );
    let rendered = last_render(&host);
    assert_eq!(
        appended(rendered),
        [
            (NodeKind::Rules, 0),
            (NodeKind::Front, 1),
            (NodeKind::Back, 1),
            (NodeKind::RulesBack, 0),
        ]
    );
    assert_eq!(
        text_of(rendered, "#count"),
        Some("1 Fragenkarten + 1 Anleitungskarte")
    );
    assert_eq!(
        numbers(rendered),
        [(NodeKind::Front, 1, 1, 1), (NodeKind::Back, 1, 1, 1),]
    );

    let another = App::from_json(&payload(&deck, "?v=15", "all", "all", true)).expect("init");
    assert_eq!(another.variant(), "15");
    assert_eq!(another.limit(), None);
    let mut another = another;
    let mut host = RecordingHost::new();
    another.start(&mut host);
    assert_eq!(
        host.commands()[0],
        Command::Attr {
            selector: "body".to_string(),
            name: "data-v".to_string(),
            value: Some("15".to_string()),
        }
    );

    let plain = App::from_json(&payload(&deck, "", "all", "all", true)).expect("init");
    assert_eq!(plain.variant(), "58");
    let mut plain = plain;
    let mut host = RecordingHost::new();
    plain.start(&mut host);
    assert!(!matches!(host.commands()[0], Command::Attr { .. }));
}

#[test]
fn malformed_init_documents_are_rejected() {
    assert!(matches!(
        App::from_json("not json"),
        Err(InitError::Json(_))
    ));
    assert_eq!(App::from_json("[]").unwrap_err(), InitError::NotObject);
    let deck = small_deck();
    let mut root = json::parse(&payload(&deck, "", "all", "all", true)).expect("payload");
    if let Value::Object(entries) = &mut root {
        entries.retain(|(key, _)| key != "deck");
    }
    assert!(matches!(
        App::from_json(&json::to_string(&root)),
        Err(InitError::Data(_))
    ));
    let mut root = json::parse(&payload(&deck, "", "all", "all", true)).expect("payload");
    if let Value::Object(entries) = &mut root {
        for (key, value) in entries {
            if key == "backs" {
                *value = Value::String("yes".to_string());
            }
        }
    }
    assert_eq!(
        App::from_json(&json::to_string(&root)).unwrap_err(),
        InitError::InvalidField("backs")
    );
}

#[test]
fn filters_limit_sheet_order_and_numbering_match_the_original_page() {
    let mut app = real_app("1.2", "all", true, "");
    let mut host = RecordingHost::new();
    app.start(&mut host);
    let rendered = last_render(&host);
    let sheet = appended(rendered);
    assert_eq!(sheet.len(), 36);
    assert_eq!(sheet[0], (NodeKind::Rules, 0));
    assert_eq!(sheet[1], (NodeKind::Front, 100));
    assert_eq!(sheet[17], (NodeKind::Front, 116));
    assert_eq!(sheet[18], (NodeKind::Back, 100));
    assert_eq!(sheet[34], (NodeKind::Back, 116));
    assert_eq!(sheet[35], (NodeKind::RulesBack, 0));
    let numbered = numbers(rendered);
    assert_eq!(numbered.len(), 34);
    assert_eq!(numbered[0], (NodeKind::Front, 100, 1, 17));
    assert_eq!(numbered[1], (NodeKind::Back, 100, 1, 17));
    assert_eq!(numbered[32], (NodeKind::Front, 116, 17, 17));
    assert_eq!(numbered[33], (NodeKind::Back, 116, 17, 17));
    assert_eq!(
        text_of(rendered, "#count"),
        Some("17 Fragenkarten + 1 Anleitungskarte")
    );
    assert_eq!(text_of(rendered, "#totalCards"), Some("350"));

    app.handle(
        &mut host,
        Event::Change {
            section: "1.2".to_string(),
            level: "BUND".to_string(),
            backs: true,
        },
    );
    let rendered = last_render(&host);
    assert_eq!(
        appended(rendered),
        [(NodeKind::Rules, 0), (NodeKind::RulesBack, 0)]
    );
    assert_eq!(
        text_of(rendered, "#count"),
        Some("0 Fragenkarten + 1 Anleitungskarte")
    );

    app.handle(
        &mut host,
        Event::Change {
            section: "all".to_string(),
            level: "BUND".to_string(),
            backs: true,
        },
    );
    let rendered = last_render(&host);
    assert_eq!(appended(rendered).len(), 550);
    assert_eq!(
        text_of(rendered, "#count"),
        Some("274 Fragenkarten + 1 Anleitungskarte")
    );

    app.handle(
        &mut host,
        Event::Change {
            section: "all".to_string(),
            level: "all".to_string(),
            backs: false,
        },
    );
    let rendered = last_render(&host);
    let sheet = appended(rendered);
    assert_eq!(sheet.len(), 351);
    assert_eq!(sheet[0], (NodeKind::Rules, 0));
    assert_eq!(sheet[1], (NodeKind::Front, 1));
    assert_eq!(sheet[350], (NodeKind::Front, 350));
    assert!(
        sheet
            .iter()
            .all(|(kind, _)| *kind == NodeKind::Rules || *kind == NodeKind::Front)
    );
    assert!(
        numbers(rendered)
            .iter()
            .all(|(kind, _, _, _)| *kind == NodeKind::Front)
    );
    assert_eq!(
        text_of(rendered, "#count"),
        Some("350 Fragenkarten + 1 Anleitungskarte")
    );

    let mut limited = real_app("all", "all", true, "?n=5");
    let mut host = RecordingHost::new();
    limited.start(&mut host);
    let rendered = last_render(&host);
    assert_eq!(appended(rendered).len(), 12);
    assert_eq!(numbers(rendered).len(), 10);
    assert_eq!(numbers(rendered)[0], (NodeKind::Front, 1, 1, 5));
    assert_eq!(numbers(rendered)[9], (NodeKind::Back, 5, 5, 5));
    assert_eq!(
        text_of(rendered, "#count"),
        Some("5 Fragenkarten + 1 Anleitungskarte")
    );
}

#[test]
fn bleed_and_marks_toggle_body_classes() {
    let mut app = small_app();
    let mut host = RecordingHost::new();
    app.start(&mut host);
    assert!(host.commands().contains(&Command::Class {
        selector: "body".to_string(),
        name: "crop".to_string(),
        on: true,
    }));
    assert!(host.commands().contains(&Command::PrintState {
        text: cards_app::INITIAL_PRINT_TEXT.to_string(),
        ready: false,
    }));
    app.handle(&mut host, Event::Bleed { checked: false });
    assert_eq!(
        host.commands().last(),
        Some(&Command::Class {
            selector: "body".to_string(),
            name: "no-bleed".to_string(),
            on: true,
        })
    );
    app.handle(&mut host, Event::Bleed { checked: true });
    assert_eq!(
        host.commands().last(),
        Some(&Command::Class {
            selector: "body".to_string(),
            name: "no-bleed".to_string(),
            on: false,
        })
    );
    app.handle(&mut host, Event::Marks { checked: false });
    assert_eq!(
        host.commands().last(),
        Some(&Command::Class {
            selector: "body".to_string(),
            name: "crop".to_string(),
            on: false,
        })
    );
    app.handle(&mut host, Event::Marks { checked: true });
    assert_eq!(
        host.commands().last(),
        Some(&Command::Class {
            selector: "body".to_string(),
            name: "crop".to_string(),
            on: true,
        })
    );
}

#[test]
fn a_single_overflowing_face_steps_down_to_the_factor_the_javascript_uses() {
    let mut app = small_app();
    let mut host = RecordingHost::new();
    host.script_overflow(NodeKey::new(NodeKind::Front, 1), 0, &[true, false]);
    app.start(&mut host);
    let commands = host.commands();
    assert_eq!(
        fits_for(commands, NodeKind::Front, 1),
        [
            (0, "1".to_string()),
            (0, "0.98".to_string()),
            (0, "0.98".to_string()),
        ]
    );
    assert_eq!(
        attr_for(commands, NodeKind::Front, 1, "data-fit"),
        Some(Some("0.98".to_string()))
    );
    assert_eq!(
        attr_for(commands, NodeKind::Front, 1, "data-unfit"),
        Some(None)
    );
}

#[test]
fn the_autofit_stops_at_the_minimum_marks_unfit_and_keeps_the_javascript_step_sequence() {
    let mut app = small_app();
    let mut host = RecordingHost::new();
    let key = NodeKey::new(NodeKind::Front, 1);
    host.script_overflow(key, 0, &[true; 64]);
    app.start(&mut host);
    let commands = host.commands();
    let fits = fits_for(commands, NodeKind::Front, 1);
    let values: Vec<&str> = fits.iter().map(|(_, value)| value.as_str()).collect();
    let expected_steps = [
        "0.98", "0.96", "0.94", "0.91", "0.89", "0.87", "0.85", "0.83", "0.81", "0.79", "0.77",
        "0.75", "0.73", "0.71", "0.69", "0.66", "0.64", "0.62", "0.6", "0.57",
    ];
    let mut expected = vec!["1"];
    expected.extend(expected_steps);
    expected.push("0.57");
    assert_eq!(values, expected);
    assert!(
        fits.iter()
            .all(|(_, value)| value.parse::<f64>().unwrap() >= cards_app::MIN_FIT)
    );
    assert!(fits.len() <= cards_app::MAX_STEPS as usize + 2);
    assert_eq!(
        attr_for(commands, NodeKind::Front, 1, "data-fit"),
        Some(Some("0.57".to_string()))
    );
    assert_eq!(
        attr_for(commands, NodeKind::Front, 1, "data-unfit"),
        Some(Some("1".to_string()))
    );
    let measured = host
        .measurements()
        .iter()
        .filter(|(measured_key, face)| *measured_key == key && *face == 0)
        .count();
    assert_eq!(measured, 22);
}

#[test]
fn several_faces_of_one_card_share_the_factor() {
    let mut app = small_app();
    let mut host = RecordingHost::new();
    let rules = NodeKey::new(NodeKind::Rules, 0);
    host.set_faces(rules, 2);
    host.script_overflow(rules, 0, &[true, false]);
    host.script_overflow(rules, 1, &[true, true, false]);
    app.start(&mut host);
    let commands = host.commands();
    assert_eq!(
        fits_for(commands, NodeKind::Rules, 0),
        [
            (0, "1".to_string()),
            (0, "0.98".to_string()),
            (1, "1".to_string()),
            (1, "0.96".to_string()),
            (1, "0.94".to_string()),
            (0, "0.94".to_string()),
            (1, "0.94".to_string()),
        ]
    );
    assert_eq!(
        attr_for(commands, NodeKind::Rules, 0, "data-fit"),
        Some(Some("0.94".to_string()))
    );
    assert_eq!(
        attr_for(commands, NodeKind::Rules, 0, "data-unfit"),
        Some(None)
    );
}

#[test]
fn a_filter_change_skips_fitted_cards_and_settle_measures_them_again() {
    let mut app = small_app();
    let mut host = RecordingHost::new();
    app.start(&mut host);
    let measurements_after_start = host.measurements().len();
    assert_eq!(measurements_after_start, 12);

    let before = host.commands().len();
    app.handle(
        &mut host,
        Event::Change {
            section: "all".to_string(),
            level: "all".to_string(),
            backs: true,
        },
    );
    assert_eq!(host.measurements().len(), measurements_after_start);
    let rerender = &host.commands()[before..];
    assert!(
        rerender
            .iter()
            .any(|command| matches!(command, Command::SheetClear))
    );
    assert!(rerender.iter().all(|command| !matches!(
        command,
        Command::SetFit { .. } | Command::CardAttr { .. } | Command::Node { .. }
    )));

    let before = host.commands().len();
    app.handle(&mut host, Event::Settle { failed: 0 });
    assert_eq!(host.measurements().len(), measurements_after_start * 2);
    let settle = &host.commands()[before..];
    assert_eq!(settle[0], Command::InkReset);
    let removed: Vec<(NodeKind, u32)> = settle
        .iter()
        .filter_map(|command| match command {
            Command::CardAttr {
                kind,
                id,
                name,
                value: None,
            } if name == "data-fit" => Some((*kind, *id)),
            _ => None,
        })
        .collect();
    assert_eq!(
        removed,
        [
            (NodeKind::Rules, 0),
            (NodeKind::Front, 1),
            (NodeKind::Front, 2),
            (NodeKind::Back, 1),
            (NodeKind::Back, 2),
            (NodeKind::RulesBack, 0),
        ]
    );
    assert!(settle.contains(&Command::PrintState {
        text: String::new(),
        ready: true,
    }));
    assert!(settle.contains(&Command::Attr {
        selector: "body".to_string(),
        name: "data-fitted".to_string(),
        value: Some("1".to_string()),
    }));
}

#[test]
fn settle_with_failed_images_keeps_the_print_button_disabled() {
    let mut app = small_app();
    let mut host = RecordingHost::new();
    app.start(&mut host);
    app.handle(&mut host, Event::Settle { failed: 2 });
    let commands = host.commands();
    assert!(commands.contains(&Command::PrintState {
        text: "2 Bild(er) konnten nicht geladen werden. Bitte die Seite neu laden.".to_string(),
        ready: false,
    }));
    assert!(commands.contains(&Command::Attr {
        selector: "body".to_string(),
        name: "data-fitted".to_string(),
        value: Some("error".to_string()),
    }));
}

#[test]
fn events_parse_from_json_and_reject_invalid_input() {
    assert_eq!(
        Event::from_json(r#"{"type":"change","section":"1.2","level":"all","backs":true}"#)
            .expect("change"),
        Event::Change {
            section: "1.2".to_string(),
            level: "all".to_string(),
            backs: true,
        }
    );
    assert_eq!(
        Event::from_json(r#"{"type":"bleed","checked":false}"#).expect("bleed"),
        Event::Bleed { checked: false }
    );
    assert_eq!(
        Event::from_json(r#"{"type":"marks","checked":true}"#).expect("marks"),
        Event::Marks { checked: true }
    );
    assert_eq!(
        Event::from_json(r#"{"type":"settle","failed":3}"#).expect("settle"),
        Event::Settle { failed: 3 }
    );
    assert_eq!(
        Event::from_json(r#"{"type":"settle"}"#).expect("settle default"),
        Event::Settle { failed: 0 }
    );
    assert!(Event::from_json("not json").is_err());
    assert!(matches!(
        Event::from_json(r#"{"type":"bleed","checked":"yes"}"#),
        Err(EventError::InvalidField("checked"))
    ));
    assert!(matches!(
        Event::from_json(r#"{"type":"change","section":"all","level":"all"}"#),
        Err(EventError::MissingField("backs"))
    ));
    assert!(matches!(
        Event::from_json(r#"{"type":"unknown"}"#),
        Err(EventError::UnknownType(_))
    ));
}
