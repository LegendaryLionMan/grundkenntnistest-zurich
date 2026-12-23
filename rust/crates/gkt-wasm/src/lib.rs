//! Browser bindings of the application core.
//!
//! The crate is compiled to `wasm32-unknown-unknown` and exposes `memory`,
//! `alloc`, `dealloc`, `init` and `dispatch` to `play/host.js`. It implements
//! the `Host` trait of `gkt-core` with the browser primitives of that bridge
//! and drives the quiz state machine of `gkt-quiz`.
//!
//! No external crate is used, so the published pages need neither a bundler nor
//! a runtime dependency. The bindings exist for WebAssembly only: on every
//! other target the crate is intentionally empty, which keeps `cargo clippy`
//! and `cargo test` free of platform-specific noise. The only `unsafe` in the
//! workspace sits in the ABI module below.

#![deny(unsafe_code)]

/// Version of the browser ABI implemented here and in `play/host.js`.
pub const ABI_VERSION: u32 = 1;

#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
mod browser {
    use std::cell::RefCell;

    use gkt_core::data::Dataset;
    use gkt_core::host::Host;
    use gkt_core::json::{self, Value};

    /// Maximum size of a single string handed over the ABI boundary.
    const MAX_INPUT: usize = 64 * 1024 * 1024;

    thread_local! {
        static APP: RefCell<Option<gkt_quiz::App>> = const { RefCell::new(None) };
    }

    #[link(wasm_import_module = "browser")]
    unsafe extern "C" {
        fn html(sel: *const u8, sel_len: usize, html: *const u8, html_len: usize);
        fn text(sel: *const u8, sel_len: usize, text: *const u8, text_len: usize);
        fn attr(
            sel: *const u8,
            sel_len: usize,
            name: *const u8,
            name_len: usize,
            value: *const u8,
            value_len: usize,
            present: i32,
        );
        fn class(sel: *const u8, sel_len: usize, name: *const u8, name_len: usize, on: i32);
        fn style(
            sel: *const u8,
            sel_len: usize,
            prop: *const u8,
            prop_len: usize,
            value: *const u8,
            value_len: usize,
        );
        fn focus(sel: *const u8, sel_len: usize);
        fn listen(event: *const u8, event_len: usize);
        fn timeout(ms: u32, token: u32);
        fn media(query: *const u8, query_len: usize) -> i32;
        fn seed() -> f64;
        fn asset(logical: *const u8, logical_len: usize, out: *mut u8, cap: usize) -> usize;
        fn preload(token: u32, urls: *const u8, urls_len: usize);
        fn call(sel: *const u8, sel_len: usize, method: *const u8, method_len: usize);
        fn scroll_top();
        fn log(message: *const u8, message_len: usize);
    }

    /// Reads a slice of linear memory that the host filled in.
    ///
    /// # Safety
    /// `ptr` must point to `len` readable bytes that stay valid for the call.
    unsafe fn slice<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }

    /// Decodes a string that came over the boundary.
    fn decode(bytes: &[u8]) -> Option<String> {
        if bytes.len() > MAX_INPUT {
            return None;
        }
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }

    /// Builds the JSON array the host expects for a preload request.
    fn urls_json(urls: &[String]) -> String {
        let items = urls
            .iter()
            .map(|url| Value::String(url.clone()))
            .collect::<Vec<Value>>();
        json::to_string(&Value::Array(items))
    }

    /// The page as seen by the application core.
    pub struct BrowserHost;

    impl BrowserHost {
        fn pair(first: &str, second: &str, run: impl FnOnce(*const u8, usize, *const u8, usize)) {
            run(first.as_ptr(), first.len(), second.as_ptr(), second.len());
        }
    }

    impl Host for BrowserHost {
        fn html(&mut self, selector: &str, markup: &str) {
            Self::pair(selector, markup, |sp, sl, hp, hl| unsafe {
                html(sp, sl, hp, hl)
            });
        }

        fn text(&mut self, selector: &str, value: &str) {
            Self::pair(selector, value, |sp, sl, tp, tl| unsafe {
                text(sp, sl, tp, tl)
            });
        }

        fn attr(&mut self, selector: &str, name: &str, value: Option<&str>) {
            let (value, present) = match value {
                Some(value) => (value, 1),
                None => ("", 0),
            };
            unsafe {
                attr(
                    selector.as_ptr(),
                    selector.len(),
                    name.as_ptr(),
                    name.len(),
                    value.as_ptr(),
                    value.len(),
                    present,
                );
            }
        }

        fn class(&mut self, selector: &str, name: &str, on: bool) {
            unsafe {
                class(
                    selector.as_ptr(),
                    selector.len(),
                    name.as_ptr(),
                    name.len(),
                    i32::from(on),
                );
            }
        }

        fn style(&mut self, selector: &str, property: &str, value: &str) {
            unsafe {
                style(
                    selector.as_ptr(),
                    selector.len(),
                    property.as_ptr(),
                    property.len(),
                    value.as_ptr(),
                    value.len(),
                );
            }
        }

        fn focus(&mut self, selector: &str) {
            unsafe { focus(selector.as_ptr(), selector.len()) };
        }

        fn listen(&mut self, event: &str) {
            unsafe { listen(event.as_ptr(), event.len()) };
        }

        fn timeout(&mut self, ms: u32, token: u32) {
            unsafe { timeout(ms, token) };
        }

        fn media(&self, query: &str) -> bool {
            unsafe { media(query.as_ptr(), query.len()) != 0 }
        }

        fn seed(&self) -> u64 {
            let value = unsafe { seed() };
            if value.is_finite() && value >= 0.0 {
                value as u64
            } else {
                0
            }
        }

        fn asset(&self, logical: &str) -> String {
            // The host reports the full length first and writes only into a
            // buffer that is large enough.
            let needed = unsafe { asset(logical.as_ptr(), logical.len(), std::ptr::null_mut(), 0) };
            if needed == 0 || needed > MAX_INPUT {
                return logical.to_owned();
            }
            let mut buffer = vec![0u8; needed];
            let written = unsafe {
                asset(
                    logical.as_ptr(),
                    logical.len(),
                    buffer.as_mut_ptr(),
                    buffer.len(),
                )
            };
            buffer.truncate(written.min(needed));
            decode(&buffer).unwrap_or_else(|| logical.to_owned())
        }

        fn preload(&mut self, token: u32, urls: &[String]) {
            let payload = urls_json(urls);
            unsafe { preload(token, payload.as_ptr(), payload.len()) };
        }

        fn call(&mut self, selector: &str, method: &str) {
            unsafe {
                call(
                    selector.as_ptr(),
                    selector.len(),
                    method.as_ptr(),
                    method.len(),
                );
            }
        }

        fn scroll_top(&mut self) {
            unsafe { scroll_top() };
        }

        fn log(&mut self, message: &str) {
            unsafe { log(message.as_ptr(), message.len()) };
        }
    }

    /// Allocates `len` bytes for the host.
    #[unsafe(no_mangle)]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        let mut buffer = Vec::<u8>::with_capacity(len);
        let ptr = buffer.as_mut_ptr();
        std::mem::forget(buffer);
        ptr
    }

    /// Frees a buffer that `alloc` handed out.
    #[unsafe(no_mangle)]
    pub extern "C" fn dealloc(ptr: *mut u8, len: usize) {
        if ptr.is_null() {
            return;
        }
        // The buffer was created with `with_capacity(len)` and never grown.
        drop(unsafe { Vec::from_raw_parts(ptr, 0, len) });
    }

    /// Receives the dataset JSON and builds the application.
    #[unsafe(no_mangle)]
    pub extern "C" fn init(ptr: *const u8, len: usize) {
        let mut host = BrowserHost;
        let source = match decode(unsafe { slice(ptr, len) }) {
            Some(source) => source,
            None => {
                host.log("init: the dataset is not valid UTF-8");
                return;
            }
        };
        match Dataset::from_json(&source) {
            Ok(dataset) => {
                let app = gkt_quiz::App::new(dataset, &mut host);
                APP.with(|slot| *slot.borrow_mut() = Some(app));
            }
            Err(error) => host.log(&format!("init: {error}")),
        }
    }

    /// Applies one event coming from the page.
    #[unsafe(no_mangle)]
    pub extern "C" fn dispatch(ptr: *const u8, len: usize) {
        let mut host = BrowserHost;
        let source = match decode(unsafe { slice(ptr, len) }) {
            Some(source) => source,
            None => {
                host.log("dispatch: the event is not valid UTF-8");
                return;
            }
        };
        let event = match gkt_quiz::Event::from_json(&source) {
            Ok(event) => event,
            Err(error) => {
                host.log(&format!("dispatch: {error}"));
                return;
            }
        };
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.handle(&mut host, event);
            }
        });
    }
}
