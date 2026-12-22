//! zlib's deflate, byte-exact: a copy of CFL's `fl-deflate` (`~/CFL/crates/deflate`, the user's own
//! MIT/Apache port of zlib 1.1.4's deflate, kept unchanged there) with one addition, the
//! `Z_FILTERED` strategy ([`zlib_compress_filtered`]), which libpng uses for filtered rows. Legacy
//! 5.5 writes its PNGs' image data at zlib level 6, `Z_FILTERED`, window 15, memLevel 8 (every IDAT
//! stream reproduced) and compresses lossless bitmaps in SWFs at level 9, default strategy.
//!
//! `Z_FILTERED` changes one thing in `deflate_slow`: a match of 5 bytes or fewer is dropped
//! (written as literals), where the default strategy drops only a 3-byte match farther than
//! `TOO_FAR`.
//!
//! The original's notes:
//! A byte-exact port of the zlib deflate the reference player links. Pure.
//!
//! The reference links zlib 1.1.4 (`lib/zlib/deflate.cpp`, `trees.cpp`;
//! the header says "1.1.3", the copyright string "deflate 1.1.4") built
//! without `UNALIGNED_OK`, `FASTEST`, `TRUNCATE_BLOCK`, `FORCE_*`.
//! `ByteArray.compress()` is `compress2(level 9)` (windowBits 15, memLevel
//! 8, default strategy, zlib header `78 DA`) into a `len*3/2+32` buffer;
//! `ByteArray.deflate()` is `deflateInit2(9, Z_DEFLATED, -15, 8,
//! Z_DEFAULT_STRATEGY)` + one `deflate(Z_FINISH)` into a `deflateBound`
//! sized buffer (output truncated to that size).
//!
//! The port follows the C code statement by statement (lazy matching,
//! hash chains, window sliding, block splitting at `lit_bufsize-1`
//! symbols, the stored/static/dynamic choice, Huffman tree construction
//! with the depth tie-break) so the output is bit-identical. The whole
//! input is given at once and the output buffer is unbounded, which is how
//! both reference callers use it (one `deflate(Z_FINISH)` call); a bounded
//! reference buffer only cuts the stream short, see [`deflate_bound`].

const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const MIN_LOOKAHEAD: usize = MAX_MATCH + MIN_MATCH + 1;
const TOO_FAR: usize = 4096;
const NIL: u16 = 0;

const LENGTH_CODES: usize = 29;
const LITERALS: usize = 256;
const L_CODES: usize = LITERALS + 1 + LENGTH_CODES;
const D_CODES: usize = 30;
const BL_CODES: usize = 19;
const HEAP_SIZE: usize = 2 * L_CODES + 1;
const MAX_BITS: usize = 15;
const MAX_BL_BITS: usize = 7;
const END_BLOCK: usize = 256;
const REP_3_6: usize = 16;
const REPZ_3_10: usize = 17;
const REPZ_11_138: usize = 18;
const STORED_BLOCK: u32 = 0;
const STATIC_TREES: u32 = 1;
const DYN_TREES: u32 = 2;

const EXTRA_LBITS: [u8; LENGTH_CODES] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const EXTRA_DBITS: [u8; D_CODES] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const EXTRA_BLBITS: [u8; BL_CODES] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 3, 7];
const BL_ORDER: [usize; BL_CODES] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// `configuration_table`: good, lazy, nice, chain, and the compress
/// function (0 stored, 1 fast, 2 slow).
const CONFIG: [(usize, usize, usize, usize, u8); 10] = [
    (0, 0, 0, 0, 0),
    (4, 4, 8, 4, 1),
    (4, 5, 16, 8, 1),
    (4, 6, 32, 32, 1),
    (4, 4, 16, 16, 2),
    (8, 16, 32, 32, 2),
    (8, 16, 128, 128, 2),
    (8, 32, 128, 256, 2),
    (32, 128, 258, 1024, 2),
    (32, 258, 258, 4096, 2),
];

/// The window/hash parameters both reference callers use.
const W_BITS: usize = 15;
const MEM_LEVEL: usize = 8;
const W_SIZE: usize = 1 << W_BITS;
const W_MASK: usize = W_SIZE - 1;
const WINDOW_SIZE: usize = 2 * W_SIZE;
const HASH_BITS: usize = MEM_LEVEL + 7;
const HASH_SIZE: usize = 1 << HASH_BITS;
const HASH_MASK: usize = HASH_SIZE - 1;
const HASH_SHIFT: usize = HASH_BITS.div_ceil(MIN_MATCH);
const LIT_BUFSIZE: usize = 1 << (MEM_LEVEL + 6);
const PENDING_BUF_SIZE: usize = LIT_BUFSIZE * 4;
const MAX_DIST: usize = W_SIZE - MIN_LOOKAHEAD;

/// Bytes of working state a compression allocates (window, prev, head,
/// pending/symbol buffers) besides the output, for budget charging.
pub const WORK_BYTES: usize =
    WINDOW_SIZE + W_SIZE * 2 + HASH_SIZE * 2 + PENDING_BUF_SIZE + 6 * 1024;

/// zlib `adler32`.
#[must_use]
pub fn adler32(adler: u32, buf: &[u8]) -> u32 {
    const BASE: u32 = 65521;
    const NMAX: usize = 5552;
    let mut s1 = adler & 0xffff;
    let mut s2 = (adler >> 16) & 0xffff;
    for chunk in buf.chunks(NMAX) {
        for &b in chunk {
            s1 += u32::from(b);
            s2 += s1;
        }
        s1 %= BASE;
        s2 %= BASE;
    }
    (s2 << 16) | s1
}

/// zlib 1.1.4 `compressBound` (the tight bound `deflateBound` returns for
/// windowBits 15 / memLevel 8).
#[must_use]
pub fn compress_bound(len: usize) -> usize {
    len + (len >> 12) + (len >> 14) + 11
}

/// The output-buffer size `ByteArray.deflate()` gives zlib
/// (`deflateBound`); the raw stream is cut at this length.
#[must_use]
pub fn deflate_bound(len: usize) -> usize {
    compress_bound(len)
}

/// `compress2(dest, &destLen, data, len, level)`: a zlib stream (2-byte
/// header, deflate data, big-endian adler32). `level` is clamped to 0..=9
/// (`-1` = `Z_DEFAULT_COMPRESSION` = 6).
#[must_use]
pub fn zlib_compress(data: &[u8], level: i32) -> Vec<u8> {
    Deflater::new(data, level, false).run()
}

/// `deflateInit2(level, Z_DEFLATED, 15, 8, Z_FILTERED)` + `deflate(Z_FINISH)`: a zlib
/// stream as libpng writes a PNG's image data.
#[must_use]
pub fn zlib_compress_filtered(data: &[u8], level: i32) -> Vec<u8> {
    Deflater::with_strategy(data, level, false, true).run()
}

/// `deflateInit2(level, Z_DEFLATED, -15, 8, Z_DEFAULT_STRATEGY)` +
/// `deflate(Z_FINISH)`: a raw deflate stream without header or trailer.
#[must_use]
pub fn raw_deflate(data: &[u8], level: i32) -> Vec<u8> {
    Deflater::new(data, level, true).run()
}

/// `ct_data`: `fc` is Freq/Code, `dl` is Dad/Len (C unions).
#[derive(Clone, Copy, Default)]
struct Ct {
    fc: u16,
    dl: u16,
}

struct StaticDesc<'a> {
    stree: Option<&'a [Ct]>,
    extra: &'a [u8],
    base: usize,
    elems: usize,
    max_length: usize,
}

struct Tables {
    static_ltree: [Ct; L_CODES + 2],
    static_dtree: [Ct; D_CODES],
    dist_code: [u8; 512],
    length_code: [u8; MAX_MATCH - MIN_MATCH + 1],
    base_length: [u16; LENGTH_CODES],
    base_dist: [u16; D_CODES],
}

fn bi_reverse(mut code: u32, mut len: usize) -> u16 {
    let mut res = 0u32;
    loop {
        res |= code & 1;
        code >>= 1;
        res <<= 1;
        len -= 1;
        if len == 0 {
            break;
        }
    }
    (res >> 1) as u16
}

fn gen_codes(tree: &mut [Ct], max_code: isize, bl_count: &[u16; MAX_BITS + 1]) {
    let mut next_code = [0u16; MAX_BITS + 1];
    let mut code: u16 = 0;
    for bits in 1..=MAX_BITS {
        code = code.wrapping_add(bl_count[bits - 1]) << 1;
        next_code[bits] = code;
    }
    let mut n = 0isize;
    while n <= max_code {
        let len = tree[n as usize].dl as usize;
        if len != 0 {
            tree[n as usize].fc = bi_reverse(u32::from(next_code[len]), len);
            next_code[len] = next_code[len].wrapping_add(1);
        }
        n += 1;
    }
}

impl Tables {
    /// `tr_static_init`.
    #[allow(clippy::needless_range_loop)]
    fn new() -> Self {
        let mut t = Tables {
            static_ltree: [Ct::default(); L_CODES + 2],
            static_dtree: [Ct::default(); D_CODES],
            dist_code: [0; 512],
            length_code: [0; MAX_MATCH - MIN_MATCH + 1],
            base_length: [0; LENGTH_CODES],
            base_dist: [0; D_CODES],
        };
        let mut length = 0usize;
        for code in 0..LENGTH_CODES - 1 {
            t.base_length[code] = length as u16;
            for _ in 0..(1 << EXTRA_LBITS[code]) {
                t.length_code[length] = code as u8;
                length += 1;
            }
        }
        t.length_code[length - 1] = (LENGTH_CODES - 1) as u8;
        let mut dist = 0usize;
        for code in 0..16 {
            t.base_dist[code] = dist as u16;
            for _ in 0..(1 << EXTRA_DBITS[code]) {
                t.dist_code[dist] = code as u8;
                dist += 1;
            }
        }
        dist >>= 7;
        for code in 16..D_CODES {
            t.base_dist[code] = (dist << 7) as u16;
            for _ in 0..(1 << (EXTRA_DBITS[code] - 7)) {
                t.dist_code[256 + dist] = code as u8;
                dist += 1;
            }
        }
        let mut bl_count = [0u16; MAX_BITS + 1];
        for (n, c) in t.static_ltree.iter_mut().enumerate() {
            let len = match n {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            };
            c.dl = len;
            bl_count[len as usize] += 1;
        }
        gen_codes(&mut t.static_ltree, (L_CODES + 1) as isize, &bl_count);
        for (n, c) in t.static_dtree.iter_mut().enumerate() {
            c.dl = 5;
            c.fc = bi_reverse(n as u32, 5);
        }
        t
    }

    fn d_code(&self, dist: usize) -> usize {
        usize::from(if dist < 256 {
            self.dist_code[dist]
        } else {
            self.dist_code[256 + (dist >> 7)]
        })
    }
}

/// The Huffman-construction scratch of `deflate_state`.
struct Heap {
    heap: [i32; HEAP_SIZE],
    heap_len: usize,
    heap_max: usize,
    depth: [u8; HEAP_SIZE],
    bl_count: [u16; MAX_BITS + 1],
    opt_len: u64,
    static_len: u64,
}

impl Heap {
    fn smaller(&self, tree: &[Ct], n: usize, m: usize) -> bool {
        tree[n].fc < tree[m].fc || (tree[n].fc == tree[m].fc && self.depth[n] <= self.depth[m])
    }

    fn pqdownheap(&mut self, tree: &[Ct], mut k: usize) {
        let v = self.heap[k] as usize;
        let mut j = k << 1;
        while j <= self.heap_len {
            if j < self.heap_len
                && self.smaller(tree, self.heap[j + 1] as usize, self.heap[j] as usize)
            {
                j += 1;
            }
            if self.smaller(tree, v, self.heap[j] as usize) {
                break;
            }
            self.heap[k] = self.heap[j];
            k = j;
            j <<= 1;
        }
        self.heap[k] = v as i32;
    }

    fn gen_bitlen(&mut self, tree: &mut [Ct], max_code: isize, desc: &StaticDesc<'_>) {
        self.bl_count.fill(0);
        let root = self.heap[self.heap_max] as usize;
        tree[root].dl = 0;
        let mut overflow = 0i32;
        let mut h = self.heap_max + 1;
        while h < HEAP_SIZE {
            let n = self.heap[h] as usize;
            let mut bits = tree[tree[n].dl as usize].dl as usize + 1;
            if bits > desc.max_length {
                bits = desc.max_length;
                overflow += 1;
            }
            tree[n].dl = bits as u16;
            h += 1;
            if n as isize > max_code {
                continue;
            }
            self.bl_count[bits] += 1;
            let xbits = if n >= desc.base {
                usize::from(desc.extra[n - desc.base])
            } else {
                0
            };
            let f = u64::from(tree[n].fc);
            self.opt_len = self.opt_len.wrapping_add(f * (bits + xbits) as u64);
            if let Some(st) = desc.stree {
                self.static_len = self
                    .static_len
                    .wrapping_add(f * (usize::from(st[n].dl) + xbits) as u64);
            }
        }
        if overflow == 0 {
            return;
        }
        loop {
            let mut bits = desc.max_length - 1;
            while self.bl_count[bits] == 0 {
                bits -= 1;
            }
            self.bl_count[bits] -= 1;
            self.bl_count[bits + 1] += 2;
            self.bl_count[desc.max_length] -= 1;
            overflow -= 2;
            if overflow <= 0 {
                break;
            }
        }
        let mut bits = desc.max_length;
        while bits != 0 {
            let mut n = self.bl_count[bits];
            while n != 0 {
                h -= 1;
                let m = self.heap[h] as usize;
                if m as isize > max_code {
                    continue;
                }
                if usize::from(tree[m].dl) != bits {
                    let d = (bits as i64 - i64::from(tree[m].dl)) * i64::from(tree[m].fc);
                    self.opt_len = self.opt_len.wrapping_add(d as u64);
                    tree[m].dl = bits as u16;
                }
                n -= 1;
            }
            bits -= 1;
        }
    }

    /// `build_tree`; returns `max_code`.
    #[allow(clippy::needless_range_loop)]
    fn build_tree(&mut self, tree: &mut [Ct], desc: &StaticDesc<'_>) -> isize {
        let elems = desc.elems;
        let mut max_code: isize = -1;
        self.heap_len = 0;
        self.heap_max = HEAP_SIZE;
        for n in 0..elems {
            if tree[n].fc != 0 {
                self.heap_len += 1;
                self.heap[self.heap_len] = n as i32;
                max_code = n as isize;
                self.depth[n] = 0;
            } else {
                tree[n].dl = 0;
            }
        }
        while self.heap_len < 2 {
            let node = if max_code < 2 {
                max_code += 1;
                max_code as usize
            } else {
                0
            };
            self.heap_len += 1;
            self.heap[self.heap_len] = node as i32;
            tree[node].fc = 1;
            self.depth[node] = 0;
            self.opt_len = self.opt_len.wrapping_sub(1);
            if let Some(st) = desc.stree {
                self.static_len = self.static_len.wrapping_sub(u64::from(st[node].dl));
            }
        }
        let mut n = self.heap_len / 2;
        while n >= 1 {
            self.pqdownheap(tree, n);
            n -= 1;
        }
        let mut node = elems;
        loop {
            // pqremove
            let n = self.heap[1] as usize;
            self.heap[1] = self.heap[self.heap_len];
            self.heap_len -= 1;
            self.pqdownheap(tree, 1);
            let m = self.heap[1] as usize;
            self.heap_max -= 1;
            self.heap[self.heap_max] = n as i32;
            self.heap_max -= 1;
            self.heap[self.heap_max] = m as i32;
            tree[node].fc = tree[n].fc.wrapping_add(tree[m].fc);
            let (dn, dm) = (self.depth[n], self.depth[m]);
            self.depth[node] = (if dn >= dm { dn } else { dm }).wrapping_add(1);
            tree[n].dl = node as u16;
            tree[m].dl = node as u16;
            self.heap[1] = node as i32;
            node += 1;
            self.pqdownheap(tree, 1);
            if self.heap_len < 2 {
                break;
            }
        }
        self.heap_max -= 1;
        self.heap[self.heap_max] = self.heap[1];
        self.gen_bitlen(tree, max_code, desc);
        let bl_count = self.bl_count;
        gen_codes(tree, max_code, &bl_count);
        max_code
    }
}

struct Deflater<'a> {
    input: &'a [u8],
    next_in: usize,
    raw: bool,
    /// `Z_FILTERED`.
    filtered: bool,
    adler: u32,
    level: usize,
    out: Vec<u8>,
    t: Tables,

    window: Vec<u8>,
    prev: Vec<u16>,
    head: Vec<u16>,
    ins_h: usize,
    block_start: i64,
    match_length: usize,
    prev_match: usize,
    match_available: bool,
    strstart: usize,
    match_start: usize,
    lookahead: usize,
    prev_length: usize,
    max_chain_length: usize,
    max_lazy_match: usize,
    good_match: usize,
    nice_match: usize,

    dyn_ltree: [Ct; HEAP_SIZE],
    dyn_dtree: [Ct; 2 * D_CODES + 1],
    bl_tree: [Ct; 2 * BL_CODES + 1],
    l_max_code: isize,
    d_max_code: isize,
    hp: Heap,
    l_buf: Vec<u8>,
    d_buf: Vec<u16>,
    last_lit: usize,
    bi_buf: u16,
    bi_valid: u32,
}

impl<'a> Deflater<'a> {
    fn new(input: &'a [u8], level: i32, raw: bool) -> Self {
        Self::with_strategy(input, level, raw, false)
    }

    fn with_strategy(input: &'a [u8], level: i32, raw: bool, filtered: bool) -> Self {
        let level = (if level == -1 { 6 } else { level.clamp(0, 9) }) as usize;
        let (good, lazy, nice, chain, _) = CONFIG[level];
        let mut d = Deflater {
            input,
            next_in: 0,
            raw,
            filtered,
            adler: 1,
            level,
            out: Vec::with_capacity(input.len() / 2 + 64),
            t: Tables::new(),
            window: vec![0; WINDOW_SIZE],
            prev: vec![0; W_SIZE],
            head: vec![0; HASH_SIZE],
            ins_h: 0,
            block_start: 0,
            match_length: MIN_MATCH - 1,
            prev_match: 0,
            match_available: false,
            strstart: 0,
            match_start: 0,
            lookahead: 0,
            prev_length: MIN_MATCH - 1,
            max_chain_length: chain,
            max_lazy_match: lazy,
            good_match: good,
            nice_match: nice,
            dyn_ltree: [Ct::default(); HEAP_SIZE],
            dyn_dtree: [Ct::default(); 2 * D_CODES + 1],
            bl_tree: [Ct::default(); 2 * BL_CODES + 1],
            l_max_code: 0,
            d_max_code: 0,
            hp: Heap {
                heap: [0; HEAP_SIZE],
                heap_len: 0,
                heap_max: 0,
                depth: [0; HEAP_SIZE],
                bl_count: [0; MAX_BITS + 1],
                opt_len: 0,
                static_len: 0,
            },
            l_buf: vec![0; LIT_BUFSIZE],
            d_buf: vec![0; LIT_BUFSIZE],
            last_lit: 0,
            bi_buf: 0,
            bi_valid: 0,
        };
        d.init_block();
        d
    }

    /// `deflate(strm, Z_FINISH)` with all the input and enough output.
    fn run(mut self) -> Vec<u8> {
        if !self.raw {
            let mut header = (8 + ((W_BITS as u32 - 8) << 4)) << 8;
            let level_flags = ((self.level as u32).wrapping_sub(1) >> 1).min(3);
            header |= level_flags << 6;
            header += 31 - (header % 31);
            self.put_short_msb(header);
        }
        match CONFIG[self.level].4 {
            0 => self.deflate_stored(),
            1 => self.deflate_fast(),
            _ => self.deflate_slow(),
        }
        if !self.raw {
            let a = self.adler;
            self.put_short_msb(a >> 16);
            self.put_short_msb(a & 0xffff);
        }
        self.out
    }

    fn put_short_msb(&mut self, b: u32) {
        self.out.push((b >> 8) as u8);
        self.out.push(b as u8);
    }

    fn update_hash(&mut self, c: u8) {
        self.ins_h = ((self.ins_h << HASH_SHIFT) ^ usize::from(c)) & HASH_MASK;
    }

    /// `INSERT_STRING`: returns the previous head of the chain.
    fn insert_string(&mut self, s: usize) -> u16 {
        self.update_hash(self.window[s + MIN_MATCH - 1]);
        let h = self.head[self.ins_h];
        self.prev[s & W_MASK] = h;
        self.head[self.ins_h] = s as u16;
        h
    }

    fn read_buf(&mut self, at: usize, size: usize) -> usize {
        let len = (self.input.len() - self.next_in).min(size);
        if len == 0 {
            return 0;
        }
        let src = &self.input[self.next_in..self.next_in + len];
        if !self.raw {
            self.adler = adler32(self.adler, src);
        }
        self.window[at..at + len].copy_from_slice(src);
        self.next_in += len;
        len
    }

    fn avail_in(&self) -> usize {
        self.input.len() - self.next_in
    }

    fn fill_window(&mut self) {
        loop {
            let mut more = WINDOW_SIZE - self.lookahead - self.strstart;
            if more == 0 && self.strstart == 0 && self.lookahead == 0 {
                more = W_SIZE;
            } else if self.strstart >= W_SIZE + MAX_DIST {
                self.window.copy_within(W_SIZE..2 * W_SIZE, 0);
                self.match_start = self.match_start.wrapping_sub(W_SIZE);
                self.strstart -= W_SIZE;
                self.block_start -= W_SIZE as i64;
                for p in self.head.iter_mut() {
                    let m = usize::from(*p);
                    *p = if m >= W_SIZE {
                        (m - W_SIZE) as u16
                    } else {
                        NIL
                    };
                }
                for p in self.prev.iter_mut() {
                    let m = usize::from(*p);
                    *p = if m >= W_SIZE {
                        (m - W_SIZE) as u16
                    } else {
                        NIL
                    };
                }
                more += W_SIZE;
            }
            if self.avail_in() == 0 {
                return;
            }
            let n = self.read_buf(self.strstart + self.lookahead, more);
            self.lookahead += n;
            if self.lookahead >= MIN_MATCH {
                self.ins_h = usize::from(self.window[self.strstart]);
                self.update_hash(self.window[self.strstart + 1]);
            }
            if !(self.lookahead < MIN_LOOKAHEAD && self.avail_in() != 0) {
                break;
            }
        }
    }

    fn longest_match(&mut self, mut cur_match: usize) -> usize {
        let mut chain_length = self.max_chain_length;
        let w = &self.window;
        let scan = self.strstart;
        let mut best_len = self.prev_length;
        let mut nice_match = self.nice_match;
        let limit = self.strstart.saturating_sub(MAX_DIST);
        let strend = self.strstart + MAX_MATCH;
        let mut scan_end1 = w[scan + best_len - 1];
        let mut scan_end = w[scan + best_len];
        if self.prev_length >= self.good_match {
            chain_length >>= 2;
        }
        if nice_match > self.lookahead {
            nice_match = self.lookahead;
        }
        loop {
            let m0 = cur_match;
            let skip = w[m0 + best_len] != scan_end
                || w[m0 + best_len - 1] != scan_end1
                || w[m0] != w[scan]
                || w[m0 + 1] != w[scan + 1];
            if !skip {
                let mut s = scan + 2;
                let mut m = m0 + 2;
                'cmp: loop {
                    for _ in 0..8 {
                        s += 1;
                        m += 1;
                        if w[s] != w[m] {
                            break 'cmp;
                        }
                    }
                    if s >= strend {
                        break;
                    }
                }
                let len = MAX_MATCH - (strend - s);
                if len > best_len {
                    self.match_start = cur_match;
                    best_len = len;
                    if len >= nice_match {
                        break;
                    }
                    scan_end1 = w[scan + best_len - 1];
                    scan_end = w[scan + best_len];
                }
            }
            cur_match = usize::from(self.prev[cur_match & W_MASK]);
            if cur_match <= limit {
                break;
            }
            chain_length -= 1;
            if chain_length == 0 {
                break;
            }
        }
        best_len.min(self.lookahead)
    }

    /// `FLUSH_BLOCK_ONLY`.
    fn flush_block(&mut self, eof: bool) {
        let buf = if self.block_start >= 0 {
            Some(self.block_start as usize)
        } else {
            None
        };
        let stored_len = (self.strstart as i64 - self.block_start) as usize;
        self.tr_flush_block(buf, stored_len, eof);
        self.block_start = self.strstart as i64;
    }

    fn deflate_stored(&mut self) {
        let max_block_size = 0xffffusize.min(PENDING_BUF_SIZE - 5);
        loop {
            if self.lookahead <= 1 {
                self.fill_window();
                if self.lookahead == 0 {
                    break;
                }
            }
            self.strstart += self.lookahead;
            self.lookahead = 0;
            let max_start = self.block_start as usize + max_block_size;
            if self.strstart == 0 || self.strstart >= max_start {
                self.lookahead = self.strstart - max_start;
                self.strstart = max_start;
                self.flush_block(false);
            }
            if self.strstart - self.block_start as usize >= MAX_DIST {
                self.flush_block(false);
            }
        }
        self.flush_block(true);
    }

    fn deflate_fast(&mut self) {
        let mut hash_head = NIL;
        loop {
            if self.lookahead < MIN_LOOKAHEAD {
                self.fill_window();
                if self.lookahead == 0 {
                    break;
                }
            }
            if self.lookahead >= MIN_MATCH {
                hash_head = self.insert_string(self.strstart);
            }
            if hash_head != NIL && self.strstart - usize::from(hash_head) <= MAX_DIST {
                self.match_length = self.longest_match(usize::from(hash_head));
            }
            let bflush;
            if self.match_length >= MIN_MATCH {
                bflush = self.tally_dist(
                    self.strstart - self.match_start,
                    self.match_length - MIN_MATCH,
                );
                self.lookahead -= self.match_length;
                if self.match_length <= self.max_lazy_match && self.lookahead >= MIN_MATCH {
                    self.match_length -= 1;
                    loop {
                        self.strstart += 1;
                        hash_head = self.insert_string(self.strstart);
                        self.match_length -= 1;
                        if self.match_length == 0 {
                            break;
                        }
                    }
                    self.strstart += 1;
                } else {
                    self.strstart += self.match_length;
                    self.match_length = 0;
                    self.ins_h = usize::from(self.window[self.strstart]);
                    self.update_hash(self.window[self.strstart + 1]);
                }
            } else {
                bflush = self.tally_lit(self.window[self.strstart]);
                self.lookahead -= 1;
                self.strstart += 1;
            }
            if bflush {
                self.flush_block(false);
            }
        }
        self.flush_block(true);
    }

    fn deflate_slow(&mut self) {
        let mut hash_head = NIL;
        loop {
            if self.lookahead < MIN_LOOKAHEAD {
                self.fill_window();
                if self.lookahead == 0 {
                    break;
                }
            }
            if self.lookahead >= MIN_MATCH {
                hash_head = self.insert_string(self.strstart);
            }
            self.prev_length = self.match_length;
            self.prev_match = self.match_start;
            self.match_length = MIN_MATCH - 1;
            if hash_head != NIL
                && self.prev_length < self.max_lazy_match
                && self.strstart - usize::from(hash_head) <= MAX_DIST
            {
                self.match_length = self.longest_match(usize::from(hash_head));
                if self.match_length <= 5
                    && (self.filtered
                        || (self.match_length == MIN_MATCH
                            && self.strstart.wrapping_sub(self.match_start) > TOO_FAR))
                {
                    self.match_length = MIN_MATCH - 1;
                }
            }
            if self.prev_length >= MIN_MATCH && self.match_length <= self.prev_length {
                let max_insert = self.strstart + self.lookahead - MIN_MATCH;
                let bflush = self.tally_dist(
                    self.strstart - 1 - self.prev_match,
                    self.prev_length - MIN_MATCH,
                );
                self.lookahead -= self.prev_length - 1;
                self.prev_length -= 2;
                loop {
                    self.strstart += 1;
                    if self.strstart <= max_insert {
                        hash_head = self.insert_string(self.strstart);
                    }
                    self.prev_length -= 1;
                    if self.prev_length == 0 {
                        break;
                    }
                }
                self.match_available = false;
                self.match_length = MIN_MATCH - 1;
                self.strstart += 1;
                if bflush {
                    self.flush_block(false);
                }
            } else if self.match_available {
                let bflush = self.tally_lit(self.window[self.strstart - 1]);
                if bflush {
                    self.flush_block(false);
                }
                self.strstart += 1;
                self.lookahead -= 1;
            } else {
                self.match_available = true;
                self.strstart += 1;
                self.lookahead -= 1;
            }
        }
        if self.match_available {
            self.tally_lit(self.window[self.strstart - 1]);
            self.match_available = false;
        }
        self.flush_block(true);
    }

    // ---- trees.c ----

    fn init_block(&mut self) {
        for c in &mut self.dyn_ltree[..L_CODES] {
            c.fc = 0;
        }
        for c in &mut self.dyn_dtree[..D_CODES] {
            c.fc = 0;
        }
        for c in &mut self.bl_tree[..BL_CODES] {
            c.fc = 0;
        }
        self.dyn_ltree[END_BLOCK].fc = 1;
        self.hp.opt_len = 0;
        self.hp.static_len = 0;
        self.last_lit = 0;
    }

    fn tally_lit(&mut self, c: u8) -> bool {
        self.d_buf[self.last_lit] = 0;
        self.l_buf[self.last_lit] = c;
        self.last_lit += 1;
        self.dyn_ltree[usize::from(c)].fc += 1;
        self.last_lit == LIT_BUFSIZE - 1
    }

    fn tally_dist(&mut self, dist: usize, len: usize) -> bool {
        self.d_buf[self.last_lit] = dist as u16;
        self.l_buf[self.last_lit] = len as u8;
        self.last_lit += 1;
        let dist = dist - 1;
        self.dyn_ltree[usize::from(self.t.length_code[len]) + LITERALS + 1].fc += 1;
        let dc = self.t.d_code(dist);
        self.dyn_dtree[dc].fc += 1;
        self.last_lit == LIT_BUFSIZE - 1
    }

    fn send_bits(&mut self, value: u32, length: u32) {
        if self.bi_valid > 16 - length {
            self.bi_buf |= (value << self.bi_valid) as u16;
            let b = self.bi_buf;
            self.out.extend_from_slice(&b.to_le_bytes());
            self.bi_buf = (value as u16) >> (16 - self.bi_valid);
            self.bi_valid += length;
            self.bi_valid -= 16;
        } else {
            self.bi_buf |= (value << self.bi_valid) as u16;
            self.bi_valid += length;
        }
    }

    fn send_code(&mut self, c: usize, tree: &[Ct]) {
        self.send_bits(u32::from(tree[c].fc), u32::from(tree[c].dl));
    }

    fn bi_windup(&mut self) {
        if self.bi_valid > 8 {
            let b = self.bi_buf;
            self.out.extend_from_slice(&b.to_le_bytes());
        } else if self.bi_valid > 0 {
            self.out.push(self.bi_buf as u8);
        }
        self.bi_buf = 0;
        self.bi_valid = 0;
    }

    fn scan_tree(bl_tree: &mut [Ct], tree: &mut [Ct], max_code: isize) {
        let mut prevlen: i32 = -1;
        let mut nextlen = i32::from(tree[0].dl);
        let mut count = 0;
        let (mut max_count, mut min_count) = if nextlen == 0 { (138, 3) } else { (7, 4) };
        tree[(max_code + 1) as usize].dl = 0xffff;
        for n in 0..=max_code as usize {
            let curlen = nextlen;
            nextlen = i32::from(tree[n + 1].dl);
            count += 1;
            if count < max_count && curlen == nextlen {
                continue;
            } else if count < min_count {
                bl_tree[curlen as usize].fc += count as u16;
            } else if curlen != 0 {
                if curlen != prevlen {
                    bl_tree[curlen as usize].fc += 1;
                }
                bl_tree[REP_3_6].fc += 1;
            } else if count <= 10 {
                bl_tree[REPZ_3_10].fc += 1;
            } else {
                bl_tree[REPZ_11_138].fc += 1;
            }
            count = 0;
            prevlen = curlen;
            (max_count, min_count) = if nextlen == 0 {
                (138, 3)
            } else if curlen == nextlen {
                (6, 3)
            } else {
                (7, 4)
            };
        }
    }

    fn send_tree(&mut self, which_l: bool, max_code: isize) {
        let tree: Vec<Ct> = if which_l {
            self.dyn_ltree.to_vec()
        } else {
            self.dyn_dtree.to_vec()
        };
        let bl = self.bl_tree;
        let mut prevlen: i32 = -1;
        let mut nextlen = i32::from(tree[0].dl);
        let mut count: i32 = 0;
        let (mut max_count, mut min_count) = if nextlen == 0 { (138, 3) } else { (7, 4) };
        for n in 0..=max_code as usize {
            let curlen = nextlen;
            nextlen = i32::from(tree[n + 1].dl);
            count += 1;
            if count < max_count && curlen == nextlen {
                continue;
            } else if count < min_count {
                loop {
                    self.send_code(curlen as usize, &bl);
                    count -= 1;
                    if count == 0 {
                        break;
                    }
                }
            } else if curlen != 0 {
                if curlen != prevlen {
                    self.send_code(curlen as usize, &bl);
                    count -= 1;
                }
                self.send_code(REP_3_6, &bl);
                self.send_bits((count - 3) as u32, 2);
            } else if count <= 10 {
                self.send_code(REPZ_3_10, &bl);
                self.send_bits((count - 3) as u32, 3);
            } else {
                self.send_code(REPZ_11_138, &bl);
                self.send_bits((count - 11) as u32, 7);
            }
            count = 0;
            prevlen = curlen;
            (max_count, min_count) = if nextlen == 0 {
                (138, 3)
            } else if curlen == nextlen {
                (6, 3)
            } else {
                (7, 4)
            };
        }
    }

    fn build_bl_tree(&mut self) -> usize {
        Self::scan_tree(&mut self.bl_tree, &mut self.dyn_ltree, self.l_max_code);
        Self::scan_tree(&mut self.bl_tree, &mut self.dyn_dtree, self.d_max_code);
        let desc = StaticDesc {
            stree: None,
            extra: &EXTRA_BLBITS,
            base: 0,
            elems: BL_CODES,
            max_length: MAX_BL_BITS,
        };
        self.hp.build_tree(&mut self.bl_tree, &desc);
        let mut max_blindex = BL_CODES - 1;
        while max_blindex >= 3 {
            if self.bl_tree[BL_ORDER[max_blindex]].dl != 0 {
                break;
            }
            max_blindex -= 1;
        }
        self.hp.opt_len = self
            .hp
            .opt_len
            .wrapping_add((3 * (max_blindex + 1) + 5 + 5 + 4) as u64);
        max_blindex
    }

    fn send_all_trees(&mut self, lcodes: usize, dcodes: usize, blcodes: usize) {
        self.send_bits((lcodes - 257) as u32, 5);
        self.send_bits((dcodes - 1) as u32, 5);
        self.send_bits((blcodes - 4) as u32, 4);
        for &o in BL_ORDER.iter().take(blcodes) {
            let l = self.bl_tree[o].dl;
            self.send_bits(u32::from(l), 3);
        }
        self.send_tree(true, lcodes as isize - 1);
        self.send_tree(false, dcodes as isize - 1);
    }

    fn stored_block(&mut self, buf: usize, stored_len: usize, eof: bool) {
        self.send_bits((STORED_BLOCK << 1) + u32::from(eof), 3);
        self.bi_windup();
        let len = stored_len as u16;
        self.out.extend_from_slice(&len.to_le_bytes());
        self.out.extend_from_slice(&(!len).to_le_bytes());
        let (w, o) = (&self.window, &mut self.out);
        o.extend_from_slice(&w[buf..buf + stored_len]);
    }

    fn compress_block(&mut self, ltree: &[Ct], dtree: &[Ct]) {
        for lx in 0..self.last_lit {
            let dist = usize::from(self.d_buf[lx]);
            let lc = usize::from(self.l_buf[lx]);
            if dist == 0 {
                self.send_code(lc, ltree);
            } else {
                let code = usize::from(self.t.length_code[lc]);
                self.send_code(code + LITERALS + 1, ltree);
                let extra = u32::from(EXTRA_LBITS[code]);
                if extra != 0 {
                    self.send_bits((lc - usize::from(self.t.base_length[code])) as u32, extra);
                }
                let dist = dist - 1;
                let code = self.t.d_code(dist);
                self.send_code(code, dtree);
                let extra = u32::from(EXTRA_DBITS[code]);
                if extra != 0 {
                    self.send_bits((dist - usize::from(self.t.base_dist[code])) as u32, extra);
                }
            }
        }
        self.send_code(END_BLOCK, ltree);
    }

    fn tr_flush_block(&mut self, buf: Option<usize>, stored_len: usize, eof: bool) {
        let mut max_blindex = 0;
        let (opt_lenb, static_lenb);
        if self.level > 0 {
            let sl = self.t.static_ltree;
            let sd = self.t.static_dtree;
            let ldesc = StaticDesc {
                stree: Some(&sl),
                extra: &EXTRA_LBITS,
                base: LITERALS + 1,
                elems: L_CODES,
                max_length: MAX_BITS,
            };
            self.l_max_code = self.hp.build_tree(&mut self.dyn_ltree, &ldesc);
            let ddesc = StaticDesc {
                stree: Some(&sd),
                extra: &EXTRA_DBITS,
                base: 0,
                elems: D_CODES,
                max_length: MAX_BITS,
            };
            self.d_max_code = self.hp.build_tree(&mut self.dyn_dtree, &ddesc);
            max_blindex = self.build_bl_tree();
            let o = (self.hp.opt_len.wrapping_add(3 + 7)) >> 3;
            static_lenb = (self.hp.static_len.wrapping_add(3 + 7)) >> 3;
            opt_lenb = if static_lenb <= o { static_lenb } else { o };
        } else {
            opt_lenb = stored_len as u64 + 5;
            static_lenb = opt_lenb;
        }
        if let Some(b) = buf.filter(|_| stored_len as u64 + 4 <= opt_lenb) {
            self.stored_block(b, stored_len, eof);
        } else if static_lenb == opt_lenb {
            self.send_bits((STATIC_TREES << 1) + u32::from(eof), 3);
            let (sl, sd) = (self.t.static_ltree, self.t.static_dtree);
            self.compress_block(&sl, &sd);
        } else {
            self.send_bits((DYN_TREES << 1) + u32::from(eof), 3);
            self.send_all_trees(
                (self.l_max_code + 1) as usize,
                (self.d_max_code + 1) as usize,
                max_blindex + 1,
            );
            let (lt, dt) = (self.dyn_ltree, self.dyn_dtree);
            self.compress_block(&lt, &dt);
        }
        self.init_block();
        if eof {
            self.bi_windup();
        }
    }
}

#[cfg(test)]
mod tests;
