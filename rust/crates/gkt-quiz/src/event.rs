//! Input events arriving from the browser host.
//!
//! The wire format is JSON. Unknown event types, malformed documents and
//! fields of the wrong type produce an [`EventError`]; parsing never panics.

use std::fmt;

use gkt_core::json::{self, JsonError, Value};

/// One input event forwarded by the browser host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A delegated click on the closest `[data-action]` element.
    Click {
        action: String,
        index: Option<i64>,
        id: Option<String>,
        tag: String,
        self_hit: bool,
        dialog_open: bool,
    },
    /// A keydown event on the document.
    Key {
        key: String,
        ctrl: bool,
        alt: bool,
        meta: bool,
        tag: String,
        prevented: bool,
        dialog_open: bool,
    },
    /// A timer scheduled through `Host::timeout` has elapsed.
    Timeout { token: u32 },
    /// Image preloading scheduled through `Host::preload` has finished.
    Images { token: u32, ok: bool },
}

impl Event {
    /// Parses an event from its JSON wire representation.
    ///
    /// The click fields `tag` and `self` are optional and default to `""` and
    /// `false`. The nullable click fields `i` and `id` default to `None` when
    /// missing or `null`. Missing optional boolean flags default to `false`.
    pub fn from_json(source: &str) -> Result<Self, EventError> {
        let root = json::parse(source)?;
        if root.as_object().is_none() {
            return Err(EventError::NotObject);
        }
        let kind = match root.get("type") {
            Some(Value::String(kind)) => kind.as_str(),
            Some(_) => return Err(EventError::InvalidField("type")),
            None => return Err(EventError::MissingField("type")),
        };
        match kind {
            "click" => {
                let action = optional_string(&root, "action")?.unwrap_or_default();
                let index = match root.get("i") {
                    None | Some(Value::Null) => None,
                    Some(value) => Some(as_i64(value).ok_or(EventError::InvalidField("i"))?),
                };
                let id = optional_string(&root, "id")?;
                let tag = optional_string(&root, "tag")?.unwrap_or_default();
                let self_hit = optional_bool(&root, "self", false)?;
                let dialog_open = optional_bool(&root, "dialog", false)?;
                Ok(Event::Click {
                    action,
                    index,
                    id,
                    tag,
                    self_hit,
                    dialog_open,
                })
            }
            "key" => {
                let key = optional_string(&root, "key")?.ok_or(EventError::MissingField("key"))?;
                let ctrl = optional_bool(&root, "ctrl", false)?;
                let alt = optional_bool(&root, "alt", false)?;
                let meta = optional_bool(&root, "meta", false)?;
                let tag = optional_string(&root, "tag")?.unwrap_or_default();
                let prevented = optional_bool(&root, "prevented", false)?;
                let dialog_open = optional_bool(&root, "dialog", false)?;
                Ok(Event::Key {
                    key,
                    ctrl,
                    alt,
                    meta,
                    tag,
                    prevented,
                    dialog_open,
                })
            }
            "timeout" => {
                let token = required_u32(&root, "token")?;
                Ok(Event::Timeout { token })
            }
            "images" => {
                let token = required_u32(&root, "token")?;
                let ok = optional_bool(&root, "ok", false)?;
                Ok(Event::Images { token, ok })
            }
            other => Err(EventError::UnknownType(other.to_string())),
        }
    }
}

/// Everything that can go wrong while reading an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventError {
    /// The input was not valid JSON.
    Json(JsonError),
    /// The top-level JSON value was not an object.
    NotObject,
    /// A required field was missing.
    MissingField(&'static str),
    /// A field had the wrong type or an invalid value.
    InvalidField(&'static str),
    /// The `type` field named an unknown event.
    UnknownType(String),
}

impl fmt::Display for EventError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EventError::Json(error) => write!(f, "invalid event JSON: {error}"),
            EventError::NotObject => write!(f, "event JSON must be an object"),
            EventError::MissingField(field) => {
                write!(f, "event JSON is missing the field {field:?}")
            }
            EventError::InvalidField(field) => {
                write!(f, "event JSON field {field:?} has an invalid type or value")
            }
            EventError::UnknownType(kind) => write!(f, "unknown event type {kind:?}"),
        }
    }
}

impl std::error::Error for EventError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            EventError::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<JsonError> for EventError {
    fn from(error: JsonError) -> Self {
        EventError::Json(error)
    }
}

fn optional_string(root: &Value, name: &'static str) -> Result<Option<String>, EventError> {
    match root.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(EventError::InvalidField(name)),
    }
}

fn optional_bool(root: &Value, name: &'static str, default: bool) -> Result<bool, EventError> {
    match root.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(EventError::InvalidField(name)),
    }
}

fn required_u32(root: &Value, name: &'static str) -> Result<u32, EventError> {
    match root.get(name) {
        None | Some(Value::Null) => Err(EventError::MissingField(name)),
        Some(value) => value.as_u32().ok_or(EventError::InvalidField(name)),
    }
}

fn as_i64(value: &Value) -> Option<i64> {
    let number = value.as_f64()?;
    let min = i64::MIN as f64;
    let max = i64::MAX as f64;
    if number.is_finite() && number.fract() == 0.0 && number >= min && number < max {
        Some(number as i64)
    } else {
        None
    }
}
