//! Error type for the PDF reader.

use std::fmt;

/// Errors returned while opening or reading a PDF.
#[derive(Debug)]
pub enum PdfError {
    /// An underlying I/O error.
    Io(std::io::Error),
    /// The input does not start with a PDF header or has an invalid header.
    NotPdf(String),
    /// A syntax or object parsing error.
    Parse(String),
    /// A cross-reference table or stream problem.
    Xref(String),
    /// A stream filter or decompression error.
    Filter(String),
    /// A feature that is valid PDF but not implemented by this reader.
    Unsupported(String),
    /// A page index outside the document.
    PageIndex { index: usize, count: usize },
}

/// Result alias used by this crate.
pub type Result<T> = std::result::Result<T, PdfError>;

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PdfError::Io(err) => write!(f, "I/O error: {err}"),
            PdfError::NotPdf(msg) => write!(f, "invalid PDF header: {msg}"),
            PdfError::Parse(msg) => write!(f, "PDF parse error: {msg}"),
            PdfError::Xref(msg) => write!(f, "PDF cross-reference error: {msg}"),
            PdfError::Filter(msg) => write!(f, "PDF stream filter error: {msg}"),
            PdfError::Unsupported(msg) => write!(f, "unsupported PDF feature: {msg}"),
            PdfError::PageIndex { index, count } => {
                write!(
                    f,
                    "page index {index} is out of range (document has {count} pages)"
                )
            }
        }
    }
}

impl std::error::Error for PdfError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PdfError::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for PdfError {
    fn from(err: std::io::Error) -> Self {
        PdfError::Io(err)
    }
}
