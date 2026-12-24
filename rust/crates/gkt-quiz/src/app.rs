//! Quiz state machine and DOM command emission.

use std::collections::BTreeMap;

use gkt_core::data::{Card, Dataset};
use gkt_core::host::Host;

use crate::event::Event;
use crate::rng::Rng;

const LETTERS: [&str; 4] = ["a", "b", "c", "d"];
const OFFICIAL_COUNT: usize = 50;
const OFFICIAL_MIX: [(&str, usize); 3] = [("BUND", 35), ("KANTON", 10), ("GEMEINDE", 5)];
const PASS_MARK: usize = 60;
const SPLASH_MS: u32 = 3000;
const SPLASH_FADE_MS: u32 = 600;
const COUNT_STEP_MS: u32 = 16;
const COUNT_DURATION_MS: u32 = 1400;
const SPLASH_ART: &str = "../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg";
const TELL_PASS: &str = "assets/tell-pass.jpg";
const TELL_FAIL: &str = "assets/tell-fail.jpg";
const REDUCED_MOTION: &str = "(prefers-reduced-motion: reduce)";
const REGION_SELECTORS: [&str; 3] = ["body > header", "body > main", "body > footer"];
const COUNT_SELECTORS: [&str; 5] = [
    "#counts .count[data-count=\"10\"]",
    "#counts .count[data-count=\"20\"]",
    "#counts .count[data-count=\"30\"]",
    "#counts .count[data-count=\"0\"]",
    "#counts .count.official",
];
const COUNT_OFFICIAL_SELECTOR: &str = "#counts .count.official";
const MODE_SELECTORS: [&str; 2] = [
    "#modes .mode[data-mode=\"seq\"]",
    "#modes .mode[data-mode=\"random\"]",
];
const CONFETTI: [&str; 5] = ["#C9A227", "#FFFFFF", "#2E7D32", "#C62828", "#1F3A6E"];

struct ChapterDef {
    number: &'static str,
    title: &'static str,
    areas: &'static [(&'static str, &'static str)],
}

const CHAPTERS: [ChapterDef; 5] = [
    ChapterDef {
        number: "1",
        title: "Demokratie und Föderalismus",
        areas: &[("1.1", "Bund"), ("1.2", "Kanton"), ("1.3", "Gemeinde")],
    },
    ChapterDef {
        number: "2",
        title: "Sozialstaat und Zivilgesellschaft",
        areas: &[("2.1", "Bund"), ("2.2", "Kanton"), ("2.3", "Gemeinde")],
    },
    ChapterDef {
        number: "3",
        title: "Geschichte",
        areas: &[("3.1", "Bund"), ("3.2", "Kanton")],
    },
    ChapterDef {
        number: "4",
        title: "Geografie",
        areas: &[("4.1", "Bund"), ("4.2", "Kanton")],
    },
    ChapterDef {
        number: "5",
        title: "Kultur und Alltagskultur",
        areas: &[("5.1", "Bund"), ("5.2", "Kanton")],
    },
];

/// Shuffling order on the start screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Seq,
    Random,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Start,
    Play,
    Result,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Face {
    Front,
    Back,
}

#[derive(Debug, Clone, Copy)]
struct SelectionSnapshot {
    count: u32,
    mode: Mode,
    chapters: [bool; 5],
}

enum Timer {
    SplashShow,
    SplashDone,
    Turn {
        turn_id: u64,
        which: Face,
    },
    ShowNext {
        nav_id: u64,
        pos: usize,
    },
    CountUp {
        count_id: u64,
        to: u32,
        elapsed: u32,
    },
}

/// The browser quiz application.
///
/// Owns the complete session state in memory. All page interaction happens
/// through the [`Host`] passed to [`App::new`] and [`App::handle`].
pub struct App {
    dataset: Dataset,
    rng: Rng,
    chapters: [bool; 5],
    count: u32,
    mode: Mode,
    official_selected: bool,
    official_prev: Option<SelectionSnapshot>,
    round: Vec<Card>,
    pos: usize,
    answered: bool,
    pick: Option<usize>,
    finished: bool,
    results: BTreeMap<u32, bool>,
    official: bool,
    screen: Screen,
    face: Face,
    splash_hidden: bool,
    image_ready: bool,
    image_token: Option<u32>,
    pending_pick: Option<usize>,
    nav_id: u64,
    turn_id: u64,
    count_id: u64,
    next_token: u32,
    timers: BTreeMap<u32, Timer>,
    info_open: bool,
}

impl App {
    /// Creates the application, registers the DOM listeners, renders the
    /// start screen and starts the splash timer.
    pub fn new(dataset: Dataset, host: &mut dyn Host) -> Self {
        let seed = host.seed();
        let mut app = App {
            dataset,
            rng: Rng::new(seed),
            chapters: [true; 5],
            count: 0,
            mode: Mode::Seq,
            official_selected: false,
            official_prev: None,
            round: Vec::new(),
            pos: 0,
            answered: false,
            pick: None,
            finished: false,
            results: BTreeMap::new(),
            official: false,
            screen: Screen::Start,
            face: Face::Front,
            splash_hidden: false,
            image_ready: false,
            image_token: None,
            pending_pick: None,
            nav_id: 0,
            turn_id: 0,
            count_id: 0,
            next_token: 0,
            timers: BTreeMap::new(),
            info_open: false,
        };

        host.listen("click");
        host.listen("keydown");
        app.setup_action_attributes(host);

        let card_count = app.dataset.deck.len();
        host.text("#deckSize", &card_count.to_string());
        app.build_chapters(host);
        app.update_hint(host);
        app.show(host, Screen::Start);

        host.text("#splashCount", &card_count.to_string());
        let art = host.asset(SPLASH_ART);
        host.style("#splashArt", "background-image", &format!("url({art})"));
        for selector in REGION_SELECTORS {
            host.attr(selector, "inert", Some(""));
        }
        let token = app.alloc_token();
        app.timers.insert(token, Timer::SplashShow);
        host.timeout(SPLASH_MS, token);
        host.class("#splash", "js", true);

        app
    }

    /// Applies one input event and emits the resulting host commands.
    pub fn handle(&mut self, host: &mut dyn Host, event: Event) {
        match event {
            Event::Click {
                action,
                index,
                id,
                self_hit,
                ..
            } => {
                self.handle_click(host, &action, index, id.as_deref(), self_hit);
            }
            Event::Key {
                key,
                ctrl,
                alt,
                meta,
                tag,
                prevented,
                dialog_open,
            } => {
                self.handle_key(
                    host,
                    KeyInput {
                        key: &key,
                        ctrl,
                        alt,
                        meta,
                        tag: &tag,
                        prevented,
                        dialog_open,
                    },
                );
            }
            Event::Timeout { token } => self.handle_timeout(host, token),
            Event::Images { token, ok } => self.handle_images(host, token, ok),
        }
    }

    fn alloc_token(&mut self) -> u32 {
        self.next_token = self.next_token.wrapping_add(1);
        if self.next_token == 0 {
            self.next_token = 1;
        }
        self.next_token
    }

    fn setup_action_attributes(&mut self, host: &mut dyn Host) {
        let counts = [
            ("#counts .count[data-count=\"10\"]", "10"),
            ("#counts .count[data-count=\"20\"]", "20"),
            ("#counts .count[data-count=\"30\"]", "30"),
            ("#counts .count[data-count=\"0\"]", "0"),
        ];
        for (selector, value) in counts {
            host.attr(selector, "data-action", Some("count"));
            host.attr(selector, "data-i", Some(value));
        }
        host.attr(COUNT_OFFICIAL_SELECTOR, "data-action", Some("official"));

        let modes = [
            ("#modes .mode[data-mode=\"seq\"]", "seq"),
            ("#modes .mode[data-mode=\"random\"]", "random"),
        ];
        for (selector, value) in modes {
            host.attr(selector, "data-action", Some("mode"));
            host.attr(selector, "data-id", Some(value));
        }

        let actions = [
            ("#btnAll", "all"),
            ("#btnNone", "none"),
            ("#btnStart", "start"),
            ("#btnResume", "resume"),
            ("#btnResumeResult", "resume"),
            ("#btnRetry", "retry"),
            ("#btnNew", "new"),
            ("#btnInfo", "info"),
            ("#infoClose", "close-info"),
            ("#infoDialog", "close-info"),
            ("#flipHint", "flip"),
            ("#btnQuit", "quit"),
            ("#btnNext", "next"),
            ("#progressWrap", "progress"),
            ("#brand", "brand"),
            ("#card", "card"),
        ];
        for (selector, action) in actions {
            host.attr(selector, "data-action", Some(action));
        }
    }

    fn build_chapters(&mut self, host: &mut dyn Host) {
        let mut html = String::new();
        for chapter in &CHAPTERS {
            let count = chapter_count(&self.dataset.deck, chapter.number);
            let areas = chapter
                .areas
                .iter()
                .map(|(code, label)| format!("{} {}", esc(code), esc(label)))
                .collect::<Vec<_>>()
                .join(" · ");
            let number = chapter.number;
            html.push_str(&format!(
                "<label class=\"chapter\"><input type=\"checkbox\" value=\"{number}\" data-action=\"chapter\" data-i=\"{number}\" checked><span><b>{number} · {}</b><small>{areas}</small></span><span class=\"n\">{count}</span></label>",
                esc(chapter.title)
            ));
        }
        host.html("#chapters", &html);
    }

    fn update_hint(&mut self, host: &mut dyn Host) {
        let selected_len = self.chapters.iter().filter(|&&on| on).count();
        let pool_len = self
            .dataset
            .deck
            .iter()
            .filter(|card| chapter_selected(card, &self.chapters))
            .count();
        let count = if self.official_selected {
            OFFICIAL_COUNT as u32
        } else {
            self.count
        };
        let seq = self.mode == Mode::Seq;
        let n = if count > 0 {
            (count as usize).min(pool_len)
        } else {
            pool_len
        };

        let text = if pool_len == 0 {
            "Bitte mindestens ein Kapitel auswählen.".to_string()
        } else if self.official_selected {
            let mixed_len = pool_len.min(OFFICIAL_COUNT);
            if mixed_len == OFFICIAL_COUNT {
                "50 Fragen wie im offiziellen Test: 35 Bund, 10 Kanton, 5 Gemeinde".to_string()
            } else {
                format!("{mixed_len} Fragen (offizielle Mischung nicht möglich)")
            }
        } else {
            let lead = if count > 0 {
                let kind = if seq {
                    "Fragen in Reihenfolge"
                } else {
                    "zufällige Fragen"
                };
                format!("{n} {kind}")
            } else {
                format!("Alle {n} Fragen")
            };
            let unit = if selected_len == 1 {
                "Kapitel"
            } else {
                "Kapiteln"
            };
            format!("{lead} aus {selected_len} {unit}")
        };

        host.text("#startHint", &text);
        set_disabled(host, "#btnStart", pool_len == 0);
        mark(host, "#btnAll", selected_len == 5);
        mark(host, "#btnNone", selected_len == 0);
    }

    fn show(&mut self, host: &mut dyn Host, screen: Screen) {
        self.nav_id = self.nav_id.wrapping_add(1);
        let screens = [
            (Screen::Start, "#screen-start"),
            (Screen::Play, "#screen-play"),
            (Screen::Result, "#screen-result"),
        ];
        for (name, selector) in screens {
            set_hidden(host, selector, name != screen);
        }
        set_hidden(host, "#progressWrap", screen != Screen::Play);
        set_disabled(host, "#progressWrap", self.official);
        set_hidden(host, "#deckWrap", screen == Screen::Play);
        set_hidden(host, "#foot", screen != Screen::Start);
        self.update_resume(host);
        self.screen = screen;
        host.scroll_top();
    }

    fn update_resume(&mut self, host: &mut dyn Host) {
        let open = !self.round.is_empty() && !self.finished;
        set_hidden(host, "#btnResume", !open);
        if !open {
            return;
        }
        let stats = round_stats(&self.round, &self.results);
        host.text(
            "#resumeInfo",
            &format!(
                "Frage {} von {} · {} beantwortet",
                self.pos + 1,
                stats.total,
                stats.touched
            ),
        );
    }

    fn update_progress(&self, host: &mut dyn Host) {
        let done = self.pos + if self.answered { 1 } else { 0 };
        let len = self.round.len();
        let value = if len > 0 {
            done as f64 / len as f64 * 100.0
        } else {
            0.0
        };
        host.style("#bar", "width", &format!("{}%", js_num(value)));
    }

    fn select_count(&self, host: &mut dyn Host, target: Option<&str>) {
        for selector in COUNT_SELECTORS {
            host.class(selector, "sel", false);
            set_pressed(host, selector, false);
        }
        if let Some(selector) = target {
            host.class(selector, "sel", true);
            set_pressed(host, selector, true);
        }
    }

    fn select_mode(&self, host: &mut dyn Host, mode: Mode) {
        for selector in MODE_SELECTORS {
            host.class(selector, "sel", false);
            set_pressed(host, selector, false);
        }
        let target = match mode {
            Mode::Seq => MODE_SELECTORS[0],
            Mode::Random => MODE_SELECTORS[1],
        };
        host.class(target, "sel", true);
        set_pressed(host, target, true);
    }

    fn lock_start(&self, host: &mut dyn Host, locked: bool) {
        for selector in &COUNT_SELECTORS[..4] {
            set_disabled(host, selector, locked);
        }
        for selector in MODE_SELECTORS {
            set_disabled(host, selector, locked);
        }
        for number in 1..=5 {
            set_disabled(host, &chapter_input_selector(number), locked);
        }
        set_disabled(host, "#btnAll", locked);
        set_disabled(host, "#btnNone", locked);
    }

    fn set_official(&mut self, host: &mut dyn Host, on: bool) {
        if on {
            if self.official_prev.is_none() {
                self.official_prev = Some(SelectionSnapshot {
                    count: self.count,
                    mode: self.mode,
                    chapters: self.chapters,
                });
            }
            self.official_selected = true;
            self.mode = Mode::Random;
            self.chapters = [true; 5];
            self.select_count(host, Some(COUNT_OFFICIAL_SELECTOR));
            self.select_mode(host, Mode::Random);
            for number in 1..=5 {
                set_checked(host, &chapter_input_selector(number), true);
            }
            self.lock_start(host, true);
        } else {
            self.lock_start(host, false);
            self.official_selected = false;
            if let Some(previous) = self.official_prev.take() {
                self.count = previous.count;
                self.mode = previous.mode;
                self.chapters = previous.chapters;
                self.select_count(host, count_selector(previous.count));
                self.select_mode(host, previous.mode);
                for (index, &checked) in previous.chapters.iter().enumerate() {
                    set_checked(host, &chapter_input_selector(index + 1), checked);
                }
            } else {
                self.count = 0;
                self.select_count(host, count_selector(0));
            }
        }
    }

    fn handle_click(
        &mut self,
        host: &mut dyn Host,
        action: &str,
        index: Option<i64>,
        id: Option<&str>,
        self_hit: bool,
    ) {
        // Clicks are not gated here: while the start card is up the page regions
        // carry `inert`, so the browser delivers no click at all. The keys are
        // gated in `handle_key`, exactly as the original script does.
        match action {
            "count" => {
                if self.official_selected {
                    return;
                }
                let value = match index {
                    Some(0) => Some(0),
                    Some(10) => Some(10),
                    Some(20) => Some(20),
                    Some(30) => Some(30),
                    _ => None,
                };
                if let Some(value) = value {
                    self.count = value;
                    self.select_count(host, count_selector(value));
                    self.update_hint(host);
                }
            }
            "official" => {
                let next = !self.official_selected;
                self.set_official(host, next);
                self.update_hint(host);
            }
            "mode" => {
                if self.official_selected {
                    return;
                }
                let mode = match id {
                    Some("seq") => Some(Mode::Seq),
                    Some("random") => Some(Mode::Random),
                    _ => None,
                };
                if let Some(mode) = mode {
                    self.mode = mode;
                    self.select_mode(host, mode);
                    self.update_hint(host);
                }
            }
            "chapter" => {
                if self.official_selected {
                    return;
                }
                if let Some(number) = index.filter(|value| (1..=5).contains(value)) {
                    let position = (number - 1) as usize;
                    self.chapters[position] = !self.chapters[position];
                    set_checked(
                        host,
                        &chapter_input_selector(number as usize),
                        self.chapters[position],
                    );
                    self.update_hint(host);
                }
            }
            "all" | "none" => {
                if self.official_selected {
                    return;
                }
                let on = action == "all";
                for (position, slot) in self.chapters.iter_mut().enumerate() {
                    *slot = on;
                    set_checked(host, &chapter_input_selector(position + 1), on);
                }
                self.update_hint(host);
            }
            "start" => self.start_from_selection(host),
            "option" => {
                if self.screen != Screen::Play {
                    return;
                }
                if let Some(value) = index.filter(|value| (0..=3).contains(value)) {
                    if !self.answered || self.official {
                        self.answer_when_ready(host, value as usize);
                    }
                }
            }
            "card" | "flip" => {
                if self.screen == Screen::Play && self.answered && !self.official {
                    self.toggle_card(host);
                }
            }
            "next" => self.next_card(host),
            "quit" => {
                if !self.official {
                    self.render_result(host);
                }
            }
            "progress" => {
                if self.screen == Screen::Play && !self.official {
                    self.render_result(host);
                }
            }
            "brand" => self.go_to_start(host, true),
            "info" => self.open_info(host),
            "close-info" => {
                if self_hit {
                    self.close_info(host);
                }
            }
            "retry-images" => {
                if self.screen == Screen::Play && !self.round.is_empty() {
                    self.render_card(host);
                }
            }
            "retry" => self.retry_failed(host),
            "new" => self.go_to_start(host, false),
            "resume" => self.resume_round(host),
            _ => {}
        }
    }

    fn handle_key(&mut self, host: &mut dyn Host, input: KeyInput<'_>) {
        // While the start card is up, the keys belong to it.
        if !self.splash_hidden {
            return;
        }
        // While any dialog is open (including the install dialog), keys belong
        // to the dialog. Without showModal(), Escape closes the info dialog.
        if input.dialog_open {
            if input.key == "Escape" && self.info_open {
                self.close_info(host);
            }
            return;
        }
        self.info_open = false;

        match self.screen {
            Screen::Play => {
                // Do not swallow browser shortcuts (Ctrl/Cmd/Alt + digit).
                if input.ctrl || input.alt || input.meta {
                    return;
                }
                if !self.answered || self.official {
                    if let Some(position) = digit_key(input.key) {
                        self.answer_when_ready(host, position);
                        return;
                    }
                }
                if self.answered
                    && input.key == "Enter"
                    && !input.prevented
                    && (input.tag.is_empty()
                        || input.tag.eq_ignore_ascii_case("BODY")
                        || input.tag.eq_ignore_ascii_case("HTML"))
                {
                    self.next_card(host);
                }
            }
            Screen::Start => {
                if input.key == "Enter"
                    && (input.tag.eq_ignore_ascii_case("BODY")
                        || input.tag.eq_ignore_ascii_case("INPUT"))
                {
                    self.start_from_selection(host);
                }
            }
            Screen::Result => {}
        }
    }

    fn handle_timeout(&mut self, host: &mut dyn Host, token: u32) {
        let Some(timer) = self.timers.remove(&token) else {
            return;
        };
        match timer {
            Timer::SplashShow => self.hide_splash(host),
            Timer::SplashDone => {
                host.attr("#splash", "hidden", Some(""));
                self.splash_hidden = true;
            }
            Timer::Turn { turn_id, which } => {
                if turn_id != self.turn_id {
                    return;
                }
                self.show_face(host, which);
                host.style("#card", "transition", "none");
                host.style("#card", "transform", "rotateY(90deg)");
                // Forced layout flush (void card.offsetWidth) has no host
                // primitive; the remaining style writes match the source.
                host.style("#card", "transition", "");
                host.style("#card", "transform", "rotateY(0deg)");
            }
            Timer::ShowNext { nav_id, pos } => {
                if nav_id == self.nav_id && self.answered && self.pos == pos {
                    self.show_next(host);
                }
            }
            Timer::CountUp {
                count_id,
                to,
                elapsed,
            } => {
                if count_id != self.count_id {
                    return;
                }
                let elapsed = elapsed.saturating_add(COUNT_STEP_MS);
                let k = (f64::from(elapsed) / f64::from(COUNT_DURATION_MS)).min(1.0);
                let eased = 1.0 - (1.0 - k).powi(3);
                let value = (f64::from(to) * eased).round() as u32;
                host.text("#verdictPct", &value.to_string());
                if k < 1.0 {
                    let next = self.alloc_token();
                    self.timers.insert(
                        next,
                        Timer::CountUp {
                            count_id,
                            to,
                            elapsed,
                        },
                    );
                    host.timeout(COUNT_STEP_MS, next);
                }
            }
        }
    }

    fn handle_images(&mut self, host: &mut dyn Host, token: u32, ok: bool) {
        if self.image_token != Some(token) {
            return;
        }
        self.image_token = None;
        if ok {
            self.image_ready = true;
            for position in 0..4 {
                set_disabled(host, &option_selector(position), false);
            }
            host.text("#imgState", "");
            set_hidden(host, "#imgState", true);
            if let Some(pick) = self.pending_pick.take() {
                self.answer(host, pick);
            }
        } else {
            host.html(
                "#imgState",
                "Die Antwortbilder konnten nicht geladen werden.<button type=\"button\" class=\"ghost small\" data-action=\"retry-images\">Erneut versuchen</button>",
            );
            set_hidden(host, "#imgState", false);
        }
    }

    fn hide_splash(&mut self, host: &mut dyn Host) {
        if self.splash_hidden {
            return;
        }
        let fade = if prefers_reduced(host) {
            0
        } else {
            SPLASH_FADE_MS
        };
        if fade > 0 {
            host.class("#splash", "out", true);
        }
        let token = self.alloc_token();
        self.timers.insert(token, Timer::SplashDone);
        host.timeout(fade, token);
        for selector in REGION_SELECTORS {
            host.attr(selector, "inert", None);
        }
    }

    fn start_from_selection(&mut self, host: &mut dyn Host) {
        let pool = selected_pool(&self.dataset.deck, &self.chapters);
        if pool.is_empty() {
            return;
        }
        if self.official_selected {
            let mixed = official_list(&pool, &mut self.rng);
            let list = if self.mode == Mode::Seq {
                deck_order(mixed)
            } else {
                self.rng.shuffle(&mixed)
            };
            self.start_round(host, list, true);
            return;
        }
        let list = build_round(&pool, self.count, self.mode, &mut self.rng);
        self.start_round(host, list, false);
    }

    fn start_round(&mut self, host: &mut dyn Host, list: Vec<Card>, official: bool) {
        self.round = list;
        self.pos = 0;
        self.answered = false;
        self.pick = None;
        self.finished = false;
        self.results.clear();
        self.official = official;
        self.show(host, Screen::Play);
        self.render_card(host);
    }

    fn render_card(&mut self, host: &mut dyn Host) {
        let Some(card) = self.round.get(self.pos).cloned() else {
            return;
        };
        self.nav_id = self.nav_id.wrapping_add(1);
        self.answered = false;
        self.pick = None;
        self.image_ready = false;
        self.image_token = None;
        self.pending_pick = None;

        host.html("#back", "");
        let position = self.pos + 1;
        let total = self.round.len();
        host.text("#live", &format!("Frage {position} von {total}."));
        set_hidden(host, "#btnNext", true);
        set_hidden(host, "#btnQuit", self.official);
        set_hidden(host, "#playRow", true);
        set_hidden(host, "#flipHint", true);
        self.face = Face::Front;
        host.class("#front", "official", self.official);
        host.class("#card", "turnable", false);
        self.update_progress(host);
        host.text("#counter", &format!("{position} / {total}"));

        let options_html = if card.is_image {
            let mut html = String::from("<div class=\"optimg\">");
            for position in 0..4 {
                let src = img_src(host, &card, position);
                let alt = esc(&img_alt(&self.dataset, &card, position));
                html.push_str(&format!(
                    "<button class=\"oi\" data-action=\"option\" data-i=\"{position}\" disabled><span class=\"k\">{}</span><img src=\"{src}\" alt=\"{alt}\"></button>",
                    letter(position)
                ));
            }
            html.push_str("</div><p class=\"imgstate\" id=\"imgState\" role=\"status\"></p>");
            html
        } else {
            let mut html = String::from("<ul class=\"opts\">");
            for position in 0..4 {
                let text = esc(card.options.get(position).map_or("", String::as_str));
                html.push_str(&format!(
                    "<li><button class=\"opt\" data-action=\"option\" data-i=\"{position}\"><span class=\"k\">{}</span><span>{text}</span></button></li>",
                    letter(position)
                ));
            }
            html.push_str("</ul>");
            html
        };

        let head = head_html(&self.dataset, &card);
        let question = esc(&card.question);
        let foot = foot_html(false);
        let art = self.art_html(host, &card);
        let front = format!("{head}<div class=\"qtext\">{question}</div>{options_html}{foot}{art}");
        host.html("#front", &front);

        if card.is_image {
            self.prepare_images(host, &card);
        }

        if let Some(upcoming) = self.round.get(self.pos + 1).cloned() {
            let mut urls = Vec::new();
            let banner = banner_src(host, &self.dataset, &upcoming);
            if !banner.is_empty() {
                urls.push(banner);
            }
            if upcoming.is_image {
                for position in 0..4 {
                    let src = img_src(host, &upcoming, position);
                    if !src.is_empty() {
                        urls.push(src);
                    }
                }
            }
            if !urls.is_empty() {
                let token = self.alloc_token();
                host.preload(token, &urls);
            }
        }

        self.turn_id = self.turn_id.wrapping_add(1);
        host.style("#card", "transition", "none");
        host.style("#card", "transform", "none");
        self.show_face(host, Face::Front);
        // Forced layout flush (void card.offsetWidth) has no host primitive.
        host.style("#card", "transition", "");
        if !prefers_reduced(host) {
            host.class(".cardwrap", "enter", false);
            host.class(".cardwrap", "enter", true);
        }
    }

    fn prepare_images(&mut self, host: &mut dyn Host, card: &Card) {
        host.text("#imgState", "Antwortbilder werden geladen …");
        set_hidden(host, "#imgState", false);
        let mut urls = Vec::with_capacity(4);
        for position in 0..4 {
            urls.push(img_src(host, card, position));
        }
        let token = self.alloc_token();
        self.image_token = Some(token);
        host.preload(token, &urls);
    }

    fn art_html(&self, host: &mut dyn Host, card: &Card) -> String {
        // In an official round a picture question carries no banner before
        // answering: it could show the answer being asked for.
        if self.official && card.is_image && !self.answered {
            return String::new();
        }
        let src = banner_src(host, &self.dataset, card);
        if src.is_empty() {
            String::new()
        } else {
            format!("<div class=\"art\" style=\"background-image:url({src})\"></div>")
        }
    }

    fn answer_when_ready(&mut self, host: &mut dyn Host, pick: usize) {
        let Some(card) = self.round.get(self.pos) else {
            return;
        };
        if !card.is_image || self.image_ready {
            self.answer(host, pick);
        } else {
            // A newer choice replaces the older one; a new card clears it.
            self.pending_pick = Some(pick);
        }
    }

    fn answer(&mut self, host: &mut dyn Host, pick: usize) {
        let Some(card) = self.round.get(self.pos).cloned() else {
            return;
        };
        if pick >= 4 {
            return;
        }
        if card.is_image && !self.image_ready {
            return;
        }
        if self.official {
            self.official_pick(host, pick);
            return;
        }
        if self.answered {
            return;
        }

        let ok = pick == card.correct;
        self.answered = true;
        self.pick = Some(pick);
        self.results.insert(card.id, ok);

        let badge = if ok {
            "<div class=\"badge ok\">✓ Richtig</div>"
        } else {
            "<div class=\"badge bad\">✕ Leider falsch</div>"
        };
        let correct_inner = ans_inner_html(host, &self.dataset, &card, card.correct);
        let plate = format!(
            "<div class=\"plate\"><div class=\"lbl\">Richtige Antwort</div><div class=\"ans\"><span class=\"kk\">{}</span>{correct_inner}</div></div>",
            letter(card.correct)
        );
        let yours = if ok {
            String::new()
        } else {
            let inner = ans_inner_html(host, &self.dataset, &card, pick);
            format!(
                "<div class=\"ex yours\"><span class=\"exl\">Deine Antwort</span><div class=\"ans wrong\"><span class=\"kk2\">{}</span>{inner}</div></div>",
                letter(pick)
            )
        };
        let explain = self
            .dataset
            .explain
            .for_card(card.id)
            .filter(|text| !text.is_empty())
            .map(|text| {
                format!(
                    "<div class=\"ex\"><span class=\"exl\">Hintergrund</span>{}</div>",
                    esc(text)
                )
            })
            .unwrap_or_default();
        let head = head_html(&self.dataset, &card);
        let foot = foot_html(true);
        let art = self.art_html(host, &card);
        let back = format!("{head}{badge}{plate}{yours}{explain}{foot}{art}");
        host.html("#back", &back);

        let correct_text = if card.is_image {
            format!(
                "Variante {}: {}",
                letter(card.correct),
                img_alt(&self.dataset, &card, card.correct)
            )
        } else {
            card.options
                .get(card.correct)
                .map_or("", String::as_str)
                .to_string()
        };
        let live = format!(
            "{}{}{correct_text}",
            if ok { "Richtig! " } else { "Leider falsch. " },
            "Richtige Antwort: "
        );
        host.text("#live", &live);

        for position in 0..4 {
            let selector = option_selector(position);
            if position == card.correct {
                host.class(&selector, "right", true);
            } else if position == pick {
                host.class(&selector, "wrong", true);
            }
            set_disabled(host, &selector, true);
        }
        // The source blurs the focused option once it becomes disabled; the
        // host has no activeElement query, so blur each option (no-op for the
        // ones that are not focused).
        for position in 0..4 {
            host.call(&option_selector(position), "blur");
        }
        host.class("#card", "turnable", true);
        set_hidden(host, "#flipHint", false);
        self.update_progress(host);

        self.turn_card(host, Face::Back);
        let nav_id = self.nav_id;
        let pos = self.pos;
        let delay = if prefers_reduced(host) { 0 } else { 280 };
        let token = self.alloc_token();
        self.timers.insert(token, Timer::ShowNext { nav_id, pos });
        host.timeout(delay, token);
    }

    fn official_pick(&mut self, host: &mut dyn Host, pick: usize) {
        let Some(card) = self.round.get(self.pos).cloned() else {
            return;
        };
        if pick >= 4 {
            return;
        }
        let first = !self.answered;
        self.answered = true;
        self.pick = Some(pick);
        self.results.insert(card.id, pick == card.correct);

        for position in 0..4 {
            let selector = option_selector(position);
            let on = position == pick;
            host.class(&selector, "chosen", on);
            set_pressed(host, &selector, on);
        }
        host.text(
            "#live",
            &format!(
                "Antwort {} gewaehlt. Die Wahl laesst sich bis zu «Weiter» aendern.",
                letter(pick)
            ),
        );
        self.update_progress(host);
        if first {
            self.show_next(host);
        }
    }

    fn show_next(&mut self, host: &mut dyn Host) {
        let last = self.pos + 1 >= self.round.len();
        set_hidden(host, "#playRow", false);
        set_hidden(host, "#btnNext", false);
        host.text(
            "#btnNext",
            if last { "Resultat anzeigen" } else { "Weiter" },
        );
        set_hidden(host, "#btnQuit", last || self.official);
        host.focus("#btnNext");
    }

    fn toggle_card(&mut self, host: &mut dyn Host) {
        if !self.answered || self.official {
            return;
        }
        let to = if self.face == Face::Front {
            Face::Back
        } else {
            Face::Front
        };
        host.text("#live", if to == Face::Back { "Antwort" } else { "Frage" });
        self.turn_card(host, to);
    }

    fn turn_card(&mut self, host: &mut dyn Host, which: Face) {
        self.turn_id = self.turn_id.wrapping_add(1);
        self.face = which;
        if prefers_reduced(host) {
            self.show_face(host, which);
            return;
        }
        let tid = self.turn_id;
        host.style("#card", "transition", "");
        host.style("#card", "transform", "rotateY(-90deg)");
        let token = self.alloc_token();
        self.timers.insert(
            token,
            Timer::Turn {
                turn_id: tid,
                which,
            },
        );
        host.timeout(280, token);
    }

    fn show_face(&self, host: &mut dyn Host, which: Face) {
        host.style(
            "#front",
            "display",
            if which == Face::Front {
                "block"
            } else {
                "none"
            },
        );
        host.style(
            "#back",
            "display",
            if which == Face::Back { "block" } else { "none" },
        );
    }

    fn next_card(&mut self, host: &mut dyn Host) {
        if !self.answered || self.screen != Screen::Play {
            return;
        }
        if self.pos + 1 >= self.round.len() {
            self.finished = true;
            self.render_result(host);
            return;
        }
        self.pos += 1;
        self.render_card(host);
        host.scroll_top();
    }

    fn retry_failed(&mut self, host: &mut dyn Host) {
        let failed: Vec<Card> = self
            .round
            .iter()
            .filter(|card| self.results.get(&card.id) == Some(&false))
            .cloned()
            .collect();
        let list = self.rng.shuffle(&failed);
        if !list.is_empty() {
            self.start_round(host, list, false);
        }
    }

    fn go_to_start(&mut self, host: &mut dyn Host, keep: bool) {
        if !keep {
            self.round.clear();
            self.pos = 0;
            self.answered = false;
            self.pick = None;
            self.finished = false;
            self.results.clear();
            self.official = false;
            self.image_ready = false;
            self.image_token = None;
            self.pending_pick = None;
            if self.official_selected {
                self.set_official(host, false);
            }
        }
        host.text("#deckSize", &self.dataset.deck.len().to_string());
        self.show(host, Screen::Start);
        self.update_hint(host);
    }

    fn resume_round(&mut self, host: &mut dyn Host) {
        if self.round.is_empty() {
            return;
        }
        let pick = self.pick;
        self.show(host, Screen::Play);
        self.render_card(host);
        if let Some(pick) = pick {
            self.answer_when_ready(host, pick);
        }
    }

    fn open_info(&mut self, host: &mut dyn Host) {
        self.info_open = true;
        host.call("#infoDialog", "showModal");
        // Fallback for hosts without showModal: mirrors setAttribute('open').
        host.attr("#infoDialog", "open", Some(""));
    }

    fn close_info(&mut self, host: &mut dyn Host) {
        self.info_open = false;
        host.call("#infoDialog", "close");
        // Fallback for hosts without close: mirrors removeAttribute('open').
        host.attr("#infoDialog", "open", None);
    }

    fn count_up(&mut self, host: &mut dyn Host, to: u32) {
        self.count_id = self.count_id.wrapping_add(1);
        if prefers_reduced(host) {
            host.text("#verdictPct", &to.to_string());
            return;
        }
        let token = self.alloc_token();
        self.timers.insert(
            token,
            Timer::CountUp {
                count_id: self.count_id,
                to,
                elapsed: 0,
            },
        );
        host.timeout(COUNT_STEP_MS, token);
    }

    fn render_result(&mut self, host: &mut dyn Host) {
        let stats = round_stats(&self.round, &self.results);
        let failed_count = self
            .round
            .iter()
            .filter(|card| self.results.get(&card.id) == Some(&false))
            .count();
        let total = stats.total;

        if self.finished {
            host.style("#bar", "width", "100%");
            host.text("#counter", &format!("{total} / {total}"));
        }
        host.text("#deckSize", &total.to_string());
        host.text(
            "#resultHeading",
            if self.finished {
                "Resultat"
            } else {
                "Zwischenstand"
            },
        );

        let share = stats
            .right
            .checked_mul(100)
            .and_then(|value| value.checked_div(total))
            .unwrap_or(0);
        host.html("#pctLine", &format!("<b>{share} %</b> der Fragen richtig"));

        let show_verdict = self.official && self.finished;
        set_hidden(host, "#verdict", !show_verdict);
        if show_verdict {
            let passed = share >= PASS_MARK;
            host.class("#verdict", "pass", passed);
            host.class("#verdict", "fail", !passed);
            let art = host.asset(if passed { TELL_PASS } else { TELL_FAIL });
            host.style("#verdictArt", "background-image", &format!("url({art})"));
            host.attr(
                "#verdictArt",
                "aria-label",
                Some(if passed {
                    "Wilhelm Tell mit erhobener Armbrust"
                } else {
                    "Wilhelm Tell, der Pfeil steckt in der Mauer neben dem Apfel"
                }),
            );
            host.html("#verdictFx", &fx_html(if passed { "pass" } else { "fail" }));
            host.text(
                "#verdictLabel",
                if passed {
                    "Bestanden"
                } else {
                    "Nicht bestanden"
                },
            );
            host.text(
                "#verdictNote",
                &format!(
                    "{} von {} Fragen richtig · {} % nötig",
                    stats.right, total, PASS_MARK
                ),
            );
            self.count_up(host, share as u32);
        }

        let pct = |n: usize| -> f64 {
            if total > 0 {
                n as f64 / total as f64 * 100.0
            } else {
                0.0
            }
        };
        let chart = format!(
            "<div class=\"track\" role=\"img\" aria-label=\"{} richtig, {} falsch, {} offen von {} Fragen\"><i class=\"seg ok\" style=\"width:{}%\"></i><i class=\"seg bad\" style=\"width:{}%\"></i><i class=\"seg open\" style=\"width:{}%\"></i></div><ul class=\"legend\"><li><span class=\"dot ok\"></span><b>{}</b> richtig</li><li><span class=\"dot bad\"></span><b>{}</b> falsch</li><li><span class=\"dot open\"></span><b>{}</b> offen</li></ul><p class=\"sum\"><b>{}</b> von <b>{}</b> Fragen beantwortet</p>",
            stats.right,
            stats.wrong,
            stats.open,
            total,
            js_num(pct(stats.right)),
            js_num(pct(stats.wrong)),
            js_num(pct(stats.open)),
            stats.right,
            stats.wrong,
            stats.open,
            stats.touched,
            total
        );
        host.html("#chart", &chart);

        struct Group {
            label: String,
            right: usize,
            wrong: usize,
            sort: i64,
        }
        let mut groups: Vec<Group> = Vec::new();
        for card in &self.round {
            let Some(&is_right) = self.results.get(&card.id) else {
                continue;
            };
            let label = format!("{} {}", card.section, card.level);
            let sort = section_sort(&card.section);
            if let Some(group) = groups.iter_mut().find(|group| group.label == label) {
                if is_right {
                    group.right += 1;
                } else {
                    group.wrong += 1;
                }
            } else {
                let mut group = Group {
                    label,
                    right: 0,
                    wrong: 0,
                    sort,
                };
                if is_right {
                    group.right = 1;
                } else {
                    group.wrong = 1;
                }
                groups.push(group);
            }
        }
        groups.sort_by_key(|group| group.sort);

        let mut table = String::from("<tr><th>Abschnitt</th><th>Richtig</th><th>Falsch</th></tr>");
        for group in &groups {
            table.push_str(&format!(
                "<tr><td>{}</td><td{}>{}</td><td{}>{}</td></tr>",
                esc(&group.label),
                if group.right == 0 {
                    " class=\"zero\""
                } else {
                    ""
                },
                group.right,
                if group.wrong == 0 {
                    " class=\"zero\""
                } else {
                    ""
                },
                group.wrong
            ));
        }
        table.push_str(&format!(
            "<tr class=\"sum\"><td>Total</td><td{}>{}</td><td{}>{}</td></tr>",
            if stats.right == 0 {
                " class=\"zero\""
            } else {
                ""
            },
            stats.right,
            if stats.wrong == 0 {
                " class=\"zero\""
            } else {
                ""
            },
            stats.wrong
        ));
        host.html("#stats", &table);

        host.html("#resultRow", &result_row_html(self.finished, failed_count));

        let empty = stats.touched == 0;
        set_hidden(host, "#statsHeading", empty);
        set_hidden(host, "#stats", empty);
        host.text(
            "#statsHint",
            if empty {
                "Noch keine Frage beantwortet."
            } else {
                "Abschnitte wie auf den Karten"
            },
        );

        self.show(host, Screen::Result);
        host.focus("#resultHeading");
    }
}

struct KeyInput<'a> {
    key: &'a str,
    ctrl: bool,
    alt: bool,
    meta: bool,
    tag: &'a str,
    prevented: bool,
    dialog_open: bool,
}

struct RoundStats {
    total: usize,
    right: usize,
    wrong: usize,
    touched: usize,
    open: usize,
}

fn round_stats(round: &[Card], results: &BTreeMap<u32, bool>) -> RoundStats {
    let mut right = 0;
    let mut wrong = 0;
    for card in round {
        match results.get(&card.id) {
            Some(true) => right += 1,
            Some(false) => wrong += 1,
            None => {}
        }
    }
    let total = round.len();
    let touched = right + wrong;
    RoundStats {
        total,
        right,
        wrong,
        touched,
        open: total.saturating_sub(touched),
    }
}

fn chapter_selected(card: &Card, chapters: &[bool; 5]) -> bool {
    card.section
        .chars()
        .next()
        .and_then(|first| first.to_digit(10))
        .is_some_and(|digit| (1..=5).contains(&digit) && chapters[(digit - 1) as usize])
}

fn chapter_count(deck: &[Card], number: &str) -> usize {
    let first = number.chars().next();
    deck.iter()
        .filter(|card| card.section.chars().next() == first)
        .count()
}

pub(crate) fn selected_pool(deck: &[Card], chapters: &[bool; 5]) -> Vec<Card> {
    deck.iter()
        .filter(|card| chapter_selected(card, chapters))
        .cloned()
        .collect()
}

pub(crate) fn build_round(pool: &[Card], count: u32, mode: Mode, rng: &mut Rng) -> Vec<Card> {
    let mut list = match mode {
        Mode::Seq => pool.to_vec(),
        Mode::Random => rng.shuffle(pool),
    };
    if count > 0 {
        list.truncate(count as usize);
    }
    list
}

pub(crate) fn official_list(pool: &[Card], rng: &mut Rng) -> Vec<Card> {
    let mut list: Vec<Card> = Vec::new();
    for (level, limit) in OFFICIAL_MIX {
        let group: Vec<Card> = pool
            .iter()
            .filter(|card| card.level == level)
            .cloned()
            .collect();
        let mut group = rng.shuffle(&group);
        group.truncate(limit);
        list.extend(group);
    }
    if list.len() < OFFICIAL_COUNT {
        let rest_pool: Vec<Card> = pool
            .iter()
            .filter(|card| !list.iter().any(|chosen| chosen.id == card.id))
            .cloned()
            .collect();
        let rest = rng.shuffle(&rest_pool);
        let needed = OFFICIAL_COUNT - list.len();
        list.extend(rest.into_iter().take(needed));
    }
    list
}

pub(crate) fn deck_order(mut list: Vec<Card>) -> Vec<Card> {
    list.sort_by_key(|card| card.id);
    list
}

fn letter(index: usize) -> &'static str {
    LETTERS.get(index).copied().unwrap_or("")
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn js_num(value: f64) -> String {
    if !value.is_finite() || value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

fn section_sort(section: &str) -> i64 {
    let mut parts = section.split('.');
    let major = parts
        .next()
        .and_then(|part| part.trim().parse::<i64>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|part| part.trim().parse::<i64>().ok())
        .unwrap_or(0);
    major * 100 + minor
}

fn head_html(dataset: &Dataset, card: &Card) -> String {
    format!(
        "<div class=\"hd\"><div class=\"hd-l\"><div class=\"num\">{:02}<span class=\"tot\">/{}</span></div></div><div class=\"tag\">{}<span class=\"lv\">{}</span></div></div>",
        card.id,
        dataset.deck.len(),
        esc(&card.section),
        esc(&card.level)
    )
}

fn foot_html(back: bool) -> &'static str {
    if back {
        "<div class=\"ft\"><span class=\"ch\">Grundkenntnistest</span><span>Antwort</span></div>"
    } else {
        "<div class=\"ft\"><span class=\"ch\">Grundkenntnistest</span><span>Frage</span></div>"
    }
}

fn img_src(host: &dyn Host, card: &Card, index: usize) -> String {
    host.asset(&format!(
        "../src/assets/source/q{:03}_{}.png",
        card.id,
        letter(index)
    ))
}

fn banner_src(host: &dyn Host, dataset: &Dataset, card: &Card) -> String {
    match dataset.banners.for_card(card.id) {
        Some(path) if !path.is_empty() => host.asset(&format!("../src/{path}")),
        _ => String::new(),
    }
}

fn img_alt(dataset: &Dataset, card: &Card, index: usize) -> String {
    match dataset
        .img_desc
        .for_card(card.id)
        .and_then(|set| set.get(index))
    {
        Some(text) if !text.is_empty() => text.clone(),
        _ => format!("Antwortvariante {}", letter(index)),
    }
}

fn ans_inner_html(host: &dyn Host, dataset: &Dataset, card: &Card, index: usize) -> String {
    if card.is_image {
        let src = img_src(host, card, index);
        let alt = esc(&img_alt(dataset, card, index));
        format!("<img src=\"{src}\" alt=\"{alt}\">")
    } else {
        format!(
            "<span>{}</span>",
            esc(card.options.get(index).map_or("", String::as_str))
        )
    }
}

fn option_selector(index: usize) -> String {
    format!("#front [data-i=\"{index}\"]")
}

fn chapter_input_selector(number: usize) -> String {
    format!("#chapters input[value=\"{number}\"]")
}

fn count_selector(count: u32) -> Option<&'static str> {
    match count {
        10 => Some(COUNT_SELECTORS[0]),
        20 => Some(COUNT_SELECTORS[1]),
        30 => Some(COUNT_SELECTORS[2]),
        0 => Some(COUNT_SELECTORS[3]),
        _ => None,
    }
}

fn set_hidden(host: &mut dyn Host, selector: &str, hidden: bool) {
    host.attr(selector, "hidden", if hidden { Some("") } else { None });
}

fn set_disabled(host: &mut dyn Host, selector: &str, disabled: bool) {
    host.attr(selector, "disabled", if disabled { Some("") } else { None });
}

fn set_checked(host: &mut dyn Host, selector: &str, checked: bool) {
    host.attr(selector, "checked", if checked { Some("") } else { None });
}

fn set_pressed(host: &mut dyn Host, selector: &str, on: bool) {
    host.attr(
        selector,
        "aria-pressed",
        Some(if on { "true" } else { "false" }),
    );
}

fn mark(host: &mut dyn Host, selector: &str, on: bool) {
    host.class(selector, "on", on);
    set_pressed(host, selector, on);
}

fn digit_key(key: &str) -> Option<usize> {
    match key {
        "1" => Some(0),
        "2" => Some(1),
        "3" => Some(2),
        "4" => Some(3),
        _ => None,
    }
}

fn prefers_reduced(host: &dyn Host) -> bool {
    host.media(REDUCED_MOTION)
}

fn fx_html(kind: &str) -> String {
    let mut html = String::new();
    if kind == "pass" {
        for i in 0..24u32 {
            let left = f64::from(i) * 4.2 + 2.0;
            let x = i32::try_from((i * 37) % 41).unwrap_or(0) - 20;
            let rotation = (i * 53) % 720;
            let duration = 2.8 + f64::from(i % 5) * 0.35;
            let delay = f64::from(i % 7) * 0.28;
            let color = CONFETTI[(i as usize) % CONFETTI.len()];
            html.push_str(&format!(
                "<i class=\"cf\" style=\"left:{left:.1}%;--x:{x}px;--r:{rotation}deg;--d:{duration:.2}s;--t:{delay:.2}s;background:{color}\"></i>"
            ));
        }
        let bursts = [(26, 30), (72, 24), (50, 44)];
        for (burst_index, (cx, cy)) in bursts.iter().enumerate() {
            let delay = burst_index as f64 * 0.55;
            for k in 0..10u32 {
                let angle = f64::from(k) / 10.0 * std::f64::consts::PI * 2.0;
                let dx = (angle.cos() * 62.0).round() as i32;
                let dy = (angle.sin() * 62.0).round() as i32;
                let color = CONFETTI[((k as usize) + burst_index) % CONFETTI.len()];
                html.push_str(&format!(
                    "<i class=\"fw\" style=\"--cx:{cx}%;--cy:{cy}%;--dx:{dx}px;--dy:{dy}px;--t:{delay:.2}s;background:{color}\"></i>"
                ));
            }
        }
    } else {
        for i in 0..22u32 {
            let left = f64::from(i) * 4.6 + 1.0;
            let x = -8 - ((i % 4) as i32) * 3;
            let duration = 0.95 + f64::from(i % 4) * 0.18;
            let delay = f64::from(i % 6) * 0.17;
            html.push_str(&format!(
                "<i class=\"rn\" style=\"left:{left:.1}%;--x:{x}px;--d:{duration:.2}s;--t:{delay:.2}s\"></i>"
            ));
        }
    }
    html
}

fn result_row_html(finished: bool, failed_count: usize) -> String {
    let retry_text = format!("Fehler wiederholen ({failed_count})");
    let retry_disabled = if failed_count == 0 { " disabled" } else { "" };
    if finished {
        format!(
            "<button class=\"primary big\" id=\"btnResumeResult\" data-action=\"resume\" hidden>Runde fortsetzen</button><button class=\"primary big\" id=\"btnRetry\" data-action=\"retry\"{retry_disabled}>{retry_text}</button><button class=\"ghost big\" id=\"btnNew\" data-action=\"new\">Neue Runde</button>"
        )
    } else {
        format!(
            "<button class=\"primary big\" id=\"btnRetry\" data-action=\"retry\" hidden{retry_disabled}>{retry_text}</button><button class=\"ghost big\" id=\"btnNew\" data-action=\"new\">Neue Runde</button><button class=\"primary big\" id=\"btnResumeResult\" data-action=\"resume\">Runde fortsetzen</button>"
        )
    }
}
