//! Self-contained zlib/DEFLATE decoder (RFC 1950 / RFC 1951).
//!
//! Supports stored, fixed-Huffman and dynamic-Huffman blocks. Output is
//! bounded by the caller-provided limit to protect against malformed or
//! deliberately oversized streams.

use crate::error::{PdfError, Result};

const MAX_BITS: usize = 15;
const MAX_BLOCKS: usize = 1_000_000;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buffer: u32,
    bit_count: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        BitReader {
            data,
            pos,
            buffer: 0,
            bit_count: 0,
        }
    }

    fn read_bits(&mut self, count: u32) -> Result<u32> {
        if count == 0 {
            return Ok(0);
        }
        if count > 24 {
            return Err(PdfError::Filter(
                "DEFLATE bit request is too wide".to_string(),
            ));
        }
        while self.bit_count < count {
            let Some(&byte) = self.data.get(self.pos) else {
                return Err(PdfError::Filter(
                    "unexpected end of DEFLATE stream".to_string(),
                ));
            };
            self.pos += 1;
            self.buffer |= u32::from(byte) << self.bit_count;
            self.bit_count += 8;
        }
        let mask = (1u32 << count) - 1;
        let value = self.buffer & mask;
        self.buffer >>= count;
        self.bit_count -= count;
        Ok(value)
    }

    fn align_byte(&mut self) {
        let drop = self.bit_count % 8;
        self.buffer >>= drop;
        self.bit_count -= drop;
    }

    /// Byte offset of the next unread byte after aligning.
    fn byte_pos(&self) -> usize {
        self.pos
    }
}

struct Huffman {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Self> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &length in lengths {
            let len = usize::from(length);
            if len > MAX_BITS {
                return Err(PdfError::Filter("invalid Huffman code length".to_string()));
            }
            if len > 0 {
                counts[len] = counts[len]
                    .checked_add(1)
                    .ok_or_else(|| PdfError::Filter("Huffman table overflow".to_string()))?;
            }
        }
        // Check for an over-subscribed code.
        let mut left: i32 = 1;
        for &count in counts.iter().skip(1) {
            left <<= 1;
            left -= i32::from(count);
            if left < 0 {
                return Err(PdfError::Filter("over-subscribed Huffman code".to_string()));
            }
        }
        let mut offsets = [0usize; MAX_BITS + 2];
        for len in 1..=MAX_BITS {
            offsets[len + 1] = offsets[len] + usize::from(counts[len]);
        }
        let total = offsets[MAX_BITS + 1];
        let mut symbols = vec![0u16; total];
        for (symbol, &length) in lengths.iter().enumerate() {
            let len = usize::from(length);
            if len > 0 {
                let index = offsets[len];
                if let Some(slot) = symbols.get_mut(index) {
                    *slot = u16::try_from(symbol).map_err(|_| {
                        PdfError::Filter("Huffman symbol does not fit in u16".to_string())
                    })?;
                }
                offsets[len] += 1;
            }
        }
        Ok(Huffman { counts, symbols })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: usize = 0;
        for len in 1..=MAX_BITS {
            code |= reader.read_bits(1)? as i32;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                let offset = (code - first) as usize;
                return self
                    .symbols
                    .get(index + offset)
                    .copied()
                    .ok_or_else(|| PdfError::Filter("invalid Huffman code".to_string()));
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(PdfError::Filter(
            "invalid Huffman code (no symbol)".to_string(),
        ))
    }
}

fn fixed_tables() -> Result<(Huffman, Huffman)> {
    let mut lit_lengths = vec![0u8; 288];
    for (symbol, slot) in lit_lengths.iter_mut().enumerate() {
        *slot = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist_lengths = vec![5u8; 32];
    Ok((Huffman::new(&lit_lengths)?, Huffman::new(&dist_lengths)?))
}

fn dynamic_tables(reader: &mut BitReader<'_>) -> Result<(Huffman, Huffman)> {
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err(PdfError::Filter(
            "invalid dynamic Huffman table sizes".to_string(),
        ));
    }
    let mut code_lengths = [0u8; 19];
    for &order_index in CODE_LENGTH_ORDER.iter().take(hclen) {
        code_lengths[order_index] = reader.read_bits(3)? as u8;
    }
    let code_tree = Huffman::new(&code_lengths)?;
    let total = hlit + hdist;
    let mut lengths = vec![0u8; total];
    let mut index = 0usize;
    while index < total {
        let symbol = code_tree.decode(reader)?;
        match symbol {
            0..=15 => {
                lengths[index] = symbol as u8;
                index += 1;
            }
            16 => {
                if index == 0 {
                    return Err(PdfError::Filter(
                        "DEFLATE repeat code without previous length".to_string(),
                    ));
                }
                let repeat = reader.read_bits(2)? as usize + 3;
                let value = lengths[index - 1];
                for _ in 0..repeat {
                    if index >= total {
                        return Err(PdfError::Filter(
                            "DEFLATE code length repeat overflows table".to_string(),
                        ));
                    }
                    lengths[index] = value;
                    index += 1;
                }
            }
            17 => {
                let repeat = reader.read_bits(3)? as usize + 3;
                if index + repeat > total {
                    return Err(PdfError::Filter(
                        "DEFLATE zero repeat overflows table".to_string(),
                    ));
                }
                index += repeat;
            }
            18 => {
                let repeat = reader.read_bits(7)? as usize + 11;
                if index + repeat > total {
                    return Err(PdfError::Filter(
                        "DEFLATE long zero repeat overflows table".to_string(),
                    ));
                }
                index += repeat;
            }
            _ => {
                return Err(PdfError::Filter(
                    "invalid code length symbol in DEFLATE header".to_string(),
                ));
            }
        }
    }
    if lengths.get(256) == Some(&0) {
        return Err(PdfError::Filter(
            "DEFLATE literal table has no end-of-block symbol".to_string(),
        ));
    }
    let lit_tree = Huffman::new(&lengths[..hlit])?;
    let dist_tree = Huffman::new(&lengths[hlit..])?;
    Ok((lit_tree, dist_tree))
}

fn inflate_block(
    reader: &mut BitReader<'_>,
    lit_tree: &Huffman,
    dist_tree: &Huffman,
    out: &mut Vec<u8>,
    max_out: usize,
) -> Result<()> {
    loop {
        let symbol = lit_tree.decode(reader)?;
        match symbol {
            0..=255 => {
                if out.len() >= max_out {
                    return Err(PdfError::Filter(
                        "decoded stream exceeds the configured size limit".to_string(),
                    ));
                }
                out.push(symbol as u8);
            }
            256 => return Ok(()),
            257..=285 => {
                let length_index = usize::from(symbol - 257);
                let length_base = *LENGTH_BASE
                    .get(length_index)
                    .ok_or_else(|| PdfError::Filter("invalid DEFLATE length code".to_string()))?;
                let length_extra = *LENGTH_EXTRA
                    .get(length_index)
                    .ok_or_else(|| PdfError::Filter("invalid DEFLATE length code".to_string()))?;
                let length =
                    usize::from(length_base) + reader.read_bits(u32::from(length_extra))? as usize;

                let dist_symbol = dist_tree.decode(reader)?;
                let dist_index = usize::from(dist_symbol);
                let dist_base = *DIST_BASE
                    .get(dist_index)
                    .ok_or_else(|| PdfError::Filter("invalid DEFLATE distance code".to_string()))?;
                let dist_extra = *DIST_EXTRA
                    .get(dist_index)
                    .ok_or_else(|| PdfError::Filter("invalid DEFLATE distance code".to_string()))?;
                let distance =
                    usize::from(dist_base) + reader.read_bits(u32::from(dist_extra))? as usize;
                if distance == 0 || distance > out.len() {
                    return Err(PdfError::Filter(
                        "DEFLATE back-reference points before the output".to_string(),
                    ));
                }
                if out.len().saturating_add(length) > max_out {
                    return Err(PdfError::Filter(
                        "decoded stream exceeds the configured size limit".to_string(),
                    ));
                }
                for _ in 0..length {
                    let source = out.len() - distance;
                    let byte = *out.get(source).ok_or_else(|| {
                        PdfError::Filter("DEFLATE back-reference out of range".to_string())
                    })?;
                    out.push(byte);
                }
            }
            _ => {
                return Err(PdfError::Filter(
                    "invalid literal/length symbol in DEFLATE stream".to_string(),
                ));
            }
        }
    }
}

/// Computes the Adler-32 checksum of `data`.
fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// Decodes a zlib-wrapped DEFLATE stream with an explicit output limit.
pub fn inflate_zlib(data: &[u8], max_out: usize) -> Result<Vec<u8>> {
    if data.len() < 2 {
        return Err(PdfError::Filter(
            "zlib stream is truncated (missing header)".to_string(),
        ));
    }
    let cmf = data[0];
    let flg = data[1];
    let method = cmf & 0x0F;
    let cinfo = cmf >> 4;
    if method != 8 || cinfo > 7 {
        return Err(PdfError::Filter(format!(
            "invalid zlib compression method/header 0x{cmf:02x} 0x{flg:02x}"
        )));
    }
    if (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 {
        return Err(PdfError::Filter("invalid zlib header checksum".to_string()));
    }
    if flg & 0x20 != 0 {
        return Err(PdfError::Filter(
            "zlib preset dictionaries are not supported".to_string(),
        ));
    }
    let mut reader = BitReader::new(data, 2);
    let mut out: Vec<u8> = Vec::new();
    let mut block_count = 0usize;
    loop {
        block_count += 1;
        if block_count > MAX_BLOCKS {
            return Err(PdfError::Filter("too many DEFLATE blocks".to_string()));
        }
        let final_block = reader.read_bits(1)? != 0;
        let block_type = reader.read_bits(2)?;
        match block_type {
            0 => {
                reader.align_byte();
                let len = reader.read_bits(16)? as usize;
                let nlen = reader.read_bits(16)? as usize;
                if len != (!nlen & 0xFFFF) {
                    return Err(PdfError::Filter(
                        "stored DEFLATE block has an invalid length complement".to_string(),
                    ));
                }
                if out.len().saturating_add(len) > max_out {
                    return Err(PdfError::Filter(
                        "decoded stream exceeds the configured size limit".to_string(),
                    ));
                }
                for _ in 0..len {
                    out.push(reader.read_bits(8)? as u8);
                }
            }
            1 => {
                let (lit, dist) = fixed_tables()?;
                inflate_block(&mut reader, &lit, &dist, &mut out, max_out)?;
            }
            2 => {
                let (lit, dist) = dynamic_tables(&mut reader)?;
                inflate_block(&mut reader, &lit, &dist, &mut out, max_out)?;
            }
            _ => {
                return Err(PdfError::Filter(
                    "reserved DEFLATE block type 3".to_string(),
                ));
            }
        }
        if final_block {
            break;
        }
    }
    reader.align_byte();
    let trailer_pos = reader.byte_pos();
    let trailer = data.get(trailer_pos..trailer_pos + 4).ok_or_else(|| {
        PdfError::Filter("zlib stream is truncated (missing checksum)".to_string())
    })?;
    let expected = u32::from_be_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let actual = adler32(&out);
    if actual != expected {
        return Err(PdfError::Filter(format!(
            "zlib checksum mismatch (expected 0x{expected:08x}, got 0x{actual:08x})"
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_hex(hex: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let bytes = hex.as_bytes();
        let mut index = 0;
        while index + 1 < bytes.len() {
            let hi = (bytes[index] as char).to_digit(16).expect("hex") as u8;
            let lo = (bytes[index + 1] as char).to_digit(16).expect("hex") as u8;
            out.push((hi << 4) | lo);
            index += 2;
        }
        out
    }

    #[test]
    fn decodes_stored_block() {
        let data = b"Hello stored block! Hello stored block! Hello stored block! ";
        let compressed = decode_hex(
            "7801013c00c3ff48656c6c6f2073746f72656420626c6f636b212048656c6c6f2073746f72656420626c6f636b212048656c6c6f2073746f72656420626c6f636b212092591534",
        );
        assert_eq!(inflate_zlib(&compressed, 1024).expect("inflate"), data);
    }

    #[test]
    fn decodes_fixed_huffman_block() {
        let data = b"abracadabra abracadabra";
        let compressed = decode_hex("78014b4c2a4a4c4e4c4904520a89083600695508c9");
        assert_eq!(inflate_zlib(&compressed, 1024).expect("inflate"), data);
    }

    #[test]
    fn decodes_dynamic_huffman_block() {
        // 64 repetitions; `zlib.compress(..., 9)` emits a dynamic-Huffman block
        // (BTYPE = 2) followed by the Adler-32 trailer 0x50e409fd.
        let expected = "The quick brown fox jumps over the lazy dog. ".repeat(64);
        let compressed = decode_hex(
            "78daedca590180201445c12a37816928e002ee3e44714baf3d3cdf33aef35a735f8faa929d8b825d1af21c37d9e193f68fa7f2b9d5585bc891c96432994c2693c9ffce2f50e409fd",
        );
        assert_eq!(
            inflate_zlib(&compressed, 8192).expect("inflate"),
            expected.as_bytes()
        );
    }

    #[test]
    fn rejects_truncated_and_corrupt_data() {
        let compressed = decode_hex("78014b4c2a4a4c4e4c4904520a89083600695508c9");
        assert!(inflate_zlib(&compressed[..compressed.len() - 3], 1024).is_err());
        let mut bad = compressed.clone();
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        assert!(inflate_zlib(&bad, 1024).is_err());
        assert!(inflate_zlib(&[], 1024).is_err());
    }

    #[test]
    fn enforces_output_limit() {
        let compressed = decode_hex(
            "7801013c00c3ff48656c6c6f2073746f72656420626c6f636b212048656c6c6f2073746f72656420626c6f636b212048656c6c6f2073746f72656420626c6f636b212092591534",
        );
        assert!(inflate_zlib(&compressed, 10).is_err());
    }
}
