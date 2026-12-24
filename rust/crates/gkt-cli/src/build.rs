//! `gkt build` — the port of `tools/build-quiz.py`.
//!
//! Builds the two published web versions of the quiz from `play/`, `src/`,
//! `web/banners/` and `web/splash.webp`:
//!
//! * `download/Grundkenntnistest-Zuerich-Quiz.html`: one self-contained file
//!   with styles, scripts, fonts and banners inlined as data URIs.
//! * `site/`: the same quiz with real files, plus the web app manifest, the
//!   service worker and the icons.
//!
//! The arguments, console messages, exit codes and output files match the
//! Python reference. The generated files are written below the repository
//! root, so tests and parity runs point `--root` at a temporary copy.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::base64;

const DOWNLOAD_REL: [&str; 2] = ["download", "Grundkenntnistest-Zuerich-Quiz.html"];
/// Mosaic band of the quiz start card (`play/host.js` resolves it through the map).
const SPLASH_SRC: &str = "assets/explore/mosaik/explore-mosaik-querschnitt.jpg";
/// Illustrations of the "Offiziell" verdict, stored with the quiz (`play/assets/`).
const PLAY_ASSETS: [&str; 2] = ["assets/tell-pass.jpg", "assets/tell-fail.jpg"];
/// The picture questions (cards 55, 110, 289) show four answer images each.
const PICTURE_CARDS: [u32; 3] = [55, 110, 289];
/// Web app manifest, service worker and icons: only the site folder has them.
const PWA_FILES: [&str; 2] = ["manifest.webmanifest", "sw.js"];
const PWA_ASSETS: [&str; 4] = [
    "assets/icon-192.png",
    "assets/icon-512.png",
    "assets/icon-maskable-512.png",
    "assets/apple-touch-icon.png",
];
const DOWNLOAD_NEEDLES: [&str; 4] = [
    "<script src=\"",
    "<link rel=\"stylesheet\"",
    "serviceWorker",
    "manifest.webmanifest",
];

/// Options of `gkt build`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOptions {
    pub root: PathBuf,
    pub download: bool,
    pub site: bool,
}

/// What one build run printed and, if it failed, the message for stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOutcome {
    lines: Vec<String>,
    error: Option<String>,
}

impl BuildOutcome {
    /// The text printed to stdout, with the platform line endings of Python's
    /// `print()`.
    pub fn stdout_text(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            out.push_str(line);
            out.push('\n');
        }
        platform_newlines(&out)
    }

    /// The message printed to stderr, empty when the build succeeded.
    pub fn stderr_text(&self) -> String {
        match &self.error {
            Some(message) => platform_newlines(&format!("{message}\n")),
            None => String::new(),
        }
    }

    /// The exit code: 1 on failure, 0 otherwise.
    pub fn exit_code(&self) -> i32 {
        if self.error.is_some() { 1 } else { 0 }
    }
}

fn platform_newlines(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

/// Runs the build and returns the console output and the exit code.
pub fn build(options: &BuildOptions) -> BuildOutcome {
    let mut lines = Vec::new();
    let error = run(options, &mut lines).err();
    BuildOutcome { lines, error }
}

fn run(options: &BuildOptions, lines: &mut Vec<String>) -> Result<(), String> {
    let root = &options.root;
    let both = !(options.download || options.site);

    check_sources(root)?;
    if both || options.download {
        let assets = asset_map(root, Resolver::Download)?;
        check_asset_map(&assets)?;
        let size = build_download(root, &assets)?;
        check_download(&root.join("download").join(DOWNLOAD_REL[1]))?;
        lines.push(format!(
            "download: {} ({:.1} MB)",
            relative_path(&DOWNLOAD_REL),
            size as f64 / 1048576.0
        ));
    }
    if both || options.site {
        let assets = asset_map(root, Resolver::Site)?;
        check_asset_map(&assets)?;
        let size = build_site(root, &assets)?;
        check_site(root, &assets)?;
        lines.push(format!("site: site ({:.1} MB)", size as f64 / 1048576.0));
    }
    Ok(())
}

/// A path as Python's `os.path.relpath` prints it on this system.
fn relative_path(parts: &[&str]) -> String {
    parts.join(std::path::MAIN_SEPARATOR_STR)
}

/// The `window.QUIZ_ASSETS` map in insertion order (for checks) and sorted
/// (for the JSON text), like the Python dict.
struct Assets {
    insertion: Vec<(String, String)>,
    sorted: BTreeMap<String, String>,
}

impl Assets {
    fn new() -> Self {
        Assets {
            insertion: Vec::new(),
            sorted: BTreeMap::new(),
        }
    }

    fn insert(&mut self, key: String, value: String) {
        if let Some(entry) = self.insertion.iter_mut().find(|(name, _)| name == &key) {
            entry.1 = value.clone();
        } else {
            self.insertion.push((key.clone(), value.clone()));
        }
        self.sorted.insert(key, value);
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.sorted.get(key).map(String::as_str)
    }

    fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.insertion
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// `json.dumps(assets, sort_keys=True)` with the default separators.
    fn json(&self) -> String {
        let mut out = String::from("{");
        for (index, (key, value)) in self.sorted.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            out.push_str(&json_string(key));
            out.push_str(": ");
            out.push_str(&json_string(value));
        }
        out.push('}');
        out
    }
}

/// A JSON string as Python's `json.dumps(..., ensure_ascii=True)` writes it.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch if (ch as u32) < 0x7f => out.push(ch),
            ch if (ch as u32) <= 0xffff => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => {
                let mut units = [0u16; 2];
                for unit in ch.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
        }
    }
    out.push('"');
    out
}

#[derive(Clone, Copy)]
enum Resolver {
    Download,
    Site,
}

#[derive(Clone, Copy)]
enum AssetKind {
    Banner,
    Splash,
    Play,
    Source,
}

impl Resolver {
    fn resolve(self, root: &Path, kind: AssetKind, name: &str) -> Result<String, String> {
        match self {
            Resolver::Download => match kind {
                AssetKind::Banner => data_uri(
                    &root.join("web").join("banners").join(web_name(name)),
                    "image/webp",
                ),
                AssetKind::Splash => data_uri(&root.join("web").join("splash.webp"), "image/webp"),
                AssetKind::Play => data_uri(&root.join("play").join(name), play_mime(name)?),
                AssetKind::Source => data_uri(
                    &root.join("src").join("assets").join("source").join(name),
                    "image/png",
                ),
            },
            Resolver::Site => Ok(match kind {
                AssetKind::Banner => format!("assets/banners/{}", web_name(name)),
                AssetKind::Splash => "assets/splash.webp".to_string(),
                AssetKind::Play => name.to_string(),
                AssetKind::Source => format!("assets/source/{name}"),
            }),
        }
    }
}

fn play_mime(name: &str) -> Result<&'static str, String> {
    let lower = name.to_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        Ok("image/jpeg")
    } else if lower.ends_with(".png") {
        Ok("image/png")
    } else if lower.ends_with(".webp") {
        Ok("image/webp")
    } else {
        Err(format!("no MIME type for {name}"))
    }
}

fn data_uri(path: &Path, mime: &str) -> Result<String, String> {
    let bytes = read_bytes(path)?;
    Ok(format!("data:{mime};base64,{}", base64::encode(&bytes)))
}

/// `window.QUIZ_ASSETS`: key = path used by `play/host.js`, value = final address.
fn asset_map(root: &Path, resolver: Resolver) -> Result<Assets, String> {
    let mut assets = Assets::new();
    for path in banner_paths(root)? {
        assets.insert(
            format!("../src/{path}"),
            resolver.resolve(root, AssetKind::Banner, &path)?,
        );
    }
    for name in source_images(root)? {
        assets.insert(
            format!("../src/assets/source/{name}"),
            resolver.resolve(root, AssetKind::Source, &name)?,
        );
    }
    let splash = root.join("web").join("splash.webp");
    if !splash.exists() {
        return Err(format!(
            "missing {} (run tools/make-web-banners.py --splash)",
            relative_path(&["web", "splash.webp"])
        ));
    }
    assets.insert(
        format!("../src/{SPLASH_SRC}"),
        resolver.resolve(root, AssetKind::Splash, SPLASH_SRC)?,
    );
    for rel in PLAY_ASSETS {
        if !root.join("play").join(rel).exists() {
            return Err(format!(
                "missing {}",
                relative_path(&["play"])
                    + std::path::MAIN_SEPARATOR_STR
                    + &rel.replace('/', std::path::MAIN_SEPARATOR_STR)
            ));
        }
        assets.insert(
            rel.to_string(),
            resolver.resolve(root, AssetKind::Play, rel)?,
        );
    }
    Ok(assets)
}

/// `os.path.basename` on a path with forward slashes.
fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// `os.path.splitext(base)[0] + ".webp"`.
fn web_name(path: &str) -> String {
    let base = base_name(path);
    let stem = match base.rfind('.') {
        Some(index) if index > 0 => &base[..index],
        _ => base,
    };
    format!("{stem}.webp")
}

/// Banner files referenced by `src/banners.js`, in sorted order.
fn banner_paths(root: &Path) -> Result<Vec<String>, String> {
    let source = read_text(&root.join("src").join("banners.js"))?;
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut rest = source.as_str();
    const PREFIX: &str = "\"assets/banners/";
    while let Some(position) = rest.find(PREFIX) {
        let after = &rest[position + 1..];
        let content = &after["assets/banners/".len()..];
        if let Some(quote) = content.find('"') {
            if quote > 0 {
                found.insert(after[.."assets/banners/".len() + quote].to_string());
                rest = &content[quote + 1..];
                continue;
            }
        }
        rest = &rest[position + 1..];
    }
    let paths: Vec<String> = found.into_iter().collect();
    let banners = root.join("web").join("banners");
    let missing: Vec<String> = paths
        .iter()
        .filter(|path| !banners.join(web_name(path)).exists())
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "missing web banners (run tools/make-web-banners.py): {}",
            missing.join(", ")
        ));
    }
    Ok(paths)
}

/// PNG files in `src/assets/source`, sorted by name.
fn source_images(root: &Path) -> Result<Vec<String>, String> {
    let folder = root.join("src").join("assets").join("source");
    let entries = fs::read_dir(&folder).map_err(|error| {
        format!(
            "cannot read answer image directory {}: {error}",
            folder.display()
        )
    })?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "cannot read answer image directory {}: {error}",
                folder.display()
            )
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_lowercase().ends_with(".png") {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// File names of the answer images the picture questions need.
fn expected_source_images() -> Vec<String> {
    let mut names = Vec::new();
    for card in PICTURE_CARDS {
        for letter in ['a', 'b', 'c', 'd'] {
            names.push(format!("q{card:03}_{letter}.png"));
        }
    }
    names
}

fn is_complete_png(data: &[u8]) -> bool {
    if data.get(..8) != Some(b"\x89PNG\r\n\x1a\n".as_slice()) {
        return false;
    }
    let Some(start) = data.len().checked_sub(8) else {
        return false;
    };
    data.get(start..start + 4) == Some(b"IEND".as_slice())
}

/// Every picture question needs its four answer images: complete, no extras.
fn check_sources(root: &Path) -> Result<(), String> {
    let folder = root.join("src").join("assets").join("source");
    let have = source_images(root)?;
    let mut want = expected_source_images();
    want.sort();
    let missing: Vec<&str> = want
        .iter()
        .filter(|name| !have.contains(name))
        .map(String::as_str)
        .collect();
    let extra: Vec<&str> = have
        .iter()
        .filter(|name| !want.contains(name))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() || !extra.is_empty() {
        let missing_text = if missing.is_empty() {
            "-".to_string()
        } else {
            missing.join(", ")
        };
        let extra_text = if extra.is_empty() {
            "-".to_string()
        } else {
            extra.join(", ")
        };
        return Err(format!(
            "answer images differ from the picture questions: missing {missing_text}, unexpected {extra_text}"
        ));
    }
    for name in &want {
        let data = read_bytes(&folder.join(name))?;
        if !is_complete_png(&data) {
            return Err(format!("{name} is not a complete PNG file"));
        }
    }
    Ok(())
}

/// Every answer image must be reachable through the map.
fn check_asset_map(assets: &Assets) -> Result<(), String> {
    for name in expected_source_images() {
        let key = format!("../src/assets/source/{name}");
        if assets.get(&key).is_none_or(str::is_empty) {
            return Err(format!("asset map lacks {key}"));
        }
    }
    Ok(())
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// Reads a text file like Python's `open(..., encoding="utf-8")`: invalid
/// UTF-8 is an error and universal newlines become `\n`.
fn read_text(path: &Path) -> Result<String, String> {
    let bytes = read_bytes(path)?;
    let text = String::from_utf8(bytes)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(universal_newlines(&text))
}

fn universal_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    fs::write(path, text.as_bytes())
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn copy_file(source: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    fs::copy(source, target).map_err(|error| {
        format!(
            "cannot copy {} to {}: {error}",
            source.display(),
            target.display()
        )
    })?;
    Ok(())
}

/// Substitutes `prefix` + a non-empty quoted value + `after_quote`, the way
/// the regular expressions of the Python tool do: non-overlapping from left
/// to right, one character further after a failed attempt.
fn substitute_quoted<F>(
    text: &str,
    prefix: &str,
    quote: char,
    after_quote: &str,
    mut replace: F,
) -> Result<String, String>
where
    F: FnMut(&str) -> Result<Option<String>, String>,
{
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find(prefix) {
        out.push_str(&rest[..position]);
        let after_prefix = &rest[position + prefix.len()..];
        if let Some(close) = after_prefix.find(quote) {
            if close > 0 {
                let candidate = &after_prefix[..close];
                let tail = &after_prefix[close + quote.len_utf8()..];
                if let Some(remainder) = tail.strip_prefix(after_quote) {
                    if let Some(replacement) = replace(candidate)? {
                        out.push_str(&replacement);
                        rest = remainder;
                        continue;
                    }
                }
            }
        }
        let ch = rest[position..]
            .chars()
            .next()
            .expect("position is inside the text");
        out.push(ch);
        rest = &rest[position + ch.len_utf8()..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Replaces every `url('...woff2')` through the closure.
fn replace_font_uris<F>(css: &str, mut replacement: F) -> Result<String, String>
where
    F: FnMut(&str) -> Result<String, String>,
{
    substitute_quoted(css, "url('", '\'', ")", |candidate| {
        if candidate.ends_with(".woff2") {
            Ok(Some(format!("url('{}')", replacement(candidate)?)))
        } else {
            Ok(None)
        }
    })
}

/// Every `url('...woff2')` of a stylesheet, in the order of appearance.
fn font_references(css: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let mut rest = css;
    while let Some(position) = rest.find("url('") {
        let after_prefix = &rest[position + 5..];
        let mut matched = false;
        if let Some(close) = after_prefix.find('\'') {
            if close > 0 {
                let candidate = &after_prefix[..close];
                let tail = &after_prefix[close + 1..];
                if candidate.ends_with(".woff2") && tail.starts_with(')') {
                    refs.push(candidate.to_string());
                    rest = &tail[1..];
                    matched = true;
                }
            }
        }
        if !matched {
            let ch = rest[position..]
                .chars()
                .next()
                .expect("position is inside the text");
            rest = &rest[position + ch.len_utf8()..];
        }
    }
    refs
}

fn remove_pwa_blocks(text: &str) -> String {
    const BEGIN: &str = "<!-- PWA-BEGIN -->";
    const END: &str = "<!-- PWA-END -->";
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    let mut search_from = 0usize;
    while let Some(relative) = text[search_from..].find(BEGIN) {
        let begin = search_from + relative;
        let after_begin = begin + BEGIN.len();
        let Some(end_relative) = text[after_begin..].find(END) else {
            break;
        };
        let mut end = after_begin + end_relative + END.len();
        let mut start = begin;
        while start > cursor && (bytes[start - 1] == b' ' || bytes[start - 1] == b'\t') {
            start -= 1;
        }
        if text[end..].starts_with('\n') {
            end += 1;
        }
        out.push_str(&text[cursor..start]);
        cursor = end;
        search_from = end;
    }
    out.push_str(&text[cursor..]);
    out
}

fn build_download(root: &Path, assets: &Assets) -> Result<u64, String> {
    let play = root.join("play");
    let mut doc = read_text(&play.join("index.html"))?;
    let css = read_text(&play.join("game.css"))?;
    let css = replace_font_uris(&css, |reference| {
        data_uri(&play.join(reference), "font/woff2")
    })?;
    let style = format!("<style>\n{css}</style>");
    doc = substitute_quoted(&doc, "<link rel=\"stylesheet\" href=\"", '"', ">", |_| {
        Ok(Some(style.clone()))
    })?;

    doc = substitute_quoted(&doc, "<script src=\"", '"', "></script>", |source| {
        let code = read_text(&play.join(source))?;
        let code = code.replace("</script", "<\\/script");
        let head = if source.ends_with("host.js") {
            format!("<script>window.QUIZ_ASSETS = {};</script>\n", assets.json())
        } else {
            String::new()
        };
        Ok(Some(format!("{head}<script>\n{code}\n</script>")))
    })?;
    doc = remove_pwa_blocks(&doc);
    doc = doc.replacen(
        "<!DOCTYPE html>",
        "<!DOCTYPE html>\n<!-- Generated by tools/build-quiz.py. Do not edit by hand. -->",
        1,
    );

    let target = root.join("download").join(DOWNLOAD_REL[1]);
    write_text(&target, &doc)?;
    let size = fs::metadata(&target)
        .map_err(|error| format!("cannot read {}: {error}", target.display()))?
        .len();
    Ok(size)
}

fn build_site(root: &Path, assets: &Assets) -> Result<u64, String> {
    let play = root.join("play");
    let site = root.join("site");
    if site.is_dir() {
        fs::remove_dir_all(&site)
            .map_err(|error| format!("cannot remove {}: {error}", site.display()))?;
    }
    fs::create_dir_all(&site)
        .map_err(|error| format!("cannot create {}: {error}", site.display()))?;

    let mut css = read_text(&play.join("game.css"))?;
    let mut copied_fonts: Vec<String> = Vec::new();
    for reference in font_references(&css) {
        if copied_fonts.contains(&reference) {
            continue;
        }
        copied_fonts.push(reference.clone());
        let name = base_name(&reference);
        copy_file(
            &play.join(&reference),
            &site.join("assets").join("fonts").join(name),
        )?;
    }
    css = replace_font_uris(&css, |reference| {
        Ok(format!("assets/fonts/{}", base_name(reference)))
    })?;
    write_text(&site.join("game.css"), &css)?;

    let doc = read_text(&play.join("index.html"))?;
    let doc = substitute_quoted(&doc, "<script src=\"", '"', "></script>", |source| {
        let target = source.replace("../src/", "");
        copy_file(&play.join(source), &site.join(&target))?;
        let mut out = String::new();
        if source.ends_with("host.js") {
            write_text(
                &site.join("assets.js"),
                &format!("window.QUIZ_ASSETS = {};\n", assets.json()),
            )?;
            out.push_str("<script src=\"assets.js\"></script>\n");
        }
        out.push_str(&format!("<script src=\"{target}\"></script>"));
        Ok(Some(out))
    })?;
    write_text(&site.join("index.html"), &doc)?;

    for path in banner_paths(root)? {
        let name = web_name(&path);
        copy_file(
            &root.join("web").join("banners").join(&name),
            &site.join("assets").join("banners").join(&name),
        )?;
    }
    for name in source_images(root)? {
        copy_file(
            &root.join("src").join("assets").join("source").join(&name),
            &site.join("assets").join("source").join(&name),
        )?;
    }
    copy_file(
        &root.join("web").join("splash.webp"),
        &site.join("assets").join("splash.webp"),
    )?;
    for rel in PLAY_ASSETS {
        copy_file(&play.join(rel), &site.join(rel))?;
    }
    for rel in PWA_FILES.into_iter().chain(PWA_ASSETS) {
        let source = play.join(rel);
        if !source.exists() {
            return Err(format!(
                "missing {} (run tools/render-icons.mjs)",
                relative_path(&["play"])
                    + std::path::MAIN_SEPARATOR_STR
                    + &rel.replace('/', std::path::MAIN_SEPARATOR_STR)
            ));
        }
        copy_file(&source, &site.join(rel))?;
    }

    directory_size(&site)
}

fn directory_size(directory: &Path) -> Result<u64, String> {
    let entries = fs::read_dir(directory)
        .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
    let mut total = 0u64;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
        let path = entry.path();
        if path.is_dir() {
            total += directory_size(&path)?;
        } else {
            let size = fs::metadata(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?
                .len();
            total += size;
        }
    }
    Ok(total)
}

/// The single file must not depend on anything outside itself.
fn check_download(path: &Path) -> Result<(), String> {
    let doc = read_text(path)?;
    for needle in DOWNLOAD_NEEDLES {
        if doc.contains(needle) {
            return Err(format!("single file still contains '{needle}'"));
        }
    }
    Ok(())
}

fn is_python_space(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{1c}'..='\u{1f}')
}

/// The body of `NAME = [ ... ]` in the service worker (non-greedy, dot
/// matches newlines).
fn service_worker_list(sw: &str, name: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(relative) = sw[search_from..].find(name) {
        let position = search_from + relative;
        let after_name = &sw[position + name.len()..];
        let after_space = after_name.trim_start_matches(is_python_space);
        if let Some(after_eq) = after_space.strip_prefix('=') {
            let after_eq_space = after_eq.trim_start_matches(is_python_space);
            if let Some(after_bracket) = after_eq_space.strip_prefix('[') {
                if let Some(close) = after_bracket.find(']') {
                    return Some(after_bracket[..close].to_string());
                }
            }
        }
        search_from = position + 1;
    }
    None
}

/// The single-quoted entries of a service worker list (`re.findall(r"'([^']+)'")`).
fn quoted_entries(body: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut rest = body;
    while let Some(position) = rest.find('\'') {
        let after = &rest[position + 1..];
        if let Some(close) = after.find('\'') {
            if close > 0 {
                entries.push(after[..close].to_string());
                rest = &after[close + 1..];
                continue;
            }
        }
        rest = &rest[position + 1..];
    }
    entries
}

/// Every file the site version refers to must exist, and so must every entry
/// of the service worker's precache lists.
fn check_site(root: &Path, assets: &Assets) -> Result<(), String> {
    let site = root.join("site");
    for (key, value) in assets.iter() {
        if value.starts_with("data:") {
            continue;
        }
        if !site.join(value).exists() {
            return Err(format!("site lacks {value} ({key})"));
        }
    }
    let sw = read_text(&site.join("sw.js"))?;
    for block in ["SHELL", "ESSENTIAL"] {
        let Some(body) = service_worker_list(&sw, block) else {
            return Err(format!("service worker has no {block} list"));
        };
        for entry in quoted_entries(&body) {
            if entry == "./" {
                continue;
            }
            if !site.join(&entry).exists() {
                return Err(format!("service worker precaches a missing file: {entry}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn universal_newlines_match_python() {
        assert_eq!(universal_newlines("a\r\nb\rc\nd"), "a\nb\nc\nd");
        assert_eq!(universal_newlines("a\r\r\nb"), "a\n\nb");
        assert_eq!(universal_newlines("plain"), "plain");
    }

    #[test]
    fn json_strings_match_python_with_ascii_only_output() {
        assert_eq!(json_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(
            json_string("line\n\ttab\u{08}\u{0c}\r"),
            "\"line\\n\\ttab\\b\\f\\r\""
        );
        assert_eq!(json_string("\u{01}"), "\"\\u0001\"");
        assert_eq!(json_string("Grüsse"), "\"Gr\\u00fcsse\"");
        assert_eq!(json_string("\u{1f600}"), "\"\\ud83d\\ude00\"");
        assert_eq!(json_string("a/b=c+"), "\"a/b=c+\"");
    }

    #[test]
    fn asset_maps_are_sorted_and_use_python_separators() {
        let mut assets = Assets::new();
        assets.insert("b".to_string(), "2".to_string());
        assets.insert("a".to_string(), "1".to_string());
        assets.insert("../src/x".to_string(), "data:x".to_string());
        assert_eq!(
            assets.json(),
            "{\"../src/x\": \"data:x\", \"a\": \"1\", \"b\": \"2\"}"
        );
        let keys: Vec<&str> = assets.iter().map(|(key, _)| key).collect();
        assert_eq!(keys, vec!["b", "a", "../src/x"]);
    }

    #[test]
    fn a_map_without_an_answer_image_is_reported() {
        let assets = Assets::new();
        let error = check_asset_map(&assets).expect_err("missing image");
        assert_eq!(error, "asset map lacks ../src/assets/source/q055_a.png");
    }

    #[test]
    fn pwa_blocks_are_removed_like_the_python_regex() {
        let text = "a\n\t <!-- PWA-BEGIN -->\nkeep in site\n<!-- PWA-END -->\nb\n<!-- PWA-BEGIN -->\nx\n<!-- PWA-END -->";
        assert_eq!(remove_pwa_blocks(text), "a\nb\n");
        assert_eq!(
            remove_pwa_blocks("a\n<!-- PWA-BEGIN -->\nopen"),
            "a\n<!-- PWA-BEGIN -->\nopen"
        );
        // The regex consumes spaces and tabs before the marker, not newlines.
        assert_eq!(
            remove_pwa_blocks("a \n  <!-- PWA-BEGIN -->x<!-- PWA-END -->\nb"),
            "a \nb"
        );
    }

    #[test]
    fn font_references_and_replacements_follow_the_python_regex() {
        let css = "a url('../src/assets/fonts/One.woff2') b url('/Two.woff2') \
                   url('keep.png') url('not.woff2 extra') url('Three.woff2')";
        assert_eq!(
            font_references(css),
            vec!["../src/assets/fonts/One.woff2", "/Two.woff2", "Three.woff2"]
        );
        let replaced = replace_font_uris(css, |reference| Ok(base_name(reference).to_string()))
            .expect("replace fonts");
        assert_eq!(
            replaced,
            "a url('One.woff2') b url('Two.woff2') \
             url('keep.png') url('not.woff2 extra') url('Three.woff2')"
        );
    }

    #[test]
    fn web_names_use_the_last_extension() {
        assert_eq!(web_name("assets/banners/banner-001.jpg"), "banner-001.webp");
        assert_eq!(web_name("assets/banners/banner-047.jpg"), "banner-047.webp");
        assert_eq!(web_name("a/b.c.d.png"), "b.c.d.webp");
    }

    #[test]
    fn service_worker_lists_and_entries_follow_the_python_regex() {
        let sw = "const SHELL = [\n  './',\n  'index.html'\n] ;\nconst ESSENTIAL = [\n  'a.png',\n  ''\n];";
        let shell = service_worker_list(sw, "SHELL").expect("SHELL");
        assert_eq!(quoted_entries(&shell), vec!["./", "index.html"]);
        let essential = service_worker_list(sw, "ESSENTIAL").expect("ESSENTIAL");
        assert_eq!(quoted_entries(&essential), vec!["a.png"]);
        assert!(service_worker_list(sw, "MISSING").is_none());
        // A first occurrence that is not followed by `= [` is skipped.
        let sw = "SHELL in prose\nconst SHELL = ['x'];";
        let shell = service_worker_list(sw, "SHELL").expect("SHELL");
        assert_eq!(quoted_entries(&shell), vec!["x"]);
    }

    #[test]
    fn a_site_without_a_mapped_file_is_reported() {
        let id = format!("gkt-build-unit-{}", std::process::id());
        let root = std::env::temp_dir().join(id);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("site")).expect("create site");
        fs::write(
            root.join("site").join("sw.js"),
            "const SHELL = [];\nconst ESSENTIAL = [];\n",
        )
        .expect("write sw");
        let mut assets = Assets::new();
        assets.insert(
            "../src/assets/source/q055_a.png".to_string(),
            "assets/source/q055_a.png".to_string(),
        );
        let error = check_site(&root, &assets).expect_err("site lacks image");
        assert_eq!(
            error,
            "site lacks assets/source/q055_a.png (../src/assets/source/q055_a.png)"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
