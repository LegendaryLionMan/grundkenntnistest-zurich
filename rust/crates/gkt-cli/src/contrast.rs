//! Text contrast of the cards (port of `tools/contrast-check.mjs`).
//!
//! The measurement runs in the page — the JavaScript of the Node tool, kept
//! verbatim in `js/` — because only the browser knows the rendered pixels. This
//! module drives it and does what the Node tool does with the numbers: the
//! WCAG AA limits, the correction of text and carrier colours, the conflicts
//! between two corrections on the same selector, the group rules and the
//! report.
//!
//! The colour maths is the code of the Node tool, quirks included: `hsl_to_rgb`
//! multiplies by `q` instead of by 6 in the branch between 1/2 and 2/3, so a
//! round trip through HSL is not lossless. The generated rules are appended to
//! `src/variants.css` by hand, so the port must not change a single value.

use std::fs;
use std::path::{Path, PathBuf};

use gkt_core::json::{self, Value};

use crate::cdp::Session;
use crate::page;

/// The collection of the text positions; it returns its probe as a JSON string.
const PROBE: &str = include_str!("../js/contrast-probe.js");
/// Makes the text of the elements invisible.
const HIDE_TEXT: &str = include_str!("../js/contrast-hide-text.js");
/// Makes the text of the elements visible again.
const SHOW_TEXT: &str = include_str!("../js/contrast-show-text.js");
/// Makes the text of the pseudo-elements invisible.
const HIDE_PSEUDO: &str = include_str!("../js/contrast-hide-pseudo.js");
/// Makes the text of the pseudo-elements visible again.
const SHOW_PSEUDO: &str = include_str!("../js/contrast-show-pseudo.js");
/// Evaluates the background under the glyphs; it returns a promise.
const MEASURE_PIXELS: &str = include_str!("../js/contrast-measure-pixels.js");

/// The header of the generated CSS file. It names the Node tool, because the
/// file has to stay byte for byte the one the Node tool writes.
pub const HEADER: &str = concat!(
    "/* ---------- Contrast corrections (automatically generated) ----------\n",
    "   Text and surfaces that were below 4.5:1 (3:1 for large text) keep their\n",
    "   hue and are only lightened or darkened until the limit is\n",
    "   reached. Measured on the rendered pixels under the glyphs and generated\n",
    "   with tools/contrast-check.mjs; regenerate after changes to a direction. */\n",
);

/// Number of design variants: `0` to `58`.
pub const VARIANT_COUNT: usize = 59;

/// The viewport of the measurement: 1400 x 1800 pixels, desktop.
pub const VIEWPORT_WIDTH: f64 = 1400.0;
/// The height of the viewport of the measurement.
pub const VIEWPORT_HEIGHT: f64 = 1800.0;
/// The measurement always looks at the first six cards.
pub const CARDS: u32 = 6;
/// How often the page is asked whether it is fitted (one minute in total).
pub const READY_ATTEMPTS: usize = 120;

/// All design variants, `0` to `58`.
pub fn all_variants() -> Vec<String> {
    (0..VARIANT_COUNT)
        .map(|variant| variant.to_string())
        .collect()
}

/// The clip of the two screenshots of a variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The bounding box of all card sides plus four pixels, inside the viewport.
pub fn clip_of(rects: &[[f64; 4]]) -> Clip {
    let left = rects
        .iter()
        .map(|rect| rect[0])
        .fold(f64::INFINITY, f64::min);
    let top = rects
        .iter()
        .map(|rect| rect[1])
        .fold(f64::INFINITY, f64::min);
    let right = rects
        .iter()
        .map(|rect| rect[0] + rect[2])
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = rects
        .iter()
        .map(|rect| rect[1] + rect[3])
        .fold(f64::NEG_INFINITY, f64::max);
    let x = (left - 4.0).floor().max(0.0);
    let y = (top - 4.0).floor().max(0.0);
    Clip {
        x,
        y,
        width: (VIEWPORT_WIDTH - x).min((right + 4.0).ceil() - x),
        height: (VIEWPORT_HEIGHT - y).min((bottom + 4.0).ceil() - y),
    }
}

/// Appends a rule unless the list holds it already.
pub fn push_unique(rules: &mut Vec<String>, rule: &str) {
    if !rules.iter().any(|known| known == rule) {
        rules.push(rule.to_string());
    }
}

/// Options of `gkt contrast`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContrastOptions {
    /// URL of the card page.
    pub url: String,
    /// DevTools port of the Chrome.
    pub port: u16,
    /// Write the correction rules to `out`.
    pub fix: bool,
    /// Design variants to measure.
    pub variants: Vec<String>,
    /// Where the correction rules are written.
    pub out: PathBuf,
    /// Print the measured background colours per finding.
    pub debug: bool,
    /// Report, but never fail.
    pub report_only: bool,
    /// How often the page is asked whether it is fitted.
    pub ready_attempts: usize,
}

/// One screenshot of the card area.
fn screenshot(session: &mut Session, clip: &Clip) -> Result<String, String> {
    let params = Value::Object(vec![
        ("format".to_string(), Value::String("png".to_string())),
        (
            "clip".to_string(),
            Value::Object(vec![
                ("x".to_string(), Value::Number(clip.x)),
                ("y".to_string(), Value::Number(clip.y)),
                ("width".to_string(), Value::Number(clip.width)),
                ("height".to_string(), Value::Number(clip.height)),
                ("scale".to_string(), Value::Number(1.0)),
            ]),
        ),
    ]);
    let answer = session.send("Page.captureScreenshot", params)?;
    answer
        .get("data")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "the screenshot of the page has no data".to_string())
}

/// Measures every variant in a Chrome with remote debugging.
pub fn check(options: &ContrastOptions) -> Result<ContrastReport, String> {
    let mut session = Session::connect(options.port)?;
    session.send("Page.enable", Value::Object(Vec::new()))?;
    session.send("Runtime.enable", Value::Object(Vec::new()))?;
    session.send(
        "Emulation.setDeviceMetricsOverride",
        page::viewport_of(VIEWPORT_WIDTH, VIEWPORT_HEIGHT),
    )?;

    let mut report = ContrastReport {
        lines: Vec::new(),
        manual: Vec::new(),
        rules: Vec::new(),
        with_fix: 0,
        variants: options.variants.len(),
        findings: 0,
    };

    for variant in &options.variants {
        let ready = page::open_fitted_with(
            &mut session,
            &options.url,
            variant,
            CARDS,
            options.ready_attempts,
        )?;
        if !ready {
            report.lines.push(format!("v={variant}: NOT READY"));
            continue;
        }
        session.evaluate("window.scrollTo(0, 0)")?;
        let probe = session.evaluate_json(&format!("({PROBE})()"))?;
        let items = parse_items(&probe)?;
        let rects = card_rects(&probe)?;
        if rects.is_empty() {
            report.lines.push(format!("v={variant}: NO CARD"));
            continue;
        }
        /* The card is photographed twice, once with and once without text. */
        let clip = clip_of(&rects);
        let visible = screenshot(&mut session, &clip)?;
        session.evaluate(&format!("({HIDE_TEXT})()"))?;
        session.evaluate(&format!("({HIDE_PSEUDO})()"))?;
        let hidden = screenshot(&mut session, &clip)?;
        session.evaluate(&format!("({SHOW_TEXT})()"))?;
        session.evaluate(&format!("({SHOW_PSEUDO})()"))?;

        let expression = format!(
            "({MEASURE_PIXELS})({},{},{},{})",
            json::to_string(&Value::String(visible)),
            json::to_string(&Value::String(hidden)),
            number_text(clip.x),
            number_text(clip.y),
        );
        let stats = parse_stats(&session.evaluate_json_awaiting(&expression)?)?;

        let measured = evaluate_variant(variant, &items, &stats, options.debug);
        report.lines.push(measured.line);
        report.manual.extend(measured.manual);
        for rule in &measured.rules {
            push_unique(&mut report.rules, rule);
        }
        if measured.findings > 0 {
            report.with_fix += 1;
        }
        report.findings += measured.findings;
    }

    session.close();
    Ok(report)
}

/// The default file of the correction rules.
pub fn default_out() -> PathBuf {
    Path::new("tools").join(".demo").join("contrast-fix.css")
}

/// One channel of an sRGB colour as linear light.
pub fn srgb(channel: f64) -> f64 {
    let value = channel / 255.0;
    if value <= 0.03928 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance of an sRGB colour.
pub fn luminance(rgb: [f64; 3]) -> f64 {
    0.2126 * srgb(rgb[0]) + 0.7152 * srgb(rgb[1]) + 0.0722 * srgb(rgb[2])
}

/// Contrast ratio of two colours.
pub fn ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
    let x = luminance(a);
    let y = luminance(b);
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `#RRGGBB` in upper case, channels clamped to `0..=255`.
pub fn hex(rgb: [f64; 3]) -> String {
    let mut out = String::with_capacity(7);
    out.push('#');
    for channel in rgb {
        let clamped = channel.round().clamp(0.0, 255.0);
        out.push_str(&format!("{:02X}", clamped as u32));
    }
    out
}

/// Hue, saturation and lightness of a colour, each in `0..=1`.
pub fn rgb_to_hsl(rgb: [f64; 3]) -> [f64; 3] {
    let r = rgb[0] / 255.0;
    let g = rgb[1] / 255.0;
    let b = rgb[2] / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let mut h = 0.0;
    let mut s = 0.0;
    if max != min {
        let d = max - min;
        s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h /= 6.0;
    }
    [h, s, l]
}

/// The colour of an HSL triple, channels rounded to integers.
///
/// The branch between 1/2 and 2/3 multiplies by `q` instead of by 6, exactly
/// like the Node tool; a round trip through HSL is therefore not lossless.
pub fn hsl_to_rgb(hsl: [f64; 3]) -> [f64; 3] {
    let [h, s, l] = hsl;
    let channel = |p: f64, q: f64, mut t: f64| -> f64 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 1.0 / 2.0 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * q;
        }
        p
    };
    if s == 0.0 {
        let grey = (l * 255.0).round();
        return [grey, grey, grey];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    [
        (channel(p, q, h + 1.0 / 3.0) * 255.0).round(),
        (channel(p, q, h) * 255.0).round(),
        (channel(p, q, h - 1.0 / 3.0) * 255.0).round(),
    ]
}

/// The text colour over a background; an opaque text stays as it is.
pub fn blend(foreground: [f64; 3], background: [f64; 3], opacity: f64) -> [f64; 3] {
    if opacity >= 0.999 {
        return foreground;
    }
    [
        foreground[0] * opacity + background[0] * (1.0 - opacity),
        foreground[1] * opacity + background[1] * (1.0 - opacity),
        foreground[2] * opacity + background[2] * (1.0 - opacity),
    ]
}

/// The smallest ratio of a text over all measured backgrounds.
pub fn min_ratio(foreground: [f64; 3], samples: &[[f64; 3]], opacity: f64) -> f64 {
    let mut smallest = f64::INFINITY;
    for sample in samples {
        let value = ratio(blend(foreground, *sample, opacity), *sample);
        if value < smallest {
            smallest = value;
        }
    }
    smallest
}

/// Moves the lightness of a text until it fits every background.
pub fn adjust_text(
    color: [f64; 3],
    samples: &[[f64; 3]],
    opacity: f64,
    target: f64,
    direction: f64,
) -> Option<[f64; 3]> {
    let [h, s, l0] = rgb_to_hsl(color);
    for step in 0..=200 {
        let part = f64::from(step) / 200.0;
        let l = if direction > 0.0 {
            l0 + part * (1.0 - l0)
        } else {
            l0 - part * l0
        };
        let candidate = hsl_to_rgb([h, s, l]);
        if min_ratio(candidate, samples, opacity) >= target {
            return Some(candidate);
        }
    }
    None
}

/// Moves the colour of a carrier away from the text until the text fits.
pub fn adjust_carrier(
    carrier: [f64; 3],
    color: [f64; 3],
    opacity: f64,
    target: f64,
) -> Option<[f64; 3]> {
    let direction = if luminance(color) > 0.5 { -1.0 } else { 1.0 };
    let [h, s, l0] = rgb_to_hsl(carrier);
    for step in 0..=200 {
        let part = f64::from(step) / 200.0;
        let l = if direction > 0.0 {
            l0 + part * (1.0 - l0)
        } else {
            l0 - part * l0
        };
        let candidate = hsl_to_rgb([h, s, l]);
        if ratio(blend(color, candidate, opacity), candidate) >= target {
            return Some(candidate);
        }
    }
    None
}

/// An opaque surface behind a text: the element itself, an ancestor or a
/// pseudo-element of one of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Carrier {
    pub rgb: [f64; 3],
    /// Selector relative to the card; empty for the card itself.
    pub sel: String,
    /// `self`, `card`, `face`, `plate`, `pseudo` or `other`.
    pub kind: String,
}

/// The carrier whose colour matches the measured background.
pub fn pick_carrier(carriers: &[Carrier], background: [f64; 3]) -> Option<&Carrier> {
    let mut best: Option<&Carrier> = None;
    let mut best_distance = f64::INFINITY;
    for carrier in carriers {
        let distance = ((carrier.rgb[0] - background[0]).powi(2)
            + (carrier.rgb[1] - background[1]).powi(2)
            + (carrier.rgb[2] - background[2]).powi(2))
        .sqrt();
        if distance < best_distance {
            best_distance = distance;
            best = Some(carrier);
        }
    }
    if best_distance <= 24.0 { best } else { None }
}

/// One text element of the page with its own text.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// `front`, `back`, `rules` or `rulesback`.
    pub side: String,
    /// Selector relative to the card, siblings told apart by `:nth-child`.
    pub sel: String,
    /// The same selector without `:nth-child`.
    pub group_sel: String,
    /// The first 30 characters of the text.
    pub text: String,
    pub color: [f64; 3],
    /// Opacity of the text including its ancestors.
    pub opacity: f64,
    /// Opacity of the element itself.
    pub own_opacity: f64,
    /// Font size in pixels.
    pub size: f64,
    /// Font weight.
    pub weight: f64,
    pub carriers: Vec<Carrier>,
    /// The colour comes from an inline style.
    pub inline_color: bool,
    /// `::before` or `::after` for text in a pseudo-element, else empty.
    pub pseudo: String,
    /// Elements the group selector matches.
    pub group_all: f64,
    /// Text elements of that group.
    pub group_text: f64,
}

/// The worst and the best background of one item.
#[derive(Debug, Clone, PartialEq)]
pub struct Extreme {
    pub ratio: f64,
    pub bg: [f64; 3],
}

/// What the page measured under the glyphs of one item.
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    /// Glyph pixels.
    pub ink: f64,
    /// Characters that are not visible at all.
    pub invisible: f64,
    /// Background colours under the glyph pixels.
    pub colours: Vec<[f64; 3]>,
    /// Background colours where the two images do not differ.
    pub hidden_colours: Vec<[f64; 3]>,
    /// All backgrounds that count for the item.
    pub samples: Vec<[f64; 3]>,
    pub worst: Option<Extreme>,
    pub best: Option<Extreme>,
}

/// Splits a declaration into its properties.
pub fn parse_decl(declaration: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for part in declaration.split(';') {
        if part.trim().is_empty() {
            continue;
        }
        match part.find(':') {
            Some(position) => entries.push((
                part[..position].trim().to_string(),
                part[position + 1..].trim().to_string(),
            )),
            // Without a colon JavaScript cuts the last character off the name
            // and keeps the whole part as the value.
            None => {
                let last = part
                    .chars()
                    .last()
                    .map(|character| part.len() - character.len_utf8())
                    .unwrap_or(0);
                entries.push((part[..last].trim().to_string(), part.trim().to_string()));
            }
        }
    }
    entries
}

/// Joins properties into one declaration.
pub fn decl_of(entries: &[(String, String)]) -> String {
    entries
        .iter()
        .map(|(key, value)| format!("{key}:{value};"))
        .collect::<Vec<String>>()
        .join(" ")
}

/// Two decimals, rounded the way `Number.prototype.toFixed(2)` rounds.
pub fn to_fixed2(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    // An exact tie is a multiple of 1/200 with an odd numerator, and that is
    // exactly an odd multiple of 1/8. V8 rounds it away from zero, while Rust
    // would round it to the even hundredth.
    let eighths = value * 8.0;
    let tie = eighths.abs() < 9.0e15 && eighths.fract() == 0.0 && (eighths as i64) % 2 != 0;
    if tie {
        let hundredths = value * 100.0;
        let rounded = if value >= 0.0 {
            hundredths.floor() + 1.0
        } else {
            hundredths.ceil() - 1.0
        };
        return format!("{:.2}", rounded / 100.0);
    }
    format!("{value:.2}")
}

/// A number as JavaScript prints it.
pub fn number_text(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    format!("{value}")
}

/// The selector of one of the four card sides; empty for an unknown side.
pub fn side_selector(side: &str) -> &'static str {
    match side {
        "front" => ".card:not(.back):not(.rules)",
        "back" => ".card.back:not(.rules)",
        "rules" => ".card.rules:not(.back)",
        "rulesback" => ".card.back.rules",
        _ => "",
    }
}

/// The selector of the body of one variant.
pub fn scope_of(variant: &str) -> String {
    if variant == "0" {
        "body:not([data-v])".to_string()
    } else {
        format!("body[data-v=\"{variant}\"]")
    }
}

/// The fields every item of a probe has.
const ITEM_FIELDS: [&str; 14] = [
    "side",
    "sel",
    "groupSel",
    "text",
    "color",
    "opacity",
    "ownOpacity",
    "size",
    "weight",
    "carriers",
    "inlineColor",
    "pseudo",
    "groupAll",
    "groupText",
];

fn field<'a>(value: &'a Value, key: &str) -> Result<&'a Value, String> {
    value
        .get(key)
        .ok_or_else(|| format!("the data of the page has no field '{key}'"))
}

fn number(value: &Value, key: &str) -> Result<f64, String> {
    field(value, key)?
        .as_f64()
        .ok_or_else(|| format!("the field '{key}' is not a number"))
}

fn text(value: &Value, key: &str) -> Result<String, String> {
    field(value, key)?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("the field '{key}' is not a string"))
}

fn flag(value: &Value, key: &str) -> Result<bool, String> {
    field(value, key)?
        .as_bool()
        .ok_or_else(|| format!("the field '{key}' is not a boolean"))
}

/// A colour of three channels.
fn colour(value: &Value) -> Result<[f64; 3], String> {
    let Some(channels) = value.as_array() else {
        return Err("a colour is not a list".to_string());
    };
    if channels.len() != 3 {
        return Err("a colour does not have three channels".to_string());
    }
    let mut out = [0.0; 3];
    for (index, channel) in channels.iter().enumerate() {
        out[index] = channel
            .as_f64()
            .ok_or_else(|| "a channel of a colour is not a number".to_string())?;
    }
    Ok(out)
}

fn colour_field(value: &Value, key: &str) -> Result<[f64; 3], String> {
    colour(field(value, key)?).map_err(|error| format!("the field '{key}': {error}"))
}

fn colour_list(value: &Value, key: &str) -> Result<Vec<[f64; 3]>, String> {
    let Some(items) = field(value, key)?.as_array() else {
        return Err(format!("the field '{key}' is not a list of colours"));
    };
    items.iter().map(colour).collect()
}

/// The text elements of a probe of the page.
pub fn parse_items(value: &Value) -> Result<Vec<Item>, String> {
    let Some(items) = field(value, "items")?.as_array() else {
        return Err("the items of the probe are not a list".to_string());
    };
    items.iter().map(parse_item).collect()
}

fn parse_item(value: &Value) -> Result<Item, String> {
    let missing: Vec<&str> = ITEM_FIELDS
        .iter()
        .copied()
        .filter(|key| value.get(key).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "an item of the probe has no field {}",
            missing.join(", ")
        ));
    }
    let side = text(value, "side")?;
    if side_selector(&side).is_empty() {
        return Err(format!("the probe names the unknown card side '{side}'"));
    }
    let Some(carriers) = field(value, "carriers")?.as_array() else {
        return Err("the field 'carriers' is not a list".to_string());
    };
    let mut parsed = Vec::with_capacity(carriers.len());
    for carrier in carriers {
        parsed.push(Carrier {
            rgb: colour_field(carrier, "rgb")?,
            sel: text(carrier, "sel")?,
            kind: text(carrier, "kind")?,
        });
    }
    Ok(Item {
        side,
        sel: text(value, "sel")?,
        group_sel: text(value, "groupSel")?,
        text: text(value, "text")?,
        color: colour_field(value, "color")?,
        opacity: number(value, "opacity")?,
        own_opacity: number(value, "ownOpacity")?,
        size: number(value, "size")?,
        weight: number(value, "weight")?,
        carriers: parsed,
        inline_color: flag(value, "inlineColor")?,
        pseudo: text(value, "pseudo")?,
        group_all: number(value, "groupAll")?,
        group_text: number(value, "groupText")?,
    })
}

/// The measurements of a variant; `None` stands for the `null` of the page.
pub fn parse_stats(value: &Value) -> Result<Vec<Option<Stats>>, String> {
    let Some(items) = value.as_array() else {
        return Err("the measurement of the page is not a list".to_string());
    };
    items
        .iter()
        .map(|item| {
            if item.is_null() {
                Ok(None)
            } else {
                parse_one_stats(item).map(Some)
            }
        })
        .collect()
}

fn parse_extreme(value: &Value, key: &str) -> Result<Option<Extreme>, String> {
    let entry = field(value, key)?;
    if entry.is_null() {
        return Ok(None);
    }
    Ok(Some(Extreme {
        ratio: number(entry, "ratio")?,
        bg: colour_field(entry, "bg")?,
    }))
}

fn parse_one_stats(value: &Value) -> Result<Stats, String> {
    if value.as_object().is_none() {
        return Err("a measurement of the page is not an object".to_string());
    }
    Ok(Stats {
        ink: number(value, "ink")?,
        invisible: number(value, "invisible")?,
        colours: colour_list(value, "colours")?,
        hidden_colours: colour_list(value, "hiddenColours")?,
        samples: colour_list(value, "samples")?,
        worst: parse_extreme(value, "worst")?,
        best: parse_extreme(value, "best")?,
    })
}

/// The rectangles of the card sides of a probe.
pub fn card_rects(value: &Value) -> Result<Vec<[f64; 4]>, String> {
    let Some(sides) = field(value, "cards")?.as_object() else {
        return Err("the cards of the probe are not an object".to_string());
    };
    let mut rects = Vec::with_capacity(sides.len());
    for (_, rect) in sides {
        let Some(numbers) = rect.as_array() else {
            return Err("a card rectangle is not a list".to_string());
        };
        if numbers.len() != 4 {
            return Err("a card rectangle does not have four numbers".to_string());
        }
        let mut out = [0.0; 4];
        for (index, number) in numbers.iter().enumerate() {
            out[index] = number
                .as_f64()
                .ok_or_else(|| "a card rectangle has a value that is not a number".to_string())?;
        }
        rects.push(out);
    }
    Ok(rects)
}

/// What one variant contributes to the report.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantReport {
    /// The line of the variant, findings included.
    pub line: String,
    /// One line per finding.
    pub bad: Vec<String>,
    /// The findings that have to be decided by hand.
    pub manual: Vec<String>,
    /// The correction rules of the variant.
    pub rules: Vec<String>,
    /// Number of findings.
    pub findings: usize,
}

/// The correction of one finding while it is searched.
#[derive(Debug, Default)]
struct Fix {
    sel: Option<String>,
    decl: Option<String>,
    how: String,
    after: Option<f64>,
    carrier_rgb: Option<[f64; 3]>,
    new_rgb: Option<[f64; 3]>,
}

/// One text below the limit.
#[derive(Debug)]
struct Finding {
    /// Index of the item in the list of the page.
    item: usize,
    /// The measured ratio.
    cur: f64,
    /// The note about invisible characters.
    inv: String,
    sel: Option<String>,
    decl: Option<String>,
    how: String,
    after: Option<f64>,
    samples: Vec<[f64; 3]>,
    carrier_rgb: Option<[f64; 3]>,
    new_rgb: Option<[f64; 3]>,
    conflict: Option<String>,
    blocked: String,
    grouped: bool,
}

/// `true` for every value JavaScript treats as set, `false` for `0` and `NaN`.
fn truthy(value: f64) -> bool {
    value != 0.0 && !value.is_nan()
}

/// Tries to correct the carrier of a text; `fixed` says whether the text is
/// already corrected.
#[allow(clippy::too_many_arguments)]
fn try_carrier(
    fix: &mut Fix,
    fixed: bool,
    carrier: Option<&Carrier>,
    kinds: &[&str],
    item: &Item,
    scope: &str,
    target: f64,
) -> bool {
    if fixed {
        return true;
    }
    let Some(carrier) = carrier else {
        return false;
    };
    if !kinds.contains(&carrier.kind.as_str()) {
        return false;
    }
    let Some(colour) = adjust_carrier(carrier.rgb, item.color, item.opacity, target) else {
        return false;
    };
    fix.how = format!(
        "Carrier {}",
        if carrier.sel.is_empty() {
            "Card"
        } else {
            carrier.sel.as_str()
        }
    );
    fix.after = Some(ratio(blend(item.color, colour, item.opacity), colour));
    fix.sel = Some(format!(
        "{scope} {}{}",
        side_selector(&item.side),
        if carrier.sel.is_empty() {
            String::new()
        } else {
            format!(" {}", carrier.sel)
        }
    ));
    fix.decl = Some(format!("background-color:{};", hex(colour)));
    fix.carrier_rgb = Some(carrier.rgb);
    fix.new_rgb = Some(colour);
    true
}

/// Turns the measurements of one variant into findings and rules.
pub fn evaluate_variant(
    variant: &str,
    items: &[Item],
    stats: &[Option<Stats>],
    debug: bool,
) -> VariantReport {
    let scope = scope_of(variant);
    let mut findings: Vec<Finding> = Vec::new();

    for (index, item) in items.iter().enumerate() {
        let Some(Some(measured)) = stats.get(index) else {
            continue;
        };
        let Some(worst) = &measured.worst else {
            continue;
        };
        let large = item.size >= 24.0 || (item.size >= 18.66 && item.weight >= 700.0);
        let need = if large { 3.0 } else { 4.5 };
        let cur = worst.ratio;
        if cur >= need {
            continue;
        }
        let target = need + 0.1;
        let samples = measured.samples.clone();
        let direction = if luminance(worst.bg) > luminance(item.color) {
            -1.0
        } else {
            1.0
        };
        let element = format!("{scope} {} {}", side_selector(&item.side), item.sel);
        let inv = if truthy(measured.invisible) {
            format!(
                "  [{} characters invisible]",
                number_text(measured.invisible)
            )
        } else {
            String::new()
        };
        /* Pseudo text and inline colour values are only reported. */
        let blocked = if !item.pseudo.is_empty() {
            "Text in pseudo-element".to_string()
        } else if item.inline_color {
            "Inline colour value (deck.js)".to_string()
        } else {
            String::new()
        };

        let mut fix = Fix::default();
        if blocked.is_empty() {
            let mut fixed = false;
            if let Some(colour) = adjust_text(item.color, &samples, item.opacity, target, direction)
            {
                fix.how = "Text".to_string();
                fix.after = Some(min_ratio(colour, &samples, item.opacity));
                fix.sel = Some(element.clone());
                fix.decl = Some(format!("color:{};", hex(colour)));
                fixed = true;
            }
            if !fixed && item.own_opacity < 0.999 {
                /* Translucent means only: the own opacity falls away. The
                opacity of the ancestors stays, otherwise the prediction
                would be too optimistic. */
                let ancestors = if item.own_opacity > 0.0 {
                    (item.opacity / item.own_opacity).min(1.0)
                } else {
                    1.0
                };
                if let Some(colour) =
                    adjust_text(item.color, &samples, ancestors, target, direction)
                {
                    fix.how = "Text, translucent".to_string();
                    fix.after = Some(min_ratio(colour, &samples, ancestors));
                    fix.sel = Some(element.clone());
                    fix.decl = Some(format!("color:{}; opacity:1;", hex(colour)));
                    fixed = true;
                }
            }
            /* Order: text in its own direction, translucent text, then the
            carrier, if it is the surface the text stands on (chip, plate,
            own surface). Only after that the opposite direction for the
            text and finally a decorative pseudo-element. */
            let carrier = pick_carrier(&item.carriers, worst.bg);
            fixed = try_carrier(
                &mut fix,
                fixed,
                carrier,
                &["self", "plate", "other"],
                item,
                &scope,
                target,
            );
            if !fixed {
                if let Some(colour) =
                    adjust_text(item.color, &samples, item.opacity, target, -direction)
                {
                    fix.how = "Text, opposite direction".to_string();
                    fix.after = Some(min_ratio(colour, &samples, item.opacity));
                    fix.sel = Some(element.clone());
                    fix.decl = Some(format!("color:{};", hex(colour)));
                    fixed = true;
                }
            }
            try_carrier(&mut fix, fixed, carrier, &["pseudo"], item, &scope, target);
        }

        findings.push(Finding {
            item: index,
            cur,
            inv,
            sel: fix.sel,
            decl: fix.decl,
            how: fix.how,
            after: fix.after,
            samples,
            carrier_rgb: fix.carrier_rgb,
            new_rgb: fix.new_rgb,
            conflict: None,
            blocked,
            grouped: false,
        });
    }

    resolve_conflicts(&mut findings, items);
    let (final_rules, sel_findings) = collect_rules(&findings);
    let group_rules = group_rules(&mut findings, items, &final_rules, &scope);

    let mut bad: Vec<String> = Vec::new();
    let mut manual: Vec<String> = Vec::new();
    for finding in &findings {
        let item = &items[finding.item];
        let label = format!("  {} {}  {}", item.side, item.sel, to_fixed2(finding.cur));
        if finding.sel.is_none() {
            let why = if !finding.blocked.is_empty() {
                finding.blocked.clone()
            } else if let Some(conflict) = finding.conflict.as_deref().filter(|c| !c.is_empty()) {
                format!("Conflict at {conflict}")
            } else if !item.carriers.is_empty() {
                let names: Vec<String> = item
                    .carriers
                    .iter()
                    .map(|carrier| {
                        if carrier.sel.is_empty() {
                            "Card".to_string()
                        } else {
                            carrier.sel.clone()
                        }
                    })
                    .collect();
                format!("Carrier {}", names.join(", "))
            } else {
                "no carrier".to_string()
            };
            manual.push(format!(
                "v={variant} {} {}  {}:1  {why}{}  ({})",
                item.side,
                item.sel,
                to_fixed2(finding.cur),
                finding.inv,
                item.text
            ));
            bad.push(format!("{label} -> MANUAL{}  ({})", finding.inv, item.text));
        } else {
            bad.push(format!(
                "{label} -> {}  [{}{}]{}  ({})",
                to_fixed2(finding.after.unwrap_or(f64::NAN)),
                finding.how,
                if finding.grouped { ", group" } else { "" },
                finding.inv,
                item.text
            ));
        }
        if debug {
            let backgrounds: Vec<String> = finding
                .samples
                .iter()
                .take(8)
                .map(|sample| {
                    format!(
                        "{} {}",
                        hex(*sample),
                        to_fixed2(ratio(blend(item.color, *sample, item.opacity), *sample))
                    )
                })
                .collect();
            bad.push(format!("    Background: {}", backgrounds.join("  ")));
        }
    }

    let mut rules: Vec<String> = Vec::new();
    for (position, (sel, declarations)) in final_rules.iter().enumerate() {
        if sel_findings[position]
            .iter()
            .all(|index| findings[*index].grouped)
        {
            continue;
        }
        rules.push(format!("{sel}{{ {} }}", decl_of(declarations)));
    }
    rules.extend(group_rules);

    let line = if bad.is_empty() {
        format!("v={variant}: {} corrections", findings.len())
    } else {
        format!(
            "v={variant}: {} corrections\n{}",
            findings.len(),
            bad.join("\n")
        )
    };

    VariantReport {
        line,
        bad,
        manual,
        rules,
        findings: findings.len(),
    }
}

/// Conflicts: the same property on the same selector with different values.
/// Several places that want to shift the same carrier in the same direction
/// get the strongest change.
fn resolve_conflicts(findings: &mut [Finding], items: &[Item]) {
    let mut groups: Vec<(String, Vec<(usize, String)>)> = Vec::new();
    for (index, finding) in findings.iter().enumerate() {
        let (Some(sel), Some(decl)) = (&finding.sel, &finding.decl) else {
            continue;
        };
        for (key, value) in parse_decl(decl) {
            let group_key = format!("{sel}|{key}");
            let existing = groups.iter().position(|(known, _)| *known == group_key);
            match existing {
                Some(position) => groups[position].1.push((index, value)),
                None => groups.push((group_key, vec![(index, value)])),
            }
        }
    }

    for (_, entries) in &groups {
        if entries
            .iter()
            .all(|(index, _)| findings[*index].sel.is_none())
        {
            continue;
        }
        let first = &entries[0].1;
        if entries.iter().all(|(_, value)| value == first) {
            continue;
        }
        let members: Vec<usize> = entries.iter().map(|(index, _)| *index).collect();
        let all_carrier = members.iter().all(|index| {
            findings[*index].carrier_rgb.is_some() && findings[*index].new_rgb.is_some()
        });
        let mut directions: Vec<i32> = Vec::new();
        for index in &members {
            if let (Some(new), Some(old)) = (findings[*index].new_rgb, findings[*index].carrier_rgb)
            {
                let direction = if luminance(new) < luminance(old) {
                    -1
                } else {
                    1
                };
                if !directions.contains(&direction) {
                    directions.push(direction);
                }
            }
        }
        if all_carrier && directions.len() == 1 {
            let deltas: Vec<f64> = members
                .iter()
                .map(
                    |index| match (findings[*index].new_rgb, findings[*index].carrier_rgb) {
                        (Some(new), Some(old)) => (luminance(new) - luminance(old)).abs(),
                        _ => 0.0,
                    },
                )
                .collect();
            let mut best = 0usize;
            for position in 1..members.len() {
                if deltas[position] > deltas[best] {
                    best = position;
                }
            }
            let Some(strongest) = findings[members[best]].new_rgb else {
                continue;
            };
            for index in &members {
                let item = &items[findings[*index].item];
                findings[*index].new_rgb = Some(strongest);
                findings[*index].decl = Some(format!("background-color:{};", hex(strongest)));
                findings[*index].after =
                    Some(ratio(blend(item.color, strongest, item.opacity), strongest));
            }
        } else {
            for index in &members {
                findings[*index].conflict = findings[*index].sel.clone();
                findings[*index].sel = None;
                findings[*index].decl = None;
            }
        }
    }
}

/// The rules per selector and the findings that belong to each of them.
type RuleSet = (Vec<(String, Vec<(String, String)>)>, Vec<Vec<usize>>);

/// Summarises the rules per selector: the properties in the order of their
/// first appearance, a later value wins.
fn collect_rules(findings: &[Finding]) -> RuleSet {
    let mut rules: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut members: Vec<Vec<usize>> = Vec::new();
    for (index, finding) in findings.iter().enumerate() {
        let (Some(sel), Some(decl)) = (&finding.sel, &finding.decl) else {
            continue;
        };
        let existing = rules.iter().position(|(known, _)| known == sel);
        let position = match existing {
            Some(position) => position,
            None => {
                rules.push((sel.clone(), Vec::new()));
                members.push(Vec::new());
                rules.len() - 1
            }
        };
        members[position].push(index);
        for (key, value) in parse_decl(decl) {
            let known = rules[position].1.iter().position(|(name, _)| *name == key);
            match known {
                Some(entry) => rules[position].1[entry].1 = value,
                None => rules[position].1.push((key, value)),
            }
        }
    }
    (rules, members)
}

/// Groups: only if the group selector matches exactly the text elements of
/// the group and all of them need the same declaration, one rule applies to
/// all.
fn group_rules(
    findings: &mut [Finding],
    items: &[Item],
    final_rules: &[(String, Vec<(String, String)>)],
    scope: &str,
) -> Vec<String> {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (index, finding) in findings.iter().enumerate() {
        let item = &items[finding.item];
        if finding.sel.is_none() || item.group_sel.is_empty() {
            continue;
        }
        let key = format!("{}|{}", item.side, item.group_sel);
        let existing = groups.iter().position(|(known, _)| *known == key);
        match existing {
            Some(position) => groups[position].1.push(index),
            None => groups.push((key, vec![index])),
        }
    }

    let mut rules = Vec::new();
    for (_, members) in &groups {
        let first_item = &items[findings[members[0]].item];
        if first_item.group_all != first_item.group_text
            || members.len() as f64 != first_item.group_text
        {
            continue;
        }
        let mut declarations: Vec<String> = Vec::new();
        for index in members {
            let Some(sel) = findings[*index].sel.as_ref() else {
                declarations.push(String::new());
                continue;
            };
            match final_rules.iter().position(|(known, _)| known == sel) {
                Some(position) => declarations.push(decl_of(&final_rules[position].1)),
                None => declarations.push(String::new()),
            }
        }
        if declarations.iter().any(|value| value != &declarations[0]) {
            continue;
        }
        let group_selector = format!(
            "{scope} {} {}",
            side_selector(&first_item.side),
            first_item.group_sel
        );
        if final_rules
            .iter()
            .any(|(known, _)| *known == group_selector)
        {
            continue;
        }
        rules.push(format!("{group_selector}{{ {} }}", declarations[0]));
        for index in members {
            findings[*index].grouped = true;
        }
    }
    rules
}

/// The report of a run over several variants.
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastReport {
    /// One line per variant.
    pub lines: Vec<String>,
    /// The findings that have to be decided by hand.
    pub manual: Vec<String>,
    /// The correction rules, without duplicates.
    pub rules: Vec<String>,
    /// Variants with at least one finding.
    pub with_fix: usize,
    /// Variants that were measured.
    pub variants: usize,
    /// Findings over all variants.
    pub findings: usize,
}

impl ContrastReport {
    /// What the Node tool prints in the mode `measure`.
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.lines.join("\n"));
        out.push('\n');
        out.push_str(&format!(
            "\nVariants with corrections: {} of {}\n",
            self.with_fix, self.variants
        ));
        if !self.manual.is_empty() {
            out.push_str(&format!(
                "Manually to decide: {}\n  {}\n",
                self.manual.len(),
                self.manual.join("\n  ")
            ));
        }
        out
    }

    /// The content of the CSS file of the mode `fix`.
    pub fn css(&self) -> String {
        format!("{HEADER}{}\n", self.rules.join("\n"))
    }

    /// Writes the CSS file; a missing folder is created.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
            }
        }
        fs::write(path, self.css())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    }

    /// `1` when there are findings and they count, `0` otherwise.
    pub fn exit_code(&self, report_only: bool) -> i32 {
        if self.findings > 0 && !report_only {
            1
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use gkt_core::json;

    const WHITE: [f64; 3] = [255.0, 255.0, 255.0];
    const BLACK: [f64; 3] = [0.0, 0.0, 0.0];

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    fn close3(a: [f64; 3], b: [f64; 3]) -> bool {
        close(a[0], b[0]) && close(a[1], b[1]) && close(a[2], b[2])
    }

    // -- colour maths, values of the Node tool ---------------------------

    #[test]
    fn hex_clamps_and_rounds_the_channels() {
        assert_eq!(hex(BLACK), "#000000");
        assert_eq!(hex(WHITE), "#FFFFFF");
        assert_eq!(hex([-5.0, 300.0, 12.5]), "#00FF0D");
        assert_eq!(hex([18.0, 52.0, 86.0]), "#123456");
        assert_eq!(hex([1.4, 2.5, 3.5]), "#010304");
    }

    #[test]
    fn the_luminance_of_the_reference_colours() {
        assert_eq!(luminance(WHITE), 1.0);
        assert_eq!(luminance(BLACK), 0.0);
        assert!(close(
            luminance([18.0, 52.0, 86.0]),
            0.032_564_668_847_759_73
        ));
        assert!(close(
            luminance([200.0, 30.0, 30.0]),
            0.133_016_441_301_570_75
        ));
    }

    #[test]
    fn the_ratio_of_black_on_white_is_twenty_one() {
        assert_eq!(ratio(WHITE, BLACK), 21.0);
        assert_eq!(ratio(BLACK, BLACK), 1.0);
        assert!(close(
            ratio([18.0, 52.0, 86.0], WHITE),
            12.717_304_079_982_272
        ));
        assert!(close(
            ratio([120.0, 120.0, 120.0], WHITE),
            4.415_089_522_426_074
        ));
    }

    #[test]
    fn hsl_of_the_reference_colours() {
        assert!(close3(
            rgb_to_hsl([18.0, 52.0, 86.0]),
            [
                0.583_333_333_333_333_4,
                0.653_846_153_846_154,
                0.203_921_568_627_450_98
            ]
        ));
        assert!(close3(rgb_to_hsl(WHITE), [0.0, 0.0, 1.0]));
        assert!(close3(rgb_to_hsl(BLACK), [0.0, 0.0, 0.0]));
        assert!(close3(
            rgb_to_hsl([200.0, 30.0, 30.0]),
            [0.0, 0.739_130_434_782_608_6, 0.450_980_392_156_862_75]
        ));
        assert!(close3(
            rgb_to_hsl([128.0, 128.0, 128.0]),
            [0.0, 0.0, 0.501_960_784_313_725_5]
        ));
    }

    #[test]
    fn hsl_to_rgb_uses_the_formula_of_the_node_tool() {
        // The branch between 1/2 and 2/3 multiplies by q, not by 6; the port
        // keeps that, because the generated rules depend on it.
        assert_eq!(hsl_to_rgb([0.6, 0.65, 0.2]), [18.0, 19.0, 84.0]);
        assert_eq!(hsl_to_rgb([0.0, 0.0, 0.5]), [128.0, 128.0, 128.0]);
        assert_eq!(hsl_to_rgb([1.0, 1.0, 1.0]), [255.0, 255.0, 255.0]);
        assert_eq!(hsl_to_rgb([0.25, 0.5, 0.75]), [164.0, 223.0, 159.0]);
        // A round trip is not lossless for every colour.
        assert_eq!(
            hsl_to_rgb(rgb_to_hsl([18.0, 52.0, 86.0])),
            [18.0, 20.0, 86.0]
        );
    }

    #[test]
    fn only_a_translucent_text_is_blended() {
        assert_eq!(blend([18.0, 52.0, 86.0], WHITE, 1.0), [18.0, 52.0, 86.0]);
        assert_eq!(blend([18.0, 52.0, 86.0], WHITE, 0.999), [18.0, 52.0, 86.0]);
        assert!(close3(
            blend([18.0, 52.0, 86.0], WHITE, 0.5),
            [136.5, 153.5, 170.5]
        ));
    }

    #[test]
    fn the_worst_sample_decides_the_minimum_ratio() {
        let samples = [WHITE, [240.0, 240.0, 240.0]];
        assert!(close(
            min_ratio([18.0, 52.0, 86.0], &samples, 1.0),
            11.159_338_880_141_311
        ));
        assert!(close(
            min_ratio([18.0, 52.0, 86.0], &samples, 0.5),
            2.803_128_804_670_124_4
        ));
        assert!(min_ratio([18.0, 52.0, 86.0], &[], 1.0).is_infinite());
    }

    #[test]
    fn a_text_is_darkened_until_it_fits_every_background() {
        let samples = [WHITE];
        let fixed = adjust_text([120.0, 130.0, 140.0], &samples, 1.0, 4.6, -1.0).expect("a fix");
        assert_eq!(fixed, [114.0, 115.0, 134.0]);
        assert_eq!(hex(fixed), "#727386");
        assert!(min_ratio(fixed, &samples, 1.0) >= 4.6);
    }

    #[test]
    fn a_text_that_cannot_reach_the_target_stays_unfixed() {
        let samples = [WHITE, [240.0, 240.0, 240.0]];
        assert_eq!(
            adjust_text([120.0, 130.0, 140.0], &samples, 1.0, 4.6, 1.0),
            None
        );
        assert_eq!(
            adjust_text([250.0, 250.0, 250.0], &samples, 1.0, 4.6, 1.0),
            None
        );
    }

    #[test]
    fn a_translucent_text_is_adjusted_with_its_opacity() {
        // One background: the text is darkened until the blended colour fits.
        assert_eq!(
            adjust_text([18.0, 52.0, 86.0], &[WHITE], 0.6, 4.6, -1.0),
            Some([18.0, 19.0, 84.0])
        );
        // Two backgrounds: the darker one decides, so the text goes further.
        let samples = [WHITE, [240.0, 240.0, 240.0]];
        let fixed = adjust_text([18.0, 52.0, 86.0], &samples, 0.6, 4.6, -1.0).expect("a fix");
        assert_eq!(fixed, [14.0, 16.0, 69.0]);
        assert!(min_ratio(fixed, &samples, 0.6) >= 4.6);
    }

    #[test]
    fn the_carrier_moves_away_from_the_text() {
        // Already far enough: the carrier stays as it is.
        assert_eq!(
            adjust_carrier([250.0, 250.0, 250.0], [18.0, 52.0, 86.0], 1.0, 4.6),
            Some([250.0, 250.0, 250.0])
        );
        assert_eq!(
            adjust_carrier([10.0, 10.0, 10.0], [250.0, 250.0, 250.0], 1.0, 4.6),
            Some([10.0, 10.0, 10.0])
        );
        // White on white: the carrier is darkened until the text fits.
        assert_eq!(
            adjust_carrier([250.0, 250.0, 250.0], [250.0, 250.0, 250.0], 1.0, 4.6),
            Some([114.0, 114.0, 114.0])
        );
    }

    #[test]
    fn the_nearest_carrier_within_24_is_chosen() {
        let carriers = vec![
            Carrier {
                rgb: [10.0, 10.0, 10.0],
                sel: ".a".to_string(),
                kind: "plate".to_string(),
            },
            Carrier {
                rgb: [10.0, 10.0, 20.0],
                sel: ".b".to_string(),
                kind: "plate".to_string(),
            },
        ];
        let picked = pick_carrier(&carriers, [10.0, 10.0, 22.0]).expect("a carrier");
        assert_eq!(picked.sel, ".b");
        assert_eq!(pick_carrier(&carriers, [100.0, 100.0, 100.0]), None);
        assert_eq!(pick_carrier(&[], [10.0, 10.0, 10.0]), None);
    }

    #[test]
    fn a_declaration_is_split_into_its_properties() {
        assert_eq!(
            parse_decl("color:#123456; opacity:1;"),
            vec![
                ("color".to_string(), "#123456".to_string()),
                ("opacity".to_string(), "1".to_string()),
            ]
        );
        assert_eq!(
            parse_decl("background-color:#FFFFFF;"),
            vec![("background-color".to_string(), "#FFFFFF".to_string())]
        );
        assert!(parse_decl("").is_empty());
        assert!(parse_decl(" ; ").is_empty());
    }

    #[test]
    fn the_properties_are_joined_into_one_declaration() {
        let entries = vec![
            ("color".to_string(), "#123456".to_string()),
            ("opacity".to_string(), "1".to_string()),
        ];
        assert_eq!(decl_of(&entries), "color:#123456; opacity:1;");
        assert_eq!(decl_of(&[]), "");
    }

    #[test]
    fn two_decimals_round_like_the_node_tool() {
        for (value, expected) in [
            (4.5, "4.50"),
            (1.005, "1.00"),
            (0.125, "0.13"),
            (2.625, "2.63"),
            (-1.125, "-1.13"),
            (-0.125, "-0.13"),
            (-4.875, "-4.88"),
            (0.875, "0.88"),
            (4.4449, "4.44"),
            (4.445, "4.45"),
            (0.005, "0.01"),
            (1.115, "1.11"),
            (8.575, "8.57"),
            (21.0, "21.00"),
            (1.0, "1.00"),
            (3.0, "3.00"),
            (0.0, "0.00"),
            (-0.004, "-0.00"),
        ] {
            assert_eq!(to_fixed2(value), expected, "toFixed(2) of {value}");
        }
    }

    #[test]
    fn a_number_is_printed_like_javascript_prints_it() {
        assert_eq!(number_text(3.0), "3");
        assert_eq!(number_text(0.0), "0");
        assert_eq!(number_text(12.0), "12");
        assert_eq!(number_text(f64::NAN), "NaN");
    }

    #[test]
    fn the_scope_and_the_side_selectors() {
        assert_eq!(scope_of("0"), "body:not([data-v])");
        assert_eq!(scope_of("58"), "body[data-v=\"58\"]");
        assert_eq!(side_selector("front"), ".card:not(.back):not(.rules)");
        assert_eq!(side_selector("back"), ".card.back:not(.rules)");
        assert_eq!(side_selector("rules"), ".card.rules:not(.back)");
        assert_eq!(side_selector("rulesback"), ".card.back.rules");
    }

    // -- the data of the page -------------------------------------------

    const PROBE: &str = r#"{
        "items": [{
            "side": "front",
            "sel": ".q",
            "groupSel": ".q",
            "text": "Frage",
            "color": [120, 130, 140],
            "opacity": 1,
            "ownOpacity": 1,
            "size": 16,
            "weight": 400,
            "chars": [[1, 2, 3, 4]],
            "subRects": [],
            "carriers": [{"rgb": [255, 255, 255], "sel": "", "kind": "card"}],
            "inlineColor": false,
            "pseudo": "",
            "groupAll": 1,
            "groupText": 1
        }],
        "cards": {"front": [10, 20, 300, 400], "back": [320, 20, 300, 400]}
    }"#;

    #[test]
    fn the_items_of_the_page_are_parsed() {
        let probe = json::parse(PROBE).expect("probe");
        let items = parse_items(&probe).expect("items");
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.side, "front");
        assert_eq!(item.sel, ".q");
        assert_eq!(item.group_sel, ".q");
        assert_eq!(item.text, "Frage");
        assert_eq!(item.color, [120.0, 130.0, 140.0]);
        assert_eq!(item.opacity, 1.0);
        assert_eq!(item.own_opacity, 1.0);
        assert_eq!(item.size, 16.0);
        assert_eq!(item.weight, 400.0);
        assert!(!item.inline_color);
        assert_eq!(item.pseudo, "");
        assert_eq!(item.group_all, 1.0);
        assert_eq!(item.group_text, 1.0);
        assert_eq!(
            item.carriers,
            vec![Carrier {
                rgb: [255.0, 255.0, 255.0],
                sel: String::new(),
                kind: "card".to_string(),
            }]
        );
    }

    #[test]
    fn a_probe_without_the_expected_fields_is_an_error() {
        assert!(parse_items(&json::parse("{}").expect("json")).is_err());
        assert!(parse_items(&json::parse(r#"{"items":{}}"#).expect("json")).is_err());
        let without_color = json::parse(r#"{"items":[{"side":"front"}]}"#).expect("json");
        let error = parse_items(&without_color).expect_err("no colour");
        assert!(error.contains("color"), "{error}");
        let unknown_side = json::parse(
            r#"{"items":[{"side":"left","sel":".q","groupSel":".q","text":"x",
                "color":[1,2,3],"opacity":1,"ownOpacity":1,"size":16,"weight":400,
                "carriers":[],"inlineColor":false,"pseudo":"","groupAll":1,"groupText":1}]}"#,
        )
        .expect("json");
        let error = parse_items(&unknown_side).expect_err("unknown side");
        assert!(error.contains("left"), "{error}");
    }

    #[test]
    fn the_measurements_of_the_page_are_parsed() {
        let value = json::parse(
            r#"[null, {"ink": 120, "invisible": 3, "colours": [[255,255,255]],
                "hiddenColours": [[240,240,240]], "samples": [[255,255,255],[240,240,240]],
                "worst": {"ratio": 3.91, "bg": [255,255,255]},
                "best": {"ratio": 4.2, "bg": [240,240,240]}}]"#,
        )
        .expect("json");
        let stats = parse_stats(&value).expect("stats");
        assert_eq!(stats.len(), 2);
        assert!(stats[0].is_none());
        let measured = stats[1].as_ref().expect("a measurement");
        assert_eq!(measured.ink, 120.0);
        assert_eq!(measured.invisible, 3.0);
        assert_eq!(measured.colours, vec![WHITE]);
        assert_eq!(measured.hidden_colours, vec![[240.0, 240.0, 240.0]]);
        assert_eq!(measured.samples.len(), 2);
        assert_eq!(
            measured.worst,
            Some(Extreme {
                ratio: 3.91,
                bg: WHITE
            })
        );
        assert_eq!(
            measured.best,
            Some(Extreme {
                ratio: 4.2,
                bg: [240.0, 240.0, 240.0]
            })
        );

        assert!(parse_stats(&json::parse("{}").expect("json")).is_err());
        assert!(parse_stats(&json::parse("[1]").expect("json")).is_err());
    }

    #[test]
    fn the_card_rectangles_are_read() {
        let probe = json::parse(PROBE).expect("probe");
        let rects = card_rects(&probe).expect("rects");
        assert_eq!(rects.len(), 2);
        assert!(rects.contains(&[10.0, 20.0, 300.0, 400.0]));
        assert!(rects.contains(&[320.0, 20.0, 300.0, 400.0]));

        let empty = json::parse(r#"{"items":[],"cards":{}}"#).expect("json");
        assert!(card_rects(&empty).expect("rects").is_empty());
        assert!(card_rects(&json::parse(r#"{"items":[]}"#).expect("json")).is_err());
    }

    // -- one variant ----------------------------------------------------

    fn item(side: &str, sel: &str, group_sel: &str, color: [f64; 3]) -> Item {
        Item {
            side: side.to_string(),
            sel: sel.to_string(),
            group_sel: group_sel.to_string(),
            text: "Frage".to_string(),
            color,
            opacity: 1.0,
            own_opacity: 1.0,
            size: 16.0,
            weight: 400.0,
            carriers: vec![Carrier {
                rgb: WHITE,
                sel: String::new(),
                kind: "card".to_string(),
            }],
            inline_color: false,
            pseudo: String::new(),
            group_all: 1.0,
            group_text: 1.0,
        }
    }

    fn measured(ratio_value: f64, bg: [f64; 3], samples: Vec<[f64; 3]>) -> Stats {
        Stats {
            ink: 100.0,
            invisible: 0.0,
            colours: samples.clone(),
            hidden_colours: Vec::new(),
            samples,
            worst: Some(Extreme {
                ratio: ratio_value,
                bg,
            }),
            best: None,
        }
    }

    const FRONT: &str = ".card:not(.back):not(.rules)";

    #[test]
    fn a_text_above_the_limit_is_not_a_finding() {
        let items = vec![item("front", ".q", ".q", [18.0, 52.0, 86.0])];
        let stats = vec![Some(measured(11.159, WHITE, vec![WHITE]))];
        let report = evaluate_variant("58", &items, &stats, false);
        assert_eq!(report.findings, 0);
        assert_eq!(report.line, "v=58: 0 corrections");
        assert!(report.bad.is_empty());
        assert!(report.manual.is_empty());
        assert!(report.rules.is_empty());
    }

    #[test]
    fn an_item_without_a_measurement_is_skipped() {
        let items = vec![item("front", ".q", ".q", [18.0, 52.0, 86.0])];
        assert_eq!(evaluate_variant("58", &items, &[], false).findings, 0);
        assert_eq!(evaluate_variant("58", &items, &[None], false).findings, 0);
        let mut without_worst = measured(1.0, WHITE, vec![WHITE]);
        without_worst.worst = None;
        assert_eq!(
            evaluate_variant("58", &items, &[Some(without_worst)], false).findings,
            0
        );
    }

    #[test]
    fn large_text_needs_only_three_to_one() {
        let mut large = item("front", ".q", ".q", [137.0, 137.0, 137.0]);
        large.size = 24.0;
        let stats = vec![Some(measured(3.498_154_318_627_802, WHITE, vec![WHITE]))];
        assert_eq!(
            evaluate_variant("58", &[large.clone()], &stats, false).findings,
            0
        );

        // 18.66 px is only large when it is bold.
        let mut bold = large.clone();
        bold.size = 18.66;
        bold.weight = 700.0;
        assert_eq!(evaluate_variant("58", &[bold], &stats, false).findings, 0);

        let mut regular = large;
        regular.size = 18.66;
        regular.weight = 400.0;
        assert_eq!(
            evaluate_variant("58", &[regular], &stats, false).findings,
            1
        );
    }

    #[test]
    fn a_text_below_the_limit_is_corrected_by_its_own_colour() {
        let items = vec![item("front", ".q", ".q", [120.0, 130.0, 140.0])];
        let stats = vec![Some(measured(3.910_354_872_657_235, WHITE, vec![WHITE]))];
        let report = evaluate_variant("58", &items, &stats, false);
        assert_eq!(report.findings, 1);
        assert_eq!(
            report.bad,
            vec!["  front .q  3.91 -> 4.65  [Text]  (Frage)".to_string()]
        );
        assert_eq!(
            report.line,
            "v=58: 1 corrections\n  front .q  3.91 -> 4.65  [Text]  (Frage)"
        );
        assert_eq!(
            report.rules,
            vec![format!(
                "body[data-v=\"58\"] {FRONT} .q{{ color:#727386; }}"
            )]
        );
        assert!(report.manual.is_empty());
    }

    #[test]
    fn a_translucent_text_is_corrected_together_with_its_opacity() {
        let mut translucent = item("front", ".q", ".q", [18.0, 52.0, 86.0]);
        translucent.opacity = 0.5;
        translucent.own_opacity = 0.5;
        let stats = vec![Some(measured(2.91, WHITE, vec![WHITE]))];
        let report = evaluate_variant("58", &[translucent], &stats, false);
        assert_eq!(report.findings, 1);
        assert_eq!(
            report.bad,
            vec!["  front .q  2.91 -> 16.66  [Text, translucent]  (Frage)".to_string()]
        );
        assert_eq!(
            report.rules,
            vec![format!(
                "body[data-v=\"58\"] {FRONT} .q{{ color:#121456; opacity:1; }}"
            )]
        );
    }

    #[test]
    fn text_in_a_pseudo_element_is_only_reported() {
        let mut pseudo = item("front", ".q::before", "", [200.0, 200.0, 200.0]);
        pseudo.pseudo = "::before".to_string();
        let stats = vec![Some(measured(1.67, WHITE, vec![WHITE]))];
        let report = evaluate_variant("58", &[pseudo], &stats, false);
        assert_eq!(report.findings, 1);
        assert!(report.rules.is_empty());
        assert_eq!(
            report.bad,
            vec!["  front .q::before  1.67 -> MANUAL  (Frage)".to_string()]
        );
        assert_eq!(
            report.manual,
            vec!["v=58 front .q::before  1.67:1  Text in pseudo-element  (Frage)".to_string()]
        );
    }

    #[test]
    fn an_inline_colour_is_only_reported() {
        let mut inline = item("front", ".q", ".q", [200.0, 200.0, 200.0]);
        inline.inline_color = true;
        let stats = vec![Some(measured(1.67, WHITE, vec![WHITE]))];
        let report = evaluate_variant("58", &[inline], &stats, false);
        assert!(report.rules.is_empty());
        assert_eq!(
            report.manual,
            vec!["v=58 front .q  1.67:1  Inline colour value (deck.js)  (Frage)".to_string()]
        );
    }

    #[test]
    fn invisible_characters_are_reported() {
        let items = vec![item("front", ".q", ".q", [120.0, 130.0, 140.0])];
        let mut stats = measured(3.910_354_872_657_235, WHITE, vec![WHITE]);
        stats.invisible = 3.0;
        let report = evaluate_variant("58", &items, &[Some(stats)], false);
        assert_eq!(
            report.bad,
            vec!["  front .q  3.91 -> 4.65  [Text]  [3 characters invisible]  (Frage)".to_string()]
        );
    }

    #[test]
    fn a_text_that_cannot_be_corrected_is_manual() {
        // On this background neither white nor black reaches 4.6:1, and there
        // is no carrier that could be moved.
        let mut stuck = item("front", ".q", ".q", [100.0, 120.0, 133.0]);
        stuck.carriers = Vec::new();
        let bg = [100.0, 120.0, 133.0];
        let stats = vec![Some(measured(1.0, bg, vec![bg]))];
        let report = evaluate_variant("58", &[stuck], &stats, false);
        assert_eq!(report.findings, 1);
        assert!(report.rules.is_empty());
        assert_eq!(
            report.bad,
            vec!["  front .q  1.00 -> MANUAL  (Frage)".to_string()]
        );
        assert_eq!(
            report.manual,
            vec!["v=58 front .q  1.00:1  no carrier  (Frage)".to_string()]
        );
    }

    #[test]
    fn two_corrections_on_the_same_selector_are_a_conflict() {
        let items = vec![
            item("front", ".q", ".q", [120.0, 130.0, 140.0]),
            item("front", ".q", ".q", [200.0, 180.0, 160.0]),
        ];
        let stats = vec![
            Some(measured(3.910_354_872_657_235, WHITE, vec![WHITE])),
            Some(measured(2.0, WHITE, vec![WHITE])),
        ];
        let report = evaluate_variant("58", &items, &stats, false);
        assert_eq!(report.findings, 2);
        assert!(report.rules.is_empty());
        assert_eq!(
            report.bad,
            vec![
                "  front .q  3.91 -> MANUAL  (Frage)".to_string(),
                "  front .q  2.00 -> MANUAL  (Frage)".to_string(),
            ]
        );
        let selector = format!("body[data-v=\"58\"] {FRONT} .q");
        assert_eq!(
            report.manual,
            vec![
                format!("v=58 front .q  3.91:1  Conflict at {selector}  (Frage)"),
                format!("v=58 front .q  2.00:1  Conflict at {selector}  (Frage)"),
            ]
        );
    }

    #[test]
    fn the_strongest_change_of_a_carrier_wins() {
        // Two light texts on the same plate; both are corrected by the plate,
        // and both want it darker. The stronger change is used for both.
        let mut first = item("front", ".q", "", [250.0, 250.0, 250.0]);
        first.carriers = vec![Carrier {
            rgb: [250.0, 250.0, 250.0],
            sel: ".plate".to_string(),
            kind: "plate".to_string(),
        }];
        let mut second = item("front", ".a", "", [255.0, 255.0, 255.0]);
        second.carriers = first.carriers.clone();
        let stats = vec![
            Some(measured(
                1.0,
                [250.0, 250.0, 250.0],
                vec![[250.0, 250.0, 250.0]],
            )),
            Some(measured(
                1.04,
                [250.0, 250.0, 250.0],
                vec![[250.0, 250.0, 250.0]],
            )),
        ];
        let report = evaluate_variant("58", &[first, second], &stats, false);
        assert_eq!(report.findings, 2);
        assert_eq!(
            report.rules,
            vec![format!(
                "body[data-v=\"58\"] {FRONT} .plate{{ background-color:#727272; }}"
            )]
        );
        assert_eq!(
            report.bad,
            vec![
                "  front .q  1.00 -> 4.61  [Carrier .plate]  (Frage)".to_string(),
                "  front .a  1.04 -> 4.81  [Carrier .plate]  (Frage)".to_string(),
            ]
        );
        assert!(report.manual.is_empty());
    }

    #[test]
    fn a_carrier_correction_lands_in_the_group_of_the_text() {
        // The Node tool builds the group selector from the group of the text
        // element and the declaration of the corrected selector. With a carrier
        // correction that is the carrier's declaration on the group of the
        // text; the port keeps it, the generated rules depend on it.
        let mut first = item("front", ".q", ".q", [250.0, 250.0, 250.0]);
        first.carriers = vec![Carrier {
            rgb: [250.0, 250.0, 250.0],
            sel: ".plate".to_string(),
            kind: "plate".to_string(),
        }];
        let stats = vec![Some(measured(
            1.0,
            [250.0, 250.0, 250.0],
            vec![[250.0, 250.0, 250.0]],
        ))];
        let report = evaluate_variant("58", &[first], &stats, false);
        assert_eq!(
            report.rules,
            vec![format!(
                "body[data-v=\"58\"] {FRONT} .q{{ background-color:#727272; }}"
            )]
        );
        assert_eq!(
            report.bad,
            vec!["  front .q  1.00 -> 4.61  [Carrier .plate, group]  (Frage)".to_string()]
        );
    }

    #[test]
    fn a_group_rule_replaces_the_single_rules() {
        let mut first = item("front", ".opt:nth-child(1)", ".opt", [120.0, 130.0, 140.0]);
        first.group_all = 2.0;
        first.group_text = 2.0;
        let mut second = item("front", ".opt:nth-child(2)", ".opt", [120.0, 130.0, 140.0]);
        second.group_all = 2.0;
        second.group_text = 2.0;
        let stats = vec![
            Some(measured(3.910_354_872_657_235, WHITE, vec![WHITE])),
            Some(measured(3.910_354_872_657_235, WHITE, vec![WHITE])),
        ];
        let report = evaluate_variant("58", &[first, second], &stats, false);
        assert_eq!(report.findings, 2);
        assert_eq!(
            report.rules,
            vec![format!(
                "body[data-v=\"58\"] {FRONT} .opt{{ color:#727386; }}"
            )]
        );
        assert_eq!(
            report.bad,
            vec![
                "  front .opt:nth-child(1)  3.91 -> 4.65  [Text, group]  (Frage)".to_string(),
                "  front .opt:nth-child(2)  3.91 -> 4.65  [Text, group]  (Frage)".to_string(),
            ]
        );
    }

    #[test]
    fn a_group_that_does_not_match_exactly_stays_single() {
        let mut first = item("front", ".opt:nth-child(1)", ".opt", [120.0, 130.0, 140.0]);
        first.group_all = 3.0; // a third element without text
        first.group_text = 2.0;
        let mut second = item("front", ".opt:nth-child(2)", ".opt", [120.0, 130.0, 140.0]);
        second.group_all = 3.0;
        second.group_text = 2.0;
        let stats = vec![
            Some(measured(3.910_354_872_657_235, WHITE, vec![WHITE])),
            Some(measured(3.910_354_872_657_235, WHITE, vec![WHITE])),
        ];
        let report = evaluate_variant("58", &[first, second], &stats, false);
        assert_eq!(
            report.rules,
            vec![
                format!("body[data-v=\"58\"] {FRONT} .opt:nth-child(1){{ color:#727386; }}"),
                format!("body[data-v=\"58\"] {FRONT} .opt:nth-child(2){{ color:#727386; }}"),
            ]
        );
    }

    #[test]
    fn the_debug_mode_prints_the_measured_backgrounds() {
        let items = vec![item("front", ".q", ".q", [120.0, 130.0, 140.0])];
        let samples = vec![WHITE, [240.0, 240.0, 240.0]];
        let stats = vec![Some(measured(3.43, [240.0, 240.0, 240.0], samples))];
        let report = evaluate_variant("58", &items, &stats, true);
        assert_eq!(report.bad.len(), 2);
        assert_eq!(report.bad[1], "    Background: #FFFFFF 3.91  #F0F0F0 3.43");
    }

    // -- the report of a run --------------------------------------------

    #[test]
    fn the_report_prints_the_variants_and_the_summary() {
        let report = ContrastReport {
            lines: vec!["v=58: 0 corrections".to_string()],
            manual: Vec::new(),
            rules: Vec::new(),
            with_fix: 0,
            variants: 1,
            findings: 0,
        };
        assert_eq!(
            report.render(),
            "v=58: 0 corrections\n\nVariants with corrections: 0 of 1\n"
        );
        assert_eq!(report.exit_code(false), 0);
    }

    #[test]
    fn the_manual_findings_are_listed() {
        let report = ContrastReport {
            lines: vec!["v=58: 1 corrections".to_string()],
            manual: vec!["v=58 front .q  1.00:1  no carrier  (Frage)".to_string()],
            rules: Vec::new(),
            with_fix: 1,
            variants: 2,
            findings: 1,
        };
        assert_eq!(
            report.render(),
            "v=58: 1 corrections\n\nVariants with corrections: 1 of 2\n\
             Manually to decide: 1\n  v=58 front .q  1.00:1  no carrier  (Frage)\n"
        );
        assert_eq!(report.exit_code(false), 1);
        assert_eq!(report.exit_code(true), 0);
    }

    #[test]
    fn the_css_file_holds_the_header_and_the_rules() {
        let report = ContrastReport {
            lines: Vec::new(),
            manual: Vec::new(),
            rules: vec![
                "body[data-v=\"58\"] .card .q{ color:#727386; }".to_string(),
                "body[data-v=\"58\"] .card .a{ color:#123456; }".to_string(),
            ],
            with_fix: 1,
            variants: 1,
            findings: 2,
        };
        let css = report.css();
        assert!(css.starts_with(HEADER));
        assert!(css.ends_with(
            "body[data-v=\"58\"] .card .q{ color:#727386; }\n\
             body[data-v=\"58\"] .card .a{ color:#123456; }\n"
        ));

        let dir = std::env::temp_dir().join(format!("gkt-contrast-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("tools").join(".demo").join("contrast-fix.css");
        report.write(&path).expect("write");
        assert_eq!(fs::read_to_string(&path).expect("read"), css);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_default_file_lies_in_the_demo_folder() {
        let out = default_out();
        assert_eq!(
            out.parent(),
            Some(Path::new("tools").join(".demo").as_path())
        );
        assert_eq!(
            out.file_name().and_then(|name| name.to_str()),
            Some("contrast-fix.css")
        );
    }

    // -- the run over the variants --------------------------------------

    #[test]
    fn all_variants_run_from_zero_to_fifty_eight() {
        let variants = all_variants();
        assert_eq!(variants.len(), 59);
        assert_eq!(variants.first().map(String::as_str), Some("0"));
        assert_eq!(variants.last().map(String::as_str), Some("58"));
        assert_eq!(variants[31], "31");
    }

    #[test]
    fn the_clip_is_the_bounding_box_of_the_cards_plus_four_pixels() {
        let clip = clip_of(&[[10.0, 20.0, 300.0, 400.0], [320.0, 20.0, 300.0, 400.0]]);
        assert_eq!(
            clip,
            Clip {
                x: 6.0,
                y: 16.0,
                width: 618.0,
                height: 408.0
            }
        );
    }

    #[test]
    fn the_clip_stays_inside_the_viewport() {
        // A card that starts left of the page and ends right of the viewport.
        let clip = clip_of(&[[-20.0, 10.0, 100.0, 100.0], [1350.0, 1750.0, 100.0, 100.0]]);
        assert_eq!(clip.x, 0.0);
        assert_eq!(clip.y, 6.0);
        assert_eq!(clip.width, VIEWPORT_WIDTH);
        assert_eq!(clip.height, 1800.0 - 6.0);
    }

    #[test]
    fn a_rule_is_appended_only_once() {
        let mut rules: Vec<String> = Vec::new();
        push_unique(&mut rules, "a{ color:#000000; }");
        push_unique(&mut rules, "b{ color:#FFFFFF; }");
        push_unique(&mut rules, "a{ color:#000000; }");
        assert_eq!(
            rules,
            vec![
                "a{ color:#000000; }".to_string(),
                "b{ color:#FFFFFF; }".to_string()
            ]
        );
    }
}
