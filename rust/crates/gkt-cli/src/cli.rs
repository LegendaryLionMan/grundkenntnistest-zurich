//! Hand-rolled command line parsing for the `gkt` commands.

use std::path::{Path, PathBuf};

use crate::align::{self, AlignOptions};
use crate::cards::CardsOptions;
use crate::cdp;
use crate::verify::VerifyOptions;

/// Usage text printed for `--help` and argument errors.
pub const USAGE: &str = "\
Usage:
  gkt verify [--root <dir>] [--pdf <file>] [--deck <dir>] [--expect <n>]
             [--images <dir>] [--image-hashes <file>]
  gkt content [--root <dir>]
  gkt cards <url> [--port <n>] [--variants <list>] [--cards <n>] [--report-only]
  gkt align <url> [out.json] [--port <n>] [--variants <list>] [--cards <n>]
             [--report-only]

Commands:
  verify   Extract the official catalogue and compare it with the deck
  content  Check background texts, banners, answer images and the service worker
  cards    Check overflow and banners of the cards in a Chrome (DevTools)
  align    Check the height of header and footer on both card sides

Options:
  --root <dir>          Repository root for the default paths (default: .)
  --pdf <file>          Catalogue PDF (default: source/grundkenntnistest-fragen.pdf)
  --deck <dir>          Card data folder (default: src/data)
  --expect <n>          Expected records on both sides (default: 350; 0 = equal counts)
  --images <dir>        Answer images of the picture questions (default: src/assets/source)
  --image-hashes <file> Approved SHA-256 list (default: 04. Documentation/source-images.sha256)
  --port <n>            DevTools port of the Chrome (default: 9222, or $CDP_PORT)
  --variants <list>     Design variants, comma separated (default: 58, or $VL)
  --cards <n>           Number of cards (default: 6 for cards, 350 for align, or $N)
  --report-only         Print the report, but always exit with 0 (or $REPORT_ONLY;
                        an empty value, 0, false and no count as unset)

Relative paths are resolved below --root. The two browser commands need a
Chrome with remote debugging, like the tools in tools/*.mjs.";

/// Options of `gkt content`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentOptions {
    pub root: PathBuf,
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    Verify(VerifyOptions),
    Content(ContentOptions),
    Cards(CardsOptions),
    Align(AlignOptions),
}

/// Parses the arguments after the program name, with the environment of the
/// process.
pub fn parse_args<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    parse_args_with(args, |name| std::env::var(name).ok())
}

/// Parses the arguments after the program name with an explicit environment.
///
/// `cards` and `align` read the same variables as the Node tools: `CDP_PORT`,
/// `VL`, `N` and `REPORT_ONLY`.
pub fn parse_args_with<I, F>(args: I, env: F) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
    F: Fn(&str) -> Option<String>,
{
    let args: Vec<String> = args.into_iter().collect();
    let Some((command, rest)) = args.split_first() else {
        return Err("missing command".to_string());
    };
    match command.as_str() {
        "-h" | "--help" | "help" => Ok(Command::Help),
        "verify" => parse_verify(rest),
        "content" => parse_content(rest),
        "cards" => parse_cards(rest, &env),
        "align" => parse_align(rest, &env),
        other => Err(format!("unknown command '{other}'")),
    }
}

fn parse_verify(args: &[String]) -> Result<Command, String> {
    let mut root = PathBuf::from(".");
    let mut pdf: Option<String> = None;
    let mut deck: Option<String> = None;
    let mut expect: Option<usize> = None;
    let mut images: Option<String> = None;
    let mut image_hashes: Option<String> = None;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = PathBuf::from(take_value(args, &mut index, inline, flag)?),
            "--pdf" => pdf = Some(take_value(args, &mut index, inline, flag)?),
            "--deck" => deck = Some(take_value(args, &mut index, inline, flag)?),
            "--expect" => {
                let value = take_value(args, &mut index, inline, flag)?;
                let parsed = value.parse::<usize>().map_err(|_| {
                    format!(
                        "invalid value for --expect: '{value}' (expected a non-negative integer)"
                    )
                })?;
                expect = Some(parsed);
            }
            "--images" => images = Some(take_value(args, &mut index, inline, flag)?),
            "--image-hashes" => image_hashes = Some(take_value(args, &mut index, inline, flag)?),
            other => return Err(format!("unknown option '{other}' for verify")),
        }
        index += 1;
    }

    let mut options = VerifyOptions::with_root(&root);
    if let Some(value) = pdf {
        options.pdf = resolve(&root, &value);
    }
    if let Some(value) = deck {
        options.deck = resolve(&root, &value);
    }
    if let Some(value) = expect {
        options.expect = value;
    }
    if let Some(value) = images {
        options.images = Some(resolve(&root, &value));
    }
    if let Some(value) = image_hashes {
        options.image_hashes = Some(resolve(&root, &value));
    }
    Ok(Command::Verify(options))
}

fn parse_content(args: &[String]) -> Result<Command, String> {
    let mut root = PathBuf::from(".");
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = PathBuf::from(take_value(args, &mut index, inline, flag)?),
            other => return Err(format!("unknown option '{other}' for content")),
        }
        index += 1;
    }
    Ok(Command::Content(ContentOptions { root }))
}

fn parse_cards(args: &[String], env: &dyn Fn(&str) -> Option<String>) -> Result<Command, String> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Command::Help);
    }
    let parsed = parse_browser(args, env, "cards", 6, false)?;
    Ok(Command::Cards(CardsOptions {
        url: parsed.url,
        port: parsed.port,
        variants: parsed.variants,
        cards: parsed.cards,
        report_only: parsed.report_only,
    }))
}

fn parse_align(args: &[String], env: &dyn Fn(&str) -> Option<String>) -> Result<Command, String> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Command::Help);
    }
    let parsed = parse_browser(args, env, "align", 350, true)?;
    Ok(Command::Align(AlignOptions {
        url: parsed.url,
        port: parsed.port,
        variants: parsed.variants,
        cards: parsed.cards,
        report_only: parsed.report_only,
        out: parsed
            .out
            .unwrap_or_else(|| PathBuf::from(align::DEFAULT_OUT)),
    }))
}

/// What `cards` and `align` share.
struct BrowserArgs {
    url: String,
    port: u16,
    variants: Vec<String>,
    cards: u32,
    report_only: bool,
    out: Option<PathBuf>,
}

fn parse_browser(
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
    command: &str,
    default_cards: u32,
    takes_out: bool,
) -> Result<BrowserArgs, String> {
    let mut positionals: Vec<String> = Vec::new();
    let mut port: Option<u16> = None;
    let mut variants: Option<Vec<String>> = None;
    let mut cards: Option<u32> = None;
    let mut report_only = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if !arg.starts_with("--") {
            positionals.push(arg.clone());
            index += 1;
            continue;
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--port" => {
                let value = take_value(args, &mut index, inline, flag)?;
                port = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| format!("invalid value for --port: '{value}'"))?,
                );
            }
            "--variants" => {
                let value = take_value(args, &mut index, inline, flag)?;
                variants = Some(split_variants(&value));
            }
            "--cards" => {
                let value = take_value(args, &mut index, inline, flag)?;
                cards = Some(value.parse::<u32>().map_err(|_| {
                    format!(
                        "invalid value for --cards: '{value}' (expected a non-negative integer)"
                    )
                })?);
            }
            "--report-only" => report_only = true,
            other => return Err(format!("unknown option '{other}' for {command}")),
        }
        index += 1;
    }

    let mut positionals = positionals.into_iter();
    let Some(url) = positionals.next() else {
        return Err(format!("{command} needs the URL of the card page"));
    };
    let out = positionals.next().map(PathBuf::from);
    if positionals.next().is_some() || (out.is_some() && !takes_out) {
        return Err(format!("too many arguments for {command}"));
    }

    let variants = match variants {
        Some(variants) => variants,
        None => match env("VL") {
            Some(value) if !value.trim().is_empty() => split_variants(&value),
            _ => vec!["58".to_string()],
        },
    };
    if variants.is_empty() {
        return Err("no design variant given".to_string());
    }

    let port = match port {
        Some(port) => port,
        None => match env("CDP_PORT") {
            Some(value) if !value.trim().is_empty() => value
                .trim()
                .parse::<u16>()
                .map_err(|_| format!("invalid CDP_PORT: '{value}'"))?,
            _ => cdp::DEFAULT_PORT,
        },
    };

    let cards = match cards {
        Some(cards) => cards,
        None => match env("N") {
            Some(value) if !value.trim().is_empty() => value
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("invalid N: '{value}'"))?,
            _ => default_cards,
        },
    };

    Ok(BrowserArgs {
        url,
        port,
        variants,
        cards,
        report_only: report_only || env_flag(env("REPORT_ONLY")),
        out,
    })
}

/// The comma separated variants of `--variants` and `VL`.
fn split_variants(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// `REPORT_ONLY` counts as set unless it is empty, `0`, `false` or `no` — the
/// Node tools take every non-empty value as set.
fn env_flag(value: Option<String>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let value = value.trim();
    !value.is_empty() && !matches!(value.to_ascii_lowercase().as_str(), "0" | "false" | "no")
}

fn split_option(arg: &str) -> Result<(&str, Option<&str>), String> {
    if !arg.starts_with("--") {
        return Err(format!("unexpected argument '{arg}'"));
    }
    match arg.find('=') {
        Some(position) => Ok((&arg[..position], Some(&arg[position + 1..]))),
        None => Ok((arg, None)),
    }
}

fn take_value(
    args: &[String],
    index: &mut usize,
    inline: Option<&str>,
    flag: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn resolve(root: &Path, value: &str) -> PathBuf {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        path
    } else {
        root.join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn verify_defaults_are_resolved_below_the_root() {
        let command = parse_args(args(&["verify", "--root", "repo"])).expect("command");
        let Command::Verify(options) = command else {
            panic!("expected verify");
        };
        assert_eq!(
            options.pdf,
            PathBuf::from("repo/source/grundkenntnistest-fragen.pdf")
        );
        assert_eq!(options.deck, PathBuf::from("repo/src/data"));
        assert_eq!(options.expect, 350);
        assert_eq!(
            options.images,
            Some(PathBuf::from("repo/src/assets/source"))
        );
        assert_eq!(
            options.image_hashes,
            Some(PathBuf::from("repo/04. Documentation/source-images.sha256"))
        );
    }

    #[test]
    fn verify_overrides_and_inline_values_are_supported() {
        // An absolute path stays untouched; which spelling is absolute depends
        // on the platform.
        let absolute = if cfg!(windows) {
            "C:\\tmp\\foo.pdf"
        } else {
            "/tmp/foo.pdf"
        };
        let command = parse_args(args(&[
            "verify",
            "--deck=custom/deck",
            "--expect",
            "12",
            "--pdf",
            absolute,
            "--images",
            "imgs",
            "--image-hashes=hashes.txt",
        ]))
        .expect("command");
        let Command::Verify(options) = command else {
            panic!("expected verify");
        };
        assert_eq!(options.deck, Path::new(".").join("custom/deck"));
        assert_eq!(options.expect, 12);
        assert_eq!(options.pdf, PathBuf::from(absolute));
        assert_eq!(options.images, Some(Path::new(".").join("imgs")));
        assert_eq!(
            options.image_hashes,
            Some(Path::new(".").join("hashes.txt"))
        );
    }

    #[test]
    fn content_accepts_root() {
        let command = parse_args(args(&["content", "--root", "repo"])).expect("command");
        let Command::Content(options) = command else {
            panic!("expected content");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
    }

    #[test]
    fn bad_arguments_are_errors() {
        assert!(parse_args(args(&[])).is_err());
        assert!(parse_args(args(&["nope"])).is_err());
        assert!(parse_args(args(&["verify", "--expect"])).is_err());
        assert!(parse_args(args(&["verify", "--expect", "many"])).is_err());
        assert!(parse_args(args(&["verify", "--unknown"])).is_err());
        assert!(parse_args(args(&["content", "--pdf", "x"])).is_err());
    }

    #[test]
    fn cards_takes_the_url_and_the_defaults() {
        let command =
            parse_args_with(args(&["cards", "file:///cards.html"]), no_env).expect("command");
        let Command::Cards(options) = command else {
            panic!("expected cards");
        };
        assert_eq!(options.url, "file:///cards.html");
        assert_eq!(options.port, 9222);
        assert_eq!(options.variants, vec!["58".to_string()]);
        assert_eq!(options.cards, 6);
        assert!(!options.report_only);
    }

    #[test]
    fn align_defaults_to_the_whole_deck_and_the_demo_folder() {
        let command =
            parse_args_with(args(&["align", "file:///cards.html"]), no_env).expect("command");
        let Command::Align(options) = command else {
            panic!("expected align");
        };
        assert_eq!(options.cards, 350);
        assert_eq!(options.out, PathBuf::from("tools/.demo/align.json"));
    }

    #[test]
    fn the_environment_of_the_node_tools_is_read() {
        let env = |name: &str| match name {
            "CDP_PORT" => Some("9333".to_string()),
            "VL" => Some("58, 0".to_string()),
            "N" => Some("12".to_string()),
            "REPORT_ONLY" => Some("1".to_string()),
            _ => None,
        };
        let command = parse_args_with(args(&["cards", "url"]), env).expect("command");
        let Command::Cards(options) = command else {
            panic!("expected cards");
        };
        assert_eq!(options.port, 9333);
        assert_eq!(options.variants, vec!["58".to_string(), "0".to_string()]);
        assert_eq!(options.cards, 12);
        assert!(options.report_only);
    }

    #[test]
    fn flags_win_over_the_environment() {
        let env = |name: &str| match name {
            "CDP_PORT" => Some("9333".to_string()),
            "VL" => Some("58".to_string()),
            "N" => Some("12".to_string()),
            "REPORT_ONLY" => Some("0".to_string()),
            _ => None,
        };
        let command = parse_args_with(
            args(&[
                "align",
                "url",
                "out.json",
                "--port=1234",
                "--variants",
                "0,31",
                "--cards",
                "350",
                "--report-only",
            ]),
            env,
        )
        .expect("command");
        let Command::Align(options) = command else {
            panic!("expected align");
        };
        assert_eq!(options.port, 1234);
        assert_eq!(options.variants, vec!["0".to_string(), "31".to_string()]);
        assert_eq!(options.cards, 350);
        assert_eq!(options.out, PathBuf::from("out.json"));
        assert!(options.report_only);
    }

    #[test]
    fn browser_arguments_are_checked() {
        // The URL is the one thing both commands need.
        assert!(parse_args_with(args(&["cards"]), no_env).is_err());
        assert!(parse_args_with(args(&["align"]), no_env).is_err());
        // A second positional is the report file of align, nothing else.
        assert!(parse_args_with(args(&["cards", "url", "out.json"]), no_env).is_err());
        assert!(parse_args_with(args(&["align", "url", "a.json", "b.json"]), no_env).is_err());
        assert!(parse_args_with(args(&["cards", "url", "--unknown"]), no_env).is_err());
        assert!(parse_args_with(args(&["cards", "url", "--port", "many"]), no_env).is_err());
        assert!(parse_args_with(args(&["cards", "url", "--cards", "-1"]), no_env).is_err());
        assert!(parse_args_with(args(&["cards", "url", "--variants", " , "]), no_env).is_err());
        // Help wins over everything else.
        assert_eq!(
            parse_args_with(args(&["cards", "--help"]), no_env),
            Ok(Command::Help)
        );
        assert_eq!(
            parse_args_with(args(&["align", "-h"]), no_env),
            Ok(Command::Help)
        );
    }
}
