//! A movie's scripts as assembly: every action block (frames, `#initclip`, buttons, clip
//! events) as `.avm1`, or every ABC block as `.avm2`.

use crate::avm1::{self, Notes};
use crate::avm2;
use std::fmt::Write as _;

/// Which assembly language a disassembly is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Avm1,
    Avm2,
}

impl Kind {
    /// The file extension: `avm1` or `avm2`.
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Avm1 => "avm1",
            Kind::Avm2 => "avm2",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Disassembly {
    pub kind: Kind,
    pub text: String,
}

#[derive(Default)]
pub struct Options<'a> {
    /// The movie's SWD debug file (ActionScript 1.0 and 2.0), for source line comments.
    pub swd: Option<&'a [u8]>,
    /// The text of a `debugfile` (ActionScript 3.0), for source line comments.
    pub sources: Option<avm2::Sources<'a>>,
    pub abc: avm2::Options,
    /// Shown in the first comment: where the movie came from.
    pub name: Option<&'a str>,
    /// The movie's file, written as `.movie swf="…"`: the assembler puts the code back
    /// into it.
    pub movie: Option<&'a str>,
}

impl std::fmt::Debug for Options<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("abc", &self.abc)
            .finish_non_exhaustive()
    }
}

/// The movie (or `.swc`, or a bare `.abc`) as assembly text.
pub fn disassemble(bytes: &[u8], opts: &Options) -> Result<Disassembly, String> {
    if bytes.starts_with(b"PK") {
        let zip = as3c::swc::Zip::open(bytes).map_err(|e| e.0)?;
        let swf = zip.read("library.swf").map_err(|e| e.0)?;
        return disassemble(&swf, opts);
    }
    if !matches!(bytes.get(..3), Some(b"FWS" | b"CWS" | b"ZWS")) {
        let f = as3c_abc::read(bytes).map_err(|e| format!("not a SWF, SWC or ABC file ({e})"))?;
        let mut text = header_comment(opts, "AVM2");
        text.push_str(&avm2::disassemble(&f, "", opts.abc, opts.sources));
        return Ok(Disassembly {
            kind: Kind::Avm2,
            text,
        });
    }
    let m = Opened::new(bytes)?;
    let buf = &m.buf;
    let parsed = swf::parse_swf(buf).map_err(|e| e.to_string())?;
    let mut w = Walk::new(buf, m.base, opts, false);
    w.walk(&parsed.tags);
    let h = &parsed.header;
    let as3 = parsed.header.version() >= 9 && w.blocks2 > 0 || w.blocks1 == 0 && w.blocks2 > 0;
    let mut text = header_comment(opts, if as3 { "AVM2" } else { "AVM1" });
    let r = h.stage_size();
    let _ = write!(
        text,
        ".swf version={} frames={} rate={} width={} height={}",
        h.version(),
        h.num_frames(),
        h.frame_rate().to_f32(),
        twips(r.x_max.get() - r.x_min.get()),
        twips(r.y_max.get() - r.y_min.get()),
    );
    if let Some(c) = w.background {
        let _ = write!(text, " background=0x{:02x}{:02x}{:02x}", c.r, c.g, c.b);
    }
    if let Some(a) = w.attributes {
        let _ = write!(text, " attributes=0x{a:02x}");
    }
    text.push('\n');
    if let Some(m) = opts.movie {
        let _ = writeln!(
            text,
            "; the code is put back into this movie (without it, a new movie is made)\n.movie swf={}",
            crate::text::quote(m.as_bytes())
        );
    }
    if as3 {
        if w.blocks1 > 0 {
            let _ = writeln!(
                text,
                "; also {} ActionScript 1.0/2.0 block(s), not shown",
                w.blocks1
            );
        }
        text.push_str(&w.avm2);
        Ok(Disassembly {
            kind: Kind::Avm2,
            text,
        })
    } else {
        if w.blocks1 == 0 {
            text.push_str("; no scripts\n");
        }
        text.push_str(&w.avm1);
        Ok(Disassembly {
            kind: Kind::Avm1,
            text,
        })
    }
}

fn header_comment(opts: &Options, what: &str) -> String {
    match opts.name {
        Some(n) => format!("; {what} assembly of {n} (SplashCraft)\n"),
        None => format!("; {what} assembly (SplashCraft)\n"),
    }
}

/// Where a script block sits in a movie, for the assembler to put a new one there.
#[derive(Clone, Debug)]
pub struct Place {
    /// `doaction`, `initaction`, `button`, `clipevent` or `abc`.
    pub kind: String,
    /// Its settings as the disassembly writes them (`sprite=5 frame=2`).
    pub attrs: Vec<(String, String)>,
    /// The bytecode there.
    pub bytes: Vec<u8>,
    /// Its range in the movie's tag data.
    pub(crate) range: (usize, usize),
    pub(crate) fix: Fix,
}

impl Place {
    /// Its directive, without the dot: `doaction sprite=5 frame=2`.
    pub fn head(&self) -> String {
        let mut h = self.kind.clone();
        for (k, v) in &self.attrs {
            let _ = write!(h, " {k}={v}");
        }
        h
    }
}

/// The length field before a block's bytecode, which follows its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fix {
    None,
    /// A button condition record: u16 at -4, the offset of the next one (4 + the actions'
    /// size), 0 for the last.
    Condition,
    /// A clip event record: u32 before the key byte (if any), the size of the actions and
    /// that byte.
    ClipEvent {
        key: bool,
    },
}

/// Twips as pixels: `550`, `12.5`.
fn twips(t: i32) -> String {
    if t % 20 == 0 {
        (t / 20).to_string()
    } else {
        format!("{}", t as f64 / 20.0)
    }
}

/// A movie, uncompressed.
pub(crate) struct Opened {
    pub buf: swf::SwfBuf,
    /// The uncompressed movie's header (signature to frame count), when known: offset `base`
    /// of the tag data.
    pub head: Option<Vec<u8>>,
    pub base: usize,
    pub signature: [u8; 3],
}

impl Opened {
    pub fn new(bytes: &[u8]) -> Result<Opened, String> {
        // The uncompressed movie, header included, for SWD offsets.
        let full: Option<Vec<u8>> = match bytes.get(..3) {
            Some(b"FWS") => Some(bytes.to_vec()),
            Some(b"CWS") => {
                let mut u = bytes[..8].to_vec();
                u[0] = b'F';
                u.extend(
                    miniz_oxide::inflate::decompress_to_vec_zlib(&bytes[8..])
                        .map_err(|e| format!("{e:?}"))?,
                );
                Some(u)
            }
            Some(b"ZWS") => None,
            _ => return Err("not a SWF movie".into()),
        };
        let buf =
            swf::decompress_swf(full.as_deref().unwrap_or(bytes)).map_err(|e| e.to_string())?;
        // Some movies declare fewer bytes than they hold: the player reads what they declare.
        let base = full.as_ref().map_or(0, |f| {
            let declared = u32::from_le_bytes([f[4], f[5], f[6], f[7]]) as usize;
            f.len().min(declared).saturating_sub(buf.data.len())
        });
        Ok(Opened {
            head: full.map(|f| f[..base].to_vec()),
            base,
            signature: [bytes[0], bytes[1], bytes[2]],
            buf,
        })
    }
}

impl<'o> Walk<'o> {
    fn new(buf: &swf::SwfBuf, base: usize, opts: &'o Options<'o>, quiet: bool) -> Walk<'o> {
        Walk {
            base,
            start: buf.data.as_ptr() as usize,
            places: Vec::new(),
            quiet,
            background: None,
            attributes: None,
            swd: opts.swd.and_then(crate::swd::read),
            avm1: String::new(),
            avm2: String::new(),
            blocks1: 0,
            blocks2: 0,
            opts,
            exports: Default::default(),
        }
    }

    fn walk(&mut self, tags: &[swf::Tag]) {
        for t in tags {
            if let swf::Tag::ExportAssets(v) = t {
                for a in v {
                    self.exports
                        .insert(a.id, a.name.to_string_lossy(swf::UTF_8));
                }
            }
        }
        self.tags(tags, None);
    }
}

/// Where each script block of `movie` is, in the order the disassembly lists them.
pub fn places(movie: &[u8]) -> Result<Vec<Place>, String> {
    let m = Opened::new(movie)?;
    let parsed = swf::parse_swf(&m.buf).map_err(|e| e.to_string())?;
    let opts = Options::default();
    let mut w = Walk::new(&m.buf, m.base, &opts, true);
    w.walk(&parsed.tags);
    Ok(w.places)
}

struct Walk<'o> {
    /// Offset in the uncompressed movie of the tag data's start, and its address.
    base: usize,
    start: usize,
    places: Vec<Place>,
    /// Places only: no text.
    quiet: bool,
    background: Option<swf::Color>,
    attributes: Option<u32>,
    swd: Option<crate::swd::Swd>,
    avm1: String,
    avm2: String,
    blocks1: usize,
    blocks2: usize,
    opts: &'o Options<'o>,
    exports: std::collections::HashMap<u16, String>,
}

pub(crate) const CLIP_EVENTS: [&str; 19] = [
    "load",
    "enterFrame",
    "unload",
    "mouseMove",
    "mouseDown",
    "mouseUp",
    "keyDown",
    "keyUp",
    "data",
    "initialize",
    "press",
    "release",
    "releaseOutside",
    "rollOver",
    "rollOut",
    "dragOver",
    "dragOut",
    "keyPress",
    "construct",
];

pub(crate) const BUTTON_EVENTS: [&str; 9] = [
    "rollOver",
    "rollOut",
    "press",
    "release",
    "dragOut",
    "dragOver",
    "releaseOutside",
    "dragOverDown",
    "dragOutDown",
];

fn names(bits: u32, names: &[&str]) -> String {
    let v: Vec<&str> = (0..names.len())
        .filter(|k| bits & (1 << k) != 0)
        .map(|k| names[k])
        .collect();
    v.join(", ")
}

impl Walk<'_> {
    fn offset(&self, s: &[u8]) -> usize {
        (s.as_ptr() as usize).wrapping_sub(self.start) + self.base
    }

    /// Source comments for the actions in `s`.
    fn notes(&self, s: &[u8]) -> Notes {
        let mut out = Notes::new();
        let Some(swd) = &self.swd else { return out };
        let at = self.offset(s);
        let mut lines: Vec<&(usize, u32, u32)> = swd
            .lines
            .iter()
            .filter(|(o, _, _)| *o >= at && *o < at + s.len())
            .collect();
        lines.sort_by_key(|(o, _, l)| (*o, *l));
        let mut module = None;
        for &&(o, m, l) in &lines {
            let v = out.entry(o - at).or_default();
            if module != Some(m) {
                module = Some(m);
                if let Some((name, _)) = swd.scripts.get(&m) {
                    v.push(format!("script: {name}"));
                }
            }
            let t = swd.line_text(m, l).map(str::trim).unwrap_or("");
            v.push(if t.is_empty() {
                format!("line {l}")
            } else {
                format!("{l}: {t}")
            });
        }
        out
    }

    fn place(&mut self, kind: &str, attrs: Vec<(String, String)>, data: &[u8], fix: Fix) {
        let at = (data.as_ptr() as usize).wrapping_sub(self.start);
        self.places.push(Place {
            kind: kind.into(),
            attrs,
            bytes: data.to_vec(),
            range: (at, at + data.len()),
            fix,
        });
    }

    fn block(
        &mut self,
        kind: &str,
        attrs: Vec<(String, String)>,
        comment: Option<String>,
        data: &[u8],
        fix: Fix,
    ) {
        self.blocks1 += 1;
        self.place(kind, attrs, data, fix);
        if self.quiet {
            return;
        }
        let head = self.places.last().map(Place::head).unwrap_or_default();
        self.avm1.push('\n');
        if let Some(c) = comment {
            let _ = writeln!(self.avm1, "; {c}");
        }
        let _ = writeln!(self.avm1, ".{head}");
        let notes = self.notes(data);
        self.avm1.push_str(&avm1::disassemble(data, &notes));
        self.avm1.push_str(".end\n");
    }

    fn tags(&mut self, tags: &[swf::Tag], sprite: Option<u16>) {
        let mut frame = 1u32;
        let kv = |k: &str, v: String| (k.to_owned(), v);
        let sp: Vec<(String, String)> = sprite
            .map(|s| kv("sprite", s.to_string()))
            .into_iter()
            .collect();
        for t in tags {
            match t {
                swf::Tag::ShowFrame => frame += 1,
                swf::Tag::DefineSprite(s) => self.tags(&s.tags, Some(s.id)),
                swf::Tag::SetBackgroundColor(c) if sprite.is_none() => self.background = Some(*c),
                swf::Tag::FileAttributes(a) if sprite.is_none() => {
                    self.attributes = Some(a.bits().into())
                }
                swf::Tag::DoAction(d) => {
                    let mut a = sp.clone();
                    a.push(kv("frame", frame.to_string()));
                    self.block("doaction", a, None, d, Fix::None);
                }
                swf::Tag::DoInitAction { id, action_data } => {
                    let c = self.exports.get(id).map(|n| format!("#initclip for {n}"));
                    self.block(
                        "initaction",
                        vec![kv("sprite", id.to_string())],
                        c,
                        action_data,
                        Fix::None,
                    );
                }
                swf::Tag::DefineButton(b) | swf::Tag::DefineButton2(b) => {
                    let v2 = matches!(t, swf::Tag::DefineButton2(_));
                    for a in &b.actions {
                        let c = a.conditions.bits();
                        let (attrs, mut comment) = if v2 {
                            (
                                vec![
                                    kv("id", b.id.to_string()),
                                    kv("condition", format!("0x{c:04x}")),
                                ],
                                names(c.into(), &BUTTON_EVENTS),
                            )
                        } else {
                            (vec![kv("id", b.id.to_string())], "release".into())
                        };
                        if let Some(k) = a.key_press() {
                            let _ = write!(
                                comment,
                                "{}keyPress {}",
                                if comment.is_empty() { "" } else { ", " },
                                k
                            );
                        }
                        let fix = if v2 { Fix::Condition } else { Fix::None };
                        self.block(
                            "button",
                            attrs,
                            Some(format!("on ({comment})")),
                            a.action_data,
                            fix,
                        );
                    }
                }
                swf::Tag::PlaceObject(p) => {
                    let Some(ca) = &p.clip_actions else { continue };
                    let placed = match p.action {
                        swf::PlaceObjectAction::Place(c) | swf::PlaceObjectAction::Replace(c) => {
                            format!(" of {c}")
                        }
                        swf::PlaceObjectAction::Modify | swf::PlaceObjectAction::None => {
                            String::new()
                        }
                    };
                    let name = p
                        .name
                        .map(|n| format!(" \"{}\"", n.to_string_lossy(swf::UTF_8)))
                        .unwrap_or_default();
                    for r in &ca.records {
                        let e = r.events.bits();
                        let c = format!(
                            "onClipEvent ({}) on the instance{name}{placed}",
                            names(e, &CLIP_EVENTS)
                        );
                        let mut a = sp.clone();
                        a.push(kv("frame", frame.to_string()));
                        a.push(kv("depth", p.depth.to_string()));
                        a.push(kv("events", format!("0x{e:08x}")));
                        if let Some(k) = r.key_code {
                            a.push(kv("key", k.to_string()));
                        }
                        let fix = Fix::ClipEvent {
                            key: r.key_code.is_some(),
                        };
                        self.block("clipevent", a, Some(c), r.action_data, fix);
                    }
                }
                swf::Tag::DoAbc(d) => self.abc(d, ""),
                swf::Tag::DoAbc2(d) => {
                    let h = format!(
                        " name={} flags={}",
                        crate::text::quote(d.name.as_bytes()),
                        d.flags.bits()
                    );
                    self.abc(d.data, &h);
                }
                swf::Tag::SymbolClass(links) if !self.quiet => {
                    // A new movie (no `.movie` to put the code into) links these.
                    self.avm2.push('\n');
                    for l in links {
                        let _ = writeln!(
                            self.avm2,
                            ".symbol id={} class={}",
                            l.id,
                            crate::text::quote(l.class_name.as_bytes())
                        );
                    }
                }
                _ => {}
            }
        }
    }

    fn abc(&mut self, data: &[u8], header: &str) {
        self.blocks2 += 1;
        self.place("abc", Vec::new(), data, Fix::None);
        if self.quiet {
            return;
        }
        self.avm2.push('\n');
        match as3c_abc::read(data) {
            Ok(f) => self.avm2.push_str(&avm2::disassemble(
                &f,
                header,
                self.opts.abc,
                self.opts.sources,
            )),
            Err(e) => {
                let _ = writeln!(self.avm2, "; this ABC block can't be read: {e}");
                let _ = writeln!(self.avm2, "; {}", crate::text::hex(data));
            }
        }
    }
}

/// The file an ActionScript 3.0 compiler's `debugfile` names: `dir;package;File.as` is
/// `dir/package/File.as`; other names are as they are.
pub fn debug_file_path(name: &str) -> String {
    let parts: Vec<&str> = name.split(';').collect();
    if parts.len() == 3 {
        let mut p = std::path::PathBuf::from(parts[0]);
        for seg in parts[1].split(['\\', '/', '.']).filter(|s| !s.is_empty()) {
            p.push(seg);
        }
        p.push(parts[2]);
        p.to_string_lossy().into_owned()
    } else {
        name.to_owned()
    }
}
