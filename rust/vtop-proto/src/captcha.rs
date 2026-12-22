//! Solves the login CAPTCHA with the embedded model. There is no remote
//! solver: the image never leaves the device (or server) doing the login.
//!
//! The image comes as a `data:image/...;base64,` URL holding a baseline JPEG.
//! Base64 and JPEG decoding are done here, without dependencies. The decoder
//! reproduces zune-jpeg 0.5 (the `image` crate's JPEG backend) pixel for
//! pixel: its integer IDCT, its "fancy" chroma upsampling (vertical, then
//! horizontal, over the padded planes) and its BT.601 colour conversion. The
//! model's thresholded features are sensitive to small pixel differences, so
//! do not swap these for textbook versions.

const LABELS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const HEIGHT: usize = 40;
const WIDTH: usize = 200;
const INPUTS: usize = 528;

/// Size caps for the untrusted login page's CAPTCHA. A real 200x40 CAPTCHA
/// JPEG is a few KiB (the largest saved sample is under 4 KiB), so these
/// leave generous headroom while bounding every allocation the base64 and
/// JPEG decoders make from the page's bytes.
const MAX_DATA_URL_BYTES: usize = 64 * 1024;
const MAX_JPEG_BYTES: usize = 32 * 1024;

/// Little-endian f32: `INPUTS` rows of `LABELS.len()` weights, then the biases.
const MODEL: &[u8] = include_bytes!("../assets/captcha_model.bin");
const _: () = assert!(MODEL.len() == (INPUTS + 1) * LABELS.len() * 4);

/// Reads the CAPTCHA in a `data:image/...;base64,` URL.
pub fn solve_data_url(data_url: &str) -> Result<String, String> {
    if data_url.len() > MAX_DATA_URL_BYTES {
        return Err("CAPTCHA image data URL is too large".to_string());
    }
    let (_, image_base64) = data_url
        .split_once(',')
        .filter(|(header, _)| {
            header.starts_with("data:image/") && header.ends_with(";base64")
        })
        .ok_or_else(|| "Unsupported CAPTCHA image data URL".to_string())?;
    let raw = base64(image_base64.as_bytes())
        .ok_or_else(|| "CAPTCHA image is not valid base64".to_string())?;
    if raw.len() > MAX_JPEG_BYTES {
        return Err("CAPTCHA image is too large".to_string());
    }
    let image =
        jpeg::decode(&raw).map_err(|error| format!("Unable to decode CAPTCHA image: {error}"))?;
    solve(&image)
}

/// Standard alphabet; the trailing `=` padding is optional.
fn base64(input: &[u8]) -> Option<Vec<u8>> {
    decode_base64(input, b'+', b'/')
}

/// URL-safe alphabet (`-` and `_`), as Gmail's API sends bodies; the
/// trailing `=` padding is optional.
pub(crate) fn base64_url(input: &[u8]) -> Option<Vec<u8>> {
    decode_base64(input, b'-', b'_')
}

/// Base64 whose last two symbols are `sym62` and `sym63`.
fn decode_base64(input: &[u8], sym62: u8, sym63: u8) -> Option<Vec<u8>> {
    let input = input
        .strip_suffix(b"==")
        .or(input.strip_suffix(b"="))
        .unwrap_or(input);
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let (mut acc, mut bits) = (0_u32, 0);
    for &byte in input {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            _ if byte == sym62 => 62,
            _ if byte == sym63 => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    // A lone trailing symbol cannot hold a byte; leftover bits must be zero.
    (bits < 6 && acc & ((1 << bits) - 1) == 0).then_some(out)
}

fn solve(image: &jpeg::Image) -> Result<String, String> {
    if image.width != WIDTH || image.height != HEIGHT {
        return Err(format!("CAPTCHA image must be {WIDTH}x{HEIGHT} pixels"));
    }
    let model: Vec<f32> = MODEL
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    let (weights, biases) = model
        .split_at_checked(INPUTS * LABELS.len())
        .ok_or_else(|| "Embedded CAPTCHA model is truncated".to_string())?;

    let blocks = saturation(&image.rgb);
    // The model reads saturation only, so an image with none anywhere (a
    // grayscale CAPTCHA, say) gives every block all-zero features and the
    // same bias-only guess whatever the characters are. Refuse it so the
    // caller fetches a fresh CAPTCHA instead of submitting that guess.
    if blocks.iter().flatten().all(|value| *value == 0.0) {
        return Err("CAPTCHA image has no colour saturation to read".to_string());
    }
    let mut output = String::with_capacity(6);
    for block in blocks {
        let bits = threshold(&block);
        let scores = dense(&bits, weights, biases);
        let best = scores
            .iter()
            .zip(LABELS)
            .max_by(|(left, _), (right, _)| left.total_cmp(right))
            .map(|(_, &label)| label)
            .ok_or_else(|| "Embedded CAPTCHA model produced no result".to_string())?;
        output.push(best as char);
    }
    Ok(output)
}

fn saturation(rgb: &[u8]) -> Vec<Vec<f32>> {
    let pixels: Vec<f32> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[red, green, blue]| {
            let max = red.max(green).max(blue) as f32;
            let min = red.min(green).min(blue) as f32;
            if max == 0.0 {
                // Black has no saturation. NaN here would poison the
                // block average in `threshold`, zeroing every feature
                // of a character that happens to contain a black pixel.
                0.0
            } else {
                (((max - min) * 255.0) / max).round()
            }
        })
        .collect();

    (0..6)
        .map(|index| {
            let row_start = 7 + 5 * (index % 2) + 1;
            let row_end = 35 - 5 * ((index + 1) % 2);
            let column_start = (index + 1) * 25 + 2;
            let column_end = (index + 2) * 25 + 1;
            let mut block = Vec::with_capacity(INPUTS);
            for row in row_start..row_end {
                block.extend_from_slice(
                    pixels
                        .get(row * WIDTH + column_start..row * WIDTH + column_end)
                        .unwrap_or_default(),
                );
            }
            block
        })
        .collect()
}

fn threshold(block: &[f32]) -> Vec<f32> {
    let average = block.iter().sum::<f32>() / block.len() as f32;
    block
        .iter()
        .map(|value| if *value > average { 1.0 } else { 0.0 })
        .collect()
}

fn dense(input: &[f32], weights: &[f32], biases: &[f32]) -> Vec<f32> {
    let mut output = biases.to_vec();
    for (input_value, row) in input.iter().zip(weights.as_chunks::<{ LABELS.len() }>().0) {
        if *input_value == 0.0 {
            continue;
        }
        for (score, weight) in output.iter_mut().zip(row) {
            *score += input_value * weight;
        }
    }
    output
}

/// Baseline sequential JPEG, 8-bit, 1 or 3 components in one scan, any
/// sampling factors, restart markers.
mod jpeg {
    const ZIGZAG: [usize; 64] = [
        0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27,
        20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
        58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
    ];

    /// Interleaved 8-bit RGB.
    pub(super) struct Image {
        pub width: usize,
        pub height: usize,
        pub rgb: Vec<u8>,
    }

    #[derive(Default, Clone)]
    struct Huffman {
        /// Per code length 1..=16: (first code, last code + 1, index into `values`).
        lengths: [(i32, i32, usize); 17],
        values: Vec<u8>,
    }

    struct Component {
        id: u8,
        h: usize,
        v: usize,
        quant: usize,
        dc: usize,
        ac: usize,
        pred: i32,
        /// Padded plane: `mcu_x * h * 8` wide, `mcu_y * v * 8` tall.
        plane: Vec<i16>,
        stride: usize,
    }

    struct Bits<'a> {
        data: &'a [u8],
        pos: usize,
        acc: u32,
        count: u32,
        /// Set once a bit had to be fabricated because the entropy data
        /// ended (EOF or a marker): the scan is truncated, and decoding
        /// on zero bits would invent pixels and a CAPTCHA guess.
        exhausted: bool,
    }

    impl Bits<'_> {
        fn bit(&mut self) -> i32 {
            if self.count == 0 {
                // A marker ends the entropy data; past it there are no
                // real bits, so flag exhaustion instead of inventing some.
                let byte = match self.data.get(self.pos..self.pos + 2) {
                    Some([0xFF, 0x00]) => {
                        self.pos += 2;
                        0xFF
                    }
                    Some(&[byte, _]) if byte != 0xFF => {
                        self.pos += 1;
                        byte
                    }
                    // A lone final byte (no EOI after it) is still entropy
                    // data; only a lone `0xFF` can be a truncated marker.
                    None => match self.data.get(self.pos) {
                        Some(&byte) if byte != 0xFF => {
                            self.pos += 1;
                            byte
                        }
                        _ => {
                            self.exhausted = true;
                            0
                        }
                    },
                    _ => {
                        self.exhausted = true;
                        0
                    }
                };
                self.acc = u32::from(byte);
                self.count = 8;
            }
            self.count -= 1;
            ((self.acc >> self.count) & 1) as i32
        }

        fn receive_extend(&mut self, size: u8) -> Result<i32, &'static str> {
            let mut value = 0;
            for _ in 0..size {
                let bit = self.bit();
                if self.exhausted {
                    return Err("truncated scan");
                }
                value = (value << 1) | bit;
            }
            Ok(if size > 0 && value < 1 << (size - 1) {
                value - (1 << size) + 1
            } else {
                value
            })
        }

        fn decode(&mut self, table: &Huffman) -> Result<u8, &'static str> {
            let mut code = 0;
            for &(first, end, index) in table.lengths.iter().skip(1) {
                let bit = self.bit();
                if self.exhausted {
                    return Err("truncated scan");
                }
                code = (code << 1) | bit;
                if code < end {
                    return table
                        .values
                        .get(index + (code - first) as usize)
                        .copied()
                        .ok_or("bad Huffman code");
                }
            }
            Err("bad Huffman code")
        }
    }

    fn u16_at(data: &[u8], pos: usize) -> Result<usize, &'static str> {
        match data.get(pos..pos + 2) {
            Some(&[high, low]) => Ok(usize::from(high) << 8 | usize::from(low)),
            _ => Err("truncated"),
        }
    }

    pub(super) fn decode(data: &[u8]) -> Result<Image, &'static str> {
        data.starts_with(&[0xFF, 0xD8]).ok_or("not a JPEG")?;
        let mut quant = [[0_i32; 64]; 4];
        let mut dc_tables = vec![Huffman::default(); 4];
        let mut ac_tables = vec![Huffman::default(); 4];
        let mut components: Vec<Component> = Vec::new();
        let (mut width, mut height, mut restart) = (0, 0, 0);
        let mut pos = 2;
        loop {
            while data.get(pos) == Some(&0xFF) && data.get(pos + 1) == Some(&0xFF) {
                pos += 1;
            }
            let marker = match data.get(pos..pos + 2) {
                Some([0xFF, marker]) => *marker,
                _ => return Err("expected a marker"),
            };
            // EOI is a standalone marker with no length field; reading one
            // would report a clean `FF D9` ending as "truncated".
            if marker == 0xD9 {
                return Err("no image data");
            }
            let length = u16_at(data, pos + 2)?;
            if length < 2 {
                return Err("bad segment length");
            }
            let segment = data.get(pos + 4..pos + 2 + length).ok_or("truncated")?;
            match marker {
                0xC0 | 0xC1 => {
                    // One frame only: repeated SOF segments would otherwise
                    // pile up components, each allocating its own plane.
                    if !components.is_empty() {
                        return Err("unsupported frame");
                    }
                    if segment.first() != Some(&8) {
                        return Err("only 8-bit JPEG is supported");
                    }
                    height = u16_at(segment, 1)?;
                    width = u16_at(segment, 3)?;
                    // The solver only accepts exactly WIDTHxHEIGHT, so reject
                    // any other frame here, before `scan`/`convert` allocate
                    // planes and RGB sized by these untrusted dimensions
                    // (a 65535x65535 header would otherwise ask for ~13 GB).
                    if width != super::WIDTH || height != super::HEIGHT {
                        return Err("unsupported frame dimensions");
                    }
                    let count = usize::from(*segment.get(5).ok_or("truncated")?);
                    if !(count == 1 || count == 3) {
                        return Err("unsupported frame");
                    }
                    let specs = segment.get(6..6 + 3 * count).ok_or("truncated")?;
                    for &[id, sampling, quant] in specs.as_chunks::<3>().0 {
                        let (h, v) = (usize::from(sampling >> 4), usize::from(sampling & 15));
                        if !(1..=4).contains(&h)
                            || !(1..=4).contains(&v)
                            || quant > 3
                            || components.iter().any(|c| c.id == id)
                        {
                            return Err("bad component");
                        }
                        // One component: blocks in raster order, factors unused.
                        let (h, v) = if count == 1 { (1, 1) } else { (h, v) };
                        components.push(Component {
                            id,
                            h,
                            v,
                            quant: usize::from(quant),
                            dc: 0,
                            ac: 0,
                            pred: 0,
                            plane: Vec::new(),
                            stride: 0,
                        });
                    }
                }
                0xC2 | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                    return Err("only baseline Huffman JPEG is supported");
                }
                0xC4 => {
                    let mut rest = segment;
                    while let [class_id, counts @ ..] = rest {
                        let counts = counts.get(..16).ok_or("truncated")?;
                        let total: usize = counts.iter().map(|&n| usize::from(n)).sum();
                        // At most 256 symbols, and the code lengths must fit
                        // the code space: an oversubscribed table would make
                        // `decode` hand out symbols for bit patterns that
                        // are really prefixes of longer codes.
                        let mut space = 1_i32;
                        for &n in counts {
                            space = space * 2 - i32::from(n);
                            if space < 0 {
                                return Err("bad Huffman table");
                            }
                        }
                        if total > 256 {
                            return Err("bad Huffman table");
                        }
                        let values = rest.get(17..17 + total).ok_or("truncated")?;
                        let mut table = Huffman {
                            values: values.to_vec(),
                            ..Huffman::default()
                        };
                        let (mut code, mut index) = (0, 0);
                        for (length, &n) in table.lengths.iter_mut().skip(1).zip(counts) {
                            *length = (code, code + i32::from(n), index);
                            code = (code + i32::from(n)) << 1;
                            index += usize::from(n);
                        }
                        let tables = match class_id >> 4 {
                            0 => &mut dc_tables,
                            1 => &mut ac_tables,
                            _ => return Err("bad Huffman table"),
                        };
                        *tables
                            .get_mut(usize::from(class_id & 15))
                            .ok_or("bad Huffman table")? = table;
                        rest = rest.get(17 + total..).unwrap_or_default();
                    }
                }
                0xDB => {
                    let mut rest = segment;
                    while let [precision_id, values @ ..] = rest {
                        // Precision is 0 (8-bit) or 1 (16-bit); anything else
                        // is not a table this decoder can trust.
                        if precision_id >> 4 > 1 {
                            return Err("bad quantisation table");
                        }
                        let wide = precision_id >> 4 == 1;
                        let size = if wide { 128 } else { 64 };
                        let values = values.get(..size).ok_or("truncated")?;
                        let table = quant
                            .get_mut(usize::from(precision_id & 15))
                            .ok_or("bad quantisation table")?;
                        let decoded: Vec<i32> = if wide {
                            values
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .map(|&[high, low]| i32::from(high) << 8 | i32::from(low))
                                .collect()
                        } else {
                            values.iter().map(|&value| i32::from(value)).collect()
                        };
                        for (&natural, value) in ZIGZAG.iter().zip(decoded) {
                            if let Some(slot) = table.get_mut(natural) {
                                *slot = value;
                            }
                        }
                        rest = rest.get(1 + size..).unwrap_or_default();
                    }
                }
                0xDD => restart = u16_at(segment, 0)?,
                0xDA => {
                    let count = usize::from(*segment.first().ok_or("truncated")?);
                    if components.is_empty() || count != components.len() {
                        return Err("only single-scan JPEG is supported");
                    }
                    // Header is count + 2 bytes per component + Ss/Se/AhAl.
                    if segment.len() != 1 + 2 * count + 3 {
                        return Err("bad scan header");
                    }
                    // Baseline sequential scans cover every coefficient:
                    // Ss=0, Se=63, Ah=Al=0. Anything else is a progressive
                    // or lossless scan this decoder would misread as one.
                    if segment.get(1 + 2 * count..) != Some(&[0, 63, 0][..]) {
                        return Err("unsupported scan parameters");
                    }
                    let specs = segment.get(1..1 + 2 * count).ok_or("truncated")?;
                    let mut seen: Vec<u8> = Vec::new();
                    for &[id, tables] in specs.as_chunks::<2>().0 {
                        // The same component twice would leave another one
                        // decoding with default table 0 instead of its own.
                        if seen.contains(&id) {
                            return Err("scan repeats a component");
                        }
                        seen.push(id);
                        let component = components
                            .iter_mut()
                            .find(|c| c.id == id)
                            .ok_or("scan names an unknown component")?;
                        // Only tables 0..=3 exist; clamping a bogus id to 3
                        // would silently decode with the wrong table.
                        if tables >> 4 > 3 || tables & 15 > 3 {
                            return Err("bad Huffman table");
                        }
                        component.dc = usize::from(tables >> 4);
                        component.ac = usize::from(tables & 15);
                    }
                    let mut bits = Bits {
                        data,
                        pos: pos + 2 + length,
                        acc: 0,
                        count: 0,
                        exhausted: false,
                    };
                    scan(
                        &mut components,
                        &quant,
                        &dc_tables,
                        &ac_tables,
                        width,
                        height,
                        restart,
                        &mut bits,
                    )?;
                    return Ok(convert(&mut components, width, height));
                }
                _ => {} // APPn, COM, ...
            }
            pos += 2 + length;
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the decoder's state for one scan"
    )]
    fn scan(
        components: &mut [Component],
        quant: &[[i32; 64]; 4],
        dc_tables: &[Huffman],
        ac_tables: &[Huffman],
        width: usize,
        height: usize,
        restart: usize,
        bits: &mut Bits,
    ) -> Result<(), &'static str> {
        let h_max = components.iter().map(|c| c.h).max().unwrap_or(1);
        let v_max = components.iter().map(|c| c.v).max().unwrap_or(1);
        if components
            .iter()
            .any(|c| h_max % c.h != 0 || v_max % c.v != 0)
        {
            return Err("unsupported sampling factors");
        }
        let mcu_x = width.div_ceil(8 * h_max);
        let mcu_y = height.div_ceil(8 * v_max);
        for c in components.iter_mut() {
            c.stride = mcu_x * c.h * 8;
            c.plane = vec![0; c.stride * mcu_y * c.v * 8];
        }
        // A component whose quantisation table was never sent (all-zero
        // default) or carries a zero step is not a decodable frame:
        // it would flatten to a grey plane and a guessed answer.
        if components.iter().any(|c| {
            quant
                .get(c.quant)
                .is_none_or(|q| q.iter().any(|&step| step == 0))
        }) {
            return Err("bad quantisation table");
        }
        let mut block = [0_i32; 64];
        for mcu in 0..mcu_x * mcu_y {
            if restart > 0 && mcu > 0 && mcu % restart == 0 {
                // Byte-align, then the RSTn marker must actually be there,
                // in sequence: silently decoding past a missing or wrong
                // marker desyncs the rest of the scan into invented pixels.
                bits.count = 0;
                while bits.data.get(bits.pos) == Some(&0xFF)
                    && bits.data.get(bits.pos + 1) == Some(&0xFF)
                {
                    bits.pos += 1; // fill byte before the marker
                }
                let expected = 0xD0 + ((mcu / restart - 1) % 8) as u8;
                if matches!(
                    bits.data.get(bits.pos..bits.pos + 2),
                    Some([0xFF, marker]) if *marker == expected
                ) {
                    bits.pos += 2;
                } else {
                    return Err("bad restart marker");
                }
                components.iter_mut().for_each(|c| c.pred = 0);
            }
            let (mx, my) = (mcu % mcu_x, mcu / mcu_x);
            for c in components.iter_mut() {
                let q = quant.get(c.quant).ok_or("bad quantisation table")?;
                let dc_table = dc_tables.get(c.dc).ok_or("bad Huffman table")?;
                let ac_table = ac_tables.get(c.ac).ok_or("bad Huffman table")?;
                for by in 0..c.v {
                    for bx in 0..c.h {
                        block.fill(0);
                        let size = bits.decode(dc_table)?;
                        if size > 11 {
                            return Err("bad DC size");
                        }
                        c.pred = c.pred.wrapping_add(bits.receive_extend(size)?);
                        block[0] = c.pred.wrapping_mul(q[0]);
                        let mut k = 1;
                        while k < 64 {
                            let rs = bits.decode(ac_table)?;
                            let (run, size) = (usize::from(rs >> 4), rs & 15);
                            if size > 10 {
                                return Err("bad AC size");
                            }
                            if size == 0 {
                                if run != 15 {
                                    break;
                                }
                                k += 16;
                                if k > 64 {
                                    return Err("bad AC run");
                                }
                                continue;
                            }
                            k += run;
                            let natural = *ZIGZAG.get(k).ok_or("bad AC run")?;
                            let value = bits.receive_extend(size)?;
                            if let (Some(slot), Some(&step)) =
                                (block.get_mut(natural), q.get(natural))
                            {
                                *slot = value.wrapping_mul(step);
                            }
                            k += 1;
                        }
                        let x = (mx * c.h + bx) * 8;
                        let y = (my * c.v + by) * 8;
                        let out = c
                            .plane
                            .get_mut(y * c.stride + x..)
                            .ok_or("bad block position")?;
                        idct(&mut block, out, c.stride);
                    }
                }
            }
        }
        Ok(())
    }

    /// zune-jpeg's scalar integer IDCT (stb_image's), output clamped to 0..=255.
    fn idct(v: &mut [i32; 64], out: &mut [i16], stride: usize) {
        if v.iter().skip(1).all(|&x| x == 0) {
            let dc = (v[0].wrapping_add(4 + 1024) >> 3).clamp(0, 255) as i16;
            for row in out.chunks_mut(stride).take(8) {
                if let Some(pixels) = row.get_mut(..8) {
                    pixels.fill(dc);
                }
            }
            return;
        }
        // Columns (step 8, bias 512, shift 10), then rows (step 1, shift 17).
        for pass in 0..2 {
            for line in 0..8 {
                let (base, step, bias) = if pass == 0 {
                    (line, 8, 512)
                } else {
                    (line * 8, 1, 512 + 65536 + (128 << 17))
                };
                let at = |i: usize| v.get(base + i * step).copied().unwrap_or(0);
                let (wa, ws, wm) = (i32::wrapping_add, i32::wrapping_sub, i32::wrapping_mul);

                let p1 = wm(wa(at(2), at(6)), 2217);
                let t2 = wa(p1, wm(at(6), -7567));
                let t3 = wa(p1, wm(at(2), 3135));
                let t0 = wa(at(0), at(4)) << 12;
                let t1 = ws(at(0), at(4)) << 12;
                let x0 = wa(wa(t0, t3), bias);
                let x3 = wa(ws(t0, t3), bias);
                let x1 = wa(wa(t1, t2), bias);
                let x2 = wa(ws(t1, t2), bias);

                let (o0, o1, o2, o3) = (at(7), at(5), at(3), at(1));
                let p3 = wa(o0, o2);
                let p4 = wa(o1, o3);
                let p5 = wm(wa(p3, p4), 4816);
                let p1 = wa(p5, wm(wa(o0, o3), -3685));
                let p2 = wa(p5, wm(wa(o1, o2), -10497));
                let p3 = wm(p3, -8034);
                let p4 = wm(p4, -1597);
                let t3 = wa(wm(o3, 6149), wa(p1, p4));
                let t2 = wa(wm(o2, 12586), wa(p2, p3));
                let t1 = wa(wm(o1, 8410), wa(p2, p4));
                let t0 = wa(wm(o0, 1223), wa(p1, p3));

                let results = [
                    wa(x0, t3),
                    wa(x1, t2),
                    wa(x2, t1),
                    wa(x3, t0),
                    ws(x3, t0),
                    ws(x2, t1),
                    ws(x1, t2),
                    ws(x0, t3),
                ];
                if pass == 0 {
                    for (i, value) in results.into_iter().enumerate() {
                        if let Some(slot) = v.get_mut(base + i * 8) {
                            *slot = value >> 10;
                        }
                    }
                } else if let Some(row) = out.get_mut(line * stride..) {
                    for (pixel, value) in row.iter_mut().zip(results) {
                        *pixel = (value >> 17).clamp(0, 255) as i16;
                    }
                }
            }
        }
    }

    /// Brings a padded plane up to full size by `h` x `v`. A factor of 2 uses
    /// zune-jpeg's triangle filter, `(3 * near + far + 2) >> 2` with repeated
    /// edges, vertical first; any other factor repeats samples.
    fn upsample(plane: Vec<i16>, width: usize, h: usize, v: usize) -> Vec<i16> {
        let tri = |near: i16, far: i16| (3 * near + far + 2) >> 2;
        match (h, v) {
            (1, 1) => plane,
            (1, 2) | (2, 1) | (2, 2) => {
                let mut out = plane;
                if v == 2 {
                    let rows: Vec<&[i16]> = out.chunks_exact(width).collect();
                    let mut next = Vec::with_capacity(out.len() * 2);
                    for (r, &row) in rows.iter().enumerate() {
                        let up = *r.checked_sub(1).and_then(|i| rows.get(i)).unwrap_or(&row);
                        let down = *rows.get(r + 1).unwrap_or(&row);
                        next.extend(row.iter().zip(up).map(|(&a, &b)| tri(a, b)));
                        next.extend(row.iter().zip(down).map(|(&a, &b)| tri(a, b)));
                    }
                    out = next;
                }
                if h == 2 {
                    let mut next = Vec::with_capacity(out.len() * 2);
                    for row in out.chunks_exact(width) {
                        for (x, &here) in row.iter().enumerate() {
                            let left = x.checked_sub(1).and_then(|i| row.get(i));
                            let right = row.get(x + 1);
                            next.push(tri(here, *left.unwrap_or(&here)));
                            next.push(tri(here, *right.unwrap_or(&here)));
                        }
                    }
                    out = next;
                }
                out
            }
            _ => {
                let mut out = Vec::with_capacity(plane.len() * h * v);
                for row in plane.chunks_exact(width) {
                    let wide: Vec<i16> = row
                        .iter()
                        .flat_map(|&s| std::iter::repeat_n(s, h))
                        .collect();
                    for _ in 0..v {
                        out.extend_from_slice(&wide);
                    }
                }
                out
            }
        }
    }

    fn convert(components: &mut [Component], width: usize, height: usize) -> Image {
        let h_max = components.iter().map(|c| c.h).max().unwrap_or(1);
        let v_max = components.iter().map(|c| c.v).max().unwrap_or(1);
        let mut planes = Vec::with_capacity(components.len());
        let mut stride = 0;
        for c in components.iter_mut() {
            let plane = std::mem::take(&mut c.plane);
            planes.push(upsample(plane, c.stride, h_max / c.h, v_max / c.v));
            stride = stride.max(c.stride * (h_max / c.h));
        }
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let at = y * stride + x;
                let sample = |plane: &[i16]| plane.get(at).copied().map_or(0, i32::from);
                match planes.as_slice() {
                    [luma] => rgb.extend_from_slice(&[sample(luma) as u8; 3]),
                    [luma, cb, cr, ..] => {
                        // BT.601 full range, 14-bit fixed point.
                        let y0 = sample(luma) * 16384 + (1 << 13) - 1;
                        let cb = sample(cb) - 128;
                        let cr = sample(cr) - 128;
                        let r = (y0 + cr * 22970) >> 14;
                        let g = (y0 + cr * -11700 + cb * -5638) >> 14;
                        let b = (y0 + cb * 29032) >> 14;
                        rgb.extend([r, g, b].map(|c| c.clamp(0, 255) as u8));
                    }
                    _ => {}
                }
            }
        }
        Image { width, height, rgb }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "CAPTCHA tests read fixture images and benchmark solve time"
)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn samples() -> Vec<(String, Vec<u8>)> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/captchas");
        (1..=50)
            .map(|n| {
                let name = format!("{n}.jpg");
                let bytes = std::fs::read(dir.join(&name)).expect("sample");
                (name, bytes)
            })
            .collect()
    }

    fn data_url(bytes: &[u8]) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::from("data:image/jpeg;base64,");
        for chunk in bytes.chunks(3) {
            let n = chunk.iter().fold(0_u32, |acc, &b| acc << 8 | u32::from(b))
                << (8 * (3 - chunk.len()));
            for i in 0..4 {
                out.push(if i <= chunk.len() {
                    ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        out
    }

    #[test]
    fn answers_match_saved_answers() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/captchas");
        let answers: BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(dir.join("answers.json")).unwrap())
                .unwrap();
        let wrong: Vec<_> = samples()
            .into_iter()
            .filter_map(|(name, bytes)| {
                let got = solve_data_url(&data_url(&bytes)).unwrap();
                (got != answers[&name]).then(|| format!("{name}: {got} != {}", answers[&name]))
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn pixels_match_image_crate() {
        let mut max_diff = 0;
        for (name, bytes) in samples() {
            let ours = jpeg::decode(&bytes).unwrap();
            let theirs = image::load_from_memory(&bytes).unwrap().to_rgb8();
            assert_eq!(
                (ours.width, ours.height),
                (theirs.width() as usize, theirs.height() as usize)
            );
            let diff = ours
                .rgb
                .iter()
                .zip(theirs.as_raw())
                .map(|(&a, &b)| a.abs_diff(b))
                .max()
                .unwrap_or(0);
            if diff > 0 {
                eprintln!("{name}: max pixel diff {diff}");
            }
            max_diff = max_diff.max(diff);
        }
        assert_eq!(max_diff, 0);
    }

    #[test]
    fn base64_round_trips() {
        for len in 0..10 {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let url = data_url(&bytes);
            let encoded = url.split_once(',').unwrap().1;
            assert_eq!(base64(encoded.as_bytes()).unwrap(), bytes);
            assert_eq!(
                base64(encoded.trim_end_matches('=').as_bytes()).unwrap(),
                bytes
            );
        }
        assert!(base64(b"ab$d").is_none());
        assert!(base64(b"A").is_none());
    }

    #[test]
    fn a_black_pixel_does_not_poison_its_block() {
        let blocks = saturation(&vec![0_u8; WIDTH * HEIGHT * 3]);
        assert_eq!(blocks.len(), 6);
        assert!(blocks.iter().all(|block| block.len() == INPUTS));
        assert!(
            blocks
                .iter()
                .flatten()
                .all(|value| value.is_finite() && *value == 0.0)
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(solve_data_url("not-an-image").is_err());
        assert!(solve_data_url("data:image/jpeg;base64,AAAA").is_err());
        // `;base64` must be the header's last parameter, not a substring.
        assert!(solve_data_url("data:image/jpeg;base64x,AAAA").is_err());
        // A clean EOI with no scan is "no image data", not "truncated".
        assert_eq!(
            jpeg::decode(&[0xFF, 0xD8, 0xFF, 0xD9]).err(),
            Some("no image data")
        );
        // A grayscale image has no saturation features; the model would
        // return the same bias-only guess for any characters.
        let gray = jpeg::Image {
            width: WIDTH,
            height: HEIGHT,
            rgb: vec![128_u8; WIDTH * HEIGHT * 3],
        };
        assert!(solve(&gray).is_err());
        let (_, mut bytes) = samples().swap_remove(0);
        let sof = bytes.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        bytes[sof + 1] = 0xC2;
        let error = solve_data_url(&data_url(&bytes)).unwrap_err();
        assert!(error.contains("baseline"), "{error}");
    }

    #[test]
    fn a_missing_eoi_does_not_drop_the_final_entropy_byte() {
        let (_, bytes) = samples().swap_remove(0);
        assert_eq!(bytes.get(bytes.len() - 2..), Some(&[0xFF, 0xD9][..]));
        let whole = jpeg::decode(&bytes).unwrap();
        let truncated = jpeg::decode(&bytes[..bytes.len() - 2]).unwrap();
        assert_eq!(truncated.rgb, whole.rgb);
    }

    #[test]
    fn rejects_a_truncated_scan_and_a_zero_quantiser() {
        let (_, bytes) = samples().swap_remove(0);
        let sos = bytes.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
        let sos_len = u16::from_be_bytes([bytes[sos + 2], bytes[sos + 3]]) as usize;
        // Keep the scan header and four entropy bytes: far too little for
        // a 200x40 frame, so the decoder must refuse rather than decode
        // invented zero bits into a guessed answer.
        let cut = sos + 2 + sos_len + 4;
        assert_eq!(jpeg::decode(&bytes[..cut]).err(), Some("truncated scan"));

        let (_, mut bytes) = samples().swap_remove(0);
        let dqt = bytes.windows(2).position(|w| w == [0xFF, 0xDB]).unwrap();
        bytes[dqt + 5] = 0; // first quantisation step
        assert_eq!(
            jpeg::decode(&bytes).err(),
            Some("bad quantisation table")
        );
    }

    #[test]
    fn rejects_progressive_scan_parameters() {
        let (_, mut bytes) = samples().swap_remove(0);
        let sos = bytes.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
        // SOS: marker, length, count, (id, tables) pairs, then Ss/Se/AhAl.
        let count = usize::from(bytes[sos + 4]);
        bytes[sos + 5 + 2 * count + 1] = 62; // Se: not the full coefficient range
        assert_eq!(
            jpeg::decode(&bytes).err(),
            Some("unsupported scan parameters")
        );
    }

    #[test]
    fn rejects_oversized_data_url_and_jpeg() {
        let url = format!(
            "data:image/jpeg;base64,{}",
            "A".repeat(MAX_DATA_URL_BYTES + 1)
        );
        let error = solve_data_url(&url).unwrap_err();
        assert!(error.contains("too large"), "{error}");

        // Under the data-URL cap once encoded, over the JPEG cap decoded:
        // rejected on size before the JPEG decoder ever sees it.
        let url = data_url(&vec![0xFF; MAX_JPEG_BYTES + 1]);
        assert!(url.len() <= MAX_DATA_URL_BYTES);
        let error = solve_data_url(&url).unwrap_err();
        assert!(error.contains("too large"), "{error}");
    }

    #[test]
    fn rejects_oversized_dimensions_before_allocating() {
        let (_, mut bytes) = samples().swap_remove(0);
        let sof = bytes.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        // SOF: marker, length, precision, then height and width. Claim the
        // largest frame the header can express; decoding must refuse it
        // outright instead of allocating planes/RGB for 65535x65535.
        bytes[sof + 5..sof + 9].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        let error = solve_data_url(&data_url(&bytes)).unwrap_err();
        assert!(error.contains("dimensions"), "{error}");
        assert_eq!(
            jpeg::decode(&bytes).err(),
            Some("unsupported frame dimensions")
        );
    }

    #[test]
    fn rejects_a_scan_that_repeats_a_component() {
        let (_, mut bytes) = samples().swap_remove(0);
        let sos = bytes.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
        // SOS: marker, length, count, then (id, tables) pairs. Name the
        // first component again in place of the second.
        assert!(bytes[sos + 4] >= 2, "sample scan has 2+ components");
        bytes[sos + 7] = bytes[sos + 5];
        assert_eq!(jpeg::decode(&bytes).err(), Some("scan repeats a component"));
    }

    /// Run with `--nocapture` (and `--release`) to see the time.
    #[test]
    fn solve_time() {
        let url = data_url(&samples()[0].1);
        let start = std::time::Instant::now();
        let runs = 20;
        for _ in 0..runs {
            solve_data_url(&url).unwrap();
        }
        eprintln!("solve_data_url: {:?} per CAPTCHA", start.elapsed() / runs);
    }
}
