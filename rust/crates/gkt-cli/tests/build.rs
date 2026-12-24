//! Integration tests for `gkt build`, the port of `tools/build-quiz.py`.
//!
//! The fixture is assembled in a temporary root outside the repository. Its
//! expected outputs and error messages were taken from a run of the Python
//! reference on the same fixture.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("gkt-build-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary root");
        TempRoot { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

const BANNERS_JS: &str = r#"window.BANNERS = {
 "1": "assets/banners/banner-002.jpg",
 "2": "assets/banners/banner-001.jpg",
 "3": "assets/banners/banner-001.jpg",
 "4": "assets/banners/banner-010.jpg",
};
"#;

const GAME_CSS: &str = r#"@font-face{ font-family:'Alpha'; src:url('../src/assets/fonts/Alpha-400.woff2') format('woff2'); }
@font-face{ font-family:'Beta'; src:url('../src/assets/fonts/Beta-700.woff2') format('woff2'); }
@font-face{ font-family:'Alpha'; src:url('../src/assets/fonts/Alpha-400.woff2') format('woff2'); }
body{ color:#14213D; background:url('../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg'); }
"#;

const INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="de-CH">
<head>
<!-- PWA-BEGIN -->
<link rel="manifest" href="manifest.webmanifest">
<!-- PWA-END -->
<link rel="stylesheet" href="game.css">
</head>
<body>
<script src="../src/data/00-core.js"></script>
<script src="../src/explain.js"></script>
<script src="../src/banners.js"></script>
<script src="../src/img-desc.js"></script>
<script src="pages.js"></script>
<script src="wasm.js"></script>
<script src="host.js"></script>
	<!-- PWA-BEGIN -->
<script>serviceWorker</script>
<!-- PWA-END -->
</body>
</html>
"#;

const SW_JS: &str = r#"const SHELL = [
  './',
  'index.html',
  'game.css',
  'assets.js',
  'data/00-core.js',
  'assets/splash.webp',
  'manifest.webmanifest',
  'sw.js'
];
const ESSENTIAL = [
  'assets/fonts/Alpha-400.woff2',
  'assets/source/q055_a.png'
];
"#;

const TEXT_FILES: &[(&str, &str)] = &[
    ("src/banners.js", BANNERS_JS),
    ("src/explain.js", "window.EXPLAIN = [];\n"),
    ("src/img-desc.js", "window.IMG_DESC = {};\n"),
    ("src/data/00-core.js", "window.CORE = 1;\n"),
    (
        "play/pages.js",
        "/* page </script> marker */\nwindow.PAGES = 1;\n",
    ),
    ("play/host.js", "// Grüsse\nwindow.HOST = true;\n"),
    ("play/wasm.js", "window.WASM = \"AA==\";\n"),
    ("play/game.css", GAME_CSS),
    ("play/index.html", INDEX_HTML),
    ("play/manifest.webmanifest", "{\"name\":\"Fixture\"}\n"),
    ("play/sw.js", SW_JS),
];

const BINARY_FILES: &[(&str, &[u8])] = &[
    ("web/banners/banner-001.webp", b"RIFF0001WEBP"),
    ("web/banners/banner-002.webp", b"RIFF0002WEBP"),
    ("web/banners/banner-010.webp", b"RIFF0010WEBP"),
    ("web/banners/banner-003.webp", b"RIFFEXTRAWEBP"),
    ("web/splash.webp", b"RIFFSPLASH"),
    ("src/assets/fonts/Alpha-400.woff2", b"WOF2ALPHA"),
    ("src/assets/fonts/Beta-700.woff2", b"WOF2BETA"),
    ("play/assets/tell-pass.jpg", b"JPGPASS"),
    ("play/assets/tell-fail.jpg", b"JPGFAIL"),
    ("play/assets/icon-192.png", b"PNG192"),
    ("play/assets/icon-512.png", b"PNG512"),
    ("play/assets/icon-maskable-512.png", b"PNGMASK"),
    ("play/assets/apple-touch-icon.png", b"PNGAPPLE"),
];

const PICTURE_CARDS: [u32; 3] = [55, 110, 289];

fn source_images() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for card in PICTURE_CARDS {
        for letter in ['a', 'b', 'c', 'd'] {
            let mut data = Vec::new();
            data.extend_from_slice(b"\x89PNG\r\n\x1a\n");
            data.extend_from_slice(format!("PNG{card}{letter}").as_bytes());
            data.extend_from_slice(b"IEND\x00\x00\x00\x00");
            files.push((format!("src/assets/source/q{card:03}_{letter}.png"), data));
        }
    }
    files
}

fn write_file(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, bytes).expect("write fixture file");
}

fn build_fixture(root: &Path) {
    for (relative, text) in TEXT_FILES {
        write_file(root, relative, text.as_bytes());
    }
    for (relative, bytes) in BINARY_FILES {
        write_file(root, relative, bytes);
    }
    for (relative, bytes) in source_images() {
        write_file(root, &relative, &bytes);
    }
}

fn fixture(label: &str) -> TempRoot {
    let temp = TempRoot::new(label);
    build_fixture(temp.path());
    temp
}

fn run_gkt<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    Command::new(env!("CARGO_BIN_EXE_gkt"))
        .args(args)
        .output()
        .expect("run gkt")
}

fn run_build(root: &Path, flags: &[&str]) -> Output {
    let mut args: Vec<OsString> = vec![
        OsString::from("build"),
        OsString::from("--root"),
        root.as_os_str().to_os_string(),
    ];
    args.extend(flags.iter().map(OsString::from));
    run_gkt(args)
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The platform line endings of Python's `print()` on the same system.
fn platform_text(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

/// A path as Python's `os.path.relpath` prints it on this system.
fn relative_path(parts: &[&str]) -> String {
    parts.join(std::path::MAIN_SEPARATOR_STR)
}

fn download_line() -> String {
    platform_text(&format!(
        "download: {} (0.0 MB)\n",
        relative_path(&["download", "Grundkenntnistest-Zuerich-Quiz.html"])
    ))
}

fn site_line() -> String {
    platform_text("site: site (0.0 MB)\n")
}

fn list_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files);
    files.sort();
    files
}

fn collect_files(base: &Path, directory: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).expect("read directory") {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        if path.is_dir() {
            collect_files(base, &path, files);
        } else {
            let relative = path.strip_prefix(base).expect("relative path");
            let joined = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            files.push(joined);
        }
    }
}

fn download_path(root: &Path) -> PathBuf {
    root.join("download")
        .join("Grundkenntnistest-Zuerich-Quiz.html")
}

const EXPECTED_DOWNLOAD: &str = r#"<!DOCTYPE html>
<!-- Generated by tools/build-quiz.py. Do not edit by hand. -->
<html lang="de-CH">
<head>
<style>
@font-face{ font-family:'Alpha'; src:url('data:font/woff2;base64,V09GMkFMUEhB') format('woff2'); }
@font-face{ font-family:'Beta'; src:url('data:font/woff2;base64,V09GMkJFVEE=') format('woff2'); }
@font-face{ font-family:'Alpha'; src:url('data:font/woff2;base64,V09GMkFMUEhB') format('woff2'); }
body{ color:#14213D; background:url('../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg'); }
</style>
</head>
<body>
<script>
window.CORE = 1;

</script>
<script>
window.EXPLAIN = [];

</script>
<script>
window.BANNERS = {
 "1": "assets/banners/banner-002.jpg",
 "2": "assets/banners/banner-001.jpg",
 "3": "assets/banners/banner-001.jpg",
 "4": "assets/banners/banner-010.jpg",
};

</script>
<script>
window.IMG_DESC = {};

</script>
<script>
/* page <\/script> marker */
window.PAGES = 1;

</script>
<script>
window.WASM = "AA==";

</script>
<script>window.QUIZ_ASSETS = {"../src/assets/banners/banner-001.jpg": "data:image/webp;base64,UklGRjAwMDFXRUJQ", "../src/assets/banners/banner-002.jpg": "data:image/webp;base64,UklGRjAwMDJXRUJQ", "../src/assets/banners/banner-010.jpg": "data:image/webp;base64,UklGRjAwMTBXRUJQ", "../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg": "data:image/webp;base64,UklGRlNQTEFTSA==", "../src/assets/source/q055_a.png": "data:image/png;base64,iVBORw0KGgpQTkc1NWFJRU5EAAAAAA==", "../src/assets/source/q055_b.png": "data:image/png;base64,iVBORw0KGgpQTkc1NWJJRU5EAAAAAA==", "../src/assets/source/q055_c.png": "data:image/png;base64,iVBORw0KGgpQTkc1NWNJRU5EAAAAAA==", "../src/assets/source/q055_d.png": "data:image/png;base64,iVBORw0KGgpQTkc1NWRJRU5EAAAAAA==", "../src/assets/source/q110_a.png": "data:image/png;base64,iVBORw0KGgpQTkcxMTBhSUVORAAAAAA=", "../src/assets/source/q110_b.png": "data:image/png;base64,iVBORw0KGgpQTkcxMTBiSUVORAAAAAA=", "../src/assets/source/q110_c.png": "data:image/png;base64,iVBORw0KGgpQTkcxMTBjSUVORAAAAAA=", "../src/assets/source/q110_d.png": "data:image/png;base64,iVBORw0KGgpQTkcxMTBkSUVORAAAAAA=", "../src/assets/source/q289_a.png": "data:image/png;base64,iVBORw0KGgpQTkcyODlhSUVORAAAAAA=", "../src/assets/source/q289_b.png": "data:image/png;base64,iVBORw0KGgpQTkcyODliSUVORAAAAAA=", "../src/assets/source/q289_c.png": "data:image/png;base64,iVBORw0KGgpQTkcyODljSUVORAAAAAA=", "../src/assets/source/q289_d.png": "data:image/png;base64,iVBORw0KGgpQTkcyODlkSUVORAAAAAA=", "assets/tell-fail.jpg": "data:image/jpeg;base64,SlBHRkFJTA==", "assets/tell-pass.jpg": "data:image/jpeg;base64,SlBHUEFTUw=="};</script>
<script>
// Grüsse
window.HOST = true;

</script>
</body>
</html>
"#;

const EXPECTED_SITE_ASSETS_JS: &str = r#"window.QUIZ_ASSETS = {"../src/assets/banners/banner-001.jpg": "assets/banners/banner-001.webp", "../src/assets/banners/banner-002.jpg": "assets/banners/banner-002.webp", "../src/assets/banners/banner-010.jpg": "assets/banners/banner-010.webp", "../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg": "assets/splash.webp", "../src/assets/source/q055_a.png": "assets/source/q055_a.png", "../src/assets/source/q055_b.png": "assets/source/q055_b.png", "../src/assets/source/q055_c.png": "assets/source/q055_c.png", "../src/assets/source/q055_d.png": "assets/source/q055_d.png", "../src/assets/source/q110_a.png": "assets/source/q110_a.png", "../src/assets/source/q110_b.png": "assets/source/q110_b.png", "../src/assets/source/q110_c.png": "assets/source/q110_c.png", "../src/assets/source/q110_d.png": "assets/source/q110_d.png", "../src/assets/source/q289_a.png": "assets/source/q289_a.png", "../src/assets/source/q289_b.png": "assets/source/q289_b.png", "../src/assets/source/q289_c.png": "assets/source/q289_c.png", "../src/assets/source/q289_d.png": "assets/source/q289_d.png", "assets/tell-fail.jpg": "assets/tell-fail.jpg", "assets/tell-pass.jpg": "assets/tell-pass.jpg"};
"#;

const EXPECTED_SITE_GAME_CSS: &str = "@font-face{ font-family:'Alpha'; src:url('assets/fonts/Alpha-400.woff2') format('woff2'); }\n\
@font-face{ font-family:'Beta'; src:url('assets/fonts/Beta-700.woff2') format('woff2'); }\n\
@font-face{ font-family:'Alpha'; src:url('assets/fonts/Alpha-400.woff2') format('woff2'); }\n\
body{ color:#14213D; background:url('../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg'); }\n";

const EXPECTED_SITE_INDEX: &str = "<!DOCTYPE html>\n\
<html lang=\"de-CH\">\n\
<head>\n\
<!-- PWA-BEGIN -->\n\
<link rel=\"manifest\" href=\"manifest.webmanifest\">\n\
<!-- PWA-END -->\n\
<link rel=\"stylesheet\" href=\"game.css\">\n\
</head>\n\
<body>\n\
<script src=\"data/00-core.js\"></script>\n\
<script src=\"explain.js\"></script>\n\
<script src=\"banners.js\"></script>\n\
<script src=\"img-desc.js\"></script>\n\
<script src=\"pages.js\"></script>\n\
<script src=\"wasm.js\"></script>\n\
<script src=\"assets.js\"></script>\n\
<script src=\"host.js\"></script>\n\
\t<!-- PWA-BEGIN -->\n\
<script>serviceWorker</script>\n\
<!-- PWA-END -->\n\
</body>\n\
</html>\n";

const SITE_FILES: &[&str] = &[
    "assets.js",
    "assets/apple-touch-icon.png",
    "assets/banners/banner-001.webp",
    "assets/banners/banner-002.webp",
    "assets/banners/banner-010.webp",
    "assets/fonts/Alpha-400.woff2",
    "assets/fonts/Beta-700.woff2",
    "assets/icon-192.png",
    "assets/icon-512.png",
    "assets/icon-maskable-512.png",
    "assets/source/q055_a.png",
    "assets/source/q055_b.png",
    "assets/source/q055_c.png",
    "assets/source/q055_d.png",
    "assets/source/q110_a.png",
    "assets/source/q110_b.png",
    "assets/source/q110_c.png",
    "assets/source/q110_d.png",
    "assets/source/q289_a.png",
    "assets/source/q289_b.png",
    "assets/source/q289_c.png",
    "assets/source/q289_d.png",
    "assets/splash.webp",
    "assets/tell-fail.jpg",
    "assets/tell-pass.jpg",
    "banners.js",
    "data/00-core.js",
    "explain.js",
    "game.css",
    "host.js",
    "img-desc.js",
    "index.html",
    "manifest.webmanifest",
    "pages.js",
    "sw.js",
    "wasm.js",
];

#[test]
fn build_both_writes_the_same_download_and_site_as_python() {
    let temp = fixture("both");
    let output = run_build(temp.path(), &[]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(stderr_of(&output), "");
    assert_eq!(
        stdout_of(&output),
        format!("{}{}", download_line(), site_line())
    );

    let download = fs::read_to_string(download_path(temp.path())).expect("read download");
    assert_eq!(download, EXPECTED_DOWNLOAD);

    let site = temp.path().join("site");
    let listed: Vec<String> = list_files(&site)
        .into_iter()
        .map(|path| format!("site/{path}"))
        .collect();
    let expected: Vec<String> = SITE_FILES
        .iter()
        .map(|path| format!("site/{path}"))
        .collect();
    assert_eq!(listed, expected);

    let read_site = |relative: &str| fs::read_to_string(site.join(relative)).expect("read file");
    assert_eq!(read_site("index.html"), EXPECTED_SITE_INDEX);
    assert_eq!(read_site("game.css"), EXPECTED_SITE_GAME_CSS);
    assert_eq!(read_site("assets.js"), EXPECTED_SITE_ASSETS_JS);
    assert_eq!(
        read_site("pages.js"),
        "/* page </script> marker */\nwindow.PAGES = 1;\n"
    );
    assert_eq!(read_site("sw.js"), SW_JS);

    for (relative, bytes) in BINARY_FILES {
        if *relative == "web/banners/banner-003.webp" {
            continue;
        }
        let site_relative = if let Some(name) = relative.strip_prefix("web/banners/") {
            format!("assets/banners/{name}")
        } else if let Some(name) = relative.strip_prefix("src/assets/fonts/") {
            format!("assets/fonts/{name}")
        } else if *relative == "web/splash.webp" {
            "assets/splash.webp".to_string()
        } else if let Some(rest) = relative.strip_prefix("play/") {
            rest.to_string()
        } else {
            continue;
        };
        assert_eq!(
            fs::read(site.join(&site_relative)).expect("read site binary"),
            *bytes,
            "{relative}"
        );
    }
    for (relative, bytes) in source_images() {
        let name = relative.rsplit('/').next().expect("file name");
        assert_eq!(
            fs::read(site.join("assets/source").join(name)).unwrap(),
            bytes
        );
    }
    // A banner file that src/banners.js does not reference is not copied.
    assert!(!site.join("assets/banners/banner-003.webp").exists());
}

#[test]
fn flags_select_the_targets() {
    let temp = fixture("download-only");
    let output = run_build(temp.path(), &["--download"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(stderr_of(&output), "");
    assert_eq!(stdout_of(&output), download_line());
    assert_eq!(
        fs::read_to_string(download_path(temp.path())).expect("read download"),
        EXPECTED_DOWNLOAD
    );
    assert!(!temp.path().join("site").exists());

    let temp = fixture("site-only");
    let output = run_build(temp.path(), &["--site"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(stderr_of(&output), "");
    assert_eq!(stdout_of(&output), site_line());
    assert!(!download_path(temp.path()).exists());
    assert_eq!(
        list_files(&temp.path().join("site")).len(),
        SITE_FILES.len()
    );

    let temp = fixture("both-flags");
    let output = run_build(temp.path(), &["--download", "--site"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&output)
    );
    assert_eq!(
        stdout_of(&output),
        format!("{}{}", download_line(), site_line())
    );
    assert!(download_path(temp.path()).exists());
    assert!(temp.path().join("site").join("index.html").exists());
}

#[test]
fn answer_images_are_checked_like_python() {
    let temp = fixture("missing-source");
    fs::remove_file(temp.path().join("src/assets/source/q055_a.png")).expect("remove image");
    let output = run_build(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text(
            "answer images differ from the picture questions: missing q055_a.png, unexpected -\n"
        )
    );
    assert!(!download_path(temp.path()).exists());

    let temp = fixture("extra-source");
    write_file(temp.path(), "src/assets/source/extra.png", b"x");
    let output = run_build(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text(
            "answer images differ from the picture questions: missing -, unexpected extra.png\n"
        )
    );

    let temp = fixture("bad-png");
    write_file(temp.path(), "src/assets/source/q055_b.png", b"notpng");
    let output = run_build(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text("q055_b.png is not a complete PNG file\n")
    );
}

#[test]
fn missing_inputs_report_the_messages_of_python() {
    let temp = fixture("missing-banner");
    fs::remove_file(temp.path().join("web/banners/banner-002.webp")).expect("remove banner");
    let output = run_build(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text(
            "missing web banners (run tools/make-web-banners.py): assets/banners/banner-002.jpg\n"
        )
    );

    let temp = fixture("missing-splash");
    fs::remove_file(temp.path().join("web/splash.webp")).expect("remove splash");
    let output = run_build(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text(&format!(
            "missing {} (run tools/make-web-banners.py --splash)\n",
            relative_path(&["web", "splash.webp"])
        ))
    );

    let temp = fixture("missing-play-asset");
    fs::remove_file(temp.path().join("play/assets/tell-pass.jpg")).expect("remove play asset");
    let output = run_build(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text(&format!(
            "missing {}\n",
            relative_path(&["play", "assets", "tell-pass.jpg"])
        ))
    );

    let temp = fixture("missing-pwa");
    fs::remove_file(temp.path().join("play/assets/icon-512.png")).expect("remove icon");
    let output = run_build(temp.path(), &["--site"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    let missing_icon = platform_text(&format!(
        "missing {} (run tools/render-icons.mjs)\n",
        relative_path(&["play", "assets", "icon-512.png"])
    ));
    assert_eq!(stderr_of(&output), missing_icon);

    // In both-target mode the download line is printed before the site build
    // fails, like in the Python tool.
    let temp = fixture("missing-pwa-both");
    fs::remove_file(temp.path().join("play/assets/icon-512.png")).expect("remove icon");
    let output = run_build(temp.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), download_line());
    assert_eq!(stderr_of(&output), missing_icon);
}

#[test]
fn a_download_with_forbidden_references_is_reported() {
    let temp = fixture("download-needle");
    write_file(
        temp.path(),
        "play/pages.js",
        b"var x = '<script src=\"y\">';\n",
    );
    let output = run_build(temp.path(), &["--download"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text("single file still contains '<script src=\"'\n")
    );
    // The file is written before the check runs, like in the Python tool.
    assert!(download_path(temp.path()).exists());
}

#[test]
fn service_worker_problems_are_reported_like_python() {
    let temp = fixture("sw-no-essential");
    write_file(
        temp.path(),
        "play/sw.js",
        b"const SHELL = [\n  './',\n  'index.html'\n];\n",
    );
    let output = run_build(temp.path(), &["--site"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text("service worker has no ESSENTIAL list\n")
    );

    let temp = fixture("sw-missing-entry");
    write_file(
        temp.path(),
        "play/sw.js",
        b"const SHELL = [\n  './',\n  'missing.js'\n];\nconst ESSENTIAL = [\n];\n",
    );
    let output = run_build(temp.path(), &["--site"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        platform_text("service worker precaches a missing file: missing.js\n")
    );
}

#[test]
fn bad_arguments_exit_with_code_two_and_help_succeeds() {
    let output = run_gkt(["build", "--bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr_of(&output).contains("unknown option '--bogus' for build"),
        "stderr: {}",
        stderr_of(&output)
    );
    assert!(stderr_of(&output).contains("gkt build"));

    let output = run_gkt(["build", "extra"]);
    assert_eq!(output.status.code(), Some(2));

    let output = run_gkt(["build", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout_of(&output).contains("gkt build"));
}
