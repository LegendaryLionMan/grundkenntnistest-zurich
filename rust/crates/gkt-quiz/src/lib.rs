//! Quiz rules, session state and view decisions of the browser quiz.
//!
//! The crate is a Rust port of `play/game.js`. It is browser-independent: it
//! talks to a page only through the [`gkt_core::host::Host`] trait, so every
//! rule can be tested without a browser. Session state lives in memory only;
//! no storage primitive is used.
//!
//! # Public API
//!
//! ```
//! use gkt_quiz::{App, Event};
//! ```
//!
//! The browser host calls [`App::new`] once with the data set and then forwards
//! every input as an [`Event`] produced by [`Event::from_json`].
//!
//! # `data-action` names
//!
//! Every clickable element resolves its action through the closest
//! `[data-action]` ancestor. [`App::new`] writes the attributes for the static
//! controls of `play/index.html` at startup, and the dynamic markup carries
//! them directly.
//!
//! | Action | Element | Value |
//! | :--- | :--- | :--- |
//! | `count` | `.count` buttons for 10, 20, 30 and Alle | `data-i` is the count (`10`, `20`, `30`, `0`) |
//! | `official` | `.count.official` | none |
//! | `mode` | `.mode` buttons | `data-id` is `seq` or `random` |
//! | `chapter` | chapter checkbox inputs and the labels forward clicks to them | `data-i` is the chapter number `1`..`5` |
//! | `all` | `#btnAll` | none |
//! | `none` | `#btnNone` | none |
//! | `start` | `#btnStart` | none |
//! | `option` | answer buttons in `#front` (`.opt` and `.oi`) | `data-i` is the option index `0`..`3` |
//! | `card` | `#card` (clicks outside an option) | none |
//! | `flip` | `#flipHint` | none |
//! | `next` | `#btnNext` | none |
//! | `quit` | `#btnQuit` | none |
//! | `progress` | `#progressWrap` | none |
//! | `brand` | `#brand` (not the progress button inside it) | none |
//! | `resume` | `#btnResume` and `#btnResumeResult` | none |
//! | `retry` | `#btnRetry` | none |
//! | `new` | `#btnNew` | none |
//! | `info` | `#btnInfo` | none |
//! | `close-info` | `#infoDialog` and `#infoClose` | uses `self_hit`: only a click on the action element itself closes |
//! | `retry-images` | retry button rendered into `#imgState` | none |
//!
//! `close-info` is shared by the dialog element and its close button, as the
//! current JavaScript compares `e.target === infoDialog` for the backdrop. A
//! click on text or a link inside the dialog resolves the dialog as its
//! `[data-action]` ancestor with `self_hit == false`, so it does not close.
//!
//! # Selectors written to or toggled
//!
//! Static shell of `play/index.html`:
//!
//! - `#screen-start`, `#screen-play`, `#screen-result` (`hidden`)
//! - `#progressWrap` (`hidden`, `disabled`, `data-action`)
//! - `#deckWrap` (`hidden`), `#deckSize` (text)
//! - `#foot` (`hidden`)
//! - `#splash` (`class` `js`/`out`, `hidden`), `#splashCount` (text),
//!   `#splashArt` (`background-image`)
//! - `body > header`, `body > main`, `body > footer` (`inert` attribute)
//! - `#brand` (`data-action`)
//! - `#btnInfo` (`data-action`), `#infoClose` (`data-action`),
//!   `#infoDialog` (`data-action`, `showModal`/`close` via `Host::call`,
//!   `open` fallback attribute)
//! - `#counts .count[data-count="10"]`, `"20"`, `"30"`, `"0"` and
//!   `#counts .count.official` (`data-action`, `data-i`, `class` `sel`,
//!   `aria-pressed`, `disabled`)
//! - `#modes .mode[data-mode="seq"]`, `#modes .mode[data-mode="random"]`
//!   (`data-action`, `data-id`, `class` `sel`, `aria-pressed`, `disabled`)
//! - `#chapters` (inner HTML), `#chapters input[value="1"]`..`[value="5"]`
//!   (`checked`, `disabled`)
//! - `#btnAll`, `#btnNone` (`data-action`, `class` `on`, `aria-pressed`,
//!   `disabled`)
//! - `#btnStart` (`data-action`, `disabled`), `#startHint` (text)
//! - `#btnResume` (`data-action`, `hidden`), `#resumeInfo` (text)
//! - `#card` (`data-action`, `class` `turnable`, `transition`, `transform`)
//! - `.cardwrap` (`class` `enter`)
//! - `#front` (inner HTML, `class` `official`, `display`)
//! - `#back` (inner HTML, `display`)
//! - `#live` (text)
//! - `#flipHint` (`data-action`, `hidden`)
//! - `#playRow` (`hidden`), `#btnQuit` (`data-action`, `hidden`),
//!   `#btnNext` (`data-action`, `hidden`, text)
//! - `#bar` (`width`), `#counter` (text)
//! - `#resultHeading` (text, focused), `#pctLine` (inner HTML),
//!   `#chart` (inner HTML)
//! - `#verdict` (`hidden`, `class` `pass`/`fail`), `#verdictArt`
//!   (`background-image`, `aria-label`), `#verdictFx` (inner HTML),
//!   `#verdictPct` (text), `#verdictLabel` (text), `#verdictNote` (text)
//! - `#resultRow` (inner HTML rebuilt with the same three buttons in the
//!   order the JavaScript produces by moving nodes)
//! - `#statsHeading` (`hidden`), `#stats` (inner HTML, `hidden`),
//!   `#statsHint` (text)
//!
//! Dynamic markup: `#front [data-i="0"]`..`[data-i="3"]` (`class`
//! `right`/`wrong`/`chosen`, `aria-pressed`, `disabled`, `blur` via
//! `Host::call`), `#imgState` (text or inner HTML, `hidden`).
//!
//! # Install dialog trigger
//!
//! `play/game.js` never opens `#installDialog` itself. The inline PWA script
//! in `play/index.html` waits until `#splash` has the `hidden` attribute,
//! `#screen-start` is visible and no dialog is open, then shows it. This crate
//! reproduces the trigger by setting `hidden` on `#splash` when the splash
//! fade timer finishes (and by keeping the start screen visible). It only
//! sets the `js` and `out` classes and the `inert` attributes the same way the
//! current script does.
//!
//! # Host notes
//!
//! - `Event::Click` carries `tag` and `self_hit` from the optional JSON fields
//!   `tag` and `self`; both default to `""` / `false`.
//! - `Event::Key` has no `repeat` field: the host must drop auto-repeat
//!   keydown events (`event.repeat === true`) before sending them.
//! - Inline CSS properties are passed in kebab case (`background-image`,
//!   `transition`, ...); an empty value clears the property.
//! - Boolean attributes (`hidden`, `disabled`, `checked`, `inert`,
//!   `aria-pressed` is always present with `"true"`/`"false"`) are set to the
//!   empty string when on and removed when off.
//! - `Host::timeout` and `Host::preload` events are not DOM listeners; only
//!   `click` and `keydown` are registered with `Host::listen`.
//! - `window.PAGE_OF` is not ported: `play/game.js` stores it on each card but
//!   never reads it.
//!
//! # Deliberate differences from the JavaScript implementation
//!
//! - `window.scrollTo(0, 0)` is emitted as `Host::scroll_top()`; forced layout
//!   reads (`offsetWidth`) have no host primitive and are omitted. The remaining
//!   style/class writes are emitted in the original order.
//! - The start card blocks input through `inert` on the page regions, which the
//!   browser enforces; the core gates the keys only, as the original script
//!   does. A click that arrives while the card fades is applied.
//! - The answer count-up uses 16 ms `Host::timeout` steps instead of
//!   `requestAnimationFrame`, because the host has no frame primitive.
//! - Cached images that the browser would report as `complete` synchronously
//!   still go through `Host::preload` and its `images` event.
//! - `#resultRow` is rebuilt through `html` instead of moving existing nodes,
//!   because `Host` has no node-move primitive; the three buttons, their
//!   order, classes, ids, text and hidden/disabled states match.
//! - `#imgState` on failure is written with one `html` command containing the
//!   error text and the retry button instead of `appendChild`.
//! - The blur of a disabled option is emitted as `call(selector, "blur")` for
//!   the four option buttons; `Host` has no `activeElement` query.

#![forbid(unsafe_code)]

mod app;
mod event;
mod rng;

#[cfg(test)]
mod tests;

pub use app::App;
pub use event::{Event, EventError};
