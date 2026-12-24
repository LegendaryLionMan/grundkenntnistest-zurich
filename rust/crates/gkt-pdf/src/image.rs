//! Decodes the image formats used by the print PDF and its answer images:
//! 8-bit RGB non-interlaced PNG and baseline/progressive JPEG.

use crate::error::{PdfError, Result};
use crate::jpeg;

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_IMAGE_PIXELS: u64 = 64_000_000;
const MAX_RAW_BYTES: usize = 256 * 1024 * 1024;

/// A decoded image with three 8-bit channels, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbImage {
    /// Image width in pixels.
    pub width: usize,
    /// Image height in pixels.
    pub height: usize,
    /// `width * height * 3` samples in RGB order.
    pub samples: Vec<u8>,
}

impl RgbImage {
    /// Creates an RGB image from its samples.
    pub fn new(width: usize, height: usize, samples: Vec<u8>) -> Result<Self> {
        if width == 0
            || height == 0
            || u64::try_from(width)
                .ok()
                .and_then(|w| u64::try_from(height).ok().and_then(|h| w.checked_mul(h)))
                .is_none_or(|pixels| pixels > MAX_IMAGE_PIXELS)
        {
            return Err(PdfError::Filter(format!(
                "image dimensions {width} x {height} are not supported"
            )));
        }
        let expected = width
            .checked_mul(height)
            .and_then(|pixels| pixels.checked_mul(3))
            .ok_or_else(|| PdfError::Filter("image size overflows".to_string()))?;
        if samples.len() != expected {
            return Err(PdfError::Filter(format!(
                "image has {} samples instead of {expected}",
                samples.len()
            )));
        }
        Ok(RgbImage {
            width,
            height,
            samples,
        })
    }
}

/// Decodes an 8-bit RGB PNG without interlacing.
pub fn decode_png(bytes: &[u8]) -> Result<RgbImage> {
    if bytes.len() < 8 || &bytes[..8] != PNG_SIGNATURE {
        return Err(PdfError::Filter("not a PNG image".to_string()));
    }
    let mut pos = 8usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut color_type = 0u8;
    let mut idat: Vec<u8> = Vec::new();
    let mut seen_ihdr = false;
    let mut seen_iend = false;
    while pos + 8 <= bytes.len() {
        let length =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize;
        let name = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(length)
            .ok_or_else(|| PdfError::Filter("PNG chunk length overflows".to_string()))?;
        if data_end + 4 > bytes.len() {
            return Err(PdfError::Filter("truncated PNG chunk".to_string()));
        }
        let data = &bytes[data_start..data_end];
        match name {
            b"IHDR" => {
                if length < 13 {
                    return Err(PdfError::Filter("PNG IHDR is too short".to_string()));
                }
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
                let bit_depth = data[8];
                color_type = data[9];
                let compression = data[10];
                let filter = data[11];
                let interlace = data[12];
                if bit_depth != 8
                    || color_type != 2
                    || compression != 0
                    || filter != 0
                    || interlace != 0
                {
                    return Err(PdfError::Unsupported(format!(
                        "PNG variant (depth {bit_depth}, colour type {color_type}, interlace {interlace}) is not supported"
                    )));
                }
                seen_ihdr = true;
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => {
                seen_iend = true;
                break;
            }
            _ => {}
        }
        pos = data_end + 4;
    }
    if !seen_ihdr || !seen_iend {
        return Err(PdfError::Filter("incomplete PNG file".to_string()));
    }
    if color_type != 2 {
        return Err(PdfError::Unsupported(
            "unsupported PNG colour type".to_string(),
        ));
    }
    let stride = width
        .checked_mul(3)
        .ok_or_else(|| PdfError::Filter("PNG width is too large".to_string()))?;
    let raw_len = height
        .checked_mul(stride + 1)
        .ok_or_else(|| PdfError::Filter("PNG height is too large".to_string()))?;
    if raw_len > MAX_RAW_BYTES {
        return Err(PdfError::Filter("PNG image is too large".to_string()));
    }
    let inflated = crate::deflate::inflate_zlib(&idat, raw_len)?;
    if inflated.len() != raw_len {
        return Err(PdfError::Filter(format!(
            "PNG image data has {} bytes instead of {raw_len}",
            inflated.len()
        )));
    }
    let mut samples = vec![0u8; width * height * 3];
    let mut row_out = vec![0u8; stride];
    for y in 0..height {
        let filter = inflated[y * (stride + 1)];
        let row = &inflated[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let previous_start = if y > 0 { Some((y - 1) * stride) } else { None };
        for x in 0..stride {
            let left = if x >= 3 { row_out[x - 3] } else { 0 };
            let up = previous_start.map_or(0, |start| samples[start + x]);
            let upper_left = if x >= 3 {
                previous_start.map_or(0, |start| samples[start + x - 3])
            } else {
                0
            };
            let predictor = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, upper_left),
                other => {
                    return Err(PdfError::Filter(format!("unknown PNG filter type {other}")));
                }
            };
            row_out[x] = row[x].wrapping_add(predictor);
        }
        samples[y * stride..(y + 1) * stride].copy_from_slice(&row_out);
    }
    RgbImage::new(width, height, samples)
}

fn paeth(left: u8, up: u8, upper_left: u8) -> u8 {
    let a = i32::from(left);
    let b = i32::from(up);
    let c = i32::from(upper_left);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        upper_left
    }
}

/// Decodes a JPEG image (8-bit, 4:4:4, baseline or progressive).
pub(crate) fn decode_jpeg(bytes: &[u8]) -> Result<RgbImage> {
    jpeg::decode(bytes)
}
