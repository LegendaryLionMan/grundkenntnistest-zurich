//! Browser bindings of the card renderer.
//!
//! The crate is compiled to `wasm32-unknown-unknown` and exposes `memory`,
//! `alloc`, `dealloc`, `init` and `dispatch` to `src/host.js`. It implements
//! the [`gkt_cards::Host`] trait with the browser primitives of that bridge and
//! drives the renderer state machine of `gkt-cards`.
//!
//! No external crate is used, so the card page needs neither a bundler nor a
//! runtime dependency. The bindings exist for WebAssembly only: on every other
//! target the crate is intentionally empty, which keeps `cargo clippy` and
//! `cargo test` free of platform-specific noise. The only `unsafe` in the
//! workspace of the cards sits in the ABI module below.

#![deny(unsafe_code)]

/// Version of the browser ABI implemented here and in `src/host.js`.
pub const ABI_VERSION: u32 = 1;

#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
mod browser {
    use std::cell::RefCell;

    use gkt_cards::host::{Host, NodeKind};
    use gkt_cards::{App, Event};

    /// Maximum size of a single string handed over the ABI boundary.
    const MAX_INPUT: usize = 64 * 1024 * 1024;

    thread_local! {
        static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    }

    #[link(wasm_import_module = "cards")]
    unsafe extern "C" {
        fn node(kind: u32, id: u32, html: *const u8, html_len: usize);
        fn sheet_clear();
        fn sheet_append(kind: u32, id: u32);
        fn number(kind: u32, id: u32, number: u32, total: u32);
        fn set_fit(kind: u32, id: u32, face: u32, value: *const u8, value_len: usize);
        fn face_count(kind: u32, id: u32) -> u32;
        fn overflows(kind: u32, id: u32, face: u32) -> i32;
        fn card_attr(
            kind: u32,
            id: u32,
            name: *const u8,
            name_len: usize,
            value: *const u8,
            value_len: usize,
            present: i32,
        );
        fn attr(
            selector: *const u8,
            selector_len: usize,
            name: *const u8,
            name_len: usize,
            value: *const u8,
            value_len: usize,
            present: i32,
        );
        fn class(
            selector: *const u8,
            selector_len: usize,
            name: *const u8,
            name_len: usize,
            on: i32,
        );
        fn text(selector: *const u8, selector_len: usize, text: *const u8, text_len: usize);
        fn option(value: *const u8, value_len: usize);
        fn print_state(text: *const u8, text_len: usize, ready: i32);
        fn ink_reset();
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

    /// Calls an import with a single string as pointer and length.
    fn with_str(text: &str, run: impl FnOnce(*const u8, usize)) {
        run(text.as_ptr(), text.len());
    }

    /// The page as seen by the card renderer.
    pub struct BrowserHost;

    impl Host for BrowserHost {
        fn node(&mut self, kind: NodeKind, id: u32, html: &str) {
            with_str(html, |ptr, len| unsafe {
                node(kind.as_u32(), id, ptr, len);
            });
        }

        fn sheet_clear(&mut self) {
            unsafe { sheet_clear() };
        }

        fn sheet_append(&mut self, kind: NodeKind, id: u32) {
            unsafe { sheet_append(kind.as_u32(), id) };
        }

        fn number(&mut self, kind: NodeKind, id: u32, n: u32, total: u32) {
            unsafe { number(kind.as_u32(), id, n, total) };
        }

        fn set_fit(&mut self, kind: NodeKind, id: u32, face: usize, value: &str) {
            with_str(value, |ptr, len| unsafe {
                set_fit(kind.as_u32(), id, face as u32, ptr, len);
            });
        }

        fn face_count(&mut self, kind: NodeKind, id: u32) -> usize {
            unsafe { face_count(kind.as_u32(), id) as usize }
        }

        fn overflows(&mut self, kind: NodeKind, id: u32, face: usize) -> bool {
            unsafe { overflows(kind.as_u32(), id, face as u32) != 0 }
        }

        fn card_attr(&mut self, kind: NodeKind, id: u32, name: &str, value: Option<&str>) {
            let (value, present) = match value {
                Some(value) => (value, 1),
                None => ("", 0),
            };
            unsafe {
                card_attr(
                    kind.as_u32(),
                    id,
                    name.as_ptr(),
                    name.len(),
                    value.as_ptr(),
                    value.len(),
                    present,
                );
            }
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

        fn text(&mut self, selector: &str, content: &str) {
            with_str(content, |tp, tl| unsafe {
                text(selector.as_ptr(), selector.len(), tp, tl);
            });
        }

        fn option(&mut self, value: &str) {
            with_str(value, |vp, vl| unsafe { option(vp, vl) });
        }

        fn print_state(&mut self, text: &str, ready: bool) {
            with_str(text, |tp, tl| unsafe {
                print_state(tp, tl, i32::from(ready));
            });
        }

        fn ink_reset(&mut self) {
            unsafe { ink_reset() };
        }

        fn log(&mut self, message: &str) {
            with_str(message, |mp, ml| unsafe { log(mp, ml) });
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

    /// Receives the initialisation JSON and builds the card renderer.
    #[unsafe(no_mangle)]
    pub extern "C" fn init(ptr: *const u8, len: usize) {
        let mut host = BrowserHost;
        let source = match decode(unsafe { slice(ptr, len) }) {
            Some(source) => source,
            None => {
                host.log("init: the initialisation document is not valid UTF-8");
                return;
            }
        };
        match App::from_json(&source) {
            Ok(mut app) => {
                app.start(&mut host);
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
        let event = match Event::from_json(&source) {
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
