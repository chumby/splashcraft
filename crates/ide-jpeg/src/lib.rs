//! JPEG as legacy 5.5 encodes bitmaps it publishes as photos:
//!
//! - Baseline, JFIF APP0, Y at 2 × 2 and Cb, Cr at 1 × 1 (component IDs 1 to 3), Huffman
//!   tables optimised for the image, written DC0, AC0, DC1, AC1.
//! - Quantisation tables are legacy 5.5's own for each quality 0.=100, not the IJG ones; they were
//!   read from legacy 5.5's output (`qtab.swf`, all 101; the same for any image) and are kept in
//!   `jpeg_qtables.bin`: per quality, luminance then chrominance, 64 values each in zigzag
//!   order, as they are written.
//! - With deblocking, an APP14 segment with legacy 5.5's 5-byte tag follows APP0.
//! - The rest is libjpeg 6's: its fixed-point colour conversion, edge replication, 2 × 2
//!   downsampling with alternating bias, integer ("islow") forward DCT, rounding quantiser
//!   and optimal Huffman tables.

const QTABLES: &[u8; 101 * 128] = include_bytes!("jpeg_qtables.bin");

/// Zigzag position k → natural (row-major) index.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The two tables (zigzag order) for `quality`.
fn tables(quality: u8) -> (&'static [u8], &'static [u8]) {
    let q = usize::from(quality.min(100)) * 128;
    (&QTABLES[q..q + 64], &QTABLES[q + 64..q + 128])
}

/// libjpeg's RGB → YCbCr (jccolor.c, SCALEBITS 16).
fn ycc(r: i32, g: i32, b: i32) -> (u8, u8, u8) {
    const fn fix(x: f64) -> i32 {
        (x * 65536.0 + 0.5) as i32
    }
    const HALF: i32 = 1 << 15;
    const OFF: i32 = 128 << 16;
    let y = (fix(0.29900) * r + fix(0.58700) * g + fix(0.11400) * b + HALF) >> 16;
    let cb = (-fix(0.16874) * r - fix(0.33126) * g + fix(0.5) * b + OFF + HALF - 1) >> 16;
    let cr = (fix(0.5) * r - fix(0.41869) * g - fix(0.08131) * b + OFF + HALF - 1) >> 16;
    (y as u8, cb as u8, cr as u8)
}

/// libjpeg's jfdctint.c (islow): an 8 × 8 block of samples − 128 in, coefficients scaled by 8
/// out.
fn fdct(d: &mut [i32; 64]) {
    const CB: i32 = 13;
    const P1: i32 = 2;
    const F0_298: i32 = 2446;
    const F0_390: i32 = 3196;
    const F0_541: i32 = 4433;
    const F0_765: i32 = 6270;
    const F0_899: i32 = 7373;
    const F1_175: i32 = 9633;
    const F1_501: i32 = 12299;
    const F1_847: i32 = 15137;
    const F1_961: i32 = 16069;
    const F2_053: i32 = 16819;
    const F2_562: i32 = 20995;
    const F3_072: i32 = 25172;
    let desc = |x: i32, n: i32| (x + (1 << (n - 1))) >> n;
    for r in 0..8 {
        let p = &mut d[r * 8..r * 8 + 8];
        let tmp0 = p[0] + p[7];
        let tmp7 = p[0] - p[7];
        let tmp1 = p[1] + p[6];
        let tmp6 = p[1] - p[6];
        let tmp2 = p[2] + p[5];
        let tmp5 = p[2] - p[5];
        let tmp3 = p[3] + p[4];
        let tmp4 = p[3] - p[4];
        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;
        p[0] = (tmp10 + tmp11) << P1;
        p[4] = (tmp10 - tmp11) << P1;
        let z1 = (tmp12 + tmp13) * F0_541;
        p[2] = desc(z1 + tmp13 * F0_765, CB - P1);
        p[6] = desc(z1 + tmp12 * -F1_847, CB - P1);
        let z1 = tmp4 + tmp7;
        let z2 = tmp5 + tmp6;
        let z3 = tmp4 + tmp6;
        let z4 = tmp5 + tmp7;
        let z5 = (z3 + z4) * F1_175;
        let t4 = tmp4 * F0_298;
        let t5 = tmp5 * F2_053;
        let t6 = tmp6 * F3_072;
        let t7 = tmp7 * F1_501;
        let z1 = z1 * -F0_899;
        let z2 = z2 * -F2_562;
        let z3 = z3 * -F1_961 + z5;
        let z4 = z4 * -F0_390 + z5;
        p[7] = desc(t4 + z1 + z3, CB - P1);
        p[5] = desc(t5 + z2 + z4, CB - P1);
        p[3] = desc(t6 + z2 + z3, CB - P1);
        p[1] = desc(t7 + z1 + z4, CB - P1);
    }
    for c in 0..8 {
        let g = |k: usize| d[k * 8 + c];
        let tmp0 = g(0) + g(7);
        let tmp7 = g(0) - g(7);
        let tmp1 = g(1) + g(6);
        let tmp6 = g(1) - g(6);
        let tmp2 = g(2) + g(5);
        let tmp5 = g(2) - g(5);
        let tmp3 = g(3) + g(4);
        let tmp4 = g(3) - g(4);
        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;
        let mut o = [0i32; 8];
        o[0] = desc(tmp10 + tmp11, P1);
        o[4] = desc(tmp10 - tmp11, P1);
        let z1 = (tmp12 + tmp13) * F0_541;
        o[2] = desc(z1 + tmp13 * F0_765, CB + P1);
        o[6] = desc(z1 + tmp12 * -F1_847, CB + P1);
        let z1 = tmp4 + tmp7;
        let z2 = tmp5 + tmp6;
        let z3 = tmp4 + tmp6;
        let z4 = tmp5 + tmp7;
        let z5 = (z3 + z4) * F1_175;
        let t4 = tmp4 * F0_298;
        let t5 = tmp5 * F2_053;
        let t6 = tmp6 * F3_072;
        let t7 = tmp7 * F1_501;
        let z1 = z1 * -F0_899;
        let z2 = z2 * -F2_562;
        let z3 = z3 * -F1_961 + z5;
        let z4 = z4 * -F0_390 + z5;
        o[7] = desc(t4 + z1 + z3, CB + P1);
        o[5] = desc(t5 + z2 + z4, CB + P1);
        o[3] = desc(t6 + z2 + z3, CB + P1);
        o[1] = desc(t7 + z1 + z4, CB + P1);
        for k in 0..8 {
            d[k * 8 + c] = o[k];
        }
    }
}

/// libjpeg's quantiser (jcdctmgr.c): the coefficient / (8 · q), rounded half away from zero.
fn quantize(d: &[i32; 64], q: &[u8]) -> [i32; 64] {
    let mut out = [0i32; 64];
    for (k, &nat) in ZIGZAG.iter().enumerate() {
        let qv = i32::from(q[k].max(1)) << 3;
        let t = d[nat];
        let a = t.abs() + (qv >> 1);
        let v = if a >= qv { a / qv } else { 0 };
        out[k] = if t < 0 { -v } else { v };
    }
    out
}

fn bits_of(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

/// libjpeg's jpeg_gen_optimal_table: code lengths (BITS[1..=16]) and symbols in order.
fn optimal_table(freq_in: &[u32; 256]) -> ([u8; 17], Vec<u8>) {
    let mut freq = [0i64; 257];
    for (i, &f) in freq_in.iter().enumerate() {
        freq[i] = i64::from(f);
    }
    freq[256] = 1; // the reserved code point
    let mut codesize = [0i32; 257];
    let mut others = [-1i32; 257];
    loop {
        let mut c1 = -1i32;
        let mut v = 1_000_000_000i64;
        for (i, &f) in freq.iter().enumerate() {
            if f != 0 && f <= v {
                v = f;
                c1 = i as i32;
            }
        }
        let mut c2 = -1i32;
        v = 1_000_000_000;
        for (i, &f) in freq.iter().enumerate() {
            if f != 0 && f <= v && i as i32 != c1 {
                v = f;
                c2 = i as i32;
            }
        }
        if c2 < 0 {
            break;
        }
        let (a, b) = (c1 as usize, c2 as usize);
        freq[a] += freq[b];
        freq[b] = 0;
        let mut c = a;
        codesize[c] += 1;
        while others[c] >= 0 {
            c = others[c] as usize;
            codesize[c] += 1;
        }
        others[c] = b as i32;
        let mut c = b;
        codesize[c] += 1;
        while others[c] >= 0 {
            c = others[c] as usize;
            codesize[c] += 1;
        }
    }
    let mut bits = [0i32; 33];
    for &cs in &codesize {
        if cs > 0 {
            bits[cs as usize] += 1;
        }
    }
    let mut i = 32;
    while i > 16 {
        while bits[i] > 0 {
            let mut j = i - 2;
            while bits[j] == 0 {
                j -= 1;
            }
            bits[i] -= 2;
            bits[i - 1] += 1;
            bits[j + 1] += 2;
            bits[j] -= 1;
        }
        i -= 1;
    }
    while bits[i] == 0 {
        i -= 1;
    }
    bits[i] -= 1;
    let mut out = [0u8; 17];
    for k in 1..=16 {
        out[k] = bits[k] as u8;
    }
    let mut vals = Vec::new();
    for size in 1..=32 {
        for (j, &cs) in codesize.iter().enumerate().take(256) {
            if cs == size {
                vals.push(j as u8);
            }
        }
    }
    (out, vals)
}

/// Codes and lengths per symbol for a table.
fn codes(bits: &[u8; 17], vals: &[u8]) -> [(u16, u8); 256] {
    let mut out = [(0u16, 0u8); 256];
    let mut code = 0u16;
    let mut k = 0;
    for len in 1..=16u8 {
        for _ in 0..bits[usize::from(len)] {
            out[usize::from(vals[k])] = (code, len);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    out
}

struct BitOut {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitOut {
    fn put(&mut self, code: u32, len: u32) {
        for k in (0..len).rev() {
            self.acc = (self.acc << 1) | ((code >> k) & 1);
            self.n += 1;
            if self.n == 8 {
                let b = self.acc as u8;
                self.out.push(b);
                if b == 0xFF {
                    self.out.push(0);
                }
                self.acc = 0;
                self.n = 0;
            }
        }
    }
    fn flush(&mut self) {
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad);
        }
    }
}

/// One block's symbols: (DC or AC table, symbol, extra bits, their length).
fn block_symbols(q: &[i32; 64], pred: i32, out: &mut Vec<(bool, u8, u32, u32)>) {
    let diff = q[0] - pred;
    let n = bits_of(diff);
    let extra = if diff < 0 {
        (diff - 1) as u32
    } else {
        diff as u32
    } & ((1u32 << n) - 1);
    out.push((false, n as u8, extra, n));
    let mut run = 0;
    for &v in &q[1..] {
        if v == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            out.push((true, 0xF0, 0, 0));
            run -= 16;
        }
        let n = bits_of(v);
        let extra = if v < 0 { (v - 1) as u32 } else { v as u32 } & ((1u32 << n) - 1);
        out.push((true, ((run << 4) | n) as u8, extra, n));
        run = 0;
    }
    if run > 0 {
        out.push((true, 0x00, 0, 0));
    }
}

/// A JPEG of `rgb` (`w` × `h`, 3 bytes a pixel) at `quality`, as legacy 5.5 writes it.
pub fn encode(rgb: &[u8], w: usize, h: usize, quality: u8, deblock: bool) -> Vec<u8> {
    let (lq, cq) = tables(quality);
    encode_with(rgb, w, h, lq, cq, deblock, false, false)
}

/// IJG's tables for `quality` (`jpeg_set_quality`, baseline): the standard tables (Annex K)
/// scaled, zigzag order.
fn ijg_tables(quality: u8) -> ([u8; 64], [u8; 64]) {
    const LUM: [u16; 64] = [
        16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69,
        56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81,
        104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
    ];
    const CHR: [u16; 64] = [
        17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99,
        99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ];
    let q = u32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    let t = |base: &[u16; 64]| {
        let mut o = [0u8; 64];
        for (k, z) in ZIGZAG.iter().enumerate() {
            o[k] = ((u32::from(base[*z]) * scale + 50) / 100).clamp(1, 255) as u8;
        }
        o
    };
    (t(&LUM), t(&CHR))
}

/// A JPEG as legacy 5.5's File ▸ Publish writes a JPEG image: libjpeg with IJG's tables at
/// `quality`, the standard Huffman tables (not optimised), and JFIF at 72 dpi.
pub fn encode_published(rgb: &[u8], w: usize, h: usize, quality: u8, progressive: bool) -> Vec<u8> {
    let (lq, cq) = ijg_tables(quality);
    encode_with(rgb, w, h, &lq, &cq, false, true, progressive)
}

/// The standard Huffman tables (Annex K.3): bits (index 1..=16) and values, DC0 AC0 DC1 AC1.
fn standard_tables() -> Vec<([u8; 17], Vec<u8>)> {
    let t = |bits: [u8; 16], vals: &[u8]| {
        let mut b = [0u8; 17];
        b[1..].copy_from_slice(&bits);
        (b, vals.to_vec())
    };
    vec![
        t(
            [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        ),
        t(
            [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
            &[
                0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51,
                0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1,
                0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18,
                0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
                0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57,
                0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75,
                0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92,
                0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
                0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
                0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8,
                0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2,
                0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
            ],
        ),
        t(
            [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        ),
        t(
            [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
            &[
                0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07,
                0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09,
                0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25,
                0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38,
                0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56,
                0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74,
                0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
                0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
                0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba,
                0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6,
                0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2,
                0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
            ],
        ),
    ]
}

/// The encoder (`progressive`: libjpeg's progressive mode, see [`progressive_scans`]):
/// quantisation tables `lq`/`cq` (zigzag), deblocking's APP14, and either
/// optimal Huffman tables and JFIF without a resolution (SWF bitmaps) or the standard tables
/// and 72 dpi (`published`).
#[allow(clippy::too_many_arguments)]
fn encode_with(
    rgb: &[u8],
    w: usize,
    h: usize,
    lq: &[u8],
    cq: &[u8],
    deblock: bool,
    published: bool,
    progressive: bool,
) -> Vec<u8> {
    // As libjpeg lays the components out (jcprepct.c, jcsample.c, jccoefct.c):
    // - Y: ceil(w / 8) × ceil(h / 8) blocks, the samples past the image's edge repeating its
    //   last column and row; the blocks an MCU needs past those are dummies.
    // - Cb, Cr: one block per MCU. Downsampled from the colour-converted rows, the input
    //   widened to the blocks' width × 2 and to an even number of rows by repetition; the
    //   downsampled plane then filled to whole blocks with its last row.
    let (mw, mh) = (w.div_ceil(16), h.div_ceil(16));
    let (ybw, ybh) = (w.div_ceil(8), h.div_ceil(8));
    let conv: Vec<(u8, u8, u8)> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| ycc(i32::from(p[0]), i32::from(p[1]), i32::from(p[2])))
        .collect();
    let at = |x: usize, y: usize| conv[y.min(h - 1) * w + x.min(w - 1)];
    let (yw, yh) = (ybw * 8, ybh * 8);
    let mut yp = vec![0u8; yw * yh];
    for y in 0..yh {
        for x in 0..yw {
            yp[y * yw + x] = at(x, y).0;
        }
    }
    let (cw, ch) = (mw * 8, mh * 8);
    let real_rows = h.div_ceil(2);
    let down = |pick: fn((u8, u8, u8)) -> u8| -> Vec<u8> {
        let mut o = vec![0u8; cw * ch];
        for y in 0..real_rows {
            let mut bias = 1;
            for x in 0..cw {
                let s = u32::from(pick(at(2 * x, 2 * y)))
                    + u32::from(pick(at(2 * x + 1, 2 * y)))
                    + u32::from(pick(at(2 * x, 2 * y + 1)))
                    + u32::from(pick(at(2 * x + 1, 2 * y + 1)));
                o[y * cw + x] = ((s + bias) >> 2) as u8;
                bias ^= 3;
            }
        }
        for y in real_rows..ch {
            let (a, b) = o.split_at_mut(y * cw);
            b[..cw].copy_from_slice(&a[(real_rows - 1) * cw..real_rows * cw]);
        }
        o
    };
    let cbp = down(|c| c.1);
    let crp = down(|c| c.2);
    let block = |p: &[u8], stride: usize, bx: usize, by: usize, q: &[u8]| -> [i32; 64] {
        let mut d = [0i32; 64];
        for y in 0..8 {
            for x in 0..8 {
                d[y * 8 + x] = i32::from(p[(by * 8 + y) * stride + bx * 8 + x]) - 128;
            }
        }
        fdct(&mut d);
        quantize(&d, q)
    };
    let dummy = |dc: i32| -> [i32; 64] {
        let mut d = [0i32; 64];
        d[0] = dc;
        d
    };
    // All symbols in MCU order (Y00 Y01 Y10 Y11 Cb Cr), component index alongside.
    let mut syms: Vec<(usize, (bool, u8, u32, u32))> = Vec::new();
    let mut pred = [0i32; 3];
    // Each component's blocks, row by row: Y with the dummy blocks that fill its MCUs.
    let mut grids: [Vec<[i32; 64]>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    grids[0].resize(4 * mw * mh, [0; 64]);
    for my in 0..mh {
        for mx in 0..mw {
            let mut ys: Vec<[i32; 64]> = Vec::with_capacity(4);
            for r in 0..2 {
                let by = 2 * my + r;
                for c in 0..2 {
                    let bx = 2 * mx + c;
                    let b = if by >= ybh {
                        // Below the image: the previous block's DC (jccoefct.c).
                        dummy(ys.last().map_or(0, |p| p[0]))
                    } else if bx >= ybw {
                        // Right of it: the last real block's DC in this row.
                        dummy(ys.last().map_or(0, |p| p[0]))
                    } else {
                        block(&yp, yw, bx, by, lq)
                    };
                    ys.push(b);
                }
            }
            let blocks = [
                (0, ys[0]),
                (0, ys[1]),
                (0, ys[2]),
                (0, ys[3]),
                (1, block(&cbp, cw, mx, my, cq)),
                (2, block(&crp, cw, mx, my, cq)),
            ];
            for (k, y) in ys.iter().enumerate() {
                grids[0][(2 * my + k / 2) * 2 * mw + 2 * mx + k % 2] = *y;
            }
            grids[1].push(blocks[4].1);
            grids[2].push(blocks[5].1);
            for (c, q) in blocks {
                let mut v = Vec::new();
                block_symbols(&q, pred[c], &mut v);
                pred[c] = q[0];
                syms.extend(v.into_iter().map(|s| (c, s)));
            }
        }
    }
    // Optimal tables: luminance (component 0) and chrominance.
    let mut freq = [[0u32; 256]; 4]; // DC0, AC0, DC1, AC1
    for (c, (ac, sym, _, _)) in &syms {
        let t = usize::from(*c > 0) * 2 + usize::from(*ac);
        freq[t][usize::from(*sym)] += 1;
    }
    let tabs: Vec<([u8; 17], Vec<u8>)> = if published {
        standard_tables()
    } else {
        freq.iter().map(optimal_table).collect()
    };
    let code_tabs: Vec<[(u16, u8); 256]> = tabs.iter().map(|(b, v)| codes(b, v)).collect();

    let mut out = vec![0xFF, 0xD8];
    if published {
        // JFIF 1.01, 72 × 72 dots per inch.
        out.extend([
            0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 1, 0, 72, 0, 72, 0, 0,
        ]);
    } else {
        out.extend([
            0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0,
        ]);
    }
    if deblock {
        out.extend([0xFF, 0xEE, 0x00, 0x0B]);
        out.extend(b"Flash");
        out.extend([0, 0, 1, 0]);
    }
    for (id, t) in [(0u8, lq), (1, cq)] {
        out.extend([0xFF, 0xDB, 0x00, 0x43, id]);
        out.extend_from_slice(t);
    }
    out.extend([0xFF, if progressive { 0xC2 } else { 0xC0 }, 0x00, 0x11, 8]);
    out.extend((h as u16).to_be_bytes());
    out.extend((w as u16).to_be_bytes());
    out.extend([3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    if progressive {
        out.extend(progressive_scans(&grids, (mw, mh), (ybw, ybh)));
        out.extend([0xFF, 0xD9]);
        return out;
    }
    for (k, (bits, vals)) in tabs.iter().enumerate() {
        let class_id = [0x00u8, 0x10, 0x01, 0x11][k];
        let len = 2 + 1 + 16 + vals.len();
        out.extend([0xFF, 0xC4]);
        out.extend((len as u16).to_be_bytes());
        out.push(class_id);
        out.extend_from_slice(&bits[1..]);
        out.extend_from_slice(vals);
    }
    out.extend([
        0xFF, 0xDA, 0x00, 0x0C, 3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0,
    ]);
    let mut bo = BitOut {
        out: Vec::new(),
        acc: 0,
        n: 0,
    };
    for (c, (ac, sym, extra, n)) in &syms {
        let t = usize::from(*c > 0) * 2 + usize::from(*ac);
        let (code, len) = code_tabs[t][usize::from(*sym)];
        bo.put(u32::from(code), u32::from(len));
        if *n > 0 {
            bo.put(*extra, *n);
        }
    }
    bo.flush();
    out.extend(bo.out);
    out.extend([0xFF, 0xD9]);
    out
}

// ---------------------------------------------------------------------------------------
// Progressive mode (libjpeg 6b's jcphuff.c, jpeg_simple_progression's script)

/// libjpeg's simple progression for YCbCr: (components, Ss, Se, Ah, Al).
const SCRIPT: [(&[usize], u8, u8, u8, u8); 10] = [
    (&[0, 1, 2], 0, 0, 0, 1),
    (&[0], 1, 5, 0, 2),
    (&[2], 1, 63, 0, 1),
    (&[1], 1, 63, 0, 1),
    (&[0], 6, 63, 0, 2),
    (&[0], 1, 63, 2, 1),
    (&[0, 1, 2], 0, 0, 1, 0),
    (&[2], 1, 63, 1, 0),
    (&[1], 1, 63, 1, 0),
    (&[0], 1, 63, 1, 0),
];

/// jcphuff's most correction bits held for an EOB run (`MAX_CORR_BITS`).
const MAX_CORR_BITS: usize = 1000;

/// One pass over a scan: gathering symbol counts (`codes` none) or writing.
struct Phuff<'a> {
    codes: Option<&'a [[(u16, u8); 256]; 4]>,
    counts: [[u32; 256]; 4],
    bo: BitOut,
    eobrun: u32,
    /// Correction bits waiting on the EOB run (`bit_buffer`, `BE`).
    be: Vec<u8>,
}

impl Phuff<'_> {
    fn sym(&mut self, t: usize, s: u8) {
        match self.codes {
            None => self.counts[t][usize::from(s)] += 1,
            Some(c) => {
                let (code, len) = c[t][usize::from(s)];
                self.bo.put(u32::from(code), u32::from(len));
            }
        }
    }
    fn bits(&mut self, v: u32, n: u32) {
        if self.codes.is_some() && n > 0 {
            self.bo.put(v & ((1u32 << n) - 1), n);
        }
    }
    fn eob(&mut self, t: usize) {
        if self.eobrun == 0 {
            return;
        }
        let mut nbits = 0;
        let mut temp = self.eobrun;
        loop {
            temp >>= 1;
            if temp == 0 {
                break;
            }
            nbits += 1;
        }
        self.sym(t, (nbits << 4) as u8);
        if nbits > 0 {
            self.bits(self.eobrun, nbits);
        }
        self.eobrun = 0;
        for b in std::mem::take(&mut self.be) {
            self.bits(u32::from(b), 1);
        }
    }
}

/// Table index: DC0, AC0, DC1, AC1 by component and kind.
fn tbl(c: usize, ac: bool) -> usize {
    usize::from(c > 0) * 2 + usize::from(ac)
}

/// One scan's pass over the blocks.
#[allow(clippy::too_many_arguments)]
fn scan_pass(
    p: &mut Phuff,
    grids: &[Vec<[i32; 64]>; 3],
    (mw, mh): (usize, usize),
    (ybw, ybh): (usize, usize),
    comps: &[usize],
    ss: usize,
    se: usize,
    ah: u8,
    al: u8,
) {
    if ss == 0 {
        // DC scans interleave every component, MCU by MCU, dummy blocks included.
        let mut last = [0i32; 3];
        for my in 0..mh {
            for mx in 0..mw {
                let mut blocks: Vec<(usize, &[i32; 64])> = Vec::with_capacity(6);
                for k in 0..4 {
                    blocks.push((0, &grids[0][(2 * my + k / 2) * 2 * mw + 2 * mx + k % 2]));
                }
                blocks.push((1, &grids[1][my * mw + mx]));
                blocks.push((2, &grids[2][my * mw + mx]));
                for (c, b) in blocks {
                    if ah == 0 {
                        let t2 = b[0] >> al;
                        let mut temp = t2 - last[c];
                        last[c] = t2;
                        let mut temp2 = temp;
                        if temp < 0 {
                            temp = -temp;
                            temp2 -= 1;
                        }
                        let nbits = bits_of(temp);
                        p.sym(tbl(c, false), nbits as u8);
                        p.bits(temp2 as u32, nbits);
                    } else {
                        p.bits(((b[0] >> al) & 1) as u32, 1);
                    }
                }
            }
        }
        return;
    }
    // AC scans: one component, its real blocks only.
    let c = comps[0];
    let t = tbl(c, true);
    let (bw, bh, stride) = if c == 0 {
        (ybw, ybh, 2 * mw)
    } else {
        (mw, mh, mw)
    };
    for by in 0..bh {
        for bx in 0..bw {
            let b = &grids[c][by * stride + bx];
            if ah == 0 {
                let mut r = 0u32;
                for &v in &b[ss..=se] {
                    if v == 0 {
                        r += 1;
                        continue;
                    }
                    let (temp, temp2) = if v < 0 {
                        let t = (-v) >> al;
                        (t, !t)
                    } else {
                        let t = v >> al;
                        (t, t)
                    };
                    if temp == 0 {
                        r += 1;
                        continue;
                    }
                    p.eob(t);
                    while r > 15 {
                        p.sym(t, 0xF0);
                        r -= 16;
                    }
                    let nbits = bits_of(temp);
                    p.sym(t, ((r << 4) + nbits) as u8);
                    p.bits(temp2 as u32, nbits);
                    r = 0;
                }
                if r > 0 {
                    p.eobrun += 1;
                    if p.eobrun == 0x7FFF {
                        p.eob(t);
                    }
                }
            } else {
                // Refinement: the next bit of coefficients already sent is buffered.
                let mut abs = [0i32; 64];
                let mut eob = 0;
                for k in ss..=se {
                    abs[k] = b[k].abs() >> al;
                    if abs[k] == 1 {
                        eob = k;
                    }
                }
                let mut r = 0u32;
                let mut cur: Vec<u8> = Vec::new();
                for k in ss..=se {
                    let temp = abs[k];
                    if temp == 0 {
                        r += 1;
                        continue;
                    }
                    while r > 15 && k <= eob {
                        p.eob(t);
                        p.sym(t, 0xF0);
                        r -= 16;
                        for bit in std::mem::take(&mut cur) {
                            p.bits(u32::from(bit), 1);
                        }
                    }
                    if temp > 1 {
                        cur.push((temp & 1) as u8);
                        continue;
                    }
                    p.eob(t);
                    p.sym(t, ((r << 4) + 1) as u8);
                    p.bits(u32::from(b[k] >= 0), 1);
                    for bit in std::mem::take(&mut cur) {
                        p.bits(u32::from(bit), 1);
                    }
                    r = 0;
                }
                if r > 0 || !cur.is_empty() {
                    p.eobrun += 1;
                    p.be.extend(cur);
                    if p.eobrun == 0x7FFF || p.be.len() > MAX_CORR_BITS - 64 + 1 {
                        p.eob(t);
                    }
                }
            }
        }
    }
    p.eob(t);
}

/// The scans of libjpeg's simple progression, each with its optimal Huffman tables (libjpeg
/// always optimises in progressive mode) in DHT segments of their own before its SOS.
fn progressive_scans(
    grids: &[Vec<[i32; 64]>; 3],
    mcus: (usize, usize),
    yblocks: (usize, usize),
) -> Vec<u8> {
    let mut out = Vec::new();
    for (comps, ss, se, ah, al) in SCRIPT {
        let (ss, se) = (usize::from(ss), usize::from(se));
        let new = |codes| Phuff {
            codes,
            counts: [[0; 256]; 4],
            bo: BitOut {
                out: Vec::new(),
                acc: 0,
                n: 0,
            },
            eobrun: 0,
            be: Vec::new(),
        };
        let mut gather = new(None);
        scan_pass(&mut gather, grids, mcus, yblocks, comps, ss, se, ah, al);
        // The tables this scan uses, in jcmarker's order.
        let mut used: Vec<usize> = Vec::new();
        for &c in comps {
            let t = match (ss, ah) {
                (0, 0) => tbl(c, false),
                (0, _) => continue,
                _ => tbl(c, true),
            };
            if !used.contains(&t) {
                used.push(t);
            }
        }
        let mut code_tabs = [[(0u16, 0u8); 256]; 4];
        for &t in &used {
            let (bits, vals) = optimal_table(&gather.counts[t]);
            code_tabs[t] = codes(&bits, &vals);
            let len = 2 + 1 + 16 + vals.len();
            out.extend([0xFF, 0xC4]);
            out.extend((len as u16).to_be_bytes());
            out.push([0x00u8, 0x10, 0x01, 0x11][t]);
            out.extend_from_slice(&bits[1..]);
            out.extend_from_slice(&vals);
        }
        // SOS: the AC table only for AC scans, the DC table only for DC first scans.
        out.extend([0xFF, 0xDA]);
        out.extend(((6 + 2 * comps.len()) as u16).to_be_bytes());
        out.push(comps.len() as u8);
        for &c in comps {
            let sel = if c == 0 { 0u8 } else { 1 };
            let (td, ta) = match (ss, ah) {
                (0, 0) => (sel, 0),
                (0, _) => (0, 0),
                _ => (0, sel),
            };
            out.extend([c as u8 + 1, (td << 4) | ta]);
        }
        out.extend([ss as u8, se as u8, (ah << 4) | al]);
        let mut emit = new(Some(&code_tabs));
        scan_pass(&mut emit, grids, mcus, yblocks, comps, ss, se, ah, al);
        emit.bo.flush();
        out.extend(emit.bo.out);
    }
    out
}
