//! Hand-rolled command line parsing for the `gkt` commands.

use std::path::{Path, PathBuf};

use crate::align::{self, AlignOptions};
use crate::audit::{self, AuditOptions};
use crate::build::BuildOptions;
use crate::cards::CardsOptions;
use crate::cdp;
use crate::contrast::{self, ContrastOptions};
use crate::deps::DepsOptions;
use crate::docs::DocsOptions;
use crate::gate::{self, GateOptions, Profile};
use crate::pdf::{self, PdfOptions};
use crate::release::ReleaseCommand;
use crate::verify::VerifyOptions;

/// Usage text printed for `--help` and argument errors.
pub const USAGE: &str = "\
Usage:
  gkt verify [--root <dir>] [--pdf <file>] [--deck <dir>] [--expect <n>]
             [--images <dir>] [--image-hashes <file>]
  gkt content [--root <dir>]
  gkt build [--root <dir>] [--download] [--site]
  gkt cards <url> [--port <n>] [--variants <list>] [--cards <n>] [--report-only]
  gkt align <url> [out.json] [--port <n>] [--variants <list>] [--cards <n>]
             [--report-only]
  gkt contrast <url> [measure|fix] [dirs] [out.css] [--port <n>]
             [--variants <list>] [--out <file>] [--debug] [--report-only]
  gkt audit [--root <dir>] [-q|--quiet]
  gkt gate [--root <dir>] [--profile webapp|stopwatch]
             [--fail-on critical|high|medium|low] [--offline]
             [--out <file>] [--json-out <file>] [--sbom-out <file>]
             [--release-version <tag>] [--commit <sha>] [--validate-sbom]
  gkt pdf [pdf] [report.txt] [--root <dir>] [--no-images] [--no-render]
  gkt docs [--root <dir>] [--advisory] [--json]
  gkt deps [--root <dir>] [--profile webapp|stopwatch] [--offline]
           [--markdown] [--json-out <file>] [--check-policy]
           [--should-open-pr] [--apply-safe-updates]
  gkt release prepare --repo <owner/name> [--bump auto|patch|minor|major]
                       [--root <dir>]
  gkt release guard --base <git ref> [--root <dir>]
  gkt release get <dotted.key> [--root <dir>]
  gkt release check-tag <tag> [--root <dir>]
  gkt release notes <version-or-tag> [--root <dir>]

Commands:
  verify   Extract the official catalogue and compare it with the deck
  content  Check background texts, banners, answer images and the service worker
  build    Build the single-file quiz and the site folder
  cards    Check overflow and banners of the cards in a Chrome (DevTools)
  align    Check the height of header and footer on both card sides
  contrast Measure the text contrasts of the cards and write correction rules
  audit    Scan the files for secrets, private keys and personal user paths
  gate     Run the release security, credentials, .gitignore and SBOM gate
  pdf      Check the print PDF against the card data
  docs     Check documentation links, anchors, Mermaid text and site assets
  deps     Check dependency health, licences and the cooldown policy
  release  Bump versions from merged pull requests, guard, inspect config and notes

Options:
  --root <dir>          Repository root for the default paths (default: .)
  --pdf <file>          Catalogue PDF (default: source/grundkenntnistest-fragen.pdf)
  --deck <dir>          Card data folder (default: src/data)
  --expect <n>          Expected records on both sides (default: 350; 0 = equal counts)
  --images <dir>        Answer images of the picture questions (default: src/assets/source)
  --image-hashes <file> Approved SHA-256 list (default: 04. Documentation/source-images.sha256)
  --port <n>            DevTools port of the Chrome (default: 9222, or $CDP_PORT)
  --variants <list>     Design variants, comma separated (default: 58, or $VL;
                        contrast measures all 59 directions)
  --cards <n>           Number of cards (default: 6 for cards, 350 for align, or $N)
  --out <file>          Where contrast writes the correction rules
                        (default: tools/.demo/contrast-fix.css)
  --debug               Print the measured background colours per finding (or $CC_DEBUG)
  --report-only         Print the report, but always exit with 0 (or $REPORT_ONLY;
                        an empty value, 0, false and no count as unset)
  -q, --quiet           Print nothing when the audit passes
  --no-images           Skip the picture-question image comparison (pdf)
  --no-render           Skip the rendered contrast spot check (pdf)
  --download            Build only the single-file HTML file (build)
  --site                Build only the site folder (build)
  --profile <name>      Profile for gate and deps: webapp or stopwatch (default: webapp)
  --fail-on <level>     Gate threshold: critical, high, medium or low (default: high)
  --offline             Skip online dependency audits and optional tools (gate, deps)
  --json-out <file>     Write the JSON report (gate, deps)
  --sbom-out <file>     Write the CycloneDX 1.5 SBOM (gate)
  --release-version <v> Release tag or version for the SBOM metadata (gate)
  --commit <sha>        Commit SHA for the SBOM metadata (gate)
  --validate-sbom       Validate the CycloneDX 1.5 SBOM (gate)
  --advisory            Review readability instead of the blocking checks (docs)
  --json                Emit JSON results to stdout (docs)
  --markdown            Print the dependency report as a Markdown table (deps)
  --check-policy        Print the loaded dependency policy and exit (deps)
  --should-open-pr      Print whether automated dependency PRs are enabled (deps)
  --apply-safe-updates  Apply safe minor and patch updates to pinned files (deps)
  --repo <owner/name>   GitHub repository of the merged pull requests (release prepare)
  --bump <part>         Version part: auto, patch, minor or major (default: auto)
  --base <git ref>      Base ref of the pull request to compare with (release guard)

Relative paths are resolved below --root. The three browser commands need a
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
    Build(BuildOptions),
    Cards(CardsOptions),
    Align(AlignOptions),
    Contrast(ContrastOptions),
    Audit(AuditOptions),
    Gate(GateOptions),
    Pdf(PdfOptions),
    Docs(DocsOptions),
    Deps(DepsOptions),
    Release(ReleaseCommand),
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
/// `VL`, `N` and `REPORT_ONLY`. `contrast` reads `CDP_PORT`, `CC_DEBUG` and
/// `REPORT_ONLY`.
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
        "build" => parse_build(rest),
        "cards" => parse_cards(rest, &env),
        "align" => parse_align(rest, &env),
        "contrast" => parse_contrast(rest, &env),
        "audit" => parse_audit(rest),
        "gate" => parse_gate(rest),
        "pdf" => parse_pdf(rest, &env),
        "docs" => parse_docs(rest),
        "deps" => parse_deps(rest),
        "release" => parse_release(rest),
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

/// `gkt build` mirrors `tools/build-quiz.py`: without a target it writes both
/// web versions, `--download` only the single file and `--site` only the site
/// folder.
fn parse_build(args: &[String]) -> Result<Command, String> {
    let mut root = PathBuf::from(".");
    let mut download = false;
    let mut site = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = PathBuf::from(take_value(args, &mut index, inline, flag)?),
            "--download" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                download = true;
            }
            "--site" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                site = true;
            }
            other => return Err(format!("unknown option '{other}' for build")),
        }
        index += 1;
    }
    Ok(Command::Build(BuildOptions {
        root,
        download,
        site,
    }))
}

/// `gkt audit` takes the root to scan and the quiet flag of
/// `tools/security_audit.py`; without a root it scans the repository of the
/// working directory.
fn parse_audit(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut quiet = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        if arg == "-q" || arg == "--quiet" {
            quiet = true;
            index += 1;
            continue;
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            other => return Err(format!("unknown option '{other}' for audit")),
        }
        index += 1;
    }

    Ok(Command::Audit(AuditOptions {
        root: root.unwrap_or_else(audit::default_root),
        quiet,
    }))
}

/// `gkt gate` mirrors `tools/security_gate.py`: the profile, the fail
/// threshold, the offline switch, the report paths and the SBOM options.
fn parse_gate(args: &[String]) -> Result<Command, String> {
    let mut root = PathBuf::from(".");
    let mut profile = Profile::Webapp;
    let mut fail_on = gate::Severity::High;
    let mut offline = false;
    let mut out: Option<PathBuf> = None;
    let mut json_out: Option<PathBuf> = None;
    let mut sbom_out: Option<PathBuf> = None;
    let mut release_version: Option<String> = None;
    let mut commit: Option<String> = None;
    let mut validate_sbom = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = PathBuf::from(take_value(args, &mut index, inline, flag)?),
            "--profile" => {
                let value = take_value(args, &mut index, inline, flag)?;
                profile = Profile::parse(&value).ok_or_else(|| {
                    format!("invalid value for --profile: '{value}' (expected webapp or stopwatch)")
                })?;
            }
            "--fail-on" => {
                let value = take_value(args, &mut index, inline, flag)?;
                fail_on = gate::Severity::parse(&value).ok_or_else(|| {
                    format!(
                        "invalid value for --fail-on: '{value}' (expected critical, high, medium or low)"
                    )
                })?;
            }
            "--offline" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                offline = true;
            }
            "--validate-sbom" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                validate_sbom = true;
            }
            "--out" => out = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            "--json-out" => {
                json_out = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?));
            }
            "--sbom-out" => {
                sbom_out = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?));
            }
            "--release-version" => {
                release_version = Some(take_value(args, &mut index, inline, flag)?);
            }
            "--commit" => commit = Some(take_value(args, &mut index, inline, flag)?),
            other => return Err(format!("unknown option '{other}' for gate")),
        }
        index += 1;
    }

    Ok(Command::Gate(GateOptions {
        root,
        profile,
        fail_on,
        offline,
        out,
        json_out,
        sbom_out,
        release_version,
        commit,
        validate_sbom,
    }))
}

/// `gkt pdf` mirrors `tools/pdfchk.py`: the PDF and the report are used as
/// given (relative to the working directory); the card data is read below the
/// repository root.
fn parse_pdf(args: &[String], env: &dyn Fn(&str) -> Option<String>) -> Result<Command, String> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Command::Help);
    }
    let mut positionals: Vec<String> = Vec::new();
    let mut root: Option<PathBuf> = None;
    let mut images = true;
    let mut render = true;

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
            "--root" => root = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            "--no-images" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                images = false;
            }
            "--no-render" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                render = false;
            }
            other => return Err(format!("unknown option '{other}' for pdf")),
        }
        index += 1;
    }

    let mut positionals = positionals.into_iter();
    let pdf = positionals
        .next()
        .unwrap_or_else(|| pdf::DEFAULT_PDF.to_string());
    let report = match positionals.next() {
        Some(report) => report,
        None => {
            let base = env("TEMP").unwrap_or_else(|| pdf::DEFAULT_REPORT_DIR.to_string());
            Path::new(&base)
                .join("pdfchk.txt")
                .to_string_lossy()
                .into_owned()
        }
    };
    if positionals.next().is_some() {
        return Err("too many arguments for pdf".to_string());
    }

    Ok(Command::Pdf(PdfOptions {
        root: root.unwrap_or_else(audit::default_root),
        pdf,
        report,
        images,
        render,
    }))
}

/// `gkt docs` mirrors `tools/check_documentation.py`: the deterministic checks
/// block, `--advisory` reviews readability and `--json` prints JSON results.
fn parse_docs(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut advisory = false;
    let mut json = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            "--advisory" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                advisory = true;
            }
            "--json" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                json = true;
            }
            other => return Err(format!("unknown option '{other}' for docs")),
        }
        index += 1;
    }

    Ok(Command::Docs(DocsOptions {
        root: root.unwrap_or_else(audit::default_root),
        advisory,
        json,
    }))
}

/// `gkt deps` mirrors the flags of `tools/deps_check.py`; without `--root` it
/// uses the repository above the working directory like the other native
/// tools (the Python tool defaults to the repository that contains `tools/`).
fn parse_deps(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut profile = Profile::Webapp;
    let mut offline = false;
    let mut markdown = false;
    let mut json_out: Option<PathBuf> = None;
    let mut check_policy = false;
    let mut should_open_pr = false;
    let mut apply_safe_updates = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            "--profile" => {
                let value = take_value(args, &mut index, inline, flag)?;
                profile = Profile::parse(&value).ok_or_else(|| {
                    format!("invalid value for --profile: '{value}' (expected webapp or stopwatch)")
                })?;
            }
            "--json-out" => {
                json_out = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?));
            }
            "--offline" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                offline = true;
            }
            "--markdown" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                markdown = true;
            }
            "--check-policy" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                check_policy = true;
            }
            "--should-open-pr" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                should_open_pr = true;
            }
            "--apply-safe-updates" => {
                if inline.is_some() {
                    return Err(format!("option '{flag}' takes no value"));
                }
                apply_safe_updates = true;
            }
            other => return Err(format!("unknown option '{other}' for deps")),
        }
        index += 1;
    }

    Ok(Command::Deps(DepsOptions {
        root: root.unwrap_or_else(audit::default_root),
        profile,
        offline,
        markdown,
        json_out,
        check_policy,
        should_open_pr,
        apply_safe_updates,
    }))
}

/// `gkt release` mirrors `tools/auto_release.py`: the sub-commands prepare,
/// guard, get, check-tag and notes. Without `--root` it uses the repository
/// of the working directory like the other native tools.
fn parse_release(args: &[String]) -> Result<Command, String> {
    let Some((subcommand, rest)) = args.split_first() else {
        return Err(
            "release needs a subcommand (prepare, guard, get, check-tag or notes)".to_string(),
        );
    };
    if subcommand == "-h" || subcommand == "--help" {
        return Ok(Command::Help);
    }
    match subcommand.as_str() {
        "prepare" => parse_release_prepare(rest),
        "guard" => parse_release_guard(rest),
        "get" => {
            parse_release_positional(rest, "get", |key, root| ReleaseCommand::Get { key, root })
        }
        "check-tag" => parse_release_positional(rest, "check-tag", |tag, root| {
            ReleaseCommand::CheckTag { tag, root }
        }),
        "notes" => parse_release_positional(rest, "notes", |version, root| ReleaseCommand::Notes {
            version,
            root,
        }),
        other => Err(format!("unknown release subcommand '{other}'")),
    }
}

fn parse_release_prepare(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut repo: Option<String> = None;
    let mut bump = "auto".to_string();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            "--repo" => repo = Some(take_value(args, &mut index, inline, flag)?),
            "--bump" => {
                let value = take_value(args, &mut index, inline, flag)?;
                if !crate::release::BUMPS.contains(&value.as_str()) {
                    return Err(format!(
                        "invalid value for --bump: '{value}' (expected auto, patch, minor or major)"
                    ));
                }
                bump = value;
            }
            other => return Err(format!("unknown option '{other}' for release prepare")),
        }
        index += 1;
    }
    let repo = repo.ok_or_else(|| "release prepare needs --repo <owner/name>".to_string())?;
    Ok(Command::Release(ReleaseCommand::Prepare {
        repo,
        bump,
        root: root.unwrap_or_else(audit::default_root),
    }))
}

fn parse_release_guard(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut base: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            "--base" => base = Some(take_value(args, &mut index, inline, flag)?),
            other => return Err(format!("unknown option '{other}' for release guard")),
        }
        index += 1;
    }
    let base = base.ok_or_else(|| "release guard needs --base <git ref>".to_string())?;
    Ok(Command::Release(ReleaseCommand::Guard {
        base,
        root: root.unwrap_or_else(audit::default_root),
    }))
}

fn parse_release_positional<F>(args: &[String], command: &str, build: F) -> Result<Command, String>
where
    F: FnOnce(String, PathBuf) -> ReleaseCommand,
{
    let mut root: Option<PathBuf> = None;
    let mut positionals: Vec<String> = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        if !arg.starts_with("--") {
            positionals.push(arg.clone());
            index += 1;
            continue;
        }
        let (flag, inline) = split_option(arg)?;
        match flag {
            "--root" => root = Some(PathBuf::from(take_value(args, &mut index, inline, flag)?)),
            other => return Err(format!("unknown option '{other}' for release {command}")),
        }
        index += 1;
    }
    let mut positionals = positionals.into_iter();
    let Some(value) = positionals.next() else {
        return Err(format!("release {command} needs an argument"));
    };
    if positionals.next().is_some() {
        return Err(format!("too many arguments for release {command}"));
    }
    Ok(Command::Release(build(
        value,
        root.unwrap_or_else(audit::default_root),
    )))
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

/// The arguments of `gkt contrast`: the URL, the mode, the directions and the
/// output file, in the order of `tools/contrast-check.mjs`.
fn parse_contrast(
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Command, String> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Command::Help);
    }
    let mut positionals: Vec<String> = Vec::new();
    let mut port: Option<u16> = None;
    let mut variants: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut debug = false;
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
                variants = Some(take_value(args, &mut index, inline, flag)?);
            }
            "--out" => {
                let value = take_value(args, &mut index, inline, flag)?;
                out = Some(PathBuf::from(value));
            }
            "--debug" => debug = true,
            "--report-only" => report_only = true,
            other => return Err(format!("unknown option '{other}' for contrast")),
        }
        index += 1;
    }

    let mut positionals = positionals.into_iter();
    let Some(url) = positionals.next() else {
        return Err("contrast needs the URL of the card page".to_string());
    };
    let mut rest: Vec<String> = positionals.collect();
    /* The second positional is the mode when it names one; otherwise it is the
    list of directions, the way the Node tool treats an unknown mode. */
    let mut fix = false;
    if let Some(first) = rest.first() {
        if first == "measure" || first == "fix" {
            fix = first == "fix";
            rest.remove(0);
        }
    }
    let mut rest = rest.into_iter();
    let dirs = rest.next();
    let out_positional = rest.next();
    if rest.next().is_some() {
        return Err("too many arguments for contrast".to_string());
    }

    let variants = match variants {
        Some(value) => contrast_variants(&value).unwrap_or_default(),
        None => match dirs {
            Some(value) => contrast_variants(&value).unwrap_or_else(contrast::all_variants),
            None => contrast::all_variants(),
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

    Ok(Command::Contrast(ContrastOptions {
        url,
        port,
        fix,
        variants,
        out: out
            .or_else(|| out_positional.map(PathBuf::from))
            .unwrap_or_else(contrast::default_out),
        debug: debug || env_flag(env("CC_DEBUG")),
        report_only: report_only || env_flag(env("REPORT_ONLY")),
        ready_attempts: contrast::READY_ATTEMPTS,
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

/// The directions of `gkt contrast`: `all` stands for every variant, an empty
/// value for none at all.
fn contrast_variants(value: &str) -> Option<Vec<String>> {
    if value.trim().is_empty() {
        return None;
    }
    if value == "all" {
        return Some(contrast::all_variants());
    }
    Some(split_variants(value))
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
    fn build_defaults_to_both_targets_and_accepts_the_flags() {
        let command = parse_args(args(&["build"])).expect("command");
        let Command::Build(options) = command else {
            panic!("expected build");
        };
        assert_eq!(options.root, PathBuf::from("."));
        assert!(!options.download);
        assert!(!options.site);

        let command =
            parse_args(args(&["build", "--root", "repo", "--download"])).expect("command");
        let Command::Build(options) = command else {
            panic!("expected build");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
        assert!(options.download);
        assert!(!options.site);

        let command = parse_args(args(&["build", "--site", "--root=repo"])).expect("command");
        let Command::Build(options) = command else {
            panic!("expected build");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
        assert!(!options.download);
        assert!(options.site);

        let command = parse_args(args(&["build", "--download", "--site"])).expect("command");
        let Command::Build(options) = command else {
            panic!("expected build");
        };
        assert!(options.download);
        assert!(options.site);
    }

    #[test]
    fn build_arguments_are_checked() {
        assert!(parse_args(args(&["build", "--unknown"])).is_err());
        assert!(parse_args(args(&["build", "positional"])).is_err());
        assert!(parse_args(args(&["build", "--root"])).is_err());
        assert!(parse_args(args(&["build", "--download=1"])).is_err());
        assert_eq!(parse_args(args(&["build", "--help"])), Ok(Command::Help));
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

    #[test]
    fn contrast_takes_the_arguments_of_the_node_tool() {
        let command = parse_args_with(
            args(&["contrast", "file:///cards.html", "measure", "58"]),
            no_env,
        )
        .expect("command");
        let Command::Contrast(options) = command else {
            panic!("expected contrast");
        };
        assert_eq!(options.url, "file:///cards.html");
        assert!(!options.fix);
        assert_eq!(options.variants, vec!["58".to_string()]);
        assert_eq!(options.port, 9222);
        assert_eq!(options.out, contrast::default_out());
        assert!(!options.debug);
        assert!(!options.report_only);
        assert_eq!(options.ready_attempts, contrast::READY_ATTEMPTS);
    }

    #[test]
    fn contrast_measures_all_directions_by_default() {
        let command = parse_args_with(args(&["contrast", "url"]), no_env).expect("command");
        let Command::Contrast(options) = command else {
            panic!("expected contrast");
        };
        assert_eq!(options.variants.len(), 59);
        assert_eq!(options.variants[0], "0");
        assert_eq!(options.variants[58], "58");
        assert!(!options.fix);
    }

    #[test]
    fn contrast_writes_the_rules_in_the_mode_fix() {
        let command = parse_args_with(args(&["contrast", "url", "fix", "0,1", "out.css"]), no_env)
            .expect("command");
        let Command::Contrast(options) = command else {
            panic!("expected contrast");
        };
        assert!(options.fix);
        assert_eq!(options.variants, vec!["0".to_string(), "1".to_string()]);
        assert_eq!(options.out, PathBuf::from("out.css"));
    }

    #[test]
    fn contrast_reads_an_unknown_mode_as_the_directions() {
        // `node tools/contrast-check.mjs <url> all` measures every direction.
        let command = parse_args_with(args(&["contrast", "url", "all"]), no_env).expect("command");
        let Command::Contrast(options) = command else {
            panic!("expected contrast");
        };
        assert!(!options.fix);
        assert_eq!(options.variants.len(), 59);
    }

    #[test]
    fn contrast_flags_win_over_the_positionals() {
        let command = parse_args_with(
            args(&[
                "contrast",
                "url",
                "fix",
                "58",
                "a.css",
                "--port=1234",
                "--variants",
                "0,31",
                "--out",
                "b.css",
                "--debug",
                "--report-only",
            ]),
            no_env,
        )
        .expect("command");
        let Command::Contrast(options) = command else {
            panic!("expected contrast");
        };
        assert!(options.fix);
        assert_eq!(options.port, 1234);
        assert_eq!(options.variants, vec!["0".to_string(), "31".to_string()]);
        assert_eq!(options.out, PathBuf::from("b.css"));
        assert!(options.debug);
        assert!(options.report_only);
    }

    #[test]
    fn contrast_reads_the_environment_of_the_node_tool() {
        let env = |name: &str| match name {
            "CDP_PORT" => Some("9333".to_string()),
            "CC_DEBUG" => Some("1".to_string()),
            "REPORT_ONLY" => Some("1".to_string()),
            _ => None,
        };
        let command = parse_args_with(args(&["contrast", "url"]), env).expect("command");
        let Command::Contrast(options) = command else {
            panic!("expected contrast");
        };
        assert_eq!(options.port, 9333);
        assert!(options.debug);
        assert!(options.report_only);
    }

    #[test]
    fn contrast_arguments_are_checked() {
        assert!(parse_args_with(args(&["contrast"]), no_env).is_err());
        assert!(
            parse_args_with(
                args(&["contrast", "url", "measure", "58", "a.css", "b.css"]),
                no_env
            )
            .is_err()
        );
        assert!(parse_args_with(args(&["contrast", "url", "--unknown"]), no_env).is_err());
        assert!(parse_args_with(args(&["contrast", "url", "--port", "many"]), no_env).is_err());
        assert!(parse_args_with(args(&["contrast", "url", "--variants", " , "]), no_env).is_err());
        assert!(parse_args_with(args(&["contrast", "url", "--out"]), no_env).is_err());
        assert_eq!(
            parse_args_with(args(&["contrast", "--help"]), no_env),
            Ok(Command::Help)
        );
    }

    #[test]
    fn audit_takes_the_root_and_the_quiet_flag() {
        let command = parse_args(args(&["audit", "--root", "repo"])).expect("command");
        let Command::Audit(options) = command else {
            panic!("expected audit");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
        assert!(!options.quiet);

        for flag in ["-q", "--quiet"] {
            let command = parse_args(args(&["audit", flag])).expect("command");
            let Command::Audit(options) = command else {
                panic!("expected audit");
            };
            assert!(options.quiet, "{flag}");
        }

        let command = parse_args(args(&["audit", "--root=repo", "-q"])).expect("command");
        let Command::Audit(options) = command else {
            panic!("expected audit");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
        assert!(options.quiet);
    }

    #[test]
    fn audit_without_arguments_scans_the_repository_of_the_working_directory() {
        let command = parse_args(args(&["audit"])).expect("command");
        let Command::Audit(options) = command else {
            panic!("expected audit");
        };
        assert_eq!(options.root, audit::default_root());
        assert!(!options.quiet);
    }

    #[test]
    fn audit_arguments_are_checked() {
        assert!(parse_args(args(&["audit", "--unknown"])).is_err());
        assert!(parse_args(args(&["audit", "--root"])).is_err());
        assert!(parse_args(args(&["audit", "positional"])).is_err());
        assert_eq!(parse_args(args(&["audit", "--help"])), Ok(Command::Help));
    }

    #[test]
    fn docs_takes_the_root_and_the_review_flags() {
        let command = parse_args(args(&["docs"])).expect("command");
        let Command::Docs(options) = command else {
            panic!("expected docs");
        };
        assert_eq!(options.root, audit::default_root());
        assert!(!options.advisory);
        assert!(!options.json);

        let command = parse_args(args(&["docs", "--root", "repo"])).expect("command");
        let Command::Docs(options) = command else {
            panic!("expected docs");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
        assert!(!options.advisory);
        assert!(!options.json);

        let command =
            parse_args(args(&["docs", "--root=repo", "--advisory", "--json"])).expect("command");
        let Command::Docs(options) = command else {
            panic!("expected docs");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
        assert!(options.advisory);
        assert!(options.json);
    }

    #[test]
    fn docs_arguments_are_checked() {
        assert!(parse_args(args(&["docs", "--unknown"])).is_err());
        assert!(parse_args(args(&["docs", "--root"])).is_err());
        assert!(parse_args(args(&["docs", "positional"])).is_err());
        assert!(parse_args(args(&["docs", "--advisory=1"])).is_err());
        assert!(parse_args(args(&["docs", "--json=1"])).is_err());
        assert_eq!(parse_args(args(&["docs", "--help"])), Ok(Command::Help));
        assert_eq!(parse_args(args(&["docs", "-h"])), Ok(Command::Help));
    }

    #[test]
    fn deps_takes_the_flags_and_the_defaults() {
        let command = parse_args(args(&["deps"])).expect("command");
        let Command::Deps(options) = command else {
            panic!("expected deps");
        };
        assert_eq!(options.root, audit::default_root());
        assert_eq!(options.profile, Profile::Webapp);
        assert!(!options.offline);
        assert!(!options.markdown);
        assert_eq!(options.json_out, None);
        assert!(!options.check_policy);
        assert!(!options.should_open_pr);
        assert!(!options.apply_safe_updates);

        let command = parse_args(args(&[
            "deps",
            "--root=repo",
            "--profile",
            "stopwatch",
            "--offline",
            "--markdown",
            "--json-out",
            "reports/deps.json",
            "--check-policy",
            "--should-open-pr",
            "--apply-safe-updates",
        ]))
        .expect("command");
        let Command::Deps(options) = command else {
            panic!("expected deps");
        };
        assert_eq!(options.root, PathBuf::from("repo"));
        assert_eq!(options.profile, Profile::Stopwatch);
        assert!(options.offline);
        assert!(options.markdown);
        assert_eq!(options.json_out, Some(PathBuf::from("reports/deps.json")));
        assert!(options.check_policy);
        assert!(options.should_open_pr);
        assert!(options.apply_safe_updates);
    }

    #[test]
    fn deps_arguments_are_checked() {
        assert!(parse_args(args(&["deps", "--unknown"])).is_err());
        assert!(parse_args(args(&["deps", "--root"])).is_err());
        assert!(parse_args(args(&["deps", "positional"])).is_err());
        assert!(parse_args(args(&["deps", "--profile", "nope"])).is_err());
        assert!(parse_args(args(&["deps", "--offline=1"])).is_err());
        assert!(parse_args(args(&["deps", "--markdown=1"])).is_err());
        assert!(parse_args(args(&["deps", "--check-policy=1"])).is_err());
        assert!(parse_args(args(&["deps", "--should-open-pr=1"])).is_err());
        assert!(parse_args(args(&["deps", "--apply-safe-updates=1"])).is_err());
        assert!(parse_args(args(&["deps", "--json-out"])).is_err());
        assert_eq!(parse_args(args(&["deps", "--help"])), Ok(Command::Help));
    }

    #[test]
    fn release_takes_the_subcommands_and_their_flags() {
        let command =
            parse_args(args(&["release", "prepare", "--repo", "owner/name"])).expect("prepare");
        assert_eq!(
            command,
            Command::Release(ReleaseCommand::Prepare {
                repo: "owner/name".to_string(),
                bump: "auto".to_string(),
                root: audit::default_root(),
            })
        );

        let command = parse_args(args(&[
            "release",
            "prepare",
            "--repo",
            "owner/name",
            "--bump=minor",
            "--root",
            "repo",
        ]))
        .expect("prepare");
        assert_eq!(
            command,
            Command::Release(ReleaseCommand::Prepare {
                repo: "owner/name".to_string(),
                bump: "minor".to_string(),
                root: PathBuf::from("repo"),
            })
        );

        let command = parse_args(args(&["release", "guard", "--base", "main", "--root=repo"]))
            .expect("guard");
        assert_eq!(
            command,
            Command::Release(ReleaseCommand::Guard {
                base: "main".to_string(),
                root: PathBuf::from("repo"),
            })
        );

        let command = parse_args(args(&["release", "get", "changelog.path"])).expect("get");
        assert_eq!(
            command,
            Command::Release(ReleaseCommand::Get {
                key: "changelog.path".to_string(),
                root: audit::default_root(),
            })
        );

        let command = parse_args(args(&["release", "check-tag", "v1.2.3", "--root", "repo"]))
            .expect("check-tag");
        assert_eq!(
            command,
            Command::Release(ReleaseCommand::CheckTag {
                tag: "v1.2.3".to_string(),
                root: PathBuf::from("repo"),
            })
        );

        let command =
            parse_args(args(&["release", "notes", "--root", "repo", "v1.2.3"])).expect("notes");
        assert_eq!(
            command,
            Command::Release(ReleaseCommand::Notes {
                version: "v1.2.3".to_string(),
                root: PathBuf::from("repo"),
            })
        );
    }

    #[test]
    fn release_arguments_are_checked() {
        assert!(parse_args(args(&["release"])).is_err());
        assert!(parse_args(args(&["release", "nope"])).is_err());
        assert!(parse_args(args(&["release", "prepare"])).is_err());
        assert!(parse_args(args(&["release", "prepare", "--repo"])).is_err());
        assert!(
            parse_args(args(&[
                "release", "prepare", "--repo", "o/n", "--bump", "nope"
            ]))
            .is_err()
        );
        assert!(parse_args(args(&["release", "prepare", "--repo", "o/n", "extra"])).is_err());
        assert!(parse_args(args(&["release", "guard"])).is_err());
        assert!(parse_args(args(&["release", "guard", "--base"])).is_err());
        assert!(parse_args(args(&["release", "get"])).is_err());
        assert!(parse_args(args(&["release", "get", "a", "b"])).is_err());
        assert!(parse_args(args(&["release", "check-tag"])).is_err());
        assert!(parse_args(args(&["release", "notes"])).is_err());
        assert!(parse_args(args(&["release", "get", "tag_prefix", "--unknown"])).is_err());
        assert!(parse_args(args(&["release", "get", "--root"])).is_err());
        assert_eq!(parse_args(args(&["release", "--help"])), Ok(Command::Help));
        assert_eq!(parse_args(args(&["release", "-h"])), Ok(Command::Help));
        assert_eq!(
            parse_args(args(&["release", "prepare", "--help"])),
            Ok(Command::Help)
        );
        assert_eq!(
            parse_args(args(&["release", "get", "--help"])),
            Ok(Command::Help)
        );
    }
}
