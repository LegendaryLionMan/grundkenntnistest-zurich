//! Hand-rolled command line parsing for `gkt verify` and `gkt content`.

use std::path::{Path, PathBuf};

use crate::verify::VerifyOptions;

/// Usage text printed for `--help` and argument errors.
pub const USAGE: &str = "\
Usage:
  gkt verify [--root <dir>] [--pdf <file>] [--deck <dir>] [--expect <n>]
             [--images <dir>] [--image-hashes <file>]
  gkt content [--root <dir>]

Commands:
  verify   Extract the official catalogue and compare it with the deck
  content  Check background texts, banners, answer images and the service worker

Options:
  --root <dir>          Repository root for the default paths (default: .)
  --pdf <file>          Catalogue PDF (default: source/grundkenntnistest-fragen.pdf)
  --deck <dir>          Card data folder (default: src/data)
  --expect <n>          Expected records on both sides (default: 350; 0 = equal counts)
  --images <dir>        Answer images of the picture questions (default: src/assets/source)
  --image-hashes <file> Approved SHA-256 list (default: 04. Documentation/source-images.sha256)

Relative paths are resolved below --root.";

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
}

/// Parses the arguments after the program name.
pub fn parse_args<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = args.into_iter().collect();
    let Some((command, rest)) = args.split_first() else {
        return Err("missing command".to_string());
    };
    match command.as_str() {
        "-h" | "--help" | "help" => Ok(Command::Help),
        "verify" => parse_verify(rest),
        "content" => parse_content(rest),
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
}
