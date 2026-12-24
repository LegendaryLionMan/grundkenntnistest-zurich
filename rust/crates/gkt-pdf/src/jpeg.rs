//! Decodes 8-bit, 4:4:4 JPEG images (baseline and progressive).
//!
//! The print PDF stores the answer images as progressive JPEGs with a
//! libjpeg-style 10-scan script. The entropy decoder follows the ITU T.81
//! successive-approximation rules; the inverse DCT and colour conversion
//! follow the integer ISLOW implementation of libjpeg so that the decoded
//! pixels match MuPDF's `Pixmap` closely.

use crate::error::{PdfError, Result};
use crate::image::RgbImage;

/// Zigzag position to natural position.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

fn jpeg_error(message: impl Into<String>) -> PdfError {
    PdfError::Filter(format!("JPEG: {}", message.into()))
}

#[derive(Clone)]
struct Huffman {
    counts: [u8; 16],
    symbols: Vec<u8>,
}

impl Huffman {
    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u8> {
        let mut code = 0u32;
        let mut first = 0u32;
        let mut index = 0usize;
        for len in 1..=16usize {
            code = (code << 1) | u32::from(reader.bit()?);
            let count = u32::from(self.counts[len - 1]);
            if code >= first && code - first < count {
                let slot = index + (code - first) as usize;
                return self
                    .symbols
                    .get(slot)
                    .copied()
                    .ok_or_else(|| jpeg_error("Huffman symbol is out of range"));
            }
            index += count as usize;
            first = (first + count) << 1;
        }
        Err(jpeg_error("invalid Huffman code"))
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    byte: u8,
    bits_left: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        BitReader {
            data,
            pos,
            byte: 0,
            bits_left: 0,
        }
    }

    fn load_byte(&mut self) -> Result<()> {
        loop {
            if self.pos >= self.data.len() {
                return Err(jpeg_error("unexpected end of entropy data"));
            }
            let byte = self.data[self.pos];
            if byte == 0xFF {
                let next = *self
                    .data
                    .get(self.pos + 1)
                    .ok_or_else(|| jpeg_error("truncated byte stuffing"))?;
                if next == 0x00 {
                    self.pos += 2;
                    self.byte = 0xFF;
                    self.bits_left = 8;
                    return Ok(());
                }
                if next == 0xFF {
                    self.pos += 1;
                    continue;
                }
                return Err(jpeg_error(format!(
                    "unexpected marker FF{next:02X} at byte {} in entropy data",
                    self.pos
                )));
            }
            self.pos += 1;
            self.byte = byte;
            self.bits_left = 8;
            return Ok(());
        }
    }

    fn bit(&mut self) -> Result<u8> {
        if self.bits_left == 0 {
            self.load_byte()?;
        }
        let bit = self.byte >> 7;
        self.byte <<= 1;
        self.bits_left -= 1;
        Ok(bit)
    }

    fn bits(&mut self, count: u8) -> Result<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            value = (value << 1) | u32::from(self.bit()?);
        }
        Ok(value)
    }

    fn finish_scan(&mut self) -> usize {
        self.bits_left = 0;
        self.pos
    }

    fn restart(&mut self, expected: u8) -> Result<()> {
        self.bits_left = 0;
        loop {
            if self.pos + 1 >= self.data.len() {
                return Err(jpeg_error("missing restart marker"));
            }
            let first = self.data[self.pos];
            if first != 0xFF {
                self.pos += 1;
                continue;
            }
            let marker = self.data[self.pos + 1];
            if marker == 0xFF {
                self.pos += 1;
                continue;
            }
            if marker == 0xD0 + expected {
                self.pos += 2;
                return Ok(());
            }
            return Err(jpeg_error(format!(
                "expected restart marker RST{expected}, found 0xFF{marker:02X}"
            )));
        }
    }
}

#[derive(Clone)]
struct Component {
    id: u8,
    quant_table: usize,
    blocks_w: usize,
    blocks_h: usize,
    coefficients: Vec<i32>,
}

struct Frame {
    width: usize,
    height: usize,
    blocks_w: usize,
    blocks_h: usize,
    components: Vec<Component>,
}

struct ScanComponent {
    index: usize,
    dc_table: usize,
    ac_table: usize,
}

struct Scan {
    components: Vec<ScanComponent>,
    ss: usize,
    se: usize,
    ah: u8,
    al: u8,
}

fn extend(value: i32, size: u8) -> i32 {
    if size == 0 {
        return 0;
    }
    let threshold = 1 << (size - 1);
    if value < threshold {
        value - (1 << size) + 1
    } else {
        value
    }
}

fn decode_dc_first(
    reader: &mut BitReader<'_>,
    block: &mut [i32],
    predictor: &mut i32,
    al: u8,
    table: &Huffman,
) -> Result<()> {
    let size = table.decode(reader)?;
    let diff = if size == 0 {
        0
    } else {
        let raw = reader.bits(size)? as i32;
        extend(raw, size)
    };
    *predictor += diff;
    block[0] = *predictor << al;
    Ok(())
}

fn decode_dc_refine(reader: &mut BitReader<'_>, block: &mut [i32], al: u8) -> Result<()> {
    if reader.bit()? != 0 {
        block[0] |= 1 << al;
    }
    Ok(())
}

fn decode_ac_first(
    reader: &mut BitReader<'_>,
    block: &mut [i32],
    scan: &Scan,
    table: &Huffman,
    eobrun: &mut u32,
) -> Result<()> {
    if *eobrun > 0 {
        *eobrun -= 1;
        return Ok(());
    }
    let mut k = scan.ss;
    while k <= scan.se {
        let symbol = table.decode(reader)?;
        let run = usize::from(symbol >> 4);
        let size = symbol & 15;
        if size == 0 {
            if run == 15 {
                k += 16;
            } else {
                let extra = if run > 0 { reader.bits(run as u8)? } else { 0 };
                let total = (1u32 << run) + extra;
                if total > 0 {
                    *eobrun = total - 1;
                }
                return Ok(());
            }
        } else {
            k += run;
            if k > scan.se {
                return Err(jpeg_error("AC coefficient index is out of range"));
            }
            let raw = reader.bits(size)? as i32;
            block[ZIGZAG[k]] = extend(raw, size) << scan.al;
            k += 1;
        }
    }
    Ok(())
}

fn adjust_nonzero(block: &mut [i32], k: usize, bit: u8, p1: i32) {
    if bit != 0 {
        let index = ZIGZAG[k];
        if block[index] & p1 == 0 {
            if block[index] > 0 {
                block[index] += p1;
            } else {
                block[index] -= p1;
            }
        }
    }
}

fn refine_remaining(
    reader: &mut BitReader<'_>,
    block: &mut [i32],
    scan: &Scan,
    start: usize,
    p1: i32,
) -> Result<()> {
    for (k, &index) in ZIGZAG.iter().enumerate().take(scan.se + 1).skip(start) {
        if block[index] != 0 {
            let bit = reader.bit()?;
            adjust_nonzero(block, k, bit, p1);
        }
    }
    Ok(())
}

fn decode_ac_refine(
    reader: &mut BitReader<'_>,
    block: &mut [i32],
    scan: &Scan,
    table: &Huffman,
    eobrun: &mut u32,
) -> Result<()> {
    let p1 = 1i32 << scan.al;
    let mut k = scan.ss;
    if *eobrun == 0 {
        while k <= scan.se {
            let symbol = table.decode(reader)?;
            let run = i32::from(symbol >> 4);
            let size = symbol & 15;
            let mut new_value = 0i32;
            if size != 0 {
                new_value = if reader.bit()? != 0 { p1 } else { -p1 };
            } else if run != 15 {
                let extra = if run > 0 { reader.bits(run as u8)? } else { 0 };
                *eobrun = (1u32 << run) + extra;
                break;
            }
            let mut remaining = run;
            loop {
                if k > scan.se {
                    break;
                }
                let index = ZIGZAG[k];
                if block[index] != 0 {
                    let bit = reader.bit()?;
                    adjust_nonzero(block, k, bit, p1);
                } else {
                    remaining -= 1;
                    if remaining < 0 {
                        break;
                    }
                }
                k += 1;
            }
            if size != 0 {
                if k > scan.se {
                    return Err(jpeg_error(
                        "AC refinement coefficient index is out of range",
                    ));
                }
                block[ZIGZAG[k]] = new_value;
            }
            k += 1;
        }
    }
    if *eobrun > 0 {
        refine_remaining(reader, block, scan, k.min(scan.se + 1), p1)?;
        *eobrun -= 1;
    }
    Ok(())
}

fn parse_sof(data: &[u8], pos: usize, length: usize) -> Result<Frame> {
    if length < 8 || pos + length > data.len() {
        return Err(jpeg_error("truncated SOF segment"));
    }
    let precision = data[pos + 2];
    if precision != 8 {
        return Err(PdfError::Unsupported(format!(
            "JPEG sample precision {precision} is not supported"
        )));
    }
    let height = u16::from_be_bytes([data[pos + 3], data[pos + 4]]) as usize;
    let width = u16::from_be_bytes([data[pos + 5], data[pos + 6]]) as usize;
    let count = data[pos + 7] as usize;
    if count != 3 {
        return Err(PdfError::Unsupported(format!(
            "JPEG with {count} colour components is not supported"
        )));
    }
    if length < 8 + 3 * count {
        return Err(jpeg_error("truncated SOF component table"));
    }
    if width == 0 || height == 0 {
        return Err(jpeg_error("zero JPEG dimensions"));
    }
    let blocks_w = width.div_ceil(8);
    let blocks_h = height.div_ceil(8);
    let mut components = Vec::with_capacity(count);
    for index in 0..count {
        let base = pos + 8 + index * 3;
        let id = data[base];
        let sampling = data[base + 1];
        let h = sampling >> 4;
        let v = sampling & 15;
        if h != 1 || v != 1 {
            return Err(PdfError::Unsupported(format!(
                "JPEG chroma subsampling {h}x{v} is not supported"
            )));
        }
        let quant_table = usize::from(data[base + 2]);
        if quant_table > 3 {
            return Err(jpeg_error("invalid quantization table selector"));
        }
        components.push(Component {
            id,
            quant_table,
            blocks_w,
            blocks_h,
            coefficients: vec![0i32; blocks_w * blocks_h * 64],
        });
    }
    Ok(Frame {
        width,
        height,
        blocks_w,
        blocks_h,
        components,
    })
}

fn parse_dqt(data: &[u8], pos: usize, length: usize, quant: &mut [[i32; 64]; 4]) -> Result<()> {
    let end = pos + length;
    if end > data.len() {
        return Err(jpeg_error("truncated DQT segment"));
    }
    let mut cursor = pos + 2;
    while cursor < end {
        let spec = data[cursor];
        cursor += 1;
        let precision = spec >> 4;
        let id = usize::from(spec & 15);
        if id > 3 {
            return Err(jpeg_error("invalid quantization table id"));
        }
        let size = if precision == 0 { 1 } else { 2 };
        if cursor + 64 * size > end {
            return Err(jpeg_error("truncated quantization table"));
        }
        for k in 0..64 {
            let value = if precision == 0 {
                i32::from(data[cursor + k])
            } else {
                i32::from(u16::from_be_bytes([
                    data[cursor + 2 * k],
                    data[cursor + 2 * k + 1],
                ]))
            };
            quant[id][ZIGZAG[k]] = value;
        }
        cursor += 64 * size;
    }
    Ok(())
}

fn parse_dht(
    data: &[u8],
    pos: usize,
    length: usize,
    dc: &mut [Option<Huffman>; 4],
    ac: &mut [Option<Huffman>; 4],
) -> Result<()> {
    let end = pos + length;
    if end > data.len() {
        return Err(jpeg_error("truncated DHT segment"));
    }
    let mut cursor = pos + 2;
    while cursor < end {
        if cursor + 17 > end {
            return Err(jpeg_error("truncated Huffman table"));
        }
        let spec = data[cursor];
        let class = spec >> 4;
        let id = usize::from(spec & 15);
        if id > 3 || class > 1 {
            return Err(jpeg_error("invalid Huffman table selector"));
        }
        let mut counts = [0u8; 16];
        counts.copy_from_slice(&data[cursor + 1..cursor + 17]);
        let total: usize = counts.iter().map(|value| usize::from(*value)).sum();
        let start = cursor + 17;
        if start + total > end {
            return Err(jpeg_error("truncated Huffman symbols"));
        }
        let table = Huffman {
            counts,
            symbols: data[start..start + total].to_vec(),
        };
        if class == 0 {
            dc[id] = Some(table);
        } else {
            ac[id] = Some(table);
        }
        cursor = start + total;
    }
    Ok(())
}

fn parse_sos(data: &[u8], pos: usize, length: usize, frame: &Frame) -> Result<(Scan, usize)> {
    if length < 6 || pos + length > data.len() {
        return Err(jpeg_error("truncated SOS segment"));
    }
    let count = usize::from(data[pos + 2]);
    if count == 0 || length < 6 + 2 * count {
        return Err(jpeg_error("invalid SOS component count"));
    }
    let mut components = Vec::with_capacity(count);
    for index in 0..count {
        let base = pos + 3 + index * 2;
        let id = data[base];
        let tables = data[base + 1];
        let component = frame
            .components
            .iter()
            .position(|component| component.id == id)
            .ok_or_else(|| jpeg_error("scan references an unknown component"))?;
        components.push(ScanComponent {
            index: component,
            dc_table: usize::from(tables >> 4),
            ac_table: usize::from(tables & 15),
        });
    }
    let tail = pos + 3 + count * 2;
    let ss = usize::from(data[tail]);
    let se = usize::from(data[tail + 1]);
    let ah = data[tail + 2] >> 4;
    let al = data[tail + 2] & 15;
    if ss > se || se > 63 {
        return Err(jpeg_error("invalid spectral selection"));
    }
    Ok((
        Scan {
            components,
            ss,
            se,
            ah,
            al,
        },
        pos + length,
    ))
}

fn decode_scan(
    data: &[u8],
    entropy_start: usize,
    frame: &mut Frame,
    scan: &Scan,
    dc_tables: &[Option<Huffman>; 4],
    ac_tables: &[Option<Huffman>; 4],
    restart_interval: usize,
) -> Result<usize> {
    let blocks_w = frame.blocks_w;
    let blocks_h = frame.blocks_h;
    let total_blocks = blocks_w * blocks_h;
    let mut reader = BitReader::new(data, entropy_start);
    let mut predictors = [0i32; 3];
    let mut eobrun = 0u32;

    let mut dc_refs: Vec<Option<&Huffman>> = Vec::with_capacity(scan.components.len());
    let mut ac_refs: Vec<Option<&Huffman>> = Vec::with_capacity(scan.components.len());
    for component in &scan.components {
        if component.dc_table > 3 || component.ac_table > 3 {
            return Err(jpeg_error("invalid Huffman table selector in scan"));
        }
        dc_refs.push(dc_tables[component.dc_table].as_ref());
        ac_refs.push(ac_tables[component.ac_table].as_ref());
    }

    let needs_dc = scan.ss == 0;
    let needs_ac = scan.se > 0;
    if needs_dc && scan.ah == 0 {
        for (slot, component) in scan.components.iter().enumerate() {
            if dc_refs[slot].is_none() {
                return Err(jpeg_error(format!(
                    "missing DC Huffman table {}",
                    component.dc_table
                )));
            }
        }
    }
    if needs_ac {
        for (slot, component) in scan.components.iter().enumerate() {
            if ac_refs[slot].is_none() {
                return Err(jpeg_error(format!(
                    "missing AC Huffman table {}",
                    component.ac_table
                )));
            }
        }
    }

    let mut restart_index = 0u8;
    for mcu in 0..total_blocks {
        for (slot, scan_component) in scan.components.iter().enumerate() {
            let component = &mut frame.components[scan_component.index];
            let block = &mut component.coefficients[mcu * 64..(mcu + 1) * 64];
            if scan.ss == 0 && scan.se == 0 {
                if scan.ah == 0 {
                    let table = dc_refs[slot].ok_or_else(|| jpeg_error("missing DC table"))?;
                    decode_dc_first(
                        &mut reader,
                        block,
                        &mut predictors[scan_component.index],
                        scan.al,
                        table,
                    )?;
                } else {
                    decode_dc_refine(&mut reader, block, scan.al)?;
                }
            } else if scan.ah == 0 {
                let table = ac_refs[slot].ok_or_else(|| jpeg_error("missing AC table"))?;
                decode_ac_first(&mut reader, block, scan, table, &mut eobrun)?;
            } else {
                let table = ac_refs[slot].ok_or_else(|| jpeg_error("missing AC table"))?;
                decode_ac_refine(&mut reader, block, scan, table, &mut eobrun)?;
            }
        }
        if restart_interval > 0 && mcu + 1 < total_blocks && (mcu + 1) % restart_interval == 0 {
            reader.restart(restart_index)?;
            restart_index = (restart_index + 1) % 8;
            predictors = [0i32; 3];
            eobrun = 0;
        }
    }
    Ok(reader.finish_scan())
}

const FIX_0_298631336: i64 = 2446;
const FIX_0_390180644: i64 = 3196;
const FIX_0_541196100: i64 = 4433;
const FIX_0_765366865: i64 = 6270;
const FIX_0_899976223: i64 = 7373;
const FIX_1_175875602: i64 = 9633;
const FIX_1_501321110: i64 = 12299;
const FIX_1_847759065: i64 = 15137;
const FIX_1_961570560: i64 = 16069;
const FIX_2_053119869: i64 = 16819;
const FIX_2_562915447: i64 = 20995;
const FIX_3_072711026: i64 = 25172;
const CONST_BITS: i32 = 13;
const PASS1_BITS: i32 = 2;

fn descale(value: i64, bits: i32) -> i64 {
    (value + (1i64 << (bits - 1))) >> bits
}

fn clamp_sample(value: i64) -> u8 {
    value.clamp(0, 255) as u8
}

fn idct_islow(coefs: &[i32; 64], quant: &[i32; 64], out: &mut [u8; 64]) {
    let mut dequant = [0i64; 64];
    for index in 0..64 {
        dequant[index] = i64::from(coefs[index]) * i64::from(quant[index]);
    }
    let mut workspace = [0i64; 64];
    // Pass 1: columns.
    for col in 0..8 {
        let ac_zero = (1..8).all(|row| dequant[row * 8 + col] == 0);
        if ac_zero {
            let dc = dequant[col] << PASS1_BITS;
            for row in 0..8 {
                workspace[row * 8 + col] = dc;
            }
            continue;
        }
        let z2 = dequant[col] << CONST_BITS;
        let z3 = dequant[4 * 8 + col] << CONST_BITS;
        let tmp0 = z2 + z3;
        let tmp1 = z2 - z3;
        let z2 = dequant[2 * 8 + col];
        let z3 = dequant[6 * 8 + col];
        let z1 = (z2 + z3) * FIX_0_541196100;
        let tmp2 = z1 + z3 * (-FIX_1_847759065);
        let tmp3 = z1 + z2 * FIX_0_765366865;
        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;
        let t0 = dequant[7 * 8 + col];
        let t1 = dequant[5 * 8 + col];
        let t2 = dequant[3 * 8 + col];
        let t3 = dequant[8 + col];
        let z1 = t0 + t3;
        let z2 = t1 + t2;
        let z3 = t0 + t2;
        let z4 = t1 + t3;
        let z5 = (z3 + z4) * FIX_1_175875602;
        let t0 = t0 * FIX_0_298631336;
        let t1 = t1 * FIX_2_053119869;
        let t2 = t2 * FIX_3_072711026;
        let t3 = t3 * FIX_1_501321110;
        let z1 = z1 * (-FIX_0_899976223);
        let z2 = z2 * (-FIX_2_562915447);
        let mut z3 = z3 * (-FIX_1_961570560);
        let mut z4 = z4 * (-FIX_0_390180644);
        z3 += z5;
        z4 += z5;
        let t0 = t0 + z1 + z3;
        let t1 = t1 + z2 + z4;
        let t2 = t2 + z2 + z3;
        let t3 = t3 + z1 + z4;
        workspace[col] = descale(tmp10 + t3, CONST_BITS - PASS1_BITS);
        workspace[7 * 8 + col] = descale(tmp10 - t3, CONST_BITS - PASS1_BITS);
        workspace[8 + col] = descale(tmp11 + t2, CONST_BITS - PASS1_BITS);
        workspace[6 * 8 + col] = descale(tmp11 - t2, CONST_BITS - PASS1_BITS);
        workspace[2 * 8 + col] = descale(tmp12 + t1, CONST_BITS - PASS1_BITS);
        workspace[5 * 8 + col] = descale(tmp12 - t1, CONST_BITS - PASS1_BITS);
        workspace[3 * 8 + col] = descale(tmp13 + t0, CONST_BITS - PASS1_BITS);
        workspace[4 * 8 + col] = descale(tmp13 - t0, CONST_BITS - PASS1_BITS);
    }
    // Pass 2: rows.
    for row in 0..8 {
        let base = row * 8;
        let ac_zero = (1..8).all(|col| workspace[base + col] == 0);
        if ac_zero {
            let dc = clamp_sample(descale(workspace[base], PASS1_BITS + 3) + 128);
            for col in 0..8 {
                out[base + col] = dc;
            }
            continue;
        }
        let z2 = workspace[base];
        let z3 = workspace[base + 4];
        let tmp0 = (z2 + z3) << CONST_BITS;
        let tmp1 = (z2 - z3) << CONST_BITS;
        let z2 = workspace[base + 2];
        let z3 = workspace[base + 6];
        let z1 = (z2 + z3) * FIX_0_541196100;
        let tmp2 = z1 + z3 * (-FIX_1_847759065);
        let tmp3 = z1 + z2 * FIX_0_765366865;
        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;
        let t0 = workspace[base + 7];
        let t1 = workspace[base + 5];
        let t2 = workspace[base + 3];
        let t3 = workspace[base + 1];
        let z1 = t0 + t3;
        let z2 = t1 + t2;
        let z3 = t0 + t2;
        let z4 = t1 + t3;
        let z5 = (z3 + z4) * FIX_1_175875602;
        let t0 = t0 * FIX_0_298631336;
        let t1 = t1 * FIX_2_053119869;
        let t2 = t2 * FIX_3_072711026;
        let t3 = t3 * FIX_1_501321110;
        let z1 = z1 * (-FIX_0_899976223);
        let z2 = z2 * (-FIX_2_562915447);
        let mut z3 = z3 * (-FIX_1_961570560);
        let mut z4 = z4 * (-FIX_0_390180644);
        z3 += z5;
        z4 += z5;
        let t0 = t0 + z1 + z3;
        let t1 = t1 + z2 + z4;
        let t2 = t2 + z2 + z3;
        let t3 = t3 + z1 + z4;
        let shift = CONST_BITS + PASS1_BITS + 3;
        out[base] = clamp_sample(descale(tmp10 + t3, shift) + 128);
        out[base + 7] = clamp_sample(descale(tmp10 - t3, shift) + 128);
        out[base + 1] = clamp_sample(descale(tmp11 + t2, shift) + 128);
        out[base + 6] = clamp_sample(descale(tmp11 - t2, shift) + 128);
        out[base + 2] = clamp_sample(descale(tmp12 + t1, shift) + 128);
        out[base + 5] = clamp_sample(descale(tmp12 - t1, shift) + 128);
        out[base + 3] = clamp_sample(descale(tmp13 + t0, shift) + 128);
        out[base + 4] = clamp_sample(descale(tmp13 - t0, shift) + 128);
    }
}

fn ycbcr_to_rgb(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
    let y = i64::from(y);
    let cb = i64::from(cb) - 128;
    let cr = i64::from(cr) - 128;
    let r = y + ((91881 * cr + 32768) >> 16);
    let g = y + ((-22554 * cb - 46802 * cr + 32768) >> 16);
    let b = y + ((116130 * cb + 32768) >> 16);
    (
        r.clamp(0, 255) as u8,
        g.clamp(0, 255) as u8,
        b.clamp(0, 255) as u8,
    )
}

fn build_component_planes(frame: &Frame, quant: &[[i32; 64]; 4]) -> Result<Vec<Vec<u8>>> {
    let mut planes = Vec::with_capacity(frame.components.len());
    for component in &frame.components {
        let table = &quant[component.quant_table];
        let width = component.blocks_w * 8;
        let height = component.blocks_h * 8;
        let mut plane = vec![0u8; width * height];
        for by in 0..component.blocks_h {
            for bx in 0..component.blocks_w {
                let offset = (by * component.blocks_w + bx) * 64;
                let mut coefs = [0i32; 64];
                coefs.copy_from_slice(&component.coefficients[offset..offset + 64]);
                let mut block = [0u8; 64];
                idct_islow(&coefs, table, &mut block);
                for row in 0..8 {
                    let dst = (by * 8 + row) * width + bx * 8;
                    plane[dst..dst + 8].copy_from_slice(&block[row * 8..row * 8 + 8]);
                }
            }
        }
        planes.push(plane);
    }
    Ok(planes)
}

/// Decodes a JPEG image into an RGB pixel buffer.
pub(crate) fn decode(data: &[u8]) -> Result<RgbImage> {
    if data.len() < 2 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err(jpeg_error("missing SOI marker"));
    }
    let mut pos = 2usize;
    let mut quant = [[0i32; 64]; 4];
    let mut dc_tables: [Option<Huffman>; 4] = [None, None, None, None];
    let mut ac_tables: [Option<Huffman>; 4] = [None, None, None, None];
    let mut frame: Option<Frame> = None;
    let mut restart_interval = 0usize;
    let mut saw_sof = false;

    while pos < data.len() {
        while pos < data.len() && data[pos] != 0xFF {
            pos += 1;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        match marker {
            0xD9 => break,
            0xD8 | 0x01 | 0xD0..=0xD7 => {}
            0xC0..=0xC2 => {
                if pos + 2 > data.len() {
                    return Err(jpeg_error("truncated SOF length"));
                }
                let length = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
                frame = Some(parse_sof(data, pos, length)?);
                saw_sof = true;
                pos += length;
            }
            0xC4 => {
                if pos + 2 > data.len() {
                    return Err(jpeg_error("truncated DHT length"));
                }
                let length = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
                parse_dht(data, pos, length, &mut dc_tables, &mut ac_tables)?;
                pos += length;
            }
            0xDB => {
                if pos + 2 > data.len() {
                    return Err(jpeg_error("truncated DQT length"));
                }
                let length = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
                parse_dqt(data, pos, length, &mut quant)?;
                pos += length;
            }
            0xDD => {
                if pos + 4 > data.len() {
                    return Err(jpeg_error("truncated DRI segment"));
                }
                restart_interval = usize::from(u16::from_be_bytes([data[pos + 2], data[pos + 3]]));
                let length = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
                pos += length;
            }
            0xDA => {
                let mut active = frame.take().ok_or_else(|| jpeg_error("SOS before SOF"))?;
                if pos + 2 > data.len() {
                    return Err(jpeg_error("truncated SOS length"));
                }
                let length = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
                let (scan, entropy_start) = parse_sos(data, pos, length, &active)?;
                let next = decode_scan(
                    data,
                    entropy_start,
                    &mut active,
                    &scan,
                    &dc_tables,
                    &ac_tables,
                    restart_interval,
                )
                .map_err(|error| match error {
                    PdfError::Filter(message) => PdfError::Filter(format!(
                        "scan ss={} se={} ah={} al={} entropy_start={entropy_start}: {message}",
                        scan.ss, scan.se, scan.ah, scan.al
                    )),
                    other => other,
                })?;
                frame = Some(active);
                pos = next;
            }
            _ => {
                if pos + 2 > data.len() {
                    return Err(jpeg_error("truncated segment length"));
                }
                let length = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
                if length < 2 || pos + length > data.len() {
                    return Err(jpeg_error("segment length is out of range"));
                }
                pos += length;
            }
        }
    }
    if !saw_sof {
        return Err(jpeg_error("missing SOF marker"));
    }
    let frame = frame.ok_or_else(|| jpeg_error("missing frame data"))?;
    let planes = build_component_planes(&frame, &quant)?;
    let width = frame.width;
    let height = frame.height;
    let plane_w = frame.blocks_w * 8;
    let mut samples = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let index = y * plane_w + x;
            let (r, g, b) = ycbcr_to_rgb(planes[0][index], planes[1][index], planes[2][index]);
            samples.push(r);
            samples.push(g);
            samples.push(b);
        }
    }
    RgbImage::new(width, height, samples)
}
