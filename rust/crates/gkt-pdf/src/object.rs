//! PDF object model.

use std::collections::BTreeMap;

/// An indirect object reference (`num gen R`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjId {
    /// Object number.
    pub num: u32,
    /// Generation number.
    pub generation: u16,
}

/// A PDF dictionary. Keys are decoded names without the leading slash.
pub type Dict = BTreeMap<String, Object>;

/// A PDF stream: its dictionary and raw (still encoded) data bytes.
#[derive(Clone, Debug)]
pub struct Stream {
    /// The stream dictionary, including `/Filter`, `/Length` and friends.
    pub dict: Dict,
    /// Raw stream bytes exactly as stored in the file.
    pub data: Vec<u8>,
}

/// A parsed PDF object.
#[derive(Clone, Debug)]
pub enum Object {
    /// The `null` object.
    Null,
    /// A boolean. The payload is parsed for completeness; the reader only
    /// needs to accept the value as an operand.
    Bool(#[allow(dead_code)] bool),
    /// An integer.
    Int(i64),
    /// A real number.
    Real(f64),
    /// A name, without the leading slash.
    Name(String),
    /// A string, as raw decoded bytes (escapes already resolved).
    String(Vec<u8>),
    /// An array.
    Array(Vec<Object>),
    /// A dictionary.
    Dict(Dict),
    /// A stream (dictionary plus data).
    Stream(Stream),
    /// An indirect reference.
    Ref(ObjId),
}

impl Object {
    /// Returns the dictionary if this is a dictionary or a stream dictionary.
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Object::Dict(dict) => Some(dict),
            Object::Stream(stream) => Some(&stream.dict),
            _ => None,
        }
    }

    /// Returns the array if this is an array.
    pub fn as_array(&self) -> Option<&[Object]> {
        match self {
            Object::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Returns the name if this object is a name.
    pub fn as_name(&self) -> Option<&str> {
        match self {
            Object::Name(name) => Some(name),
            _ => None,
        }
    }

    /// Returns an integer view for integer (and integral real) objects.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Object::Int(value) => Some(*value),
            Object::Real(value) if value.is_finite() && value.fract() == 0.0 => Some(*value as i64),
            _ => None,
        }
    }

    /// Returns a finite floating point value for numeric objects.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Object::Int(value) => Some(*value as f64),
            Object::Real(value) if value.is_finite() => Some(*value),
            _ => None,
        }
    }

    /// Returns the indirect reference if this is one.
    pub fn as_ref(&self) -> Option<ObjId> {
        match self {
            Object::Ref(id) => Some(*id),
            _ => None,
        }
    }

    /// Returns the stream if this is one.
    pub fn as_stream(&self) -> Option<&Stream> {
        match self {
            Object::Stream(stream) => Some(stream),
            _ => None,
        }
    }
}
