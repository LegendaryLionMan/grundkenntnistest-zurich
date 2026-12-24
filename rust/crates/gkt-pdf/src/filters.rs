//! PDF stream filters (FlateDecode plus lightweight ASCII/run-length filters)
//! and PNG/TIFF predictors.

use crate::deflate::inflate_zlib;
use crate::error::{PdfError, Result};
use crate::object::{Dict, Object};

/// Maximum decoded stream size accepted by the filter pipeline (128 MiB).
pub(crate) const MAX_STREAM_SIZE: usize = 128 * 1024 * 1024;

fn filter_names(dict: &Dict) -> Result<Vec<&str>> {
    match dict.get("Filter") {
        None | Some(Object::Null) => Ok(Vec::new()),
        Some(Object::Name(name)) => Ok(vec![name.as_str()]),
        Some(Object::Array(items)) => {
            let mut names = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Object::Name(name) => names.push(name.as_str()),
                    Object::Null => {}
                    _ => {
                        return Err(PdfError::Filter(
                            "stream /Filter array contains a non-name entry".to_string(),
                        ));
                    }
                }
            }
            Ok(names)
        }
        Some(_) => Err(PdfError::Filter(
            "stream /Filter must be a name or an array of names".to_string(),
        )),
    }
}

fn decode_parms(dict: &Dict, count: usize) -> Result<Vec<Option<&Dict>>> {
    match dict.get("DecodeParms") {
        None | Some(Object::Null) => Ok(vec![None; count]),
        Some(Object::Dict(parms)) => {
            let mut out = vec![None; count];
            if let Some(first) = out.first_mut() {
                *first = Some(parms);
            }
            Ok(out)
        }
        Some(Object::Array(items)) => {
            let mut out = Vec::with_capacity(count);
            for index in 0..count {
                match items.get(index) {
                    None | Some(Object::Null) => out.push(None),
                    Some(Object::Dict(parms)) => out.push(Some(parms)),
                    Some(_) => {
                        return Err(PdfError::Filter(
                            "stream /DecodeParms array contains an invalid entry".to_string(),
                        ));
                    }
                }
            }
            Ok(out)
        }
        Some(_) => Err(PdfError::Filter(
            "stream /DecodeParms must be a dictionary, null or an array".to_string(),
        )),
    }
}

fn int_param(dict: &Dict, key: &str, default: i64) -> Result<i64> {
    match dict.get(key) {
        None | Some(Object::Null) => Ok(default),
        Some(Object::Int(value)) => Ok(*value),
        Some(Object::Real(value)) if value.is_finite() && value.fract() == 0.0 => Ok(*value as i64),
        Some(_) => Err(PdfError::Filter(format!(
            "predictor parameter /{key} is not an integer"
        ))),
    }
}

/// Decodes a stream according to its `/Filter` and `/DecodeParms`.
pub fn decode_stream(dict: &Dict, raw: &[u8]) -> Result<Vec<u8>> {
    let names = filter_names(dict)?;
    if names.is_empty() {
        return Ok(raw.to_vec());
    }
    let parms = decode_parms(dict, names.len())?;
    let mut data = raw.to_vec();
    for (index, name) in names.iter().enumerate() {
        let parm = parms.get(index).copied().flatten();
        data = match *name {
            "FlateDecode" | "Fl" => {
                let inflated = inflate_zlib(&data, MAX_STREAM_SIZE)?;
                match parm {
                    Some(parms) => apply_predictor(&inflated, parms)?,
                    None => inflated,
                }
            }
            "ASCIIHexDecode" | "AHx" => ascii_hex_decode(&data)?,
            "ASCII85Decode" | "A85" => ascii85_decode(&data)?,
            "RunLengthDecode" | "RL" => run_length_decode(&data)?,
            "LZWDecode" | "LZW" => {
                return Err(PdfError::Unsupported(
                    "LZWDecode stream filter is not supported".to_string(),
                ));
            }
            "Crypt" => {
                return Err(PdfError::Unsupported(
                    "encrypted streams (/Crypt filter) are not supported".to_string(),
                ));
            }
            other => {
                return Err(PdfError::Filter(format!(
                    "stream filter '{other}' cannot be decoded to bytes"
                )));
            }
        };
    }
    Ok(data)
}

/// Applies a PNG or TIFF predictor as described by `/DecodeParms`.
pub(crate) fn apply_predictor(data: &[u8], parms: &Dict) -> Result<Vec<u8>> {
    let predictor = int_param(parms, "Predictor", 1)?;
    if predictor <= 1 {
        return Ok(data.to_vec());
    }
    let colors = int_param(parms, "Colors", 1)?;
    let bits = int_param(parms, "BitsPerComponent", 8)?;
    let columns = int_param(parms, "Columns", 1)?;
    if !(1..=32).contains(&colors) {
        return Err(PdfError::Filter(format!(
            "unsupported predictor /Colors value {colors}"
        )));
    }
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return Err(PdfError::Filter(format!(
            "unsupported predictor /BitsPerComponent value {bits}"
        )));
    }
    if !(1..=1_000_000).contains(&columns) {
        return Err(PdfError::Filter(format!(
            "unsupported predictor /Columns value {columns}"
        )));
    }
    match predictor {
        2 => tiff_predictor(data, colors as usize, bits as usize, columns as usize),
        10..=15 => png_predictor(data, colors as usize, bits as usize, columns as usize),
        other => Err(PdfError::Filter(format!(
            "unsupported predictor value {other}"
        ))),
    }
}

fn row_bytes(colors: usize, bits: usize, columns: usize) -> Result<usize> {
    let total_bits = colors
        .checked_mul(bits)
        .and_then(|v| v.checked_mul(columns))
        .ok_or_else(|| PdfError::Filter("predictor row size overflow".to_string()))?;
    Ok(total_bits.div_ceil(8))
}

fn png_predictor(data: &[u8], colors: usize, bits: usize, columns: usize) -> Result<Vec<u8>> {
    let row = row_bytes(colors, bits, columns)?;
    let stride = row
        .checked_add(1)
        .ok_or_else(|| PdfError::Filter("predictor row stride overflow".to_string()))?;
    if stride == 0 || data.len() % stride != 0 {
        return Err(PdfError::Filter(
            "PNG predictor data length is not a multiple of the row stride".to_string(),
        ));
    }
    let bytes_per_pixel = (colors * bits).div_ceil(8).max(1);
    let rows = data.len() / stride;
    let mut out = Vec::with_capacity(rows * row);
    let mut prev = vec![0u8; row];
    for r in 0..rows {
        let start = r * stride;
        let filter = data[start];
        let source = &data[start + 1..start + stride];
        let mut current = vec![0u8; row];
        for i in 0..row {
            let raw = source[i];
            let left = if i >= bytes_per_pixel {
                current[i - bytes_per_pixel]
            } else {
                0
            };
            let up = prev[i];
            let up_left = if i >= bytes_per_pixel {
                prev[i - bytes_per_pixel]
            } else {
                0
            };
            let value = match filter {
                0 => raw,
                1 => raw.wrapping_add(left),
                2 => raw.wrapping_add(up),
                3 => raw.wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => raw.wrapping_add(paeth(left, up, up_left)),
                other => {
                    return Err(PdfError::Filter(format!(
                        "invalid PNG predictor filter type {other}"
                    )));
                }
            };
            current[i] = value;
        }
        out.extend_from_slice(&current);
        prev = current;
    }
    Ok(out)
}

fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let a = i32::from(left);
    let b = i32::from(up);
    let c = i32::from(up_left);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        up_left
    }
}

fn tiff_predictor(data: &[u8], colors: usize, bits: usize, columns: usize) -> Result<Vec<u8>> {
    let row = row_bytes(colors, bits, columns)?;
    if row == 0 || data.len() % row != 0 {
        return Err(PdfError::Filter(
            "TIFF predictor data length is not a multiple of the row size".to_string(),
        ));
    }
    let mut out = data.to_vec();
    match bits {
        8 => {
            let mut rows = out.chunks_exact_mut(row);
            for row_data in &mut rows {
                for i in colors..row {
                    row_data[i] = row_data[i].wrapping_add(row_data[i - colors]);
                }
            }
        }
        16 => {
            let sample_bytes = 2usize;
            let row_samples = row / sample_bytes;
            let mut rows = out.chunks_exact_mut(row);
            for row_data in &mut rows {
                for sample in colors..row_samples {
                    let current_pos = sample * sample_bytes;
                    let previous_pos = (sample - colors) * sample_bytes;
                    let current =
                        u16::from_be_bytes([row_data[current_pos], row_data[current_pos + 1]]);
                    let previous =
                        u16::from_be_bytes([row_data[previous_pos], row_data[previous_pos + 1]]);
                    let sum = current.wrapping_add(previous);
                    let bytes = sum.to_be_bytes();
                    row_data[current_pos] = bytes[0];
                    row_data[current_pos + 1] = bytes[1];
                }
            }
        }
        other => {
            return Err(PdfError::Unsupported(format!(
                "TIFF predictor with {other} bits per component is not supported"
            )));
        }
    }
    Ok(out)
}

fn ascii_hex_decode(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut high: Option<u8> = None;
    for &byte in data {
        if byte == b'>' {
            if let Some(hi) = high {
                out.push(hi << 4);
            }
            return Ok(out);
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => {
                return Err(PdfError::Filter(format!(
                    "invalid character 0x{byte:02x} in ASCIIHexDecode stream"
                )));
            }
        };
        match high.take() {
            Some(hi) => out.push((hi << 4) | digit),
            None => high = Some(digit),
        }
    }
    // Missing EOD marker: tolerate end of data like most PDF readers.
    if let Some(hi) = high {
        out.push(hi << 4);
    }
    Ok(out)
}

fn ascii85_decode(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut group = [0u8; 5];
    let mut count = 0usize;
    let mut index = 0usize;
    if data.starts_with(b"<~") {
        index = 2;
    }
    while index < data.len() {
        let byte = data[index];
        index += 1;
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'~' {
            // Terminator (the optional '>' is ignored with the remaining data).
            break;
        }
        if byte == b'z' && count == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if !(b'!'..=b'u').contains(&byte) {
            return Err(PdfError::Filter(format!(
                "invalid character 0x{byte:02x} in ASCII85Decode stream"
            )));
        }
        group[count] = byte - b'!';
        count += 1;
        if count == 5 {
            let value = ascii85_group(&group, 5)?;
            out.extend_from_slice(&value.to_be_bytes());
            count = 0;
        }
    }
    if count == 1 {
        return Err(PdfError::Filter(
            "truncated final group in ASCII85Decode stream".to_string(),
        ));
    }
    if count > 1 {
        let original = count;
        for slot in group.iter_mut().skip(count) {
            *slot = 84; // 'u' - '!'
        }
        let value = ascii85_group(&group, 5)?;
        let bytes = value.to_be_bytes();
        out.extend_from_slice(&bytes[..original - 1]);
    }
    Ok(out)
}

fn ascii85_group(group: &[u8; 5], used: usize) -> Result<u32> {
    let mut value: u64 = 0;
    for &digit in group.iter().take(used) {
        value = value
            .checked_mul(85)
            .and_then(|v| v.checked_add(u64::from(digit)))
            .ok_or_else(|| PdfError::Filter("ASCII85 group overflow".to_string()))?;
    }
    if used == 5 && value > u64::from(u32::MAX) {
        return Err(PdfError::Filter(
            "ASCII85 group does not fit in 32 bits".to_string(),
        ));
    }
    Ok(value as u32)
}

fn run_length_decode(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < data.len() {
        let length = data[index];
        index += 1;
        if length == 128 {
            return Ok(out);
        }
        if length < 128 {
            let count = usize::from(length) + 1;
            let end = index
                .checked_add(count)
                .ok_or_else(|| PdfError::Filter("RunLengthDecode overflow".to_string()))?;
            let slice = data.get(index..end).ok_or_else(|| {
                PdfError::Filter("truncated literal run in RunLengthDecode stream".to_string())
            })?;
            if out.len().saturating_add(slice.len()) > MAX_STREAM_SIZE {
                return Err(PdfError::Filter(
                    "decoded stream exceeds the configured size limit".to_string(),
                ));
            }
            out.extend_from_slice(slice);
            index = end;
        } else {
            let Some(&byte) = data.get(index) else {
                return Err(PdfError::Filter(
                    "truncated repeat run in RunLengthDecode stream".to_string(),
                ));
            };
            index += 1;
            let count = 257 - usize::from(length);
            if out.len().saturating_add(count) > MAX_STREAM_SIZE {
                return Err(PdfError::Filter(
                    "decoded stream exceeds the configured size limit".to_string(),
                ));
            }
            out.extend(std::iter::repeat_n(byte, count));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_predictor_round_trip() {
        // Two rows of 3 bytes, columns=3, filter Sub then Up.
        let source = [10u8, 20, 30, 15, 25, 35];
        let mut encoded = Vec::new();
        // Row 0 with Sub filter.
        encoded.push(1);
        encoded.extend_from_slice(&[10, 10, 10]);
        // Row 1 with Up filter.
        encoded.push(2);
        encoded.extend_from_slice(&[5, 5, 5]);
        let mut parms = Dict::new();
        parms.insert("Predictor".to_string(), Object::Int(12));
        parms.insert("Colors".to_string(), Object::Int(1));
        parms.insert("BitsPerComponent".to_string(), Object::Int(8));
        parms.insert("Columns".to_string(), Object::Int(3));
        let decoded = apply_predictor(&encoded, &parms).expect("predictor");
        assert_eq!(decoded, source);
    }

    #[test]
    fn tiff_predictor_8bit() {
        // Row 0 differences [10, 10, 10] -> [10, 20, 30];
        // row 1 differences [15, 10, 10] -> [15, 25, 35].
        let encoded = [10u8, 10, 10, 15, 10, 10];
        let mut parms = Dict::new();
        parms.insert("Predictor".to_string(), Object::Int(2));
        parms.insert("Colors".to_string(), Object::Int(1));
        parms.insert("BitsPerComponent".to_string(), Object::Int(8));
        parms.insert("Columns".to_string(), Object::Int(3));
        let decoded = apply_predictor(&encoded, &parms).expect("predictor");
        assert_eq!(decoded, [10u8, 20, 30, 15, 25, 35]);
    }

    #[test]
    fn ascii_hex_and_ascii85() {
        assert_eq!(ascii_hex_decode(b"48 65 6C6C6F>").expect("hex"), b"Hello");
        assert_eq!(
            ascii85_decode(b"87cURD]j7BEbo7~>").expect("a85"),
            b"Hello world"
        );
    }
}
