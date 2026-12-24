//! Markup of the card faces, the instruction card and its back.
//!
//! Every string is the exact concatenation that `src/deck.js` produced before
//! the port; the fixtures in `tests/fixtures/markup.json` were captured from
//! the original JavaScript.

use gkt_core::data::{Card, Dataset};

/// Option letters for the four answers.
pub const LETTERS: [&str; 4] = ["a", "b", "c", "d"];

/// The picture questions and the file names of their four answer images.
fn card_images(id: u32) -> Option<[&'static str; 4]> {
    match id {
        55 => Some(["q055_a", "q055_b", "q055_c", "q055_d"]),
        110 => Some(["q110_a", "q110_b", "q110_c", "q110_d"]),
        289 => Some(["q289_a", "q289_b", "q289_c", "q289_d"]),
        _ => None,
    }
}

/// Escapes `&`, `<`, `>` and `"` like `esc()` in `src/deck.js`.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// Pads a number below ten with a leading zero.
pub fn pad(number: u32) -> String {
    if number < 10 {
        format!("0{number}")
    } else {
        number.to_string()
    }
}

/// The crop marks of every card.
pub fn marks() -> &'static str {
    concat!(
        "<div class=\"marks\">",
        "<i class=\"mv h tl-h\"></i><i class=\"mv v tl-v\"></i>",
        "<i class=\"mv h tr-h\"></i><i class=\"mv v tr-v\"></i>",
        "<i class=\"mv h bl-h\"></i><i class=\"mv v bl-v\"></i>",
        "<i class=\"mv h br-h\"></i><i class=\"mv v br-v\"></i>",
        "</div>"
    )
}

/// Padded card number, denominator, section and level.
pub fn head(number: u32, total: u32, section: &str, level: &str) -> String {
    let mut out = String::new();
    out.push_str("<div class=\"hd\"><div class=\"hd-l\"><div class=\"num\">");
    out.push_str(&pad(number));
    out.push_str("<span class=\"tot\">/");
    out.push_str(&pad(total));
    out.push_str("</span></div></div><div class=\"tag\">");
    out.push_str(&escape(section));
    out.push_str("<span class=\"lv\">");
    out.push_str(&escape(level));
    out.push_str("</span></div></div>");
    out
}

/// Footer line; the back carries `Antwort`, the front `Frage`.
pub fn foot(back: bool) -> &'static str {
    if back {
        "<div class=\"ft\"><span class=\"ch\">Grundkenntnistest</span><span>Antwort</span></div>"
    } else {
        "<div class=\"ft\"><span class=\"ch\">Grundkenntnistest</span><span>Frage</span></div>"
    }
}

/// The four answer options as a list.
pub fn opt_list(card: &Card, back: bool) -> String {
    let mut out = String::from("<ul class=\"opts\">");
    for (index, option) in card.options.iter().enumerate() {
        let hit = back && index == card.correct;
        out.push_str("<li class=\"opt");
        if hit {
            out.push_str(" correct");
        }
        out.push_str("\"><span class=\"k\">");
        out.push_str(LETTERS[index]);
        out.push_str("</span><span>");
        out.push_str(&escape(option));
        out.push_str("</span></li>");
    }
    out.push_str("</ul>");
    out
}

/// Path of one answer image of a picture question, or an empty string.
pub fn img_src(card_id: u32, option: usize) -> String {
    match card_images(card_id).and_then(|set| set.get(option).copied()) {
        Some(name) => format!("assets/source/{name}.png"),
        None => String::new(),
    }
}

/// Alternative text of one answer image, or an empty string.
pub fn img_alt(dataset: &Dataset, card_id: u32, option: usize) -> String {
    dataset
        .img_desc
        .for_card(card_id)
        .and_then(|set| set.get(option))
        .cloned()
        .unwrap_or_default()
}

/// The four answer options of a picture question as images.
pub fn img_opts(card_id: u32, dataset: &Dataset) -> String {
    let mut out = String::from("<div class=\"optimg\">");
    for (index, letter) in LETTERS.iter().enumerate() {
        out.push_str("<div class=\"oi\"><span class=\"k\">");
        out.push_str(letter);
        out.push_str("</span><img src=\"");
        out.push_str(&img_src(card_id, index));
        out.push_str("\" alt=\"");
        out.push_str(&escape(&img_alt(dataset, card_id, index)));
        out.push_str("\"></div>");
    }
    out.push_str("</div>");
    out
}

/// Name of the graphic set that a design direction uses.
pub fn art_set_name(variant: &str) -> &'static str {
    match variant {
        "51" => "linolschnitt",
        "52" => "aquarell",
        "53" => "risographie",
        "54" => "papierschnitt",
        "55" => "bauhaus",
        "56" => "kupferstich",
        "57" => "scherenschnitt",
        "58" => "mosaik",
        _ => "band",
    }
}

/// URL of the graphic of a chapter within a graphic set.
///
/// `chapter` is the first dot-separated segment of the section; unknown
/// chapters and the empty string fall back to the cross-section image.
pub fn art_url(set: &str, chapter: &str) -> String {
    let topic = match chapter {
        "1" => "demokratie",
        "2" => "sozialstaat",
        "3" => "geschichte",
        "4" => "geografie",
        "5" => "kultur",
        _ => "querschnitt",
    };
    if set == "band" {
        let number = match topic {
            "demokratie" => "01",
            "sozialstaat" => "02",
            "geschichte" => "03",
            "geografie" => "04",
            "kultur" => "05",
            _ => "06",
        };
        format!("assets/band/bg-{number}-{topic}-band.jpg")
    } else {
        format!("assets/explore/{set}/explore-{set}-{topic}.jpg")
    }
}

/// The graphic band of one card face.
pub fn art_for(card: &Card, index: usize, variant: &str, dataset: &Dataset) -> String {
    let set = art_set_name(variant);
    if variant == "58" {
        if let Some(path) = dataset.banners.for_card(card.id) {
            if !path.is_empty() {
                return format!("<div class=\"art\" style=\"background-image:url({path})\"></div>");
            }
        }
    }
    let chapter = if card.section.is_empty() {
        "x"
    } else {
        card.section.split('.').next().unwrap_or("")
    };
    let url = art_url(set, chapter);
    /* Only the old set is mirrored every other card; the newer sets keep
    their reading direction so that panoramas are not cut in two. */
    let mirror = if set == "band" && index % 2 != 0 {
        "transform:scaleX(-1);"
    } else {
        ""
    };
    format!("<div class=\"art\" style=\"background-image:url({url});{mirror}\"></div>")
}

/// Front face of a question card.
pub fn front(
    card: &Card,
    index: usize,
    number: u32,
    total: u32,
    variant: &str,
    dataset: &Dataset,
) -> String {
    let mut out = String::new();
    out.push_str("<div class=\"card\">");
    out.push_str(marks());
    out.push_str("<div class=\"face\">");
    out.push_str(&art_for(card, index, variant, dataset));
    out.push_str(&head(number, total, &card.section, &card.level));
    out.push_str("<div class=\"q\">");
    out.push_str(&escape(&card.question));
    out.push_str("</div>");
    if card.is_image {
        out.push_str(&img_opts(card.id, dataset));
    } else {
        out.push_str(&opt_list(card, false));
    }
    out.push_str(foot(false));
    out.push_str("</div></div>");
    out
}

/// Back face of a question card: correct answer and background text.
pub fn back(
    card: &Card,
    index: usize,
    number: u32,
    total: u32,
    variant: &str,
    dataset: &Dataset,
) -> String {
    let letter = LETTERS.get(card.correct).copied().unwrap_or("");
    let explanation = dataset.explain.for_card(card.id).unwrap_or("");
    let mut out = String::new();
    out.push_str("<div class=\"card back\">");
    out.push_str(marks());
    out.push_str("<div class=\"face\">");
    out.push_str(&art_for(card, index, variant, dataset));
    out.push_str(&head(number, total, &card.section, &card.level));
    out.push_str("<div class=\"plate\"><div class=\"lbl\">Richtige Antwort</div>");
    out.push_str("<div class=\"ans\"><span class=\"kk\">");
    out.push_str(letter);
    out.push_str("</span>");
    if card.is_image {
        out.push_str("<img class=\"ansimg\" src=\"");
        out.push_str(&img_src(card.id, card.correct));
        out.push_str("\" alt=\"");
        out.push_str(&escape(&img_alt(dataset, card.id, card.correct)));
        out.push_str("\">");
    } else {
        let answer = card
            .options
            .get(card.correct)
            .map(String::as_str)
            .unwrap_or("");
        out.push_str(&escape(answer));
    }
    out.push_str("</div></div>");
    if !explanation.is_empty() {
        out.push_str("<div class=\"ex\"><span class=\"exl\">Hintergrund</span>");
        out.push_str(&escape(explanation));
        out.push_str("</div>");
    }
    out.push_str(foot(true));
    out.push_str("</div></div>");
    out
}

/// Front of the instruction card.
pub fn rules(variant: &str) -> String {
    let art = art_url(art_set_name(variant), "x");
    let mut out = String::new();
    out.push_str("<div class=\"card rules\">");
    out.push_str(marks());
    out.push_str("<div class=\"face\">");
    out.push_str("<div class=\"art\" style=\"background-image:url(");
    out.push_str(&art);
    out.push_str(")\"></div>");
    out.push_str(concat!(
        "<div class=\"hd\"><div class=\"hd-l\"><div class=\"num\">00</div></div>",
        "<div class=\"tag\">Spielanleitung<span class=\"lv\">Kurz erklärt</span></div></div>"
    ));
    out.push_str("<h3>Spielablauf</h3>");
    out.push_str(concat!(
        "<ol class=\"steps\">",
        "<li><span>1</span>Karten mischen</li>",
        "<li><span>2</span>Frage vorlesen</li>",
        "<li><span>3</span>Umdrehen, prüfen</li>",
        "<li><span>4</span>Richtig = 1 Punkt.</li>",
        "</ol>"
    ));
    out.push_str("<h3>Modi</h3>");
    out.push_str(concat!(
        "<p class=\"modes\"><b>Einzel:</b> falsche Karte zurück in den Stapel.</p>",
        "<p class=\"modes\"><b>Team:</b> zwei Teams, Punkte addieren.</p>"
    ));
    out.push_str("<h3>Bereiche</h3>");
    out.push_str(concat!(
        "<div class=\"areas\">",
        "<div><span>1</span>Demokratie &amp; Föderalismus</div>",
        "<div><span>2</span>Sozialstaat &amp; Zivilgesellschaft</div>",
        "<div><span>3</span>Geschichte</div>",
        "<div><span>4</span>Geografie</div>",
        "<div><span>5</span>Kultur &amp; Alltagskultur</div>",
        "</div>"
    ));
    out.push_str("</div></div>");
    out
}

/// Back of the instruction card. Direction 58 carries the graphic band here as
/// well, so that the footer sits at the same height on both sides.
pub fn rules_back(variant: &str, total: u32) -> String {
    let mut out = String::new();
    out.push_str("<div class=\"card back rules\">");
    out.push_str(marks());
    out.push_str("<div class=\"face\">");
    if variant == "58" {
        out.push_str("<div class=\"art\" style=\"background-image:url(");
        out.push_str(&art_url(art_set_name(variant), "x"));
        out.push_str(")\"></div>");
    }
    out.push_str("<div class=\"rb\">");
    out.push_str(concat!(
        "<div style=\"width:14mm; height:14mm; background:var(--red); display:flex; ",
        "align-items:center; justify-content:center; color:#fff; font-size:22pt; ",
        "font-weight:700; margin-bottom:6mm\">✚</div>"
    ));
    out.push_str(concat!(
        "<div style=\"font-size:13pt; font-weight:700; line-height:1.1; letter-spacing:-.02em\">",
        "Grundkenntnistest<br>Zürich</div>"
    ));
    out.push_str(
        "<div style=\"width:26mm; height:1.4mm; background:var(--red); margin:4mm 0 3mm\"></div>",
    );
    out.push_str(concat!(
        "<div class=\"rbsub\" style=\"font-size:5.8pt; letter-spacing:.14em; text-transform:uppercase\">",
        "Kanton Zürich<br>Einbürgerungsverfahren · "
    ));
    out.push_str(&total.to_string());
    out.push_str(" Fragen</div></div></div></div>");
    out
}
