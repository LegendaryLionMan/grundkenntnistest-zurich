//! Browser-independent host abstraction and a recording test double.
//!
//! [`Host`] exposes only primitives of the page. The application never assumes
//! DOM structure beyond the selectors it writes itself, and every asynchronous
//! result comes back through the normal event channel as an event: timeouts,
//! media changes and asset preloading never complete through return values.
//! `gkt-wasm` implements the trait with the browser primitives, while tests
//! use [`RecordingHost`].

use std::collections::BTreeMap;

/// The page primitives the application may call.
///
/// Every method is a primitive of the page; the core never reaches into the
/// DOM in any other way. Selectors are always written by the application
/// itself, so the application can rely on the elements it created but never on
/// surrounding page structure. Asynchronous results always arrive as events
/// dispatched through the normal event channel.
pub trait Host {
    /// Replaces the inner HTML of the element matching `selector`.
    fn html(&mut self, selector: &str, html: &str);

    /// Sets the text content of the element matching `selector`.
    fn text(&mut self, selector: &str, text: &str);

    /// Sets an attribute on the element matching `selector`; `None` removes it.
    fn attr(&mut self, selector: &str, name: &str, value: Option<&str>);

    /// Toggles the class `name` on the element matching `selector`.
    fn class(&mut self, selector: &str, name: &str, on: bool);

    /// Sets an inline style property on the element matching `selector`.
    fn style(&mut self, selector: &str, property: &str, value: &str);

    /// Moves keyboard focus to the element matching `selector`.
    fn focus(&mut self, selector: &str);

    /// Registers a delegated listener for `event` once; repeated calls for the
    /// same event are no-ops.
    fn listen(&mut self, event: &str);

    /// Schedules an event for `token` after `ms` milliseconds. The event
    /// arrives through the normal event channel.
    fn timeout(&mut self, ms: u32, token: u32);

    /// Returns whether the media query matches.
    fn media(&self, query: &str) -> bool;

    /// Returns the deterministic seed for shuffling, provided by the page.
    fn seed(&self) -> u64;

    /// Resolves a logical asset path (for example
    /// `assets/banners/banner-001.jpg` or `assets/source/q055_a.png`) to a URL
    /// usable in the page. In the browser this uses `window.QUIZ_ASSETS` when
    /// present and the development path otherwise.
    fn asset(&self, logical: &str) -> String;

    /// Asks the host to load `urls`. When all of them finished decoding, the
    /// host dispatches an event carrying `token` and a success flag through
    /// the normal event channel.
    fn preload(&mut self, token: u32, urls: &[String]);

    /// Invokes a zero-argument DOM method on the first element matching
    /// `selector`, for example `showModal` or `close` on a native `<dialog>`.
    ///
    /// This exists because the quiz opens and closes native dialogs (the info
    /// panel and the install prompt). The application must not assume the call
    /// succeeded: the host may report that the method does not exist. Dialog
    /// state is otherwise only observable through the events the host sends.
    fn call(&mut self, selector: &str, method: &str);

    /// Scrolls the page to the top.
    ///
    /// The quiz resets the scroll position when it switches screens and when it
    /// shows the next card, so a card always starts at the top of a small
    /// screen. Hosts that cannot scroll (the recording double, native tools)
    /// may ignore the call, which is why the method has a default
    /// implementation and is not part of the recorded command stream.
    fn scroll_top(&mut self) {}

    /// Writes a diagnostic message to the host's console.
    fn log(&mut self, message: &str);
}

/// One command emitted through a [`Host`], in call order.
///
/// Queries (`media`, `seed`, `asset`) are not commands and are not recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Html {
        selector: String,
        html: String,
    },
    Text {
        selector: String,
        text: String,
    },
    Attr {
        selector: String,
        name: String,
        value: Option<String>,
    },
    Class {
        selector: String,
        name: String,
        on: bool,
    },
    Style {
        selector: String,
        property: String,
        value: String,
    },
    Focus {
        selector: String,
    },
    Listen {
        event: String,
    },
    Timeout {
        ms: u32,
        token: u32,
    },
    Preload {
        token: u32,
        urls: Vec<String>,
    },
    Call {
        selector: String,
        method: String,
    },
    Log {
        message: String,
    },
}

/// A [`Host`] test double that records every emitted command in order.
///
/// Query answers are deterministic: `media` returns `false` unless configured
/// with [`RecordingHost::set_media`], `seed` returns the configured seed
/// (default `0`), and `asset` returns the logical path unchanged.
#[derive(Debug, Clone, Default)]
pub struct RecordingHost {
    commands: Vec<Command>,
    media: BTreeMap<String, bool>,
    seed_value: u64,
}

impl RecordingHost {
    /// Creates an empty recording host with seed `0`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty recording host with the given seed.
    pub fn with_seed(seed: u64) -> Self {
        RecordingHost {
            seed_value: seed,
            ..Self::default()
        }
    }

    /// Returns the recorded commands in call order.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Consumes the host and returns the recorded commands in call order.
    pub fn into_commands(self) -> Vec<Command> {
        self.commands
    }

    /// Configures the answer of [`Host::media`] for a media query.
    pub fn set_media(&mut self, query: &str, matches: bool) {
        self.media.insert(query.to_string(), matches);
    }

    /// Changes the value returned by [`Host::seed`].
    pub fn set_seed(&mut self, seed: u64) {
        self.seed_value = seed;
    }
}

impl Host for RecordingHost {
    fn html(&mut self, selector: &str, html: &str) {
        self.commands.push(Command::Html {
            selector: selector.to_string(),
            html: html.to_string(),
        });
    }

    fn text(&mut self, selector: &str, text: &str) {
        self.commands.push(Command::Text {
            selector: selector.to_string(),
            text: text.to_string(),
        });
    }

    fn attr(&mut self, selector: &str, name: &str, value: Option<&str>) {
        self.commands.push(Command::Attr {
            selector: selector.to_string(),
            name: name.to_string(),
            value: value.map(str::to_string),
        });
    }

    fn class(&mut self, selector: &str, name: &str, on: bool) {
        self.commands.push(Command::Class {
            selector: selector.to_string(),
            name: name.to_string(),
            on,
        });
    }

    fn style(&mut self, selector: &str, property: &str, value: &str) {
        self.commands.push(Command::Style {
            selector: selector.to_string(),
            property: property.to_string(),
            value: value.to_string(),
        });
    }

    fn focus(&mut self, selector: &str) {
        self.commands.push(Command::Focus {
            selector: selector.to_string(),
        });
    }

    fn listen(&mut self, event: &str) {
        self.commands.push(Command::Listen {
            event: event.to_string(),
        });
    }

    fn timeout(&mut self, ms: u32, token: u32) {
        self.commands.push(Command::Timeout { ms, token });
    }

    fn media(&self, query: &str) -> bool {
        self.media.get(query).copied().unwrap_or(false)
    }

    fn seed(&self) -> u64 {
        self.seed_value
    }

    fn asset(&self, logical: &str) -> String {
        logical.to_string()
    }

    fn preload(&mut self, token: u32, urls: &[String]) {
        self.commands.push(Command::Preload {
            token,
            urls: urls.to_vec(),
        });
    }

    fn call(&mut self, selector: &str, method: &str) {
        self.commands.push(Command::Call {
            selector: selector.to_string(),
            method: method.to_string(),
        });
    }

    fn log(&mut self, message: &str) {
        self.commands.push(Command::Log {
            message: message.to_string(),
        });
    }
}
