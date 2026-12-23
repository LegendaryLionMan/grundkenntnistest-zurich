//! Page geometry helpers.

/// PDF points per millimetre conversion factor.
pub const POINTS_PER_MM: f64 = 72.0 / 25.4;

/// A rectangle in PDF coordinates, normalised so `x0 <= x1` and `y0 <= y1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x0: f64,
    /// Bottom edge.
    pub y0: f64,
    /// Right edge.
    pub x1: f64,
    /// Top edge.
    pub y1: f64,
}

impl Rect {
    /// Creates a rectangle from four coordinates, swapping inverted edges.
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Rect {
            x0: x0.min(x1),
            y0: y0.min(y1),
            x1: x0.max(x1),
            y1: y0.max(y1),
        }
    }

    /// Width in the coordinate unit of the rectangle.
    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    /// Height in the coordinate unit of the rectangle.
    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    /// Converts the rectangle from PDF points to millimetres.
    pub fn to_mm(&self) -> Rect {
        let factor = 25.4 / 72.0;
        Rect {
            x0: self.x0 * factor,
            y0: self.y0 * factor,
            x1: self.x1 * factor,
            y1: self.y1 * factor,
        }
    }
}
