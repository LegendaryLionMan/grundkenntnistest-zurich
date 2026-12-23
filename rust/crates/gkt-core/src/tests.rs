use std::collections::{BTreeMap, BTreeSet};

use crate::data::{Banners, DataError, Dataset, Explain, ImgDesc, parse_data_file, parse_row};
use crate::host::{Command, Host, RecordingHost};
use crate::json::{self, JsonError, MAX_DEPTH, Value};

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

fn real_rows() -> Vec<String> {
    DATA_FILES
        .iter()
        .flat_map(|(_, text)| parse_data_file(text))
        .collect()
}

fn real_dataset() -> Dataset {
    Dataset::from_sources(&DATA_FILES, EXPLAIN_JS, BANNERS_JS, IMG_DESC_JS)
        .expect("repository data must parse")
}

fn dataset_from_rows(rows: &[String]) -> Result<Dataset, DataError> {
    let source = rows
        .iter()
        .map(|row| format!("\"{row}\""))
        .collect::<Vec<_>>()
        .join(",\n");
    let files = [("rows.js", source.as_str())];
    Dataset::from_sources(&files, EXPLAIN_JS, BANNERS_JS, IMG_DESC_JS)
}

fn wire_json(dataset: &Dataset, rows: &[String]) -> String {
    let deck = Value::Array(rows.iter().cloned().map(Value::String).collect());
    let explain = Value::Array(
        dataset
            .explain
            .texts
            .iter()
            .cloned()
            .map(Value::String)
            .collect(),
    );
    let explain_card = Value::Object(
        dataset
            .explain
            .card_map
            .iter()
            .map(|(card, index)| (card.to_string(), Value::Number(*index as f64)))
            .collect(),
    );
    let explain_skip = Value::Array(
        dataset
            .explain
            .skip
            .iter()
            .map(|card| Value::Number(f64::from(*card)))
            .collect(),
    );
    let banners = Value::Object(
        dataset
            .banners
            .map
            .iter()
            .map(|(card, path)| (card.to_string(), Value::String(path.clone())))
            .collect(),
    );
    let img_desc = Value::Object(
        dataset
            .img_desc
            .map
            .iter()
            .map(|(card, options)| {
                let fields = ["a", "b", "c", "d"]
                    .iter()
                    .zip(options.iter())
                    .map(|(name, text)| ((*name).to_string(), Value::String(text.clone())))
                    .collect();
                (card.to_string(), Value::Object(fields))
            })
            .collect(),
    );
    let root = Value::Object(vec![
        ("deck".to_string(), deck),
        ("explain".to_string(), explain),
        ("explainCard".to_string(), explain_card),
        ("explainSkip".to_string(), explain_skip),
        ("banners".to_string(), banners),
        ("imgDesc".to_string(), img_desc),
    ]);
    json::to_string(&root)
}

#[test]
fn real_data_has_expected_structure() {
    let dataset = real_dataset();
    assert_eq!(dataset.deck.len(), 350);
    for (index, card) in dataset.deck.iter().enumerate() {
        assert_eq!(card.id, index as u32 + 1);
    }

    let mut levels: BTreeMap<&str, usize> = BTreeMap::new();
    for card in &dataset.deck {
        *levels.entry(card.level.as_str()).or_insert(0) += 1;
    }
    assert_eq!(levels.len(), 3);
    assert_eq!(levels.get("BUND"), Some(&274));
    assert_eq!(levels.get("KANTON"), Some(&56));
    assert_eq!(levels.get("GEMEINDE"), Some(&20));

    let pictures: Vec<u32> = dataset
        .deck
        .iter()
        .filter(|card| card.is_image)
        .map(|card| card.id)
        .collect();
    assert_eq!(pictures, vec![55, 110, 289]);

    assert!(parse_data_file(DATA_FILES[0].1).is_empty());
    assert_eq!(real_rows().len(), 350);

    // Source order and fields are kept verbatim.
    let first = &dataset.deck[0];
    assert_eq!(first.section, "1.1");
    assert_eq!(first.level, "BUND");
    assert_eq!(first.question, "Die Schweiz ist neutral. Was heisst das?");
    assert_eq!(
        first.options[0],
        "Sie unterzeichnet keine internationalen Verträge."
    );
    assert_eq!(
        first.options[3],
        "Sie will als Transitland wirtschaftlich unabhängig sein."
    );
    assert_eq!(first.correct, 2);
    assert!(!first.is_image);

    assert_eq!(dataset.explain.texts.len(), 207);
    let distinct: BTreeSet<&str> = dataset.explain.texts.iter().map(String::as_str).collect();
    assert_eq!(distinct.len(), 207);
    assert_eq!(dataset.explain.card_map.len(), 350);
    assert!(dataset.explain.skip.is_empty());

    let used: BTreeSet<usize> = dataset.explain.card_map.values().copied().collect();
    assert_eq!(used.len(), 207);

    for card in &dataset.deck {
        let text = dataset
            .explain
            .for_card(card.id)
            .expect("every card has a background text");
        assert!(!text.trim().is_empty());
        let banner = dataset
            .banners
            .for_card(card.id)
            .expect("every card has a banner");
        assert!(!banner.is_empty());
    }
    assert_eq!(dataset.banners.map.len(), 350);

    assert_eq!(dataset.img_desc.map.len(), 3);
    for &id in &[55, 110, 289] {
        let descriptions = dataset
            .img_desc
            .for_card(id)
            .expect("picture card descriptions");
        assert!(descriptions.iter().all(|text| !text.is_empty()));
    }

    let picture = &dataset.deck[54];
    assert_eq!(picture.id, 55);
    assert!(picture.is_image);
    assert_eq!(
        picture.options,
        [String::new(), String::new(), String::new(), String::new()]
    );

    assert_eq!(dataset.validate(), Ok(()));
}

#[test]
fn from_json_matches_file_based_dataset() {
    let file_dataset = real_dataset();
    let rows = real_rows();
    let wire = wire_json(&file_dataset, &rows);
    let json_dataset = Dataset::from_json(&wire).expect("wire JSON must parse");
    assert_eq!(json_dataset, file_dataset);
    assert_eq!(json_dataset.validate(), Ok(()));
}

#[test]
fn parse_row_keeps_fields_verbatim() {
    let row = " 1.1 |BUND| Was ist «Zürich»? | a | b | c | d |3";
    let card = parse_row(row, 42).expect("row must parse");
    assert_eq!(card.id, 42);
    assert_eq!(card.section, " 1.1 ");
    assert_eq!(card.level, "BUND");
    assert_eq!(card.question, " Was ist «Zürich»? ");
    assert_eq!(card.options, [" a ", " b ", " c ", " d "]);
    assert_eq!(card.correct, 3);
    assert!(!card.is_image);

    let picture = parse_row("1.2|KANTON|Wappen?|||||2|img", 7).expect("picture row must parse");
    assert!(picture.is_image);
    assert_eq!(picture.correct, 2);
    assert_eq!(
        picture.options,
        [String::new(), String::new(), String::new(), String::new()]
    );
}

#[test]
fn parse_data_file_handles_comments_escapes_and_truncation() {
    let source = "/* \"kommentar\" */\n\
        // \"zeile\"\n\
        window.DECK.push(\n\
        \"a|b|c|d|e|f|g|0\",\n\
        \"q\\\"uote|b|c|d|e|f|g|1\",\n\
        \"back\\\\slash|b|c|d|e|f|g|2\"\n\
        );\n";
    assert_eq!(
        parse_data_file(source),
        vec![
            "a|b|c|d|e|f|g|0".to_string(),
            "q\"uote|b|c|d|e|f|g|1".to_string(),
            "back\\slash|b|c|d|e|f|g|2".to_string(),
        ]
    );

    let unterminated = "window.DECK.push(\n\"ok|b|c|d|e|f|g|0\",\n\"broken|b|c";
    assert_eq!(
        parse_data_file(unterminated),
        vec!["ok|b|c|d|e|f|g|0".to_string()]
    );
    assert!(parse_data_file("").is_empty());
    assert!(parse_data_file("window.DECK = window.DECK || [];").is_empty());
}

#[test]
fn negative_wrong_field_count_is_rejected() {
    let rows = real_rows();
    let fields: Vec<&str> = rows[0].split('|').collect();
    assert_eq!(fields.len(), 8);

    let too_short = fields[..7].join("|");
    assert_eq!(
        parse_row(&too_short, 1),
        Err(DataError::RowFieldCount { id: 1, fields: 7 })
    );

    let mut too_many = fields.clone();
    too_many.push("extra");
    too_many.push("extra");
    assert_eq!(
        parse_row(&too_many.join("|"), 1),
        Err(DataError::RowFieldCount { id: 1, fields: 10 })
    );

    let mut bad_marker = fields.clone();
    bad_marker.push("image");
    assert_eq!(
        parse_row(&bad_marker.join("|"), 1),
        Err(DataError::InvalidImageMarker {
            id: 1,
            value: "image".to_string()
        })
    );

    assert_eq!(
        parse_row("", 1),
        Err(DataError::RowFieldCount { id: 1, fields: 1 })
    );

    let source = format!("\"{too_short}\"");
    let files = [("bad.js", source.as_str())];
    let result = Dataset::from_sources(&files, EXPLAIN_JS, BANNERS_JS, IMG_DESC_JS);
    assert!(matches!(
        result,
        Err(DataError::RowFieldCount { id: 1, .. })
    ));
}

#[test]
fn negative_correct_index_outside_range_is_rejected() {
    let rows = real_rows();
    let fields: Vec<&str> = rows[0].split('|').collect();
    for bad_index in ["4", "-1", "9", "zwei", "", " 2"] {
        let mut changed = fields.clone();
        changed[7] = bad_index;
        assert!(
            matches!(
                parse_row(&changed.join("|"), 1),
                Err(DataError::InvalidCorrectIndex { id: 1, .. })
            ),
            "index {bad_index:?} must be rejected"
        );
    }

    let mut changed = fields[..8].to_vec();
    changed[7] = "4";
    let source = format!("\"{}\"", changed.join("|"));
    let files = [("bad.js", source.as_str())];
    let result = Dataset::from_sources(&files, EXPLAIN_JS, BANNERS_JS, IMG_DESC_JS);
    assert!(matches!(
        result,
        Err(DataError::InvalidCorrectIndex { id: 1, .. })
    ));
}

#[test]
fn negative_changed_picture_answer_text_is_reported() {
    let rows = real_rows();
    let picture_index = 54;
    let fields: Vec<&str> = rows[picture_index].split('|').collect();
    assert_eq!(fields.len(), 9);
    assert_eq!(fields[8], "img");

    let mut changed = fields.clone();
    changed[3] = "geänderte Antwort";
    let changed_row = changed.join("|");
    let card = parse_row(&changed_row, 55).expect("well-formed picture row still parses");
    assert!(card.is_image);
    assert_eq!(card.options[0], "geänderte Antwort");

    let mut changed_rows = rows.clone();
    changed_rows[picture_index] = changed_row;
    let dataset = dataset_from_rows(&changed_rows).expect("dataset with changed option parses");
    let problems = dataset
        .validate()
        .expect_err("picture card with an option text must fail validation");
    assert!(problems.iter().any(|problem| problem.contains("Card 55")));
}

#[test]
fn changed_answer_text_is_kept_verbatim_not_repaired() {
    let rows = real_rows();
    let fields: Vec<&str> = rows[0].split('|').collect();
    let mut changed = fields.clone();
    changed[3] = "  Geänderte Antwort mit Leerzeichen  ";
    let card = parse_row(&changed.join("|"), 1).expect("changed answer parses");
    assert_eq!(card.options[0], "  Geänderte Antwort mit Leerzeichen  ");

    let reference = real_dataset();
    assert_ne!(card, reference.deck[0]);
    assert_ne!(card.options[0], reference.deck[0].options[0]);
}

#[test]
fn negative_missing_row_is_reported() {
    let rows = real_rows();
    let dataset = dataset_from_rows(&rows[..rows.len() - 1]).expect("349 rows still parse");
    assert_eq!(dataset.deck.len(), 349);
    let problems = dataset
        .validate()
        .expect_err("missing card must fail validation");
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("349 cards, expected 350"))
    );
}

#[test]
fn negative_duplicated_row_is_reported() {
    let rows = real_rows();
    let mut doubled = rows.clone();
    doubled.push(rows[rows.len() - 1].clone());
    let dataset = dataset_from_rows(&doubled).expect("351 rows still parse");
    assert_eq!(dataset.deck.len(), 351);
    let problems = dataset
        .validate()
        .expect_err("duplicated row must fail validation");
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("351 cards, expected 350"))
    );
}

#[test]
fn negative_truncated_json_is_an_error() {
    let dataset = real_dataset();
    let wire = wire_json(&dataset, &real_rows());

    let mut cut = wire.len() / 2;
    while !wire.is_char_boundary(cut) {
        cut -= 1;
    }
    assert!(matches!(
        Dataset::from_json(&wire[..cut]),
        Err(DataError::Json(_))
    ));
    assert!(Dataset::from_json("").is_err());
    assert!(Dataset::from_json(&wire[..wire.len() - 1]).is_err());

    for (index, _) in wire.char_indices().step_by(997) {
        let result = Dataset::from_json(&wire[..index]);
        if let Ok(parsed) = result {
            assert_eq!(parsed, dataset);
        }
    }
}

#[test]
fn negative_json_wire_format_errors_are_reported() {
    assert!(matches!(
        Dataset::from_json("[]"),
        Err(DataError::InvalidType {
            field: "dataset",
            ..
        })
    ));
    assert!(matches!(
        Dataset::from_json("{}"),
        Err(DataError::MissingField("deck"))
    ));
    assert!(matches!(
        Dataset::from_json(
            r#"{"deck":[],"explain":[],"explainCard":{"x":0},"explainSkip":[],"banners":{},"imgDesc":{}}"#
        ),
        Err(DataError::InvalidCardNumber { .. })
    ));
    assert!(matches!(
        Dataset::from_json(
            r#"{"deck":[],"explain":[],"explainCard":{"1":-1},"explainSkip":[],"banners":{},"imgDesc":{}}"#
        ),
        Err(DataError::InvalidTextIndex { card: 1 })
    ));

    let minimal =
        r#"{"deck":[],"explain":[],"explainCard":{},"explainSkip":[],"banners":{},"imgDesc":{}}"#;
    let empty = Dataset::from_json(minimal).expect("empty wire dataset parses");
    assert!(empty.deck.is_empty());
    assert!(empty.explain.texts.is_empty());
    assert!(empty.validate().is_err());
}

#[test]
fn explain_for_card_handles_unmapped_and_out_of_range_indices() {
    let explain = Explain {
        texts: vec!["Text".to_string()],
        card_map: BTreeMap::from([(1, 0), (2, 5)]),
        skip: vec![3],
    };
    assert_eq!(explain.for_card(1), Some("Text"));
    assert_eq!(explain.for_card(2), None);
    assert_eq!(explain.for_card(3), None);
    assert_eq!(explain.for_card(99), None);
}

#[test]
fn explain_parse_handles_null_mapping_and_skip() {
    let source = r#"
        /* Beispiel */
        window.EXPLAIN = ["eins", "zwei"];
        window.EXPLAIN_CARD = { 1: 0, 2: null, 10: 1 };
        window.EXPLAIN_SKIP = [2, 7];
        window.explainForCard = function (id) { return window.EXPLAIN[window.EXPLAIN_CARD[id]]; };
    "#;
    let explain = Explain::parse(source).expect("synthetic explain parses");
    assert_eq!(explain.texts, vec!["eins".to_string(), "zwei".to_string()]);
    assert_eq!(explain.card_map, BTreeMap::from([(1, 0), (10, 1)]));
    assert_eq!(explain.skip, vec![2, 7]);
    assert_eq!(explain.for_card(2), None);
    assert_eq!(explain.for_card(10), Some("zwei"));

    assert!(matches!(
        Explain::parse("window.EXPLAIN = [];"),
        Err(DataError::MissingAssignment {
            name: "window.EXPLAIN_CARD"
        })
    ));
}

#[test]
fn banners_and_img_desc_parse_wire_and_source_shapes() {
    let banners = Banners::parse(r#"window.BANNERS = { "1": "assets/banners/banner-001.jpg" };"#)
        .expect("banners parse");
    assert_eq!(banners.for_card(1), Some("assets/banners/banner-001.jpg"));
    assert_eq!(banners.for_card(2), None);

    let desc =
        ImgDesc::parse("window.IMG_DESC = { 55: { a: 'eins', b: 'zwei', c: 'drei', d: 'vier' } };")
            .expect("img desc parses");
    assert_eq!(
        desc.for_card(55),
        Some(&[
            "eins".to_string(),
            "zwei".to_string(),
            "drei".to_string(),
            "vier".to_string()
        ])
    );
    assert_eq!(desc.for_card(56), None);
}

#[test]
fn json_round_trip_handles_unicode_quotes_and_backslashes() {
    let value = Value::Object(vec![
        (
            "gruss".to_string(),
            Value::String("Grüsse aus Zürich – «Grüezi»".to_string()),
        ),
        (
            "quotes".to_string(),
            Value::String("er sagte \"Hallo\" und 'Tschüss'".to_string()),
        ),
        (
            "backslash".to_string(),
            Value::String("C:\\dev\\grundkenntnistest-zurich".to_string()),
        ),
        (
            "controls".to_string(),
            Value::String("a\nb\tc\u{0008}d\u{000C}e\u{0001}f".to_string()),
        ),
        ("emoji".to_string(), Value::String("🌟 🇨🇭".to_string())),
        (
            "scalars".to_string(),
            Value::Array(vec![
                Value::Null,
                Value::Bool(true),
                Value::Bool(false),
                Value::Number(350.0),
                Value::Number(-2.5),
                Value::Number(1e20),
                Value::Number(0.125),
            ]),
        ),
    ]);
    let text = json::to_string(&value);
    let parsed = json::parse(&text).expect("written JSON must parse");
    assert_eq!(parsed, value);
    assert!(text.contains("Grüsse aus Zürich"));
    assert!(text.contains("\\\"Hallo\\\""));
    assert!(text.contains("C:\\\\dev"));
    assert!(text.contains("[null,true,false,350,"));
}

#[test]
fn json_parses_unicode_escapes_and_surrogate_pairs() {
    let parsed = json::parse(
        r#"{"text":"Gr\u00fcsse \u00abZ\u00fcrich\u00bb \ud83c\udf1f \u0041","line":"a\nb\tc","quote":"\"/\\"}"#,
    )
    .expect("escaped JSON must parse");
    assert_eq!(
        parsed.get("text").and_then(Value::as_str),
        Some("Grüsse «Zürich» 🌟 A")
    );
    assert_eq!(parsed.get("line").and_then(Value::as_str), Some("a\nb\tc"));
    assert_eq!(parsed.get("quote").and_then(Value::as_str), Some("\"/\\"));
    assert_eq!(
        json::parse(r#""\b\f\r\/""#).expect("control escapes"),
        Value::String("\u{0008}\u{000C}\r/".to_string())
    );
    assert_eq!(
        json::parse(r#""\ud83c\udf1f""#),
        Ok(Value::String("🌟".to_string()))
    );
    assert!(matches!(
        json::parse(r#""\ud83c""#),
        Err(JsonError::UnpairedSurrogate { .. })
    ));
    assert!(matches!(
        json::parse(r#""\udf1f""#),
        Err(JsonError::UnpairedSurrogate { .. })
    ));
    assert!(matches!(
        json::parse(r#""\ud83c\u0041""#),
        Err(JsonError::UnpairedSurrogate { .. })
    ));
    assert!(matches!(
        json::parse(r#""\u12zz""#),
        Err(JsonError::InvalidUnicodeEscape { .. })
    ));
    assert!(matches!(
        json::parse(r#""\q""#),
        Err(JsonError::InvalidEscape { .. })
    ));
}

#[test]
fn json_parses_and_writes_numbers() {
    assert_eq!(json::parse("0"), Ok(Value::Number(0.0)));
    assert_eq!(json::parse("-0"), Ok(Value::Number(-0.0)));
    assert_eq!(json::parse("350"), Ok(Value::Number(350.0)));
    assert_eq!(json::parse("-2.5e3"), Ok(Value::Number(-2500.0)));
    assert_eq!(json::to_string(&Value::Number(350.0)), "350");
    assert_eq!(json::to_string(&Value::Number(-0.0)), "0");
    assert_eq!(json::to_string(&Value::Number(0.5)), "0.5");
    assert_eq!(
        json::parse(&json::to_string(&Value::Number(1e300))),
        Ok(Value::Number(1e300))
    );
    assert_eq!(json::to_string(&Value::Number(f64::NAN)), "null");
    assert_eq!(json::to_string(&Value::Number(f64::INFINITY)), "null");
    assert!(matches!(
        json::parse("1e400"),
        Err(JsonError::NumberOutOfRange { .. })
    ));
}

#[test]
fn json_enforces_maximum_nesting_depth() {
    let at_limit = format!("{}1{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
    assert!(json::parse(&at_limit).is_ok());

    let too_deep = format!(
        "{}1{}",
        "[".repeat(MAX_DEPTH + 1),
        "]".repeat(MAX_DEPTH + 1)
    );
    assert_eq!(
        json::parse(&too_deep),
        Err(JsonError::DepthLimit { limit: MAX_DEPTH })
    );

    let objects = format!(
        "{}1{}",
        "{\"a\":".repeat(MAX_DEPTH + 1),
        "}".repeat(MAX_DEPTH + 1)
    );
    assert_eq!(
        json::parse(&objects),
        Err(JsonError::DepthLimit { limit: MAX_DEPTH })
    );

    assert_eq!(
        json::parse(&"[".repeat(10_000)),
        Err(JsonError::DepthLimit { limit: MAX_DEPTH })
    );
}

#[test]
fn json_writer_handles_deeply_nested_values_without_recursion() {
    let mut value = Value::Number(1.0);
    for _ in 0..5_000 {
        value = Value::Array(vec![value]);
    }
    let text = json::to_string(&value);
    assert_eq!(text.len(), 5_000 * 2 + 1);
    assert!(text.starts_with("[[[["));
    assert!(text.ends_with("]]]]"));
    assert_eq!(
        json::parse(&text),
        Err(JsonError::DepthLimit { limit: MAX_DEPTH })
    );
}

#[test]
fn json_pretty_writer_matches_javascript_stringify() {
    let value = Value::Object(vec![
        ("v".to_string(), Value::String("58".to_string())),
        ("ready".to_string(), Value::Bool(true)),
        ("total".to_string(), Value::Number(350.0)),
        (
            "bad".to_string(),
            Value::Array(vec![Value::Object(vec![
                ("i".to_string(), Value::Number(1.0)),
                ("why".to_string(), Value::String("no back side".to_string())),
            ])]),
        ),
        ("overflow".to_string(), Value::Array(vec![])),
        ("backBg".to_string(), Value::Null),
    ]);
    let expected = "{\n \"v\": \"58\",\n \"ready\": true,\n \"total\": 350,\n \"bad\": [\n  {\n   \"i\": 1,\n   \"why\": \"no back side\"\n  }\n ],\n \"overflow\": [],\n \"backBg\": null\n}";
    assert_eq!(json::to_string_pretty(&value, 1), expected);
    // The indented text is the same document as the compact one.
    assert_eq!(
        json::parse(&json::to_string_pretty(&value, 1)),
        Ok(value.clone())
    );
}

#[test]
fn json_pretty_writer_keeps_empty_containers_and_scalars_inline() {
    assert_eq!(json::to_string_pretty(&Value::Object(vec![]), 1), "{}");
    assert_eq!(json::to_string_pretty(&Value::Array(vec![]), 1), "[]");
    assert_eq!(json::to_string_pretty(&Value::Number(0.5), 1), "0.5");
    assert_eq!(
        json::to_string_pretty(&Value::String("x".to_string()), 1),
        "\"x\""
    );
    assert_eq!(
        json::to_string_pretty(
            &Value::Array(vec![Value::Number(1.0), Value::Number(2.0)]),
            1
        ),
        "[\n 1,\n 2\n]"
    );
    // A zero indent still breaks the lines, it only drops the spaces.
    assert_eq!(
        json::to_string_pretty(&Value::Array(vec![Value::Number(1.0)]), 0),
        "[\n1\n]"
    );
}

#[test]
fn json_pretty_writer_handles_deeply_nested_values_without_recursion() {
    let mut value = Value::Number(1.0);
    for _ in 0..5_000 {
        value = Value::Array(vec![value]);
    }
    let text = json::to_string_pretty(&value, 1);
    assert!(text.starts_with("[\n [\n"));
    assert!(text.ends_with("\n]"));
}

#[test]
fn json_rejects_malformed_input_without_panicking() {
    let malformed = [
        "{",
        "[",
        "{\"a\"}",
        "{\"a\":}",
        "[1,]",
        "{\"a\":1,}",
        "01",
        "-",
        "1.",
        ".5",
        "+1",
        "1e",
        "1e+",
        "tru",
        "truex",
        "\"abc",
        "\"\\",
        "\"\\u12\"",
        "\"a\nb\"",
        "'single'",
        "1 2",
        "NaN",
        "[1 2]",
        "{\"a\":1 \"b\":2}",
    ];
    for input in malformed {
        assert!(
            json::parse(input).is_err(),
            "input {input:?} must be rejected"
        );
    }
    assert!(matches!(json::parse(""), Err(JsonError::UnexpectedEnd)));
    assert!(matches!(
        json::parse("1 2"),
        Err(JsonError::TrailingData { .. })
    ));
    assert_eq!(json::parse("  null  "), Ok(Value::Null));
    assert!(json::parse(" [1, true, false, null] ").is_ok());
}

#[test]
fn recording_host_records_commands_in_order() {
    let mut host = RecordingHost::new();
    host.set_media("(prefers-reduced-motion: reduce)", true);
    host.set_seed(42);
    assert!(host.media("(prefers-reduced-motion: reduce)"));
    assert!(!host.media("(min-width: 900px)"));
    assert_eq!(host.seed(), 42);
    assert_eq!(
        host.asset("assets/banners/banner-001.jpg"),
        "assets/banners/banner-001.jpg"
    );

    drive(&mut host);

    let expected = vec![
        Command::Html {
            selector: "#app".to_string(),
            html: "<p>Grüezi</p>".to_string(),
        },
        Command::Text {
            selector: "#title".to_string(),
            text: "Frage 1".to_string(),
        },
        Command::Attr {
            selector: "#app".to_string(),
            name: "hidden".to_string(),
            value: None,
        },
        Command::Attr {
            selector: "#app".to_string(),
            name: "data-level".to_string(),
            value: Some("BUND".to_string()),
        },
        Command::Class {
            selector: "#opt-a".to_string(),
            name: "is-correct".to_string(),
            on: true,
        },
        Command::Style {
            selector: "#bar".to_string(),
            property: "width".to_string(),
            value: "50%".to_string(),
        },
        Command::Focus {
            selector: "#opt-a".to_string(),
        },
        Command::Listen {
            event: "click".to_string(),
        },
        Command::Timeout { ms: 400, token: 7 },
        Command::Preload {
            token: 9,
            urls: vec![
                "assets/source/q055_a.png".to_string(),
                "assets/source/q055_b.png".to_string(),
            ],
        },
        Command::Call {
            selector: "#info".to_string(),
            method: "showModal".to_string(),
        },
        Command::Log {
            message: "ready".to_string(),
        },
    ];
    assert_eq!(host.commands(), expected.as_slice());
    assert_eq!(host.into_commands(), expected);

    let fresh = RecordingHost::with_seed(99);
    assert_eq!(fresh.seed(), 99);
    assert_eq!(
        fresh.asset("assets/source/q055_a.png"),
        "assets/source/q055_a.png"
    );
    assert!(fresh.commands().is_empty());
}

fn drive(host: &mut dyn Host) {
    host.html("#app", "<p>Grüezi</p>");
    host.text("#title", "Frage 1");
    host.attr("#app", "hidden", None);
    host.attr("#app", "data-level", Some("BUND"));
    host.class("#opt-a", "is-correct", true);
    host.style("#bar", "width", "50%");
    host.focus("#opt-a");
    host.listen("click");
    host.timeout(400, 7);
    host.preload(
        9,
        &[
            "assets/source/q055_a.png".to_string(),
            "assets/source/q055_b.png".to_string(),
        ],
    );
    host.call("#info", "showModal");
    host.log("ready");
    assert_eq!(host.asset("ignored"), "ignored");
}
