//! What the two browser checks share: the URL of a design variant and the wait
//! until the card page has finished fitting.
//!
//! `src/deck.js` sets `data-fitted="1"` on the body when the autofit is done
//! and `data-v` to the variant it fitted. Measuring before that would measure
//! the previous page or an unfitted layout.

use std::time::Duration;

use gkt_core::json::{self, Value};

use crate::cdp::Session;

/// Pause between two questions to the page.
pub const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// How often the page is asked whether it is fitted (two minutes in total).
pub const POLL_ATTEMPTS: usize = 240;

/// The URL of one variant with a given number of cards.
pub fn page_url(base: &str, variant: &str, cards: u32) -> String {
    format!("{base}?v={variant}&n={cards}")
}

/// The expression that reports whether the page with the requested variant has
/// finished fitting. `v=0` removes the attribute, so the page has none.
pub fn ready_expression(variant: &str) -> String {
    let want = if variant == "0" {
        "null".to_string()
    } else {
        json::to_string(&Value::String(variant.to_string()))
    };
    format!(
        "document.body && document.body.getAttribute('data-fitted') === '1' && \
         document.body.getAttribute('data-v') === {want}"
    )
}

/// The viewport of the checks: 1400 x 900 pixels, desktop.
pub fn viewport() -> Value {
    viewport_of(1400.0, 900.0)
}

/// The viewport of a check with its own size, desktop and without scaling.
pub fn viewport_of(width: f64, height: f64) -> Value {
    Value::Object(vec![
        ("width".to_string(), Value::Number(width)),
        ("height".to_string(), Value::Number(height)),
        ("deviceScaleFactor".to_string(), Value::Number(1.0)),
        ("mobile".to_string(), Value::Bool(false)),
    ])
}

/// Navigates to the variant and waits until it is fitted, with an explicit
/// patience. `false` means that the page did not get there in time; the caller
/// measures anyway, as the Node tools do.
pub fn open_fitted_with(
    session: &mut Session,
    base: &str,
    variant: &str,
    cards: u32,
    attempts: usize,
) -> Result<bool, String> {
    let url = page_url(base, variant, cards);
    session.send(
        "Page.navigate",
        Value::Object(vec![("url".to_string(), Value::String(url))]),
    )?;
    let expression = ready_expression(variant);
    for _ in 0..attempts {
        std::thread::sleep(POLL_INTERVAL);
        let result = session.evaluate(&expression)?;
        if result.get("value").and_then(Value::as_bool) == Some(true) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Navigates to the variant and waits until it is fitted. `false` means that
/// the page did not get there in time; the caller measures anyway, as the Node
/// tools do.
pub fn open_fitted(
    session: &mut Session,
    base: &str,
    variant: &str,
    cards: u32,
) -> Result<bool, String> {
    open_fitted_with(session, base, variant, cards, POLL_ATTEMPTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_of_a_variant_carries_variant_and_card_count() {
        assert_eq!(
            page_url("file:///cards.html", "58", 350),
            "file:///cards.html?v=58&n=350"
        );
        assert_eq!(
            page_url("http://localhost/x", "0", 6),
            "http://localhost/x?v=0&n=6"
        );
    }

    #[test]
    fn the_ready_question_expects_the_variant_of_the_url() {
        assert_eq!(
            ready_expression("58"),
            "document.body && document.body.getAttribute('data-fitted') === '1' && \
             document.body.getAttribute('data-v') === \"58\""
        );
        // v=0 removes the attribute, so the page has none.
        assert!(ready_expression("0").ends_with("=== null"));
    }

    #[test]
    fn the_checks_measure_on_a_desktop_viewport() {
        let value = viewport();
        assert_eq!(value.get("width").and_then(Value::as_usize), Some(1400));
        assert_eq!(value.get("height").and_then(Value::as_usize), Some(900));
        assert_eq!(
            value.get("deviceScaleFactor").and_then(Value::as_f64),
            Some(1.0)
        );
        assert_eq!(value.get("mobile"), Some(&Value::Bool(false)));
    }

    #[test]
    fn a_check_can_bring_its_own_viewport() {
        let value = viewport_of(1400.0, 1800.0);
        assert_eq!(value.get("width").and_then(Value::as_usize), Some(1400));
        assert_eq!(value.get("height").and_then(Value::as_usize), Some(1800));
        assert_eq!(
            value.get("deviceScaleFactor").and_then(Value::as_f64),
            Some(1.0)
        );
        assert_eq!(value.get("mobile"), Some(&Value::Bool(false)));
    }
}
