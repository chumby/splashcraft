//! Assembly text back into a movie: each block put where it came from in the movie it was
//! taken from (a `.movie`, or one the caller gives), or a new movie made from the `.swf`
//! line.
//!
//! Into a movie, a block replaces the bytecode at its place: `.doaction sprite=5 frame=2`
//! the second frame's actions of sprite 5, `.abc` the movie's ABC blocks in turn (or the one
//! `block=N` names). Everything else in the movie, scripts the text leaves out included,
//! stays as it was; the lengths around a changed block (its tag, button condition and clip
//! event records, sprites, the file's) follow it.

use crate::swf::{Fix, Kind, Opened, Place};
use crate::text::{self, Error, Tok};
use crate::{avm1, avm2};

/// Where a listing says its code goes (`.movie`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Movie {
    /// `.movie swf="path"`: that movie file.
    Swf(String),
    /// `.movie document`: the open document, published; `.movie document file="path"`: with
    /// that script file (a class, or a frame script) in it.
    Document { file: Option<String> },
}

/// The `.movie` line of `text`, if it has one.
pub fn movie_of(text: &str) -> Option<Movie> {
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if !t.starts_with(".movie") {
            if t.starts_with(".abc") || avm1::BLOCKS.iter().any(|b| t.starts_with(&format!(".{b}")))
            {
                return None;
            }
            continue;
        }
        let toks = text::tokens(t, i + 1).ok()?;
        if toks.get(1) == Some(&Tok::Ident("document".into())) {
            let attrs = avm1::attrs(&toks[2..], i + 1).ok()?;
            let file = attrs.into_iter().find(|(k, _)| k == "file").map(|(_, v)| v);
            return Some(Movie::Document { file });
        }
        let attrs = avm1::attrs(&toks[1..], i + 1).ok()?;
        return attrs
            .into_iter()
            .find(|(k, _)| k == "swf")
            .map(|(_, v)| Movie::Swf(v));
    }
    None
}

/// The text's `.swf` settings, for a new movie.
struct NewMovie {
    version: u8,
    frames: u16,
    rate: f32,
    width: f64,
    height: f64,
    background: Option<u32>,
    attributes: Option<u32>,
    symbols: Vec<(u16, Vec<u8>)>,
}

fn new_movie(src: &str, kind: Kind) -> Result<NewMovie, Error> {
    let mut m = NewMovie {
        version: if kind == Kind::Avm2 { 10 } else { 8 },
        frames: 1,
        rate: 24.0,
        width: 550.0,
        height: 400.0,
        background: None,
        attributes: None,
        symbols: Vec::new(),
    };
    for (i, line) in src.lines().enumerate() {
        let n = i + 1;
        let t = line.trim_start();
        let (swf, symbol) = (t.starts_with(".swf "), t.starts_with(".symbol "));
        if !swf && !symbol {
            continue;
        }
        let toks = text::tokens(t, n)?;
        let attrs = avm1::attrs(&toks[1..], n)?;
        let bad = |k: &str| text::err::<()>(n, format!("{k}= needs a number")).unwrap_err();
        let num = |k: &str, v: &str| -> Result<f64, Error> {
            parse_num(v)
                .map(|x| x as f64)
                .or_else(|| v.parse::<f64>().ok())
                .ok_or_else(|| bad(k))
        };
        if symbol {
            let id = attrs.iter().find(|(k, _)| k == "id");
            let class = attrs.iter().find(|(k, _)| k == "class");
            let (Some((_, id)), Some((_, class))) = (id, class) else {
                return text::err(n, ".symbol needs id= and class=");
            };
            let id = num("id", id)? as u16;
            m.symbols.push((id, class.as_bytes().to_vec()));
            continue;
        }
        for (k, v) in &attrs {
            match k.as_str() {
                "version" => m.version = num(k, v)? as u8,
                "frames" => m.frames = num(k, v)? as u16,
                "rate" => m.rate = num(k, v)? as f32,
                "width" => m.width = num(k, v)?,
                "height" => m.height = num(k, v)?,
                "background" => m.background = Some(num(k, v)? as u32),
                "attributes" => m.attributes = Some(num(k, v)? as u32),
                _ => {}
            }
        }
    }
    Ok(m)
}

/// `12`, `0x0c`.
fn parse_num(v: &str) -> Option<u64> {
    match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => v.parse().ok(),
    }
}

/// Whether a block's settings name `p`: the same settings, numbers compared as numbers
/// (`condition=8` is `condition=0x0008`). `order=` (a `#initclip`'s, which the movie's
/// tags don't keep) is left out.
fn names_place(kind: &str, attrs: &[(String, String)], p: &Place) -> bool {
    if p.kind != kind {
        return false;
    }
    let mine: Vec<&(String, String)> = attrs.iter().filter(|(k, _)| k != "order").collect();
    mine.len() == p.attrs.len()
        && p.attrs.iter().all(|(k, v)| {
            mine.iter().any(|(k2, v2)| {
                k == k2
                    && (v == v2
                        || matches!((parse_num(v), parse_num(v2)), (Some(a), Some(b)) if a == b))
            })
        })
}

/// A new block's bytecode at `place`.
struct Put {
    range: (usize, usize),
    fix: Fix,
    bytes: Vec<u8>,
}

/// Assembles `src` (`.avm1` or `.avm2` text) into a movie: into `base` when given, else a
/// new one made from the text's `.swf` line (only frame scripts of the main timeline, for
/// `.avm1`, and ABC blocks, for `.avm2`, need no movie to go into).
pub fn assemble(kind: Kind, src: &str, base: Option<&[u8]>) -> Result<Vec<u8>, Error> {
    let x = crate::macros::expand(src)?;
    assemble_plain(kind, &x.text, base).map_err(|e| x.error(e))
}

/// As [`assemble`], for text whose macros are expanded.
fn assemble_plain(kind: Kind, src: &str, base: Option<&[u8]>) -> Result<Vec<u8>, Error> {
    let general = |m: String| Error {
        line: 0,
        message: m,
    };
    let Some(base) = base else {
        return new_swf(kind, src);
    };
    let opened = Opened::new(base).map_err(general)?;
    let places = crate::swf::places(base).map_err(general)?;
    let mut puts: Vec<Put> = Vec::new();
    match kind {
        Kind::Avm1 => {
            let mut used = vec![false; places.len()];
            for b in avm1::assemble_plain(src)? {
                // The first place of these settings not yet given code.
                let Some(i) = (0..places.len())
                    .find(|&i| !used[i] && names_place(&b.kind, &b.attrs, &places[i]))
                else {
                    let mut head = b.kind.clone();
                    for (k, v) in &b.attrs {
                        head.push_str(&format!(" {k}={v}"));
                    }
                    return text::err(
                        b.line,
                        format!("the movie has no .{head} (or fewer of them)"),
                    );
                };
                used[i] = true;
                let p = &places[i];
                puts.push(Put {
                    range: p.range,
                    fix: p.fix,
                    bytes: b.bytes,
                });
            }
        }
        Kind::Avm2 => {
            let abcs: Vec<&Place> = places.iter().filter(|p| p.kind == "abc").collect();
            let which = |k: usize, attrs: &[(String, String)]| -> Option<usize> {
                match attrs.iter().find(|(a, _)| a == "block") {
                    Some((_, v)) => v.parse().ok(),
                    None => Some(k),
                }
            };
            let blocks = avm2::assemble_onto_plain(src, &mut |k, attrs| {
                let p = abcs.get(which(k, attrs)?)?;
                as3c_abc::read(&p.bytes).ok()
            })?;
            for (k, b) in blocks.iter().enumerate() {
                let Some(p) = which(k, &b.attrs).and_then(|i| abcs.get(i)) else {
                    return text::err(
                        b.line,
                        format!("the movie has {} ABC block(s), not this one", abcs.len()),
                    );
                };
                if b.attr("part") == Some("true") && as3c_abc::read(&p.bytes).is_err() {
                    return text::err(b.line, "the movie's ABC block here can't be read");
                }
                puts.push(Put {
                    range: p.range,
                    fix: Fix::None,
                    bytes: as3c_abc::write(&b.abc),
                });
            }
        }
    }
    puts.sort_by_key(|p| p.range.0);
    let data = &opened.buf.data;
    let tags = rewrite(data, 0, data.len(), &puts).map_err(general)?;
    let h = opened.buf.header.swf_header();
    let head = match &opened.head {
        Some(h) => h.clone(),
        None => header_bytes(
            h.version,
            {
                let r = opened.buf.header.stage_size();
                (r.x_min.get(), r.x_max.get(), r.y_min.get(), r.y_max.get())
            },
            opened.buf.header.frame_rate().get() as u16,
            opened.buf.header.num_frames(),
        ),
    };
    // An LZMA movie comes back zlib-compressed.
    Ok(finish(head, tags, opened.signature != *b"FWS"))
}

/// The movie: `head` (signature to frame count) and `tags`, its length set, compressed.
fn finish(mut head: Vec<u8>, tags: Vec<u8>, compress: bool) -> Vec<u8> {
    let len = (head.len() + tags.len()) as u32;
    head[4..8].copy_from_slice(&len.to_le_bytes());
    if compress {
        head[..3].copy_from_slice(b"CWS");
        let mut body = head[8..].to_vec();
        body.extend(tags);
        head.truncate(8);
        head.extend(miniz_oxide::deflate::compress_to_vec_zlib(&body, 6));
        head
    } else {
        head[..3].copy_from_slice(b"FWS");
        head.extend(tags);
        head
    }
}

/// `FWS`, version, length (set later), stage rectangle, frame rate, frame count.
fn header_bytes(
    version: u8,
    (x0, x1, y0, y1): (i32, i32, i32, i32),
    rate: u16,
    frames: u16,
) -> Vec<u8> {
    let mut h = b"FWS".to_vec();
    h.push(version);
    h.extend([0; 4]);
    let bits = [x0, x1, y0, y1]
        .iter()
        .map(|&v| {
            33 - if v < 0 {
                (!v).leading_zeros()
            } else {
                v.leading_zeros()
            }
        })
        .max()
        .unwrap_or(1)
        .max(1);
    let mut w = Bits::default();
    w.put(bits, 5);
    for v in [x0, x1, y0, y1] {
        w.put(v as u32 & ((1u64 << bits) - 1) as u32, bits);
    }
    h.extend(w.done());
    h.extend(rate.to_le_bytes());
    h.extend(frames.to_le_bytes());
    h
}

#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, bits: u32) {
        for k in (0..bits).rev() {
            self.acc = self.acc << 1 | u64::from(v >> k & 1);
            self.n += 1;
            if self.n == 8 {
                self.out.push(self.acc as u8);
                self.acc = 0;
                self.n = 0;
            }
        }
    }

    fn done(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push((self.acc << (8 - self.n)) as u8);
        }
        self.out
    }
}

/// A tag: its code and body.
fn tag(out: &mut Vec<u8>, code: u16, body: &[u8], long: bool) {
    if body.len() < 0x3f && !long {
        out.extend((code << 6 | body.len() as u16).to_le_bytes());
    } else {
        out.extend((code << 6 | 0x3f).to_le_bytes());
        out.extend((body.len() as u32).to_le_bytes());
    }
    out.extend(body);
}

const DEFINE_SPRITE: u16 = 39;

/// The tags in `data[from..to]` with `puts` (sorted) in place: a tag holding one gets its
/// new body (a sprite its new tags), the others are copied as they are.
fn rewrite(data: &[u8], from: usize, to: usize, puts: &[Put]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(to - from);
    let mut at = from;
    while at < to {
        let short = u16::from_le_bytes(
            data.get(at..at + 2)
                .ok_or("the movie's tags end early")?
                .try_into()
                .unwrap_or_default(),
        );
        let code = short >> 6;
        let (len, head) = if short & 0x3f == 0x3f {
            let l = data
                .get(at + 2..at + 6)
                .ok_or("the movie's tags end early")?;
            (
                u32::from_le_bytes(l.try_into().unwrap_or_default()) as usize,
                6,
            )
        } else {
            ((short & 0x3f) as usize, 2)
        };
        let (b, e) = (at + head, (at + head + len).min(to));
        let mine: Vec<&Put> = puts
            .iter()
            .filter(|p| p.range.0 >= b && p.range.1 <= e)
            .collect();
        if mine.is_empty() {
            out.extend(&data[at..e]);
        } else if code == DEFINE_SPRITE {
            let mut body = data[b..b + 4].to_vec();
            let inner: Vec<Put> = mine
                .iter()
                .map(|p| Put {
                    range: p.range,
                    fix: p.fix,
                    bytes: p.bytes.clone(),
                })
                .collect();
            body.extend(rewrite(data, b + 4, e, &inner)?);
            tag(&mut out, code, &body, head == 6);
        } else {
            let mut body = Vec::with_capacity(len);
            let mut cur = b;
            for p in mine {
                body.extend(&data[cur..p.range.0]);
                // The record's length field, already copied: before the actions.
                let end = body.len();
                match p.fix {
                    Fix::None => {}
                    Fix::Condition => {
                        let f = end - 4;
                        if body[f..f + 2] != [0, 0] {
                            let v = u16::try_from(p.bytes.len() + 4)
                                .map_err(|_| "a button's actions are too long")?;
                            body[f..f + 2].copy_from_slice(&v.to_le_bytes());
                        }
                    }
                    Fix::ClipEvent { key } => {
                        let k = usize::from(key);
                        let f = end - 4 - k;
                        let v = (p.bytes.len() + k) as u32;
                        body[f..f + 4].copy_from_slice(&v.to_le_bytes());
                    }
                }
                body.extend(&p.bytes);
                cur = p.range.1;
            }
            body.extend(&data[cur..e]);
            tag(&mut out, code, &body, head == 6);
        }
        at = e;
    }
    Ok(out)
}

/// A movie made from the text alone.
fn new_swf(kind: Kind, src: &str) -> Result<Vec<u8>, Error> {
    let m = new_movie(src, kind)?;
    let mut tags = Vec::new();
    let attributes = m
        .attributes
        .unwrap_or(if kind == Kind::Avm2 { 0x08 } else { 0 });
    if m.version >= 8 {
        tag(&mut tags, 69, &attributes.to_le_bytes(), false);
    }
    if let Some(c) = m.background {
        tag(
            &mut tags,
            9,
            &[(c >> 16) as u8, (c >> 8) as u8, c as u8],
            false,
        );
    }
    let mut frames = m.frames.max(1);
    match kind {
        Kind::Avm1 => {
            let mut by_frame: Vec<Vec<Vec<u8>>> = vec![Vec::new(); frames as usize];
            for b in avm1::assemble_plain(src)? {
                let frame = match (b.kind.as_str(), b.attr("sprite"), b.attr("frame")) {
                    ("doaction", None, Some(f)) => f.parse::<u16>().ok().filter(|&f| f >= 1),
                    ("doaction", None, None) => Some(1),
                    _ => None,
                };
                let Some(f) = frame else {
                    return text::err(
                        b.line,
                        format!(
                            "a new movie has only its main timeline's frames: .{} needs the movie it came from (.movie)",
                            b.kind
                        ),
                    );
                };
                if f > frames {
                    frames = f;
                    by_frame.resize(f as usize, Vec::new());
                }
                by_frame[f as usize - 1].push(b.bytes);
            }
            for actions in by_frame {
                for a in actions {
                    tag(&mut tags, 12, &a, false);
                }
                tag(&mut tags, 1, &[], false);
            }
        }
        Kind::Avm2 => {
            for b in avm2::assemble_onto_plain(src, &mut |_, _| None)? {
                if b.attr("part") == Some("true") {
                    return text::err(
                        b.line,
                        "part of an ABC block (part=true) needs the movie it came from (.movie)",
                    );
                }
                let mut body = Vec::new();
                let flags = b.attr("flags").and_then(parse_num).unwrap_or(1) as u32;
                body.extend(flags.to_le_bytes());
                body.extend(b.attr("name").unwrap_or("").as_bytes());
                body.push(0);
                body.extend(as3c_abc::write(&b.abc));
                tag(&mut tags, 82, &body, true);
            }
            if !m.symbols.is_empty() {
                let mut body = (m.symbols.len() as u16).to_le_bytes().to_vec();
                for (id, name) in &m.symbols {
                    body.extend(id.to_le_bytes());
                    body.extend(name);
                    body.push(0);
                }
                tag(&mut tags, 76, &body, false);
            }
            for _ in 0..frames {
                tag(&mut tags, 1, &[], false);
            }
        }
    }
    tag(&mut tags, 0, &[], false);
    let tw = |px: f64| (px * 20.0).round() as i32;
    let rate = (m.rate * 256.0).round().clamp(0.0, 65535.0) as u16;
    let head = header_bytes(m.version, (0, tw(m.width), 0, tw(m.height)), rate, frames);
    Ok(finish(head, tags, m.version >= 6))
}
