//! Input events arriving from the browser host.
//!
//! The wire format is JSON. Unknown event types, malformed documents and
//! fields of the wrong type produce an [`EventError`]; parsing never panics.

use std::fmt;

use gkt_core::json::{self, JsonError, Value};

/// One input event forwarded by the browser bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A filter control changed. The host sends the current values of all
    /// three controls.
    Change {
        section: String,
        level: String,
        backs: bool,
    },
    /// The bleed checkbox changed (`#optBleed`).
    Bleed { checked: bool },
    /// The crop mark checkbox changed (`#optMarks`).
    Marks { checked: bool },
    /// Fonts and images have finished loading, or a timeout; `failed` is the
    /// number of images that could not be loaded.
    Settle { failed: u32 },
}

impl Event {
    /// Parses an event from its JSON wire representation.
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
            "change" => {
                let section = required_string(&root, "section")?;
                let level = required_string(&root, "level")?;
                let backs = required_bool(&root, "backs")?;
                Ok(Event::Change {
                    section,
                    level,
                    backs,
                })
            }
            "bleed" => Ok(Event::Bleed {
                checked: required_bool(&root, "checked")?,
            }),
            "marks" => Ok(Event::Marks {
                checked: required_bool(&root, "checked")?,
            }),
            "settle" => {
                let failed = match root.get("failed") {
                    None | Some(Value::Null) => 0,
                    Some(value) => value.as_u32().ok_or(EventError::InvalidField("failed"))?,
                };
                Ok(Event::Settle { failed })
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

fn required_string(root: &Value, name: &'static str) -> Result<String, EventError> {
    match root.get(name) {
        None | Some(Value::Null) => Err(EventError::MissingField(name)),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(EventError::InvalidField(name)),
    }
}

fn required_bool(root: &Value, name: &'static str) -> Result<bool, EventError> {
    match root.get(name) {
        None | Some(Value::Null) => Err(EventError::MissingField(name)),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(EventError::InvalidField(name)),
    }
}
