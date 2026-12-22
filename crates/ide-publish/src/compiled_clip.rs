//! Compiled clips: AS2 v2 components placed from their SWCs (`DOMCompiledClipItem`, whose compiled
//! movie is `bin/<swfScmHRef>`), published as legacy 5.5 publishes them.
//!
//! What legacy 5.5 does with a compiled clip's movie:
//! - It keeps the symbols reachable from the clip's root symbol (the one exported as
//!   `rootSymbolLinkageID`) through placements and button records, in the movie's order, with
//!   its own character ids. Their export names come with them, each name once in the movie;
//!   a symbol another compiled clip already brought (by export name) isn't written again.
//!   The movie's other symbols (e.g. Button's `ButtonIcon`), its frame script and its own
//!   placement are left out.
//! - The symbols' `#initclip` blocks (DoInitAction on the symbol) are kept as they are.
//! - Its classes (`__Packages.*` sprites with DoInitAction) are copied byte for byte, each
//!   class once, with the document's: their sprites have one frame, where compiled
//!   classes' have none. A class the document's own scripts compile from source (legacy 5.5
//!   has the `mx` sources) is that one instead; SplashCraft has no `mx` sources, so it always
//!   takes the clip's.
//!
//! - The classes' order and ids come from the clips' catalogs (`classProperties`, the SWC's
//!   `componentPackage`), see `ClassOrder`.
//!
//! Only the tags v2 components use are renumbered: shapes, sprites (PlaceObject2,
//! RemoveObject2), DefineButton2, DefineEditText, DefineFont2 (every compiled clip in the
//! corpus; shapes' bitmap fills aren't, as there are no bitmaps in them).

use std::collections::{HashMap, HashSet};

/// One tag of a compiled clip's movie.
#[derive(Clone, Debug)]
pub struct RawTag {
    pub code: u16,
    pub body: Vec<u8>,
}

/// A compiled clip's movie, read for publishing.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    /// The movie's top-level tags.
    pub tags: Vec<RawTag>,
    /// Export names by character id (in the movie's order, each id's names once).
    pub exports: Vec<(u16, String)>,
    /// The characters reachable from the root symbol.
    pub reach: HashSet<u16>,
    /// The root symbol's id.
    pub root: Option<u16>,
    /// Class blocks (`__Packages.*` name, DoInitAction actions) in the movie's order.
    pub classes: Vec<(String, Vec<u8>)>,
    /// `#initclip` actions of the symbols (not classes), by symbol id.
    pub init: HashMap<u16, Vec<Vec<u8>>>,
}

/// Tags that define a character with its id first.
pub(crate) fn defines(code: u16) -> bool {
    matches!(
        code,
        2 | 6
            | 7
            | 10
            | 11
            | 14
            | 20
            | 21
            | 22
            | 32
            | 33
            | 34
            | 35
            | 36
            | 37
            | 39
            | 46
            | 48
            | 60
            | 75
            | 83
            | 84
            | 87
    )
}

/// Reads a SWF's tags (from the header on; `CWS` is inflated).
pub fn read_tags(swf: &[u8]) -> Option<Vec<RawTag>> {
    let data: Vec<u8> = match swf.get(..3)? {
        b"FWS" => swf.to_vec(),
        b"CWS" => {
            let mut d = swf[..8].to_vec();
            d.extend(miniz_oxide::inflate::decompress_to_vec_zlib(&swf[8..]).ok()?);
            d
        }
        _ => return None,
    };
    let bits = usize::from(*data.get(8)? >> 3);
    let start = 8 + (5 + 4 * bits).div_ceil(8) + 4;
    walk(data.get(start..)?)
}

/// Splits a tag stream into tags (to the End tag or the end of the data).
pub fn walk(mut d: &[u8]) -> Option<Vec<RawTag>> {
    let mut out = Vec::new();
    while d.len() >= 2 {
        let h = u16::from_le_bytes([d[0], d[1]]);
        d = &d[2..];
        let code = h >> 6;
        let mut len = usize::from(h & 63);
        if len == 63 {
            len = u32::from_le_bytes(d.get(..4)?.try_into().ok()?) as usize;
            d = &d[4..];
        }
        let body = d.get(..len)?.to_vec();
        d = &d[len..];
        if code == 0 {
            break;
        }
        out.push(RawTag { code, body });
    }
    Some(out)
}

/// A bit reader over a byte slice (SWF's big-endian bit fields).
struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn ub(&mut self, n: usize) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            let b = self.d.get(self.pos >> 3).copied().unwrap_or(0);
            v = (v << 1) | u32::from((b >> (7 - (self.pos & 7))) & 1);
            self.pos += 1;
        }
        v
    }
    fn byte_end(&self) -> usize {
        self.pos.div_ceil(8)
    }
}

/// The length in bytes of a MATRIX record at the start of `d`.
fn matrix_len(d: &[u8]) -> usize {
    let mut b = Bits { d, pos: 0 };
    if b.ub(1) == 1 {
        let n = b.ub(5) as usize;
        b.pos += 2 * n;
    }
    if b.ub(1) == 1 {
        let n = b.ub(5) as usize;
        b.pos += 2 * n;
    }
    let n = b.ub(5) as usize;
    b.pos += 2 * n;
    b.byte_end()
}

/// The length in bytes of a CXFORMWITHALPHA record at the start of `d`.
fn cxform_alpha_len(d: &[u8]) -> usize {
    let mut b = Bits { d, pos: 0 };
    let add = b.ub(1);
    let mul = b.ub(1);
    let n = b.ub(4) as usize;
    b.pos += 4 * n * (add + mul) as usize;
    b.byte_end()
}

/// The length in bytes of a RECT record at the start of `d`.
fn rect_len(d: &[u8]) -> usize {
    let n = usize::from(d.first().copied().unwrap_or(0) >> 3);
    (5 + 4 * n).div_ceil(8)
}

/// Where a tag body refers to other characters: (byte offset, id).
pub fn refs(code: u16, body: &[u8]) -> Vec<(usize, u16)> {
    let id = |o: usize| body.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let mut out = Vec::new();
    match code {
        // DefineSprite: its placements.
        39 => {
            let mut q = 4;
            while q + 2 <= body.len() {
                let h = u16::from_le_bytes([body[q], body[q + 1]]);
                q += 2;
                let mut len = usize::from(h & 63);
                if len == 63 {
                    let Some(b) = body.get(q..q + 4) else { break };
                    len = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
                    q += 4;
                }
                let Some(inner) = body.get(q..q + len) else {
                    break;
                };
                for (o, i) in refs(h >> 6, inner) {
                    out.push((q + o, i));
                }
                q += len;
            }
        }
        // PlaceObject / RemoveObject: the character first.
        4 | 5 => out.extend(id(0).map(|i| (0, i))),
        26 if body.first().is_some_and(|f| f & 2 != 0) => out.extend(id(3).map(|i| (3, i))),
        70 if body.first().is_some_and(|f| f & 2 != 0) => {
            // Flags (2), depth (2), the class name when there is one, then the character.
            let mut o = 4;
            if body.get(1).is_some_and(|f| f & 8 != 0) {
                o += body[o..].iter().position(|&c| c == 0).map_or(0, |p| p + 1);
            }
            out.extend(id(o).map(|i| (o, i)));
        }
        // DefineButton2: id, flags, action offset, then the records.
        34 => {
            let mut q = 5;
            while let Some(&flags) = body.get(q) {
                if flags == 0 {
                    break;
                }
                out.extend(id(q + 1).map(|i| (q + 1, i)));
                q += 5;
                q += matrix_len(&body[q.min(body.len())..]);
                q += cxform_alpha_len(&body[q.min(body.len())..]);
                if flags & 0x10 != 0 {
                    // Filters: not in v2 components; stop rather than misread.
                    break;
                }
                if flags & 0x20 != 0 {
                    q += 1;
                }
            }
        }
        // Shapes: their bitmap fills (FLVPlayback v2's play button).
        2 | 22 | 32 | 83 => out.extend(shape_bitmaps(code, body).unwrap_or_default()),
        // DefineButton: id, then records with a matrix only.
        7 => {
            let mut q = 2;
            while let Some(&flags) = body.get(q) {
                if flags == 0 {
                    break;
                }
                out.extend(id(q + 1).map(|i| (q + 1, i)));
                q += 5;
                q += matrix_len(&body[q.min(body.len())..]);
            }
        }
        // DefineEditText: its font.
        37 => {
            let o = 2 + rect_len(&body[2.min(body.len())..]);
            if body.get(o).is_some_and(|f| f & 1 != 0) {
                out.extend(id(o + 2).map(|i| (o + 2, i)));
            }
        }
        // DoInitAction, DefineScalingGrid, font extras: the character first.
        59 | 78 | 13 | 62 | 73 | 74 | 88 => out.extend(id(0).map(|i| (0, i))),
        _ => {}
    }
    out
}

impl Clip {
    /// Reads a compiled clip's movie; `root` is its `rootSymbolLinkageID`.
    pub fn read(swf: &[u8], root: &str) -> Option<Clip> {
        let tags = read_tags(swf)?;
        let mut clip = Clip::default();
        let mut by_id: HashMap<u16, usize> = HashMap::new();
        for (i, t) in tags.iter().enumerate() {
            if defines(t.code) && t.body.len() >= 2 {
                by_id.insert(u16::from_le_bytes([t.body[0], t.body[1]]), i);
            }
            // ExportAssets (AS2 v2 components), SymbolClass (AS3 components' library.swf).
            if t.code == 56 || t.code == 76 {
                for (id, name) in exported(&t.body) {
                    if !clip.exports.iter().any(|(i, n)| *i == id && *n == name) {
                        clip.exports.push((id, name));
                    }
                }
            }
        }
        let names: HashMap<u16, &str> =
            clip.exports.iter().map(|(i, n)| (*i, n.as_str())).collect();
        for t in &tags {
            if t.code == 59 && t.body.len() >= 2 {
                let id = u16::from_le_bytes([t.body[0], t.body[1]]);
                match names.get(&id).and_then(|n| n.strip_prefix("__Packages.")) {
                    Some(_) => {
                        let name = names[&id].to_owned();
                        if !clip.classes.iter().any(|(n, _)| *n == name) {
                            clip.classes.push((name, t.body[2..].to_vec()));
                        }
                    }
                    None => clip.init.entry(id).or_default().push(t.body[2..].to_vec()),
                }
            }
        }
        clip.root = clip
            .exports
            .iter()
            .find(|(_, n)| n == root)
            .map(|(i, _)| *i);
        let mut stack: Vec<u16> = clip.root.into_iter().collect();
        while let Some(c) = stack.pop() {
            if !clip.reach.insert(c) {
                continue;
            }
            if let Some(&i) = by_id.get(&c) {
                let t = &tags[i];
                stack.extend(refs(t.code, &t.body).into_iter().map(|(_, r)| r));
            }
        }
        clip.tags = tags;
        Some(clip)
    }

    /// The export names of character `id`.
    pub fn names_of(&self, id: u16) -> impl Iterator<Item = &str> {
        self.exports
            .iter()
            .filter(move |(i, _)| *i == id)
            .map(|(_, n)| n.as_str())
    }
}

/// Reads bits from a byte slice, most significant first.
struct ShapeBits<'a> {
    b: &'a [u8],
    /// The position in bits.
    pos: usize,
}

impl ShapeBits<'_> {
    fn ub(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.b.get(self.pos / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - self.pos % 8)) & 1);
            self.pos += 1;
        }
        Some(v)
    }

    fn skip(&mut self, n: u32) -> Option<()> {
        self.pos += n as usize;
        (self.pos <= self.b.len() * 8).then_some(())
    }

    fn align(&mut self) {
        self.pos = self.pos.div_ceil(8) * 8;
    }

    fn byte(&mut self) -> Option<usize> {
        self.align();
        let v = *self.b.get(self.pos / 8)?;
        self.pos += 8;
        Some(usize::from(v))
    }

    fn bytes(&mut self, n: usize) -> Option<()> {
        self.align();
        self.skip(n as u32 * 8)
    }

    fn rect(&mut self) -> Option<()> {
        self.align();
        let n = self.ub(5)?;
        self.skip(4 * n)?;
        self.align();
        Some(())
    }

    fn matrix(&mut self) -> Option<()> {
        self.align();
        for _ in 0..2 {
            if self.ub(1)? == 1 {
                let n = self.ub(5)?;
                self.skip(2 * n)?;
            }
        }
        let n = self.ub(5)?;
        self.skip(2 * n)?;
        self.align();
        Some(())
    }

    fn count(&mut self, extended: bool) -> Option<usize> {
        let n = self.byte()?;
        if n == 0xff && extended {
            let lo = self.byte()?;
            return Some(lo | self.byte()? << 8);
        }
        Some(n)
    }
}

/// A shape's fill style array, adding each bitmap fill's (byte offset, id) to `out`.
fn fill_styles(r: &mut ShapeBits, code: u16, out: &mut Vec<(usize, u16)>) -> Option<()> {
    let n = r.count(code != 2)?;
    for _ in 0..n {
        fill_style(r, code, out)?;
    }
    Some(())
}

fn fill_style(r: &mut ShapeBits, code: u16, out: &mut Vec<(usize, u16)>) -> Option<()> {
    let rgba = matches!(code, 32 | 83);
    let colour = if rgba { 4 } else { 3 };
    match r.byte()? {
        0x00 => r.bytes(colour)?,
        t @ (0x10 | 0x12 | 0x13) => {
            r.matrix()?;
            let n = r.byte()? & 15;
            r.bytes(n * (1 + colour))?;
            if t == 0x13 {
                r.bytes(2)?;
            }
        }
        0x40..=0x43 => {
            let o = r.pos / 8;
            let id = u16::from_le_bytes([*r.b.get(o)?, *r.b.get(o + 1)?]);
            if id != 0xffff {
                out.push((o, id));
            }
            r.bytes(2)?;
            r.matrix()?;
        }
        _ => return None,
    }
    Some(())
}

fn line_styles(r: &mut ShapeBits, code: u16, out: &mut Vec<(usize, u16)>) -> Option<()> {
    let n = r.count(code != 2)?;
    for _ in 0..n {
        r.bytes(2)?;
        if code == 83 {
            // LINESTYLE2: StartCap 2, Join 2, HasFill, NoHScale, NoVScale, PixelHinting; then
            // a byte of NoClose and EndCap.
            let f1 = r.byte()?;
            r.bytes(1)?;
            if (f1 >> 4) & 3 == 2 {
                r.bytes(2)?;
            }
            if f1 & 8 != 0 {
                fill_style(r, code, out)?;
            } else {
                r.bytes(4)?;
            }
        } else {
            r.bytes(if code == 32 { 4 } else { 3 })?;
        }
    }
    Some(())
}

/// A DefineShape body's bitmap fills: each (byte offset, bitmap id), in the shape's styles and
/// in its records' new styles. `None` when the body can't be read.
fn shape_bitmaps(code: u16, body: &[u8]) -> Option<Vec<(usize, u16)>> {
    let mut out = Vec::new();
    let mut r = ShapeBits { b: body, pos: 16 };
    r.rect()?;
    if code == 83 {
        r.rect()?;
        r.bytes(1)?;
    }
    fill_styles(&mut r, code, &mut out)?;
    line_styles(&mut r, code, &mut out)?;
    r.align();
    let (mut fb, mut lb) = (r.ub(4)?, r.ub(4)?);
    loop {
        if r.ub(1)? == 0 {
            let flags = r.ub(5)?;
            if flags == 0 {
                break;
            }
            if flags & 1 != 0 {
                let n = r.ub(5)?;
                r.skip(2 * n)?;
            }
            if flags & 2 != 0 {
                r.skip(fb)?;
            }
            if flags & 4 != 0 {
                r.skip(fb)?;
            }
            if flags & 8 != 0 {
                r.skip(lb)?;
            }
            if flags & 16 != 0 {
                fill_styles(&mut r, code, &mut out)?;
                line_styles(&mut r, code, &mut out)?;
                r.align();
                fb = r.ub(4)?;
                lb = r.ub(4)?;
            }
        } else {
            let straight = r.ub(1)?;
            let n = r.ub(4)? + 2;
            if straight == 1 {
                if r.ub(1)? == 1 {
                    r.skip(2 * n)?;
                } else {
                    r.skip(1 + n)?;
                }
            } else {
                r.skip(4 * n)?;
            }
        }
    }
    Some(out)
}

/// An ExportAssets body's (id, name) pairs.
pub fn exported(body: &[u8]) -> Vec<(u16, String)> {
    let mut out = Vec::new();
    let Some(n) = body.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]])) else {
        return out;
    };
    let mut q = 2;
    for _ in 0..n {
        let Some(b) = body.get(q..q + 2) else { break };
        let id = u16::from_le_bytes([b[0], b[1]]);
        q += 2;
        let Some(end) = body[q.min(body.len())..].iter().position(|&c| c == 0) else {
            break;
        };
        out.push((id, String::from_utf8_lossy(&body[q..q + end]).into_owned()));
        q += end + 1;
    }
    out
}

/// A DefineSprite body with its tags' headers written as legacy 5.5 writes them: short below 63
/// bytes, long otherwise, DoAction always long (the compiled clips' movies have long ones).
pub fn reheader_sprite(body: &[u8]) -> Vec<u8> {
    let Some(tags) = body.get(4..).and_then(walk) else {
        return body.to_vec();
    };
    let mut out = body[..4].to_vec();
    for t in tags.iter().chain([&RawTag {
        code: 0,
        body: Vec::new(),
    }]) {
        if t.body.len() < 63 && t.code != 12 {
            out.extend_from_slice(&((t.code << 6) | t.body.len() as u16).to_le_bytes());
        } else {
            out.extend_from_slice(&((t.code << 6) | 0x3f).to_le_bytes());
            out.extend_from_slice(&(t.body.len() as u32).to_le_bytes());
        }
        out.extend_from_slice(&t.body);
    }
    out
}

/// `body` with its own id (for defining tags) and every reference renumbered by `map`.
pub fn renumber(code: u16, body: &[u8], map: &HashMap<u16, u16>) -> Vec<u8> {
    let mut b = body.to_vec();
    let mut put = |o: usize, old: u16| {
        if let Some(&new) = map.get(&old) {
            b[o..o + 2].copy_from_slice(&new.to_le_bytes());
        }
    };
    if defines(code) && body.len() >= 2 {
        put(0, u16::from_le_bytes([body[0], body[1]]));
    }
    for (o, old) in refs(code, body) {
        put(o, old);
    }
    b
}

/// A compiled clip's catalog: its component's id, class chain (the class first, then its
/// superclasses) and every asset's dependencies (`exportAfter`: written after; `include`:
/// uses), from the item's `classProperties`.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub component: String,
    pub chain: Vec<String>,
    /// Asset id → (is `exportAfter`, the asset it names), in the catalog's order.
    pub assets: Vec<(String, Vec<(bool, String)>)>,
    /// Asset id → its `modified` time stamp.
    pub modified: HashMap<String, u64>,
}

impl Catalog {
    /// Reads a `classProperties` text.
    pub fn read(text: &str) -> Option<Catalog> {
        let text = match text.trim_start().strip_prefix("<?xml") {
            Some(rest) => &rest[rest.find("?>")? + 2..],
            None => text,
        };
        let root = ide_xfl::xml::parse(text.as_bytes()).ok()?;
        let comp = root.elements().find(|e| e.name == "component")?;
        let deps = |e: &ide_xfl::xml::Element| -> Vec<(bool, String)> {
            e.elements()
                .filter(|c| c.name == "include" || c.name == "exportAfter")
                .filter_map(|c| Some((c.name == "exportAfter", c.attr("id")?.to_owned())))
                .collect()
        };
        let mut cat = Catalog {
            component: comp.attr("id")?.to_owned(),
            ..Default::default()
        };
        cat.assets.push((cat.component.clone(), deps(comp)));
        for e in comp.elements() {
            match e.name.as_str() {
                "class" => {
                    if let Some(id) = e.attr("id").filter(|i| i.contains('.')) {
                        cat.chain.push(id.to_owned());
                    }
                }
                "asset" => {
                    if let Some(id) = e.attr("id") {
                        if let Some(m) = e.attr("modified").and_then(|m| m.parse().ok()) {
                            cat.modified.insert(id.to_owned(), m);
                        }
                        cat.assets.push((id.to_owned(), deps(e)));
                    }
                }
                _ => {}
            }
        }
        Some(cat)
    }
}

/// The order legacy 5.5 writes compiled clips' classes in, and when it numbers them (c1, c3, c4 and
/// c5 exactly). The catalogs of every compiled clip in the library are merged in library order (an
/// asset's first listing wins). Defining a clip first finishes the clip before it, then places the
/// new clip's class chain (superclasses first, each after what it is `exportAfter`). Finishing a
/// clip: the classes its chain classes use, then a walk of its component's assets, where each
/// asset's `exportAfter` classes are placed and its `include`d assets walked. Placing a class
/// places what it is `exportAfter`, then what it `include`s, then the class; a class met again
/// while being placed (a cycle: FLVPlayback's VideoPlayer and INCManager) is placed there and then.
/// The rest are finished when the classes are written.
#[derive(Clone, Debug, Default)]
pub struct ClassOrder {
    graph: HashMap<String, Vec<(bool, String)>>,
    /// Classes placed, by name (`mx.core.UIObject`), in order.
    pub done: Vec<String>,
    seen: HashSet<String>,
    pending: Option<(String, Vec<String>)>,
}

const PACKAGES: &str = "__Packages.";

impl ClassOrder {
    pub fn new<'a>(catalogs: impl IntoIterator<Item = &'a Catalog>) -> ClassOrder {
        let mut o = ClassOrder::default();
        for c in catalogs {
            for (id, deps) in &c.assets {
                o.graph.entry(id.clone()).or_insert_with(|| deps.clone());
            }
        }
        o
    }

    fn class_deps(&self, class: &str) -> Vec<(bool, String)> {
        let deps = self
            .graph
            .get(&format!("{PACKAGES}{class}"))
            .cloned()
            .unwrap_or_default();
        let strip = |v: &String| v.strip_prefix(PACKAGES).unwrap_or(v).to_owned();
        let after = deps.iter().filter(|d| d.0).map(|d| (true, strip(&d.1)));
        let uses = deps.iter().filter(|d| !d.0).map(|d| (false, strip(&d.1)));
        after.chain(uses).collect()
    }

    fn place(&mut self, class: &str, stack: &mut Vec<String>) {
        if self.done.iter().any(|d| d == class) {
            return;
        }
        if stack.iter().any(|s| s == class) {
            self.done.push(class.to_owned());
            return;
        }
        stack.push(class.to_owned());
        for (_, d) in self.class_deps(class) {
            self.place(&d, stack);
        }
        stack.pop();
        if !self.done.iter().any(|d| d == class) {
            self.done.push(class.to_owned());
        }
    }

    /// Places `class` after only what it is `exportAfter` (a chain class).
    fn place_chain(&mut self, class: &str, stack: &mut Vec<String>) {
        if self.done.iter().any(|d| d == class) || stack.iter().any(|s| s == class) {
            return;
        }
        stack.push(class.to_owned());
        for (a, d) in self.class_deps(class) {
            if a {
                self.place_chain(&d, stack);
            }
        }
        stack.pop();
        if !self.done.iter().any(|d| d == class) {
            self.done.push(class.to_owned());
        }
    }

    fn walk(&mut self, asset: &str) {
        if !self.seen.insert(asset.to_owned()) {
            return;
        }
        let deps = self.graph.get(asset).cloned().unwrap_or_default();
        for (a, d) in &deps {
            if *a {
                let class = d.strip_prefix(PACKAGES).unwrap_or(d).to_owned();
                self.place(&class, &mut Vec::new());
            }
        }
        for (a, d) in &deps {
            if !*a && !d.starts_with(PACKAGES) {
                self.walk(d);
            }
        }
    }

    /// Finishes the clip defined last. Returns how many classes were placed before.
    pub fn finish(&mut self) -> usize {
        let before = self.done.len();
        if let Some((component, chain)) = self.pending.take() {
            for c in chain.iter().rev() {
                for (_, d) in self.class_deps(c) {
                    self.place(&d, &mut Vec::new());
                }
            }
            self.walk(&component);
        }
        before
    }

    /// A compiled clip is defined. Returns how many classes were placed before.
    pub fn define(&mut self, cat: &Catalog) -> usize {
        let before = self.done.len();
        self.finish();
        for c in cat.chain.iter().rev() {
            self.place_chain(c, &mut Vec::new());
        }
        self.pending = Some((cat.component.clone(), cat.chain.clone()));
        before
    }
}

/// One parameter of a compiled clip instance: the variable it sets, its type and value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Param {
    pub name: String,
    pub kind: String,
    pub value: String,
}

/// An instance's `parametersAsXML` text read as parameters, in its order (each Inspectable's
/// `variable`, else its `name`).
pub fn parameters(text: &str) -> Vec<Param> {
    let Ok(x) = ide_xfl::xml::parse(format!("<p>{text}</p>").as_bytes()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    x.walk(&mut |e| {
        if e.name == "Inspectable" {
            let name = e
                .attr("variable")
                .filter(|v| !v.is_empty())
                .or(e.attr("name"))
                .unwrap_or("");
            out.push(Param {
                name: name.to_owned(),
                kind: e.attr("type").unwrap_or("String").to_owned(),
                value: e.attr("defaultValue").unwrap_or("").to_owned(),
            });
        }
    });
    out
}

/// A component's instance's parameters as legacy 5.5 publishes them: the parameters of its item's
/// Component Definition (`def`) in that order, each with the instance's value when the instance has
/// it (an instance placed before a parameter was added doesn't, and gets the definition's value).
pub fn with_definition(instance: Vec<Param>, def: Vec<Param>) -> Vec<Param> {
    if def.is_empty() {
        return instance;
    }
    def.into_iter()
        .map(|d| match instance.iter().find(|p| p.name == d.name) {
            Some(p) => Param {
                value: p.value.clone(),
                ..d
            },
            None => d,
        })
        .collect()
}

/// The source of a compiled clip instance's parameters, as legacy 5.5 compiles them into the
/// instance's Construct handler: one assignment per parameter in the instance's order, numbers as
/// numbers, `null` as null, Booleans as Booleans, an empty Array, Object (or cue point list) left
/// out, cue points as their flat array, an Array item by item and an Object member by member (`a =
/// []; a[0] = 5; a[1] = "x";`, `o = {}; o["k"] = "v";`.swf), and everything else a string (corpus:
/// 132 placed instances against their published SWFs).
pub fn parameters_source(params: &[Param]) -> String {
    let mut s = String::from("onClipEvent (initialize) {\n");
    for p in params {
        let v = p.value.as_str();
        let value = match p.kind.as_str() {
            "Boolean" => (if v == "true" { "true" } else { "false" }).to_owned(),
            // FLVPlayback's cue points: none, left out.
            "Array" | "Object" | "DataProvider" | "Video Cue Points" if v.is_empty() => continue,
            // Cue points: the flat array legacy 5.5 sets.
            "Video Cue Points" => ide_command::cue_points::source(v),
            "Array" => {
                s.push_str(&format!("{} = [];\n", p.name));
                for (k, x) in ide_command::component::array_items(v).iter().enumerate() {
                    s.push_str(&format!("{}[{k}] = {};\n", p.name, item(x)));
                }
                continue;
            }
            "Object" => {
                s.push_str(&format!("{} = {{}};\n", p.name));
                for (k, x) in ide_command::component::object_items(v) {
                    s.push_str(&format!("{}[{}] = {};\n", p.name, string(&k), item(&x)));
                }
                continue;
            }
            // (v/*a2.swf: without a choice, none.)
            "List" if v.is_empty() => continue,
            "List" => number(v).unwrap_or_else(|| string(v)),
            "Default" => item(v),
            "Number" if v == "null" || v.is_empty() => "null".to_owned(),
            "Number" => octal(v)
                .or_else(|| plain_number(v))
                .unwrap_or_else(|| "0".to_owned()),
            _ => string(v),
        };
        s.push_str(&format!("{} = {value};\n", p.name));
    }
    s.push('}');
    s
}

/// The number a value is, as source: spaces around it, a `+` and zeros before it don't count (v:
/// `010` is 10, ` 5` is 5; `0x10`, `1-2` and `Infinity` aren't numbers. `00` is 0, where legacy 5.5
/// writes nothing and loses the script).
pub(crate) fn number(v: &str) -> Option<String> {
    let v = v.trim_matches(' ');
    if !v.bytes().all(|c| b"0123456789.eE+-".contains(&c)) || !v.parse::<f64>().ok()?.is_finite() {
        return None;
    }
    let (sign, v) = match v.strip_prefix('-') {
        Some(v) => ("-", v),
        None => ("", v.strip_prefix('+').unwrap_or(v)),
    };
    let v = v.trim_start_matches('0');
    let zero = if v.starts_with(|c: char| c.is_ascii_digit()) {
        ""
    } else {
        "0"
    };
    Some(format!("{sign}{zero}{}", v.strip_suffix('.').unwrap_or(v)))
}

/// A Number parameter's: one with an exponent isn't taken for a number (the same probe).
pub(crate) fn plain_number(v: &str) -> Option<String> {
    number(v).filter(|n| !n.contains(['e', 'E']))
}

/// A Number parameter's as ActionScript 2.0 reads it: `010` is 8.
fn octal(v: &str) -> Option<String> {
    let v = v.trim_matches(' ');
    let (sign, d) = v.strip_prefix('-').map_or(("", v), |d| ("-", d));
    let d = d.strip_prefix('0').filter(|d| !d.is_empty())?;
    (d.bytes().all(|c| (b'0'..b'8').contains(&c)))
        .then(|| i64::from_str_radix(d, 8).ok())
        .flatten()
        .map(|n| format!("{sign}{n}"))
}

fn string(v: &str) -> String {
    let mut s = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// An Array item's, Object member's or Default parameter's value: a number as a number, `true` and
/// `false` as Booleans, else a string. A comma in it is stored as `&#2C` and published as a comma.
pub(crate) fn item(x: &str) -> String {
    match x {
        "true" | "false" => x.to_owned(),
        _ => number(x).unwrap_or_else(|| string(x)),
    }
}

/// The characters an AS3 component's tag uses: [`refs`], and a shape's bitmap fills (its
/// fill and line styles, new styles in its records included).
pub fn as3_refs(code: u16, body: &[u8], version: u8) -> Vec<u16> {
    if !matches!(code, 2 | 22 | 32 | 83) {
        return refs(code, body).into_iter().map(|(_, r)| r).collect();
    }
    let mut buf = Vec::with_capacity(body.len() + 6);
    buf.extend_from_slice(&((code << 6) | 0x3f).to_le_bytes());
    buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
    buf.extend_from_slice(body);
    let Ok(swf::Tag::DefineShape(s)) = swf::read::Reader::new(&buf, version).read_tag() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut styles = |st: &swf::ShapeStyles| {
        for f in &st.fill_styles {
            if let swf::FillStyle::Bitmap { id, .. } = f {
                out.push(*id);
            }
        }
    };
    styles(&s.styles);
    for r in &s.shape {
        if let swf::ShapeRecord::StyleChange(c) = r
            && let Some(st) = &c.new_styles
        {
            styles(st);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_as_legacy_writes_them() {
        let p = |name: &str, kind: &str, value: &str| Param {
            name: name.into(),
            kind: kind.into(),
            value: value.into(),
        };
        let s = parameters_source(&[
            p("icon", "Default", ""),
            p("rowCount", "Number", "5"),
            p("minWidth", "Number", "0"),
            p("labels", "Array", ""),
            p("selected", "Boolean", "false"),
            p("maxChars", "Number", "null"),
            p("hLineScrollSize", "Default", "5"),
            p("label", "String", "Say \"hi\""),
        ]);
        assert_eq!(
            s,
            "onClipEvent (initialize) {\nicon = \"\";\nrowCount = 5;\nminWidth = 0;\n\
             selected = false;\nmaxChars = null;\nhLineScrollSize = 5;\nlabel = \"Say \\\"hi\\\"\";\n}"
        );
    }

    #[test]
    fn array_items_with_commas() {
        // A2.fla's labels publish as "a,b" and "defaultValue".
        let s = parameters_source(&[Param {
            name: "labels".into(),
            kind: "Array".into(),
            value: "a&#2Cb,defaultValue".into(),
        }]);
        assert_eq!(
            s,
            "onClipEvent (initialize) {\nlabels = [];\nlabels[0] = \"a,b\";\n\
             labels[1] = \"defaultValue\";\n}"
        );
    }

    #[test]
    fn button_records_and_edit_text_fonts_are_found() {
        // DefineEditText 3 with font 9: RECT of 0-bit fields (1 byte), flags HasFont.
        let body = [3, 0, 0x00, 0x01, 0x00, 9, 0, 0xf0, 0];
        assert_eq!(refs(37, &body), vec![(5, 9)]);
        let map = HashMap::from([(3, 30), (9, 90)]);
        assert_eq!(
            renumber(37, &body, &map),
            vec![30, 0, 0x00, 0x01, 0x00, 90, 0, 0xf0, 0]
        );
    }
}
