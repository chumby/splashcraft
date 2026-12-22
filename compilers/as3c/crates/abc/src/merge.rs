//! Merging ABC blocks into one, as legacy 5.5 does when it publishes with `ASCFLAG_OPTIMIZE`:
//! `adobe.abc.authoring.Optimizer.merge`, which feeds every block through ASC's
//! `macromedia.abc.Decoder` into one `macromedia.abc.Encoder`. The encoder merges the constant
//! pools (`ConstantPool.merge`, `IndexHistory`), drops debug information and metadata, and runs its
//! peephole optimizer over the code.
//!
//! The port follows the Java classes of legacy 5.5 `asc.jar` closely (`Scanner`, `ConstantPool`,
//! `IndexHistory` and its pools, `Decoder`, `Encoder` with `BytecodeBuffer2/3` and
//! `ByteArrayPool2`), including their quirks, because the output is compared byte for byte with
//! legacy 5.5's. Legacy 5.5 `Encoder` differs from the Flex SDK source in one place: a `getlocal`
//! peephole. Where Java would throw (malformed input), `Optimizer.merge` gives up and leaves the
//! blocks as they are; [`merge`] returns `None` then.

// Opcode names follow ASC's ActionBlockConstants.
#![allow(non_upper_case_globals)]

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// What to merge with. Legacy 5.5's `Optimizer.merge(list, debug, true, "")` is
/// [`MergeOptions::publish`].
#[derive(Clone, Debug, Default)]
pub struct MergeOptions {
    /// Keep debug opcodes, method names and parameter names (`Encoder.disableDebugging` is not
    /// called).
    pub debug: bool,
    /// `Encoder.enablePeepHole`.
    pub peephole: bool,
    /// `Encoder.removeMetadata`: drop every metadata entry whose name is not in `keep_metadata`.
    pub remove_metadata: bool,
    /// `Encoder.addMetadataToKeep`.
    pub keep_metadata: Vec<String>,
}

impl MergeOptions {
    /// The options `AuthBatchCompiler.writeOptimizedABC` passes (`Optimizer.as3metadata`, the
    /// list of metadata to keep, is never set, so all metadata goes).
    pub fn publish(debug: bool) -> MergeOptions {
        MergeOptions { debug, peephole: true, remove_metadata: true, keep_metadata: Vec::new() }
    }
}

/// Merge ABC blocks the way legacy 5.5's OPTIMIZE publish does. `None` when there is nothing to
/// merge or when ASC's decoder or encoder would have thrown (legacy 5.5 then keeps the blocks
/// unmerged). The DoABC tag legacy 5.5 writes for the result has flags 1 (or the single input
/// block's flags) and an empty name.
pub fn merge(blocks: &[&[u8]], debug: bool) -> Option<Vec<u8>> {
    merge_with(blocks, &MergeOptions::publish(debug))
}

/// [`merge`] with explicit encoder options.
pub fn merge_with(blocks: &[&[u8]], opts: &MergeOptions) -> Option<Vec<u8>> {
    if blocks.is_empty() {
        return None;
    }
    let decs = blocks.iter().map(|b| Dec::new(b)).collect::<R<Vec<_>>>().ok()?;
    let last = decs.last()?;
    let mut enc = Enc::new(last.major, last.minor, &decs);
    if !opts.debug {
        enc.disable_debugging = true;
        enc.hist.disable_debugging = true;
    }
    if opts.remove_metadata {
        enc.remove_metadata = true;
    }
    enc.keep_metadata = opts.keep_metadata.iter().map(|s| s.encode_utf16().collect()).collect();
    enc.peephole = opts.peephole;
    enc.configure(&decs);
    enc.run(&decs).ok()?;
    Some(enc.to_abc())
}

/// A Java exception: the merge is abandoned.
#[derive(Debug)]
struct Abort;
type R<T> = Result<T, Abort>;

// ---------------------------------------------------------------------------------------------
// BytecodeBuffer (reading)

/// `BytecodeBuffer` over an input block.
#[derive(Clone)]
struct In<'a> {
    b: &'a [u8],
    pos: i64,
}

impl<'a> In<'a> {
    fn at(b: &'a [u8], pos: i64) -> In<'a> {
        In { b, pos }
    }

    fn remaining(&self) -> i64 {
        self.b.len() as i64 - self.pos
    }

    fn u8(&mut self) -> R<i32> {
        let p = self.pos;
        if p < 0 || p >= self.b.len() as i64 {
            return Err(Abort);
        }
        self.pos += 1;
        Ok(self.b[p as usize] as i32)
    }

    fn s8(&mut self) -> R<i32> {
        Ok(self.u8()? as u8 as i8 as i32)
    }

    fn u16(&mut self) -> R<i32> {
        Ok(self.u8()? | (self.u8()? << 8))
    }

    /// `readU32`: up to five bytes, the result as a Java `int`.
    fn u32(&mut self) -> R<i32> {
        let mut r = self.u8()?;
        if r & 0x80 == 0 {
            return Ok(r);
        }
        r = (r & 0x7f) | (self.u8()? << 7);
        if r & 0x4000 == 0 {
            return Ok(r);
        }
        r = (r & 0x3fff) | (self.u8()? << 14);
        if r & 0x0020_0000 == 0 {
            return Ok(r);
        }
        r = (r & 0x001f_ffff) | (self.u8()? << 21);
        if r & 0x1000_0000 == 0 {
            return Ok(r);
        }
        Ok((r & 0x0fff_ffff) | (self.u8()? << 28))
    }

    fn s24(&mut self) -> R<i32> {
        Ok(self.u8()? | (self.u8()? << 8) | (self.s8()? << 16))
    }

    fn skip(&mut self, n: i64) {
        self.pos += n;
    }

    /// `readDouble` / `readBytes(n)`: bytes that must exist.
    fn bytes(&mut self, n: i64) -> R<()> {
        if self.pos < 0 || n > self.remaining() {
            return Err(Abort);
        }
        self.pos += n;
        Ok(())
    }

    fn skip_entries(&mut self, n: i64) -> R<()> {
        let mut i = 0;
        while i < n {
            self.u32()?;
            i += 1;
        }
        Ok(())
    }

    /// `minorVersion()`: the first two bytes of the buffer.
    fn minor_version(&self) -> i32 {
        self.b[0] as i32 | ((self.b[1] as i32) << 8)
    }
}

/// `new int[size]` for a table whose entries take at least a byte each: a size that cannot fit
/// would make Java throw while scanning, so give up early.
fn positions(size: i32, c: &In) -> R<Vec<i32>> {
    if size < 0 || size as i64 > c.remaining() + 1 {
        return Err(Abort);
    }
    Ok(vec![0; size as usize])
}

// ---------------------------------------------------------------------------------------------
// BytecodeBuffer (writing)

/// `BytecodeBuffer` being written. `data` is the Java array (bytes past `size` stay readable,
/// as stale bytes do in Java), `size` the logical size.
#[derive(Default)]
struct Out {
    data: Vec<u8>,
    size: usize,
}

impl Out {
    fn put(&mut self, v: u8) {
        if self.size < self.data.len() {
            self.data[self.size] = v;
        } else {
            self.data.push(v);
        }
        self.size += 1;
    }

    fn u8(&mut self, v: i32) {
        self.put(v as u8);
    }

    /// `writeU32(long)`.
    fn u32(&mut self, v: i64) {
        if (0..128).contains(&v) {
            self.put(v as u8);
        } else if (0..16384).contains(&v) {
            self.put(((v & 0x7f) | 0x80) as u8);
            self.put(((v >> 7) & 0x7f) as u8);
        } else if (0..2_097_152).contains(&v) {
            self.put(((v & 0x7f) | 0x80) as u8);
            self.put(((v >> 7) | 0x80) as u8);
            self.put(((v >> 14) & 0x7f) as u8);
        } else if (0..268_435_456).contains(&v) {
            self.put(((v & 0x7f) | 0x80) as u8);
            self.put(((v >> 7) | 0x80) as u8);
            self.put(((v >> 14) | 0x80) as u8);
            self.put(((v >> 21) & 0x7f) as u8);
        } else {
            self.put(((v & 0x7f) | 0x80) as u8);
            self.put(((v >> 7) | 0x80) as u8);
            self.put(((v >> 14) | 0x80) as u8);
            self.put(((v >> 21) | 0x80) as u8);
            self.put(((v >> 28) & 0x0f) as u8);
        }
    }

    fn s24(&mut self, v: i32) {
        self.put(v as u8);
        self.put((v >> 8) as u8);
        self.put((v >> 16) as u8);
    }

    fn set(&mut self, pos: usize, v: u8) {
        if pos >= self.data.len() {
            self.data.resize(pos + 1, 0);
        }
        self.data[pos] = v;
    }

    fn set_s24(&mut self, pos: i32, v: i32) -> R<()> {
        if pos < 0 {
            return Err(Abort);
        }
        let p = pos as usize;
        self.set(p, v as u8);
        self.set(p + 1, (v >> 8) as u8);
        self.set(p + 2, (v >> 16) as u8);
        Ok(())
    }

    fn get(&self, pos: usize) -> i32 {
        self.data.get(pos).copied().unwrap_or(0) as i32
    }

    /// `readU32(int pos)`, as the `int` it computes.
    fn get_u32(&self, mut pos: usize) -> i32 {
        let mut next = || {
            let v = self.get(pos);
            pos += 1;
            v
        };
        let mut r = next();
        if r & 0x80 == 0 {
            return r;
        }
        r = (r & 0x7f) | (next() << 7);
        if r & 0x4000 == 0 {
            return r;
        }
        r = (r & 0x3fff) | (next() << 14);
        if r & 0x0020_0000 == 0 {
            return r;
        }
        r = (r & 0x001f_ffff) | (next() << 21);
        if r & 0x1000_0000 == 0 {
            return r;
        }
        (r & 0x0fff_ffff) | (next() << 28)
    }

    fn delete(&mut self, n: usize) {
        self.size -= n;
    }

    fn clear(&mut self) {
        self.size = 0;
    }

    fn bytes(&self) -> &[u8] {
        &self.data[..self.size]
    }
}

// ---------------------------------------------------------------------------------------------
// ConstantPool (scanned)

const CP_INT: i32 = 0;
const CP_UINT: i32 = 1;
const CP_DOUBLE: i32 = 2;
const CP_DECIMAL: i32 = 3;
const CP_STRING: i32 = 4;
const CP_NS: i32 = 5;
const CP_NSSET: i32 = 6;
const CP_MN: i32 = 7;

/// A block's constant pool as `Scanner` leaves it: entry positions per kind (index 0 unused)
/// and where each table ends.
struct Pool {
    pos: [Vec<i32>; 8],
    end: [i64; 8],
    size: i32,
}

impl Pool {
    fn scan(c: &mut In, has_decimal: bool) -> R<Pool> {
        let mut pos: [Vec<i32>; 8] = Default::default();
        let mut end = [0i64; 8];
        for kind in 0..8 {
            if kind == CP_DECIMAL as usize && !has_decimal {
                end[kind] = c.pos;
                continue;
            }
            let size = c.u32()?;
            let mut p = positions(size, c)?;
            for slot in p.iter_mut().skip(1) {
                *slot = c.pos as i32;
                match kind as i32 {
                    CP_INT | CP_UINT => {
                        c.u32()?;
                    }
                    CP_DOUBLE => c.bytes(8)?,
                    CP_DECIMAL => c.bytes(16)?,
                    CP_STRING => {
                        let len = c.u32()? as i64;
                        c.skip(len);
                    }
                    CP_NS => {
                        c.u8()?;
                        c.u32()?;
                    }
                    CP_NSSET => {
                        let count = c.u32()? as i64;
                        c.skip_entries(count)?;
                    }
                    _ => match c.u8()? {
                        K_QNAME | K_QNAME_A | K_MULTINAME | K_MULTINAME_A => {
                            c.u32()?;
                            c.u32()?;
                        }
                        K_RTQNAME | K_RTQNAME_A | K_MULTINAME_L | K_MULTINAME_LA => {
                            c.u32()?;
                        }
                        K_RTQNAME_L | K_RTQNAME_LA => {}
                        K_TYPENAME => {
                            c.u32()?;
                            let count = c.u32()? as i64;
                            c.skip_entries(count)?;
                        }
                        _ => return Err(Abort),
                    },
                }
            }
            pos[kind] = p;
            end[kind] = c.pos;
        }
        let size = pos.iter().map(|p| p.len().saturating_sub(1) as i32).sum();
        Ok(Pool { pos, end, size })
    }
}

const K_UTF8: i32 = 0x01;
const K_DECIMAL: i32 = 0x02;
const K_INTEGER: i32 = 0x03;
const K_UINTEGER: i32 = 0x04;
const K_PRIVATE_NS: i32 = 0x05;
const K_DOUBLE: i32 = 0x06;
const K_QNAME: i32 = 0x07;
const K_NAMESPACE: i32 = 0x08;
const K_MULTINAME: i32 = 0x09;
const K_FALSE: i32 = 0x0A;
const K_TRUE: i32 = 0x0B;
const K_NULL: i32 = 0x0C;
const K_QNAME_A: i32 = 0x0D;
const K_MULTINAME_A: i32 = 0x0E;
const K_RTQNAME: i32 = 0x0F;
const K_RTQNAME_A: i32 = 0x10;
const K_RTQNAME_L: i32 = 0x11;
const K_RTQNAME_LA: i32 = 0x12;
const K_NAMESPACE_SET: i32 = 0x15;
const K_PACKAGE_NS: i32 = 0x16;
const K_PACKAGE_INTERNAL_NS: i32 = 0x17;
const K_PROTECTED_NS: i32 = 0x18;
const K_EXPLICIT_NS: i32 = 0x19;
const K_STATIC_PROTECTED_NS: i32 = 0x1A;
const K_MULTINAME_L: i32 = 0x1B;
const K_MULTINAME_LA: i32 = 0x1C;
const K_TYPENAME: i32 = 0x1D;

fn is_ns_kind(k: i32) -> bool {
    matches!(k, K_PRIVATE_NS | K_NAMESPACE | K_PACKAGE_NS | K_PACKAGE_INTERNAL_NS | K_PROTECTED_NS | K_EXPLICIT_NS | K_STATIC_PROTECTED_NS)
}

/// The `IndexHistory` kind a default value or slot value of constant kind `vk` lives in (-1
/// when the encoder does not know it).
fn value_pool_kind(vk: i32) -> i32 {
    match vk {
        K_UTF8 => CP_STRING,
        K_INTEGER => CP_INT,
        K_UINTEGER => CP_UINT,
        K_DOUBLE => CP_DOUBLE,
        K_DECIMAL => CP_DECIMAL,
        k if is_ns_kind(k) => CP_NS,
        K_QNAME | K_QNAME_A | K_MULTINAME | K_MULTINAME_A | K_TYPENAME => CP_MN,
        K_NAMESPACE_SET => CP_NSSET,
        _ => -1,
    }
}

// ---------------------------------------------------------------------------------------------
// IndexHistory and its pools

/// A `ByteArrayPool`: entries in the order they were stored (index = position + 1), and the
/// lookup by the entry's `equals`. Entries that equal nothing (private namespaces, whose
/// `equals` is identity) have no key.
struct Table<K> {
    entries: Vec<Vec<u8>>,
    index: HashMap<K, i32>,
}

impl<K: Hash + Eq> Default for Table<K> {
    fn default() -> Self {
        Table { entries: Vec::new(), index: HashMap::new() }
    }
}

impl<K: Hash + Eq> Table<K> {
    fn intern(&mut self, bytes: Vec<u8>, key: Option<K>) -> i32 {
        if let Some(k) = &key
            && let Some(&i) = self.index.get(k)
        {
            return i;
        }
        self.entries.push(bytes);
        let i = self.entries.len() as i32;
        if let Some(k) = key {
            self.index.insert(k, i);
        }
        i
    }

    /// `ByteArrayPool.writeTo`: the count (entries + 1, or 0) and the entries.
    fn write(&self, out: &mut Vec<u8>) {
        let mut o = Out::default();
        o.u32(if self.entries.is_empty() { 0 } else { self.entries.len() as i64 + 1 });
        out.extend_from_slice(o.bytes());
        for e in &self.entries {
            out.extend_from_slice(e);
        }
    }
}

struct History<'p> {
    pools: Vec<(&'p [u8], &'p Pool)>,
    pool_sizes: Vec<i64>,
    map: Vec<i32>,
    has_decimal: bool,
    disable_debugging: bool,
    bytes: [Table<Vec<u8>>; 5],
    ns: Table<(i32, i32)>,
    nsset: Table<Vec<u8>>,
    mn: Table<(i32, i32, i32)>,
    /// Nesting of `decodeOnDemand`: a name that refers to itself recurses until Java's
    /// `StackOverflowError`, which `Optimizer.merge` catches like any other failure.
    depth: u32,
}

impl<'p> History<'p> {
    fn new(pools: Vec<(&'p [u8], &'p Pool)>, has_decimal: bool) -> History<'p> {
        let mut pool_sizes = Vec::with_capacity(pools.len());
        let mut size = 0i64;
        for (_, p) in &pools {
            pool_sizes.push(size);
            size += p.size as i64;
        }
        History {
            pools,
            pool_sizes,
            map: vec![0; size.max(0) as usize],
            has_decimal,
            disable_debugging: false,
            bytes: Default::default(),
            ns: Table::default(),
            nsset: Table::default(),
            mn: Table::default(),
            depth: 0,
        }
    }

    fn get_index(&mut self, pi: usize, kind: i32, index: i32) -> R<i32> {
        if index == 0 {
            return Ok(0);
        }
        let ni = self.calculate_index(pi, kind, index);
        if ni < 0 || ni >= self.map.len() as i64 {
            return Err(Abort);
        }
        let ni = ni as usize;
        if self.map[ni] == 0 {
            if self.depth > 1000 {
                return Err(Abort);
            }
            self.depth += 1;
            let r = self.decode_on_demand(pi, kind, index, ni);
            self.depth -= 1;
            r?;
        }
        Ok(self.map[ni])
    }

    fn calculate_index(&self, pi: usize, kind: i32, old: i32) -> i64 {
        let pool = self.pools[pi].1;
        let n = |k: i32| pool.pos[k as usize].len().saturating_sub(1) as i64;
        let mut index = self.pool_sizes[pi];
        for k in CP_INT..CP_MN {
            if kind > k && (k != CP_DECIMAL || self.has_decimal) {
                index += n(k);
            }
        }
        if kind > CP_MN {
            index += n(CP_MN);
        }
        index + old as i64 - 1
    }

    fn decode_on_demand(&mut self, pi: usize, kind: i32, j: i32, j2: usize) -> R<()> {
        let (buf, pool) = self.pools[pi];
        if !(CP_INT..=CP_MN).contains(&kind) {
            return Err(Abort);
        }
        let positions = &pool.pos[kind as usize];
        if j < 0 || j as usize >= positions.len() {
            return Err(Abort);
        }
        let start = positions[j as usize] as i64;
        let end = if j as usize != positions.len() - 1 { positions[j as usize + 1] as i64 } else { pool.end[kind as usize] };
        let mut c = In::at(buf, start);
        let mut o = Out::default();
        let new_index = match kind {
            CP_NS => {
                let k = c.u8()?;
                o.u8(k);
                let key = if k == K_PRIVATE_NS && self.disable_debugging {
                    o.u32(0);
                    None
                } else if is_ns_kind(k) {
                    let i = c.u32()?;
                    let ni = self.get_index(pi, CP_STRING, i)?;
                    o.u32(ni as i64);
                    (k != K_PRIVATE_NS).then_some((k, ni))
                } else {
                    Some((k, 0))
                };
                self.ns.intern(o.bytes().to_vec(), key)
            }
            CP_NSSET => {
                let count = c.u32()?;
                o.u32(count as i64);
                for _ in 0..count.max(0) {
                    let i = c.u32()?;
                    let ni = self.get_index(pi, CP_NS, i)?;
                    o.u32(ni as i64);
                }
                let bytes = o.bytes().to_vec();
                self.nsset.intern(bytes.clone(), Some(bytes))
            }
            CP_MN => {
                let k = c.u8()?;
                if k != K_TYPENAME {
                    o.u8(k);
                }
                let key = match k {
                    K_QNAME | K_QNAME_A => {
                        let ns = self.get_index(pi, CP_NS, c.u32()?)?;
                        o.u32(ns as i64);
                        let name = self.get_index(pi, CP_STRING, c.u32()?)?;
                        o.u32(name as i64);
                        Some((k, ns, name))
                    }
                    K_MULTINAME | K_MULTINAME_A => {
                        let name = self.get_index(pi, CP_STRING, c.u32()?)?;
                        o.u32(name as i64);
                        let set = self.get_index(pi, CP_NSSET, c.u32()?)?;
                        o.u32(set as i64);
                        Some((k, name, set))
                    }
                    K_RTQNAME | K_RTQNAME_A => {
                        let name = self.get_index(pi, CP_STRING, c.u32()?)?;
                        o.u32(name as i64);
                        Some((k, name, 0))
                    }
                    K_RTQNAME_L | K_RTQNAME_LA => Some((k, 0, 0)),
                    K_MULTINAME_L | K_MULTINAME_LA => {
                        let set = self.get_index(pi, CP_NSSET, c.u32()?)?;
                        o.u32(set as i64);
                        Some((k, set, 0))
                    }
                    K_TYPENAME => {
                        let name = self.get_index(pi, CP_MN, c.u32()?)?;
                        let count = c.u32()?;
                        let mut params = Vec::new();
                        for _ in 0..count.max(0) {
                            params.push(self.get_index(pi, CP_MN, c.u32()?)?);
                        }
                        o.u8(k);
                        o.u32(name as i64);
                        o.u32(count as i64);
                        for &p in &params {
                            o.u32(p as i64);
                        }
                        // MN.equals compares the name and the first parameter only.
                        Some((k, name, params.first().copied().unwrap_or(0)))
                    }
                    _ => None,
                };
                self.mn.intern(o.bytes().to_vec(), key)
            }
            _ => {
                if kind == CP_DECIMAL && !self.has_decimal {
                    return Err(Abort);
                }
                if start < 0 || end < start || end > buf.len() as i64 {
                    return Err(Abort);
                }
                let bytes = buf[start as usize..end as usize].to_vec();
                self.bytes[kind as usize].intern(bytes.clone(), Some(bytes))
            }
        };
        if j != 0 {
            self.map[j2] = new_index;
        }
        Ok(())
    }

    fn write(&self, out: &mut Vec<u8>) {
        for (k, t) in self.bytes.iter().enumerate() {
            if k as i32 != CP_DECIMAL || self.has_decimal {
                t.write(out);
            }
        }
        self.ns.write(out);
        self.nsset.write(out);
        self.mn.write(out);
    }
}

// ---------------------------------------------------------------------------------------------
// Decoder

struct Dec<'a> {
    b: &'a [u8],
    minor: i32,
    major: i32,
    pool: Pool,
    methods: Vec<i32>,
    metadata: Vec<i32>,
    instances: Vec<i32>,
    classes: Vec<i32>,
    scripts: Vec<i32>,
    bodies: Vec<i32>,
}

impl<'a> Dec<'a> {
    fn new(b: &'a [u8]) -> R<Dec<'a>> {
        let mut c = In::at(b, 0);
        let minor = c.u16()?;
        let major = c.u16()?;
        let pool = Pool::scan(&mut c, minor >= 17)?;

        let size = c.u32()?;
        let mut methods = positions(size, &c)?;
        for p in methods.iter_mut() {
            *p = c.pos as i32;
            let params = c.u32()? as i64;
            c.u32()?;
            c.skip_entries(params)?;
            c.u32()?;
            let flags = c.u8()?;
            let optional = if flags & METHOD_HAS_OPTIONAL != 0 { c.u32()? as i64 } else { 0 };
            for _ in 0..optional.max(0) {
                c.u32()?;
                c.u8()?;
            }
            if flags & METHOD_HAS_PARAM_NAMES != 0 {
                c.skip_entries(params)?;
            }
        }

        let size = c.u32()?;
        let mut metadata = positions(size, &c)?;
        for p in metadata.iter_mut() {
            *p = c.pos as i32;
            c.u32()?;
            let values = c.u32()? as i64;
            c.skip_entries(values * 2)?;
        }

        let size = c.u32()?;
        let mut instances = positions(size, &c)?;
        for p in instances.iter_mut() {
            *p = c.pos as i32;
            c.skip_entries(2)?;
            let flags = c.u8()?;
            if flags & CLASS_FLAG_PROTECTED != 0 {
                c.u32()?;
            }
            let interfaces = c.u32()? as i64;
            c.skip_entries(interfaces)?;
            c.u32()?;
            scan_traits(&mut c)?;
        }
        let mut classes = positions(size, &c)?;
        for p in classes.iter_mut() {
            *p = c.pos as i32;
            c.u32()?;
            scan_traits(&mut c)?;
        }

        let size = c.u32()?;
        let mut scripts = positions(size, &c)?;
        for p in scripts.iter_mut() {
            *p = c.pos as i32;
            c.u32()?;
            scan_traits(&mut c)?;
        }

        let size = c.u32()?;
        let mut bodies = positions(size, &c)?;
        for p in bodies.iter_mut() {
            *p = c.pos as i32;
            c.skip_entries(5)?;
            let len = c.u32()? as i64;
            c.skip(len as i32 as i64);
            let count = c.u32()? as i64;
            c.skip_entries(count * if c.minor_version() == 15 { 4 } else { 5 })?;
            scan_traits(&mut c)?;
        }

        Ok(Dec { b, minor, major, pool, methods, metadata, instances, classes, scripts, bodies })
    }
}

const METHOD_HAS_OPTIONAL: i32 = 0x08;
const METHOD_HAS_PARAM_NAMES: i32 = 0x80;
const CLASS_FLAG_SEALED: i32 = 0x01;
const CLASS_FLAG_FINAL: i32 = 0x02;
const CLASS_FLAG_INTERFACE: i32 = 0x04;
const CLASS_FLAG_PROTECTED: i32 = 0x08;
const TRAIT_FLAG_METADATA: i32 = 0x04;

fn scan_traits(c: &mut In) -> R<()> {
    let count = c.u32()? as i64;
    let mut i = 0;
    while i < count {
        c.u32()?;
        let kind = c.u8()?;
        match kind & 0x0f {
            0 | 6 => {
                c.skip_entries(2)?;
                if c.u32()? > 0 {
                    c.u8()?;
                }
            }
            1..=5 => c.skip_entries(2)?,
            _ => {} // ASC prints "invalid trait type" and carries on
        }
        if (kind >> 4) & TRAIT_FLAG_METADATA != 0 {
            let n = c.u32()? as i64;
            c.skip_entries(n)?;
        }
        i += 1;
    }
    Ok(())
}

fn table_get(t: &[i32], index: i32) -> R<i64> {
    if index < 0 || index as usize >= t.len() {
        return Err(Abort);
    }
    Ok(t[index as usize] as i64)
}

/// `Decoder.Traits.decodeMetaData`.
fn decode_metadata(c: &mut In, kind: i32) -> R<Option<Vec<i32>>> {
    if (kind >> 4) & TRAIT_FLAG_METADATA == 0 {
        return Ok(None);
    }
    let len = c.u32()?;
    if len <= 0 {
        return Ok(None);
    }
    let mut md = Vec::new();
    for _ in 0..len {
        md.push(c.u32()?);
    }
    Ok(Some(md))
}

// ---------------------------------------------------------------------------------------------
// Encoder

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cur {
    None,
    Class,
    Script,
    Body,
}

/// `Encoder.ByteArrayPool2`: metadata entries, shared by equal bytes, and the map from
/// (block, old index) to the new zero-based index.
#[derive(Default)]
struct MetaPool {
    table: Table<Vec<u8>>,
    sizes: Vec<i64>,
    indexes: HashMap<i64, i32>,
}

impl MetaPool {
    fn calc(&self, pi: usize, old: i32) -> i64 {
        self.sizes[..pi].iter().sum::<i64>() + old as i64
    }
}

const W: i32 = 8;

struct Enc<'p> {
    major: i32,
    minor: i32,
    pi: usize,
    opcode_pass: i32,
    ex_pass: i32,
    disable_debugging: bool,
    remove_metadata: bool,
    peephole: bool,
    keep_metadata: Vec<Vec<u16>>,
    hist: History<'p>,
    method_info: Out,
    method_sizes: Vec<i64>,
    metadata: MetaPool,
    class_info: Out,
    class_sizes: Vec<i64>,
    script_info: Out,
    method_bodies: Out,
    opcodes: Out,
    offsets: HashMap<i32, i32>,
    exceptions: Out,
    current: Cur,
    window: [i32; W as usize],
    window_size: i32,
    head: i32,
}

/// `BytecodeBuffer2.getIndex`: the old index shifted past the earlier blocks' entries.
fn shifted(sizes: &[i64], pi: usize, old: i32) -> i64 {
    sizes[..pi].iter().sum::<i64>() + old as i64
}

impl<'p> Enc<'p> {
    fn new(major: i32, minor: i32, decs: &'p [Dec<'p>]) -> Enc<'p> {
        // ConstantPool.merge
        let has_decimal = decs.iter().any(|d| !d.pool.pos[CP_DECIMAL as usize].is_empty());
        let hist = History::new(decs.iter().map(|d| (d.b, &d.pool)).collect(), has_decimal);
        Enc {
            major,
            minor,
            pi: 0,
            opcode_pass: 0,
            ex_pass: 0,
            disable_debugging: false,
            remove_metadata: false,
            peephole: false,
            keep_metadata: Vec::new(),
            hist,
            method_info: Out::default(),
            method_sizes: Vec::new(),
            metadata: MetaPool::default(),
            class_info: Out::default(),
            class_sizes: Vec::new(),
            script_info: Out::default(),
            method_bodies: Out::default(),
            opcodes: Out::default(),
            offsets: HashMap::new(),
            exceptions: Out::default(),
            current: Cur::None,
            window: [0; W as usize],
            window_size: 0,
            head: 0,
        }
    }

    fn configure(&mut self, decs: &[Dec]) {
        self.method_sizes = decs.iter().map(|d| d.methods.len() as i64).collect();
        self.method_info.u32(self.method_sizes.iter().sum());
        self.metadata.sizes = decs.iter().map(|d| d.metadata.len() as i64).collect();
        self.class_sizes = decs.iter().map(|d| d.classes.len() as i64).collect();
        self.class_info.u32(self.class_sizes.iter().sum());
        self.script_info.u32(decs.iter().map(|d| d.scripts.len() as i64).sum());
        self.method_bodies.u32(decs.iter().map(|d| d.bodies.len() as i64).sum());
    }

    /// The phases of `Optimizer.merge`.
    fn run(&mut self, decs: &[Dec]) -> R<()> {
        for (i, d) in decs.iter().enumerate() {
            self.pi = i;
            for j in 0..d.methods.len() {
                self.decode_method_info(d, j)?;
            }
        }
        for (i, d) in decs.iter().enumerate() {
            self.pi = i;
            for j in 0..d.metadata.len() {
                self.decode_metadata_info(d, j)?;
            }
        }
        for (i, d) in decs.iter().enumerate() {
            self.pi = i;
            for j in 0..d.classes.len() {
                self.decode_instance(d, j)?;
            }
        }
        for (i, d) in decs.iter().enumerate() {
            self.pi = i;
            for j in 0..d.classes.len() {
                self.decode_class(d, j)?;
            }
        }
        for (i, d) in decs.iter().enumerate() {
            self.pi = i;
            for j in 0..d.scripts.len() {
                self.decode_script(d, j)?;
            }
        }
        for (i, d) in decs.iter().enumerate() {
            self.pi = i;
            for j in 0..d.bodies.len() {
                self.decode_body(d, j)?;
            }
        }
        Ok(())
    }

    fn to_abc(&self) -> Vec<u8> {
        let mut out = vec![self.minor as u8, (self.minor >> 8) as u8, self.major as u8, (self.major >> 8) as u8];
        self.hist.write(&mut out);
        out.extend_from_slice(self.method_info.bytes());
        // ByteArrayPool2.writeTo: the count is the number of entries.
        let mut o = Out::default();
        o.u32(self.metadata.table.entries.len() as i64);
        out.extend_from_slice(o.bytes());
        for e in &self.metadata.table.entries {
            out.extend_from_slice(e);
        }
        out.extend_from_slice(self.class_info.bytes());
        out.extend_from_slice(self.script_info.bytes());
        out.extend_from_slice(self.method_bodies.bytes());
        out
    }

    fn idx(&mut self, kind: i32, index: i32) -> R<i64> {
        Ok(self.hist.get_index(self.pi, kind, index)? as i64)
    }

    fn mn(&mut self, index: i32) -> R<i64> {
        self.idx(CP_MN, index)
    }

    fn method_index(&self, old: i32) -> i64 {
        shifted(&self.method_sizes, self.pi, old)
    }

    fn class_index(&self, old: i32) -> i64 {
        shifted(&self.class_sizes, self.pi, old)
    }

    fn value_index(&mut self, vk: i32, value: i32) -> R<i64> {
        match vk {
            0 | K_FALSE | K_TRUE | K_NULL => Ok(value as i64),
            _ => self.idx(value_pool_kind(vk), value),
        }
    }

    fn cur(&mut self) -> R<&mut Out> {
        match self.current {
            Cur::None => Err(Abort),
            Cur::Class => Ok(&mut self.class_info),
            Cur::Script => Ok(&mut self.script_info),
            Cur::Body => Ok(&mut self.method_bodies),
        }
    }

    // --- method info, metadata, classes, scripts ---

    fn decode_method_info(&mut self, d: &Dec, j: usize) -> R<()> {
        let mut c = In::at(d.b, d.methods[j] as i64);
        let param_count = c.u32()?;
        let return_type = c.u32()?;
        let mut param_types = None;
        if param_count > 0 {
            let mut v = Vec::new();
            for _ in 0..param_count {
                v.push(c.u32()?);
            }
            param_types = Some(v);
        }
        let native_name = c.u32()?;
        let flags = c.u8()?;
        let optional = if flags & METHOD_HAS_OPTIONAL != 0 { c.u32()? } else { 0 };
        let mut values = None;
        if optional > 0 {
            let mut v = Vec::new();
            for _ in 0..optional {
                let value = c.u32()?;
                v.push((value, c.u8()?));
            }
            values = Some(v);
        }
        let mut has_param_names = false;
        let names = if flags & METHOD_HAS_PARAM_NAMES != 0 { param_count } else { 0 };
        if names > 0 {
            for _ in 0..names {
                c.u32()?;
            }
            has_param_names = true;
        }

        // Encoder.methodInfo
        let params = param_types.as_deref().unwrap_or(&[]);
        self.method_info.u32(params.len() as i64);
        let r = self.mn(return_type)?;
        self.method_info.u32(r);
        for &p in params {
            let p = self.mn(p)?;
            self.method_info.u32(p);
        }
        let name = if self.disable_debugging { 0 } else { self.idx(CP_STRING, native_name)? };
        self.method_info.u32(name);
        let mut flags = flags;
        if self.disable_debugging {
            flags &= !METHOD_HAS_PARAM_NAMES;
        }
        self.method_info.u8(flags);
        if flags & METHOD_HAS_OPTIONAL != 0 {
            self.method_info.u32(values.as_ref().map_or(0, |v| v.len() as i64));
        }
        for &(value, kind) in values.as_deref().unwrap_or(&[]) {
            let ni = self.value_index(kind, value)?;
            self.method_info.u32(ni);
            self.method_info.u8(kind);
        }
        if flags & METHOD_HAS_PARAM_NAMES != 0 && has_param_names {
            // Encoder writes the return type's index as a string, once per parameter name.
            for _ in 0..names {
                let ni = self.idx(CP_STRING, return_type)?;
                self.method_info.u32(ni);
            }
        }
        Ok(())
    }

    fn decode_metadata_info(&mut self, d: &Dec, j: usize) -> R<()> {
        let mut c = In::at(d.b, d.metadata[j] as i64);
        let name = c.u32()?;
        let count = c.u32()?;
        let mut keys = Vec::new();
        let mut values = Vec::new();
        if count > 0 {
            for _ in 0..count {
                keys.push(c.u32()?);
            }
            for _ in 0..count {
                values.push(c.u32()?);
            }
        }

        // Encoder.metadataInfo: the name is read from the block's own pool first.
        let s = pool_string(d, name)?;
        if self.remove_metadata && !s.is_some_and(|s| self.keep_metadata.contains(&s)) {
            return Ok(());
        }
        let mut b = Out::default();
        let ni = self.idx(CP_STRING, name)?;
        b.u32(ni);
        b.u32(keys.len() as i64);
        for &k in &keys {
            let ni = self.idx(CP_STRING, k)?;
            b.u32(ni);
        }
        for &v in &values {
            let ni = self.idx(CP_STRING, v)?;
            b.u32(ni);
        }
        let bytes = b.bytes().to_vec();
        let index = self.metadata.table.intern(bytes.clone(), Some(bytes));
        let key = self.metadata.calc(self.pi, j as i32);
        self.metadata.indexes.insert(key, index - 1);
        Ok(())
    }

    fn decode_instance(&mut self, d: &Dec, j: usize) -> R<()> {
        let mut c = In::at(d.b, d.instances[j] as i64);
        let name = c.u32()?;
        let super_name = c.u32()?;
        let flags = c.u8()?;
        let protected_ns = if flags & CLASS_FLAG_PROTECTED != 0 { c.u32()? } else { 0 };
        let count = c.u32()?;
        if count < 0 {
            return Err(Abort); // new int[negative]
        }
        let mut interfaces = Vec::new();
        for _ in 0..count {
            interfaces.push(c.u32()?);
        }
        let iinit = c.u32()?;

        // Encoder.startInstance
        let v = self.mn(name)?;
        self.class_info.u32(v);
        let v = self.mn(super_name)?;
        self.class_info.u32(v);
        let mut f = 0;
        if flags & CLASS_FLAG_FINAL != 0 {
            f |= CLASS_FLAG_FINAL;
        }
        if flags & CLASS_FLAG_SEALED != 0 {
            f |= CLASS_FLAG_SEALED;
        }
        if flags & CLASS_FLAG_INTERFACE != 0 {
            f |= CLASS_FLAG_INTERFACE;
        }
        if protected_ns != 0 {
            f |= CLASS_FLAG_PROTECTED;
        }
        self.class_info.u8(f);
        if protected_ns != 0 {
            let v = self.idx(CP_NS, protected_ns)?;
            self.class_info.u32(v);
        }
        self.class_info.u32(interfaces.len() as i64);
        for &i in &interfaces {
            let v = self.mn(i)?;
            self.class_info.u32(v);
        }
        let v = self.method_index(iinit);
        self.class_info.u32(v);
        self.current = Cur::Class;
        self.decode_traits(&mut c)?;
        self.current = Cur::None;
        Ok(())
    }

    fn decode_class(&mut self, d: &Dec, j: usize) -> R<()> {
        let mut c = In::at(d.b, d.classes[j] as i64);
        let cinit = c.u32()?;
        let v = self.method_index(cinit);
        self.class_info.u32(v);
        self.current = Cur::Class;
        self.decode_traits(&mut c)?;
        self.current = Cur::None;
        Ok(())
    }

    fn decode_script(&mut self, d: &Dec, j: usize) -> R<()> {
        let mut c = In::at(d.b, d.scripts[j] as i64);
        let init = c.u32()?;
        let v = self.method_index(init);
        self.script_info.u32(v);
        self.current = Cur::Script;
        self.decode_traits(&mut c)?;
        self.current = Cur::None;
        Ok(())
    }

    // --- traits ---

    fn decode_traits(&mut self, c: &mut In) -> R<()> {
        let count = c.u32()?;
        self.cur()?.u32(count as i64);
        for _ in 0..count.max(0) {
            let name = c.u32()?;
            let kind = c.u8()?;
            match kind & 0x0f {
                0 | 6 => {
                    let slot = c.u32()?;
                    let ty = c.u32()?;
                    let value = c.u32()?;
                    let vk = if value != 0 { c.u8()? } else { 0 };
                    let md = decode_metadata(c, kind)?;
                    self.slot_trait(kind, name, slot, ty, value, vk, md.as_deref())?;
                }
                1..=3 => {
                    let disp = c.u32()?;
                    let method = c.u32()?;
                    let md = decode_metadata(c, kind)?;
                    let v = self.method_index(method);
                    self.trait_common(kind, name, md.as_deref(), disp as i64, v)?;
                }
                4 => {
                    let slot = c.u32()?;
                    let class = c.u32()?;
                    let md = decode_metadata(c, kind)?;
                    let v = self.class_index(class);
                    self.trait_common(kind, name, md.as_deref(), slot as i64, v)?;
                }
                5 => {
                    let slot = c.u32()?;
                    let method = c.u32()?;
                    let md = decode_metadata(c, kind)?;
                    let v = self.method_index(method);
                    self.trait_common(kind, name, md.as_deref(), slot as i64, v)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// `Encoder.trimMetadata`: the entries that survived, renumbered.
    fn trim_metadata(&self, md: Option<&[i32]>) -> Vec<i32> {
        md.unwrap_or(&[]).iter().filter_map(|&m| self.metadata.indexes.get(&self.metadata.calc(self.pi, m)).copied()).collect()
    }

    /// The name, the trait kind (without the metadata flag when no metadata is left) and the
    /// trimmed metadata.
    fn trait_head(&mut self, kind: i32, name: i32, md: Option<&[i32]>) -> R<(i32, Vec<i32>)> {
        let v = self.mn(name)?;
        self.cur()?.u32(v);
        let md = self.trim_metadata(md);
        let mut kind = kind;
        if (kind >> 4) & TRAIT_FLAG_METADATA != 0 && md.is_empty() {
            kind &= !(TRAIT_FLAG_METADATA << 4);
        }
        self.cur()?.u8(kind);
        Ok((kind, md))
    }

    fn encode_metadata(&mut self, kind: i32, md: &[i32]) -> R<()> {
        if (kind >> 4) & TRAIT_FLAG_METADATA != 0 {
            let out = self.cur()?;
            out.u32(md.len() as i64);
            for &m in md {
                out.u32(m as i64);
            }
        }
        Ok(())
    }

    /// Method, getter, setter, class and function traits: two numbers after the kind.
    fn trait_common(&mut self, kind: i32, name: i32, md: Option<&[i32]>, a: i64, b: i64) -> R<()> {
        let (kind, md) = self.trait_head(kind, name, md)?;
        let out = self.cur()?;
        out.u32(a);
        out.u32(b);
        self.encode_metadata(kind, &md)
    }

    #[allow(clippy::too_many_arguments)]
    fn slot_trait(&mut self, kind: i32, name: i32, slot: i32, ty: i32, value: i32, vk: i32, md: Option<&[i32]>) -> R<()> {
        let (kind, md) = self.trait_head(kind, name, md)?;
        self.cur()?.u32(slot as i64);
        let t = self.mn(ty)?;
        self.cur()?.u32(t);
        let ni = self.value_index(vk, value)?;
        let out = self.cur()?;
        out.u32(ni);
        if value != 0 {
            out.u8(vk);
        }
        self.encode_metadata(kind, &md)
    }

    // --- method bodies ---

    fn decode_body(&mut self, d: &Dec, j: usize) -> R<()> {
        let mut c = In::at(d.b, d.bodies[j] as i64);
        let method = c.u32()?;
        let max_stack = c.u32()?;
        let max_regs = c.u32()?;
        let scope_depth = c.u32()?;
        let max_scope = c.u32()?;
        let code_len = c.u32()? as i64;
        let code_start = c.pos;
        c.skip(code_len as i32 as i64);

        // startMethodBody
        let v = self.method_index(method);
        self.method_bodies.u32(v);
        self.method_bodies.u32(max_stack as i64);
        self.method_bodies.u32(max_regs as i64);
        self.method_bodies.u32(scope_depth as i64);
        self.method_bodies.u32(max_scope as i64);
        self.current = Cur::Body;
        self.opcode_pass = 1;
        self.ex_pass = 1;

        let ex_pos = c.pos;
        let mut targets = HashSet::new();
        for _ in 0..2 {
            targets.clear();
            c.pos = ex_pos;
            let ex_count = c.u32()?;
            if self.ex_pass == 2 {
                self.exceptions.u32(ex_count as i64);
            }
            let has_names = c.minor_version() != 15;
            for _ in 0..ex_count.max(0) {
                let start = code_start + c.u32()? as i64;
                let end = code_start + c.u32()? as i64;
                let target = code_start + c.u32()? as i64;
                let ty = c.u32()?;
                let name = if has_names { c.u32()? } else { 0 };
                targets.insert(start as i32);
                targets.insert(end as i32);
                targets.insert(target as i32);
                if self.ex_pass == 2 {
                    for p in [start, end, target] {
                        let v = self.offset_of(p as i32);
                        self.exceptions.u32(v);
                    }
                    let v = self.mn(ty)?;
                    self.exceptions.u32(v);
                    if self.minor != 15 {
                        let v = self.mn(name)?;
                        self.exceptions.u32(v);
                    }
                }
            }
            self.decode_ops(d.b, code_start, code_len, &mut targets)?;
            // endOpcodes
            if self.opcode_pass == 1 {
                self.opcode_pass = 2;
            } else if self.opcode_pass == 2 {
                self.method_bodies.u32(self.opcodes.size as i64);
                for &b in self.opcodes.bytes() {
                    self.method_bodies.put(b);
                }
            }
            // endExceptions
            if self.ex_pass == 1 {
                self.ex_pass = 2;
            } else if self.ex_pass == 2 {
                for &b in self.exceptions.bytes() {
                    self.method_bodies.put(b);
                }
            }
        }
        self.decode_traits(&mut c)?;
        // endMethodBody
        self.current = Cur::None;
        self.opcodes.clear();
        self.offsets.clear();
        self.exceptions.clear();
        Ok(())
    }

    /// `BytecodeBuffer3.getOffset` (0 when the old offset was never mapped).
    fn offset_of(&self, old: i32) -> i64 {
        self.offsets.get(&old).copied().unwrap_or(0) as i64
    }

    fn map_offsets(&mut self, old: i32) {
        self.offsets.insert(old, self.opcodes.size as i32);
    }

    /// `BytecodeBuffer3.updateOffset(offset)` for a branch whose operand ends at `pos`.
    fn update_offset(&mut self, target: i32, pos: i32) -> R<()> {
        if let (Some(&i), Some(&p)) = (self.offsets.get(&target), self.offsets.get(&pos)) {
            self.opcodes.set_s24(p - 3, i - p)?;
        }
        Ok(())
    }

    // --- the peephole window ---

    fn clear_window(&mut self) {
        self.window = [0; W as usize];
        self.window_size = 0;
    }

    fn slot(&self, i: i32) -> usize {
        ((self.head - i) & (W - 1)) as usize
    }

    fn beginop(&mut self, op: i32) {
        self.window[self.head as usize] = self.opcodes.size as i32;
        self.head = (self.head + 1) & (W - 1);
        if self.window_size < 8 {
            self.window_size += 1;
        }
        self.opcodes.u8(op);
    }

    fn opat(&self, i: i32) -> i32 {
        if self.peephole && i <= self.window_size {
            let ip = self.window[self.slot(i)];
            if (ip as usize) < self.opcodes.size {
                return self.opcodes.get(ip as usize);
            }
        }
        0
    }

    fn set_opcode_at(&mut self, i: i32, op: i32) {
        if i <= self.window_size {
            let ip = self.window[self.slot(i)];
            if (ip as usize) < self.opcodes.size {
                self.opcodes.set(ip as usize, op as u8);
            }
        }
    }

    fn read_byte_at(&self, i: i32) -> i32 {
        if i <= self.window_size {
            let ip = 1 + self.window[self.slot(i)];
            return self.opcodes.get(ip as usize) as u8 as i8 as i32;
        }
        0
    }

    fn read_int_at(&self, i: i32) -> i32 {
        if i <= self.window_size {
            let ip = 1 + self.window[self.slot(i)];
            return self.opcodes.get_u32(ip as usize);
        }
        0
    }

    fn rewind(&mut self, i: i32) {
        let to = self.slot(i);
        let ip = self.window[to] as usize;
        let end = self.opcodes.size;
        self.opcodes.delete(end - ip);
        self.head = to as i32;
        self.window_size -= i;
    }

    // --- opcodes ---

    fn p1(&self) -> bool {
        self.opcode_pass == 1
    }

    fn op(&mut self, op: i32) {
        if self.p1() {
            self.beginop(op);
        }
    }

    fn op_u32(&mut self, op: i32, v: i32) {
        if self.p1() {
            self.beginop(op);
            self.opcodes.u32(v as i64);
        }
    }

    fn op_u32_u32(&mut self, op: i32, a: i64, b: i64) {
        if self.p1() {
            self.beginop(op);
            self.opcodes.u32(a);
            self.opcodes.u32(b);
        }
    }

    fn op_pool(&mut self, op: i32, kind: i32, index: i32) -> R<()> {
        if self.p1() {
            self.beginop(op);
            let v = self.idx(kind, index)?;
            self.opcodes.u32(v);
        }
        Ok(())
    }

    fn op_mn_argc(&mut self, op: i32, index: i32, argc: i32) -> R<()> {
        if self.p1() {
            self.beginop(op);
            let v = self.mn(index)?;
            self.opcodes.u32(v);
            self.opcodes.u32(argc as i64);
        }
        Ok(())
    }

    /// An op that drops a preceding `coerce_a` first.
    fn after_coerce_a(&mut self) {
        if self.opat(1) == OP_coerce_a {
            self.rewind(1);
        }
    }

    fn branch(&mut self, op: i32, offset: i32, pos: i32) -> R<()> {
        if self.opcode_pass == 1 {
            self.beginop(op);
            self.opcodes.s24(offset);
            self.map_offsets(pos);
        } else if self.opcode_pass == 2 {
            self.update_offset(pos + offset, pos)?;
        }
        Ok(())
    }

    fn op_iftrue(&mut self, offset: i32, pos: i32) -> R<()> {
        if self.opcode_pass == 1 {
            if self.opat(1) == OP_convert_b {
                self.rewind(1);
            }
            if self.opat(1) == OP_pushtrue {
                self.rewind(1);
                return self.branch(OP_jump, offset, pos);
            }
        }
        self.branch(OP_iftrue, offset, pos)
    }

    fn op_iffalse(&mut self, offset: i32, pos: i32) -> R<()> {
        if self.opcode_pass == 1 {
            if self.opat(1) == OP_convert_b {
                self.rewind(1);
            }
            if self.opat(2) == OP_strictequals && self.opat(1) == OP_not {
                self.rewind(2);
                return self.branch(OP_ifstricteq, offset, pos);
            }
            if self.opat(2) == OP_equals && self.opat(1) == OP_not {
                self.rewind(2);
                return self.branch(OP_ifeq, offset, pos);
            }
            if self.opat(1) == OP_not {
                self.rewind(1);
                return self.op_iftrue(offset, pos);
            }
            if self.opat(1) == OP_pushfalse {
                self.rewind(1);
                return self.branch(OP_jump, offset, pos);
            }
        }
        self.branch(OP_iffalse, offset, pos)
    }

    fn op_pushbyte(&mut self, n: i32) {
        if self.p1() {
            if (self.opat(1) == OP_pushbyte && self.read_byte_at(1) == n)
                || (self.opat(1) == OP_dup && self.opat(2) == OP_pushbyte && self.read_byte_at(2) == n)
            {
                self.beginop(OP_dup);
                return;
            }
            self.beginop(OP_pushbyte);
            self.opcodes.u8(n);
        }
    }

    /// `setlocal` and `setlocal1..3`: `getlocal x; increment[_i]; setlocal x` becomes
    /// `inclocal[_i] x`. `get` is `None` for the `setlocal <index>` form.
    fn op_setlocal(&mut self, index: i32, short: Option<i32>) {
        if !self.p1() {
            return;
        }
        let same = match short {
            Some(get) => self.opat(2) == get,
            None => self.opat(2) == OP_getlocal && self.read_int_at(2) == index,
        };
        if same && self.opat(1) == OP_increment_i {
            self.rewind(2);
            self.op_u32(OP_inclocal_i, index);
            return;
        }
        let same = match short {
            Some(get) => self.opat(2) == get,
            None => self.opat(2) == OP_getlocal && self.read_int_at(2) == index,
        };
        if same && self.opat(1) == OP_increment {
            self.rewind(2);
            self.op_u32(OP_inclocal, index);
            return;
        }
        match short {
            Some(_) => self.beginop(match index {
                1 => OP_setlocal1,
                2 => OP_setlocal2,
                _ => OP_setlocal3,
            }),
            None => {
                self.beginop(OP_setlocal);
                self.opcodes.u32(index as i64);
            }
        }
    }

    /// An op dropped when the previous op is one of `redundant_after`.
    fn op_unless_after(&mut self, op: i32, redundant_after: &[i32]) {
        if self.p1() {
            if redundant_after.contains(&self.opat(1)) {
                return;
            }
            self.beginop(op);
        }
    }

    /// `convert_s` and `coerce_s`.
    fn op_to_string(&mut self, op: i32) {
        if self.p1() {
            if op == OP_convert_s {
                self.after_coerce_a();
            }
            if matches!(self.opat(1), OP_coerce_s | OP_convert_s | OP_pushstring | OP_typeof) {
                return;
            }
            if self.opat(2) == OP_pushstring && self.opat(1) == OP_add {
                return;
            }
            self.beginop(op);
        }
    }

    /// `Decoder.Opcodes.decode` driving the encoder.
    fn decode_ops(&mut self, b: &[u8], start: i64, length: i64, targets: &mut HashSet<i32>) -> R<()> {
        let mut c = In::at(b, start);
        let end = start + length;
        while c.pos < end {
            let pos = c.pos as i32;
            let opcode = c.u8()?;
            if opcode == OP_label {
                targets.insert(pos);
            }
            if targets.contains(&pos) && self.p1() {
                self.map_offsets(pos);
                self.clear_window();
            }
            match opcode {
                OP_ifnlt | OP_ifnle | OP_ifngt | OP_ifnge | OP_jump | OP_iftrue | OP_iffalse | OP_ifeq | OP_ifne | OP_ifstricteq | OP_ifstrictne
                | OP_iflt | OP_ifle | OP_ifgt | OP_ifge => {
                    let offset = c.s24()?;
                    let p = c.pos as i32;
                    targets.insert(offset.wrapping_add(p));
                    match opcode {
                        OP_iftrue => self.op_iftrue(offset, p)?,
                        OP_iffalse => self.op_iffalse(offset, p)?,
                        _ => self.branch(opcode, offset, p)?,
                    }
                }
                OP_lookupswitch => {
                    let op_pos = c.pos as i32 - 1;
                    let default = c.s24()?;
                    targets.insert(default.wrapping_add(op_pos));
                    let size_1 = c.u32()?;
                    let n = size_1.wrapping_add(1);
                    if n < 0 {
                        return Err(Abort);
                    }
                    let table_pos = c.pos as i32;
                    let mut cases = Vec::new();
                    for _ in 0..n {
                        let o = c.s24()?;
                        targets.insert(o.wrapping_add(op_pos));
                        cases.push(o);
                    }
                    self.op_lookupswitch(default, &cases, op_pos, table_pos)?;
                }

                // no operands, no peephole
                OP_pushscope | OP_newactivation | OP_deldescendants | OP_getglobalscope | OP_getlocal0 | OP_getlocal1 | OP_getlocal2
                | OP_getlocal3 | OP_setlocal0 | OP_returnvoid | OP_nop | OP_bkpt | OP_timestamp | OP_pushnull | OP_pushundefined | OP_pushtrue
                | OP_pushfalse | OP_pushnan | OP_pushdnan | OP_dup | OP_swap | OP_esc_xelem | OP_esc_xattr | OP_checkfilter | OP_convert_d
                | OP_convert_o | OP_convert_m | OP_negate | OP_negate_i | OP_increment | OP_increment_i | OP_label | OP_decrement
                | OP_decrement_i | OP_typeof | OP_not | OP_bitnot | OP_add_i | OP_multiply | OP_multiply_i | OP_divide | OP_modulo | OP_lshift
                | OP_rshift | OP_urshift | OP_bitand | OP_bitor | OP_bitxor | OP_equals | OP_strictequals | OP_lessthan | OP_lessequals
                | OP_greaterthan | OP_greaterequals | OP_nextname | OP_nextvalue | OP_hasnext | OP_coerce_b | OP_coerce_o | OP_istypelate
                | OP_pushwith | OP_popscope | OP_convert_u | OP_throw | OP_instanceof | OP_in | OP_dxnslate | OP_astypelate | OP_li8 | OP_li16
                | OP_li32 | OP_lf32 | OP_lf64 | OP_si8 | OP_si16 | OP_si32 | OP_sf32 | OP_sf64 | OP_sxi1 | OP_sxi8 | OP_sxi16 => self.op(opcode),
                OP_bkptline => {
                    c.u32()?;
                    self.op(OP_bkptline);
                }

                // no operands, peephole
                OP_returnvalue => {
                    if self.p1() {
                        self.after_coerce_a();
                        if self.opat(1) == OP_pushundefined {
                            self.rewind(1);
                            self.beginop(OP_returnvoid);
                        } else {
                            self.beginop(OP_returnvalue);
                        }
                    }
                }
                OP_pop => {
                    if self.p1() {
                        match self.opat(1) {
                            OP_callproperty => self.set_opcode_at(1, OP_callpropvoid),
                            OP_callsuper => self.set_opcode_at(1, OP_callsupervoid),
                            _ => self.beginop(OP_pop),
                        }
                    }
                }
                OP_convert_s | OP_coerce_s => self.op_to_string(opcode),
                OP_convert_b => self.op_unless_after(
                    OP_convert_b,
                    &[
                        OP_equals,
                        OP_strictequals,
                        OP_not,
                        OP_greaterthan,
                        OP_lessthan,
                        OP_greaterequals,
                        OP_lessequals,
                        OP_istype,
                        OP_istypelate,
                        OP_instanceof,
                        OP_deleteproperty,
                        OP_in,
                        OP_convert_b,
                        OP_pushtrue,
                        OP_pushfalse,
                    ],
                ),
                OP_add => {
                    if self.p1() {
                        self.after_coerce_a();
                        self.beginop(OP_add);
                    }
                }
                OP_subtract => {
                    if self.p1() {
                        if self.opat(1) == OP_pushbyte && self.read_byte_at(1) == 1 {
                            self.rewind(1);
                            self.beginop(OP_decrement);
                        } else {
                            self.beginop(OP_subtract);
                        }
                    }
                }
                OP_subtract_i => {
                    if self.p1() {
                        if self.opat(1) == OP_pushbyte && self.read_int_at(1) == 1 {
                            self.rewind(1);
                            self.beginop(OP_decrement_i);
                        } else {
                            self.beginop(OP_subtract_i);
                        }
                    }
                }
                OP_setlocal1 | OP_setlocal2 | OP_setlocal3 => {
                    let i = opcode - OP_setlocal0;
                    self.op_setlocal(i, Some(OP_getlocal0 + i));
                }
                OP_coerce_a => self.op_unless_after(OP_coerce_a, &[OP_coerce_a]),
                OP_coerce_i => self.op_unless_after(
                    OP_coerce_i,
                    &[
                        OP_coerce_i,
                        OP_convert_i,
                        OP_increment_i,
                        OP_decrement_i,
                        OP_pushbyte,
                        OP_pushshort,
                        OP_pushint,
                        OP_bitand,
                        OP_bitor,
                        OP_bitxor,
                        OP_lshift,
                        OP_rshift,
                        OP_add_i,
                        OP_subtract_i,
                        OP_multiply_i,
                        OP_bitnot,
                    ],
                ),
                OP_coerce_u => self.op_unless_after(OP_coerce_u, &[OP_coerce_u, OP_convert_u, OP_urshift]),
                OP_coerce_d => self.op_unless_after(
                    OP_coerce_d,
                    &[
                        OP_subtract,
                        OP_multiply,
                        OP_divide,
                        OP_modulo,
                        OP_increment,
                        OP_decrement,
                        OP_inclocal,
                        OP_declocal,
                        OP_coerce_d,
                        OP_convert_d,
                    ],
                ),
                OP_convert_i => self.op_unless_after(
                    OP_convert_i,
                    &[
                        OP_convert_i,
                        OP_coerce_i,
                        OP_bitand,
                        OP_bitor,
                        OP_bitxor,
                        OP_lshift,
                        OP_rshift,
                        OP_add_i,
                        OP_subtract_i,
                        OP_increment_i,
                        OP_decrement_i,
                        OP_multiply_i,
                        OP_pushbyte,
                        OP_pushshort,
                        OP_pushint,
                    ],
                ),

                OP_getlocal => {
                    // Legacy 5.5 Encoder (not the Flex SDK's): `setlocal x; getlocal x` becomes
                    // `dup; setlocal x`.
                    let v = c.u32()?;
                    if self.p1() {
                        if self.opat(1) == OP_setlocal && self.read_int_at(1) == v {
                            self.rewind(1);
                            self.beginop(OP_dup);
                            self.op_setlocal(v, None);
                        } else {
                            self.op_u32(OP_getlocal, v);
                        }
                    }
                }

                // one raw number
                OP_negate_p | OP_increment_p | OP_inclocal | OP_inclocal_i | OP_decrement_p | OP_declocal | OP_declocal_i | OP_multiply_p
                | OP_divide_p | OP_modulo_p | OP_newarray | OP_setslot | OP_getslot | OP_getglobalslot | OP_call | OP_construct | OP_applytype
                | OP_constructsuper | OP_newcatch | OP_pushuninitialized => {
                    let v = c.u32()?;
                    self.op_u32(opcode, v);
                }
                OP_convert_m_p => {
                    let v = c.u32()?;
                    self.op_u32(OP_convert_m, v);
                }
                OP_inclocal_p | OP_declocal_p | OP_hasnext2 => {
                    let a = c.u32()?;
                    let b = c.u32()?;
                    self.op_u32_u32(opcode, a as i64, b as i64);
                }
                OP_kill => {
                    let v = c.u32()?;
                    if self.p1() && !matches!(self.opat(1), OP_returnvalue | OP_returnvoid) {
                        self.beginop(OP_kill);
                        self.opcodes.u32(v as i64);
                    }
                }
                OP_setlocal => {
                    let v = c.u32()?;
                    self.op_setlocal(v, None);
                }
                OP_add_p | OP_setglobalslot => {
                    let v = c.u32()?;
                    if self.p1() {
                        self.after_coerce_a();
                    }
                    self.op_u32(opcode, v);
                }
                OP_subtract_p => {
                    let v = c.u32()?;
                    if self.p1() {
                        if self.opat(1) == OP_pushbyte && self.read_byte_at(1) == 1 {
                            self.rewind(1);
                            self.op_u32(OP_decrement_p, v);
                        } else {
                            self.op_u32(OP_subtract_p, v);
                        }
                    }
                }
                OP_newobject => {
                    let v = c.u32()?;
                    if self.p1() {
                        if self.opat(1) == OP_coerce_a && v >= 1 {
                            self.rewind(1);
                        }
                        self.op_u32(OP_newobject, v);
                    }
                }
                OP_pushshort => {
                    let n = c.u32()?;
                    if self.p1() {
                        if self.peephole && (-128..=127).contains(&n) {
                            self.op_pushbyte(n);
                        } else {
                            self.op_u32(OP_pushshort, n);
                        }
                    }
                }
                OP_pushbyte => {
                    let n = c.u8()?;
                    self.op_pushbyte(n);
                }
                OP_getscopeobject => {
                    let n = c.u8()?;
                    if self.p1() {
                        self.beginop(OP_getscopeobject);
                        self.opcodes.u8(n);
                    }
                }

                // debug information
                OP_debugline => {
                    let line = c.u32()?;
                    if !self.disable_debugging {
                        self.op_u32(OP_debugline, line);
                    }
                }
                OP_debug => {
                    let di_local = c.u8()?;
                    let index = c.u32()?;
                    let slot = c.u8()?;
                    let line = c.u32()?;
                    if self.p1() && !self.disable_debugging {
                        self.beginop(OP_debug);
                        self.opcodes.u8(di_local);
                        let v = self.idx(CP_STRING, index)?;
                        self.opcodes.u32(v);
                        self.opcodes.u8(slot);
                        self.opcodes.u32(line as i64);
                    }
                }
                OP_debugfile => {
                    let index = c.u32()?;
                    if !self.disable_debugging {
                        self.op_pool(OP_debugfile, CP_STRING, index)?;
                    }
                }

                // constant pool operands
                OP_pushstring | OP_dxns => {
                    let i = c.u32()?;
                    self.op_pool(opcode, CP_STRING, i)?;
                }
                OP_pushnamespace => {
                    let i = c.u32()?;
                    self.op_pool(opcode, CP_NS, i)?;
                }
                OP_pushint => {
                    let i = c.u32()?;
                    self.op_pool(opcode, CP_INT, i)?;
                }
                OP_pushuint => {
                    let i = c.u32()?;
                    self.op_pool(opcode, CP_UINT, i)?;
                }
                OP_pushdouble => {
                    let i = c.u32()?;
                    self.op_pool(opcode, CP_DOUBLE, i)?;
                }
                OP_pushdecimal => {
                    let i = c.u32()?;
                    self.op_pool(opcode, CP_DECIMAL, i)?;
                }
                OP_getdescendants | OP_findpropstrict | OP_findproperty | OP_finddef | OP_getlex | OP_deleteproperty | OP_getsuper | OP_setsuper
                | OP_astype | OP_istype => {
                    let i = c.u32()?;
                    self.op_pool(opcode, CP_MN, i)?;
                }
                OP_setproperty | OP_initproperty => {
                    let i = c.u32()?;
                    if self.p1() {
                        self.after_coerce_a();
                    }
                    self.op_pool(opcode, CP_MN, i)?;
                }
                OP_getproperty => {
                    let i = c.u32()?;
                    if self.p1() {
                        if self.opat(1) == OP_findpropstrict && self.read_int_at(1) as i64 == self.mn(i)? {
                            self.rewind(1);
                            self.op_pool(OP_getlex, CP_MN, i)?;
                        } else {
                            self.op_pool(OP_getproperty, CP_MN, i)?;
                        }
                    }
                }
                OP_coerce => {
                    let i = c.u32()?;
                    if self.p1() {
                        if self.opat(1) == OP_coerce && self.read_int_at(1) as i64 == self.mn(i)? {
                            continue;
                        }
                        self.op_pool(OP_coerce, CP_MN, i)?;
                    }
                }
                OP_callproplex | OP_constructprop | OP_callsuper | OP_callsupervoid | OP_callpropvoid => {
                    let i = c.u32()?;
                    let argc = c.u32()?;
                    self.op_mn_argc(opcode, i, argc)?;
                }
                OP_callproperty => {
                    let i = c.u32()?;
                    let argc = c.u32()?;
                    if self.p1() {
                        self.after_coerce_a();
                    }
                    self.op_mn_argc(opcode, i, argc)?;
                }

                // method and class indexes
                OP_newfunction => {
                    let id = c.u32()?;
                    let v = self.method_index(id);
                    if self.p1() {
                        self.beginop(OP_newfunction);
                        self.opcodes.u32(v);
                    }
                }
                OP_newclass => {
                    let id = c.u32()?;
                    let v = self.class_index(id);
                    if self.p1() {
                        self.beginop(OP_newclass);
                        self.opcodes.u32(v);
                    }
                }
                OP_callstatic | OP_callmethod => {
                    let id = c.u32()?;
                    let argc = c.u32()?;
                    let v = self.method_index(id);
                    self.op_u32_u32(opcode, v, argc as i64);
                }

                _ => return Err(Abort), // "unknown opcode??"
            }
        }
        Ok(())
    }

    fn op_lookupswitch(&mut self, default: i32, cases: &[i32], old_pos: i32, table_pos: i32) -> R<()> {
        if self.opcode_pass == 1 {
            self.map_offsets(old_pos);
            self.beginop(OP_lookupswitch);
            self.map_offsets(old_pos + 1);
            self.opcodes.s24(default);
            self.opcodes.u32(if cases.is_empty() { 0 } else { cases.len() as i64 - 1 });
            for (i, &c) in cases.iter().enumerate() {
                self.map_offsets(table_pos + 3 * i as i32);
                self.opcodes.s24(c);
            }
        } else if self.opcode_pass == 2 {
            self.update_offset3(old_pos + 1, old_pos, old_pos.wrapping_add(default))?;
            for (i, &c) in cases.iter().enumerate() {
                self.update_offset3(table_pos + 3 * i as i32, old_pos, old_pos.wrapping_add(c))?;
            }
        }
        Ok(())
    }

    /// `BytecodeBuffer3.updateOffset(oldOffsetPos, oldPos, oldTarget)`.
    fn update_offset3(&mut self, offset_pos: i32, pos: i32, target: i32) -> R<()> {
        if let (Some(&i), Some(&p), Some(&s)) = (self.offsets.get(&target), self.offsets.get(&pos), self.offsets.get(&offset_pos)) {
            self.opcodes.set_s24(s, i - p)?;
        }
        Ok(())
    }
}

/// `ConstantPool.getString` on the block's own pool, as `Encoder.metadataInfo` calls it: index
/// 0 is Java `null`; a bad index or a string running past the block throws.
fn pool_string(d: &Dec, index: i32) -> R<Option<Vec<u16>>> {
    if index == 0 {
        return Ok(None);
    }
    let pos = table_get(&d.pool.pos[CP_STRING as usize], index)?;
    let mut c = In::at(d.b, pos);
    let len = c.u32()?;
    let start = c.pos;
    if len < 0 || start + len as i64 > d.b.len() as i64 {
        return Err(Abort);
    }
    Ok(Some(crate::java::decode_utf8(&d.b[start as usize..start as usize + len as usize])))
}

#[allow(dead_code, non_upper_case_globals)]
mod opc {
    pub const OP_bkpt: i32 = 0x01;
    pub const OP_nop: i32 = 0x02;
    pub const OP_throw: i32 = 0x03;
    pub const OP_getsuper: i32 = 0x04;
    pub const OP_setsuper: i32 = 0x05;
    pub const OP_dxns: i32 = 0x06;
    pub const OP_dxnslate: i32 = 0x07;
    pub const OP_kill: i32 = 0x08;
    pub const OP_label: i32 = 0x09;
    pub const OP_ifnlt: i32 = 0x0c;
    pub const OP_ifnle: i32 = 0x0d;
    pub const OP_ifngt: i32 = 0x0e;
    pub const OP_ifnge: i32 = 0x0f;
    pub const OP_jump: i32 = 0x10;
    pub const OP_iftrue: i32 = 0x11;
    pub const OP_iffalse: i32 = 0x12;
    pub const OP_ifeq: i32 = 0x13;
    pub const OP_ifne: i32 = 0x14;
    pub const OP_iflt: i32 = 0x15;
    pub const OP_ifle: i32 = 0x16;
    pub const OP_ifgt: i32 = 0x17;
    pub const OP_ifge: i32 = 0x18;
    pub const OP_ifstricteq: i32 = 0x19;
    pub const OP_ifstrictne: i32 = 0x1a;
    pub const OP_lookupswitch: i32 = 0x1b;
    pub const OP_pushwith: i32 = 0x1c;
    pub const OP_popscope: i32 = 0x1d;
    pub const OP_nextname: i32 = 0x1e;
    pub const OP_hasnext: i32 = 0x1f;
    pub const OP_pushnull: i32 = 0x20;
    pub const OP_pushundefined: i32 = 0x21;
    pub const OP_pushuninitialized: i32 = 0x22;
    pub const OP_nextvalue: i32 = 0x23;
    pub const OP_pushbyte: i32 = 0x24;
    pub const OP_pushshort: i32 = 0x25;
    pub const OP_pushtrue: i32 = 0x26;
    pub const OP_pushfalse: i32 = 0x27;
    pub const OP_pushnan: i32 = 0x28;
    pub const OP_pop: i32 = 0x29;
    pub const OP_dup: i32 = 0x2a;
    pub const OP_swap: i32 = 0x2b;
    pub const OP_pushstring: i32 = 0x2c;
    pub const OP_pushint: i32 = 0x2d;
    pub const OP_pushuint: i32 = 0x2e;
    pub const OP_pushdouble: i32 = 0x2f;
    pub const OP_pushscope: i32 = 0x30;
    pub const OP_pushnamespace: i32 = 0x31;
    pub const OP_hasnext2: i32 = 0x32;
    pub const OP_pushdecimal: i32 = 0x33;
    pub const OP_pushdnan: i32 = 0x34;
    pub const OP_li8: i32 = 0x35;
    pub const OP_li16: i32 = 0x36;
    pub const OP_li32: i32 = 0x37;
    pub const OP_lf32: i32 = 0x38;
    pub const OP_lf64: i32 = 0x39;
    pub const OP_si8: i32 = 0x3A;
    pub const OP_si16: i32 = 0x3B;
    pub const OP_si32: i32 = 0x3C;
    pub const OP_sf32: i32 = 0x3D;
    pub const OP_sf64: i32 = 0x3E;
    pub const OP_newfunction: i32 = 0x40;
    pub const OP_call: i32 = 0x41;
    pub const OP_construct: i32 = 0x42;
    pub const OP_callmethod: i32 = 0x43;
    pub const OP_callstatic: i32 = 0x44;
    pub const OP_callsuper: i32 = 0x45;
    pub const OP_callproperty: i32 = 0x46;
    pub const OP_returnvoid: i32 = 0x47;
    pub const OP_returnvalue: i32 = 0x48;
    pub const OP_constructsuper: i32 = 0x49;
    pub const OP_constructprop: i32 = 0x4A;
    pub const OP_callproplex: i32 = 0x4C;
    pub const OP_callsupervoid: i32 = 0x4E;
    pub const OP_callpropvoid: i32 = 0x4F;
    pub const OP_sxi1: i32 = 0x50;
    pub const OP_sxi8: i32 = 0x51;
    pub const OP_sxi16: i32 = 0x52;
    pub const OP_applytype: i32 = 0x53;
    pub const OP_newobject: i32 = 0x55;
    pub const OP_newarray: i32 = 0x56;
    pub const OP_newactivation: i32 = 0x57;
    pub const OP_newclass: i32 = 0x58;
    pub const OP_getdescendants: i32 = 0x59;
    pub const OP_newcatch: i32 = 0x5a;
    pub const OP_deldescendants: i32 = 0x5b;
    pub const OP_findpropstrict: i32 = 0x5d;
    pub const OP_findproperty: i32 = 0x5e;
    pub const OP_finddef: i32 = 0x5f;
    pub const OP_getlex: i32 = 0x60;
    pub const OP_setproperty: i32 = 0x61;
    pub const OP_getlocal: i32 = 0x62;
    pub const OP_setlocal: i32 = 0x63;
    pub const OP_getglobalscope: i32 = 0x64;
    pub const OP_getscopeobject: i32 = 0x65;
    pub const OP_getproperty: i32 = 0x66;
    pub const OP_initproperty: i32 = 0x68;
    pub const OP_deleteproperty: i32 = 0x6a;
    pub const OP_getslot: i32 = 0x6c;
    pub const OP_setslot: i32 = 0x6d;
    pub const OP_getglobalslot: i32 = 0x6e;
    pub const OP_setglobalslot: i32 = 0x6f;
    pub const OP_convert_s: i32 = 0x70;
    pub const OP_esc_xelem: i32 = 0x71;
    pub const OP_esc_xattr: i32 = 0x72;
    pub const OP_convert_i: i32 = 0x73;
    pub const OP_convert_u: i32 = 0x74;
    pub const OP_convert_d: i32 = 0x75;
    pub const OP_convert_b: i32 = 0x76;
    pub const OP_convert_o: i32 = 0x77;
    pub const OP_checkfilter: i32 = 0x78;
    pub const OP_convert_m: i32 = 0x79;
    pub const OP_convert_m_p: i32 = 0x7a;
    pub const OP_coerce: i32 = 0x80;
    pub const OP_coerce_b: i32 = 0x81;
    pub const OP_coerce_a: i32 = 0x82;
    pub const OP_coerce_i: i32 = 0x83;
    pub const OP_coerce_d: i32 = 0x84;
    pub const OP_coerce_s: i32 = 0x85;
    pub const OP_astype: i32 = 0x86;
    pub const OP_astypelate: i32 = 0x87;
    pub const OP_coerce_u: i32 = 0x88;
    pub const OP_coerce_o: i32 = 0x89;
    pub const OP_negate_p: i32 = 0x8f;
    pub const OP_negate: i32 = 0x90;
    pub const OP_increment: i32 = 0x91;
    pub const OP_inclocal: i32 = 0x92;
    pub const OP_decrement: i32 = 0x93;
    pub const OP_declocal: i32 = 0x94;
    pub const OP_typeof: i32 = 0x95;
    pub const OP_not: i32 = 0x96;
    pub const OP_bitnot: i32 = 0x97;
    pub const OP_increment_p: i32 = 0x9c;
    pub const OP_inclocal_p: i32 = 0x9d;
    pub const OP_decrement_p: i32 = 0x9e;
    pub const OP_declocal_p: i32 = 0x9f;
    pub const OP_add: i32 = 0xa0;
    pub const OP_subtract: i32 = 0xa1;
    pub const OP_multiply: i32 = 0xa2;
    pub const OP_divide: i32 = 0xa3;
    pub const OP_modulo: i32 = 0xa4;
    pub const OP_lshift: i32 = 0xa5;
    pub const OP_rshift: i32 = 0xa6;
    pub const OP_urshift: i32 = 0xa7;
    pub const OP_bitand: i32 = 0xa8;
    pub const OP_bitor: i32 = 0xa9;
    pub const OP_bitxor: i32 = 0xaa;
    pub const OP_equals: i32 = 0xab;
    pub const OP_strictequals: i32 = 0xac;
    pub const OP_lessthan: i32 = 0xad;
    pub const OP_lessequals: i32 = 0xae;
    pub const OP_greaterthan: i32 = 0xaf;
    pub const OP_greaterequals: i32 = 0xb0;
    pub const OP_instanceof: i32 = 0xb1;
    pub const OP_istype: i32 = 0xb2;
    pub const OP_istypelate: i32 = 0xb3;
    pub const OP_in: i32 = 0xb4;
    pub const OP_add_p: i32 = 0xb5;
    pub const OP_subtract_p: i32 = 0xb6;
    pub const OP_multiply_p: i32 = 0xb7;
    pub const OP_divide_p: i32 = 0xb8;
    pub const OP_modulo_p: i32 = 0xb9;
    pub const OP_increment_i: i32 = 0xc0;
    pub const OP_decrement_i: i32 = 0xc1;
    pub const OP_inclocal_i: i32 = 0xc2;
    pub const OP_declocal_i: i32 = 0xc3;
    pub const OP_negate_i: i32 = 0xc4;
    pub const OP_add_i: i32 = 0xc5;
    pub const OP_subtract_i: i32 = 0xc6;
    pub const OP_multiply_i: i32 = 0xc7;
    pub const OP_getlocal0: i32 = 0xd0;
    pub const OP_getlocal1: i32 = 0xd1;
    pub const OP_getlocal2: i32 = 0xd2;
    pub const OP_getlocal3: i32 = 0xd3;
    pub const OP_setlocal0: i32 = 0xd4;
    pub const OP_setlocal1: i32 = 0xd5;
    pub const OP_setlocal2: i32 = 0xd6;
    pub const OP_setlocal3: i32 = 0xd7;
    pub const OP_debug: i32 = 0xef;
    pub const OP_debugline: i32 = 0xf0;
    pub const OP_debugfile: i32 = 0xf1;
    pub const OP_bkptline: i32 = 0xf2;
    pub const OP_timestamp: i32 = 0xf3;
}

use opc::*;
