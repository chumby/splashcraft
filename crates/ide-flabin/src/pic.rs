//! The scene (`P n id` / `Page N`) and symbol (`S n id` / `Symbol N`) streams: a tree of
//! `CPic*` objects, read strictly. Layouts after fla-decoder's `docs/FORMAT.md` (MIT) and
//! fla-viewer's fixes (ISC), corrected from bytes as `docs/binary-fla.md` records; the
//! prototype is `tools/flabin/walk.py`. Anything not accounted for stops the walk with its
//! position and reason (no resyncing).

use crate::archive::{Reader, Result, Table, Tag, latin1, utf16};

/// `CPicObj`'s fields, which every object starts with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Obj {
    pub schema: u8,
    pub flags: u8,
    pub children: Vec<Node>,
    /// Registration point in twips (`INT_MIN` when unset).
    pub point: Option<(i32, i32)>,
    pub extra1: Option<u8>,
    /// For a symbol instance: cache as bitmap.
    pub extra2: Option<u8>,
}

/// A 2D matrix: a–d in 16.16 fixed point, tx/ty in twips.
pub type Matrix = [i32; 6];

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Page(Page),
    Layer(Layer),
    Frame(Frame),
    Shape(Shape),
    Instance(Instance),
    Text(Text),
    Bitmap(Bitmap),
    Video(Video),
    CompiledClip(CompiledClipInstance),
    /// A shape tween's pairing (a frame's `CPicMorphShape`).
    Morph(Morph),
    /// A `CObList` (a frame's shape hints).
    List(Vec<Node>),
    /// A shape hint (`CMorphHintItem`).
    Hint(MorphHint),
    /// A reference to an object already read.
    Ref(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub obj: Obj,
    pub schema: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub obj: Obj,
    pub schema: u8,
    pub name: String,
    /// The layer the editor last had selected.
    pub current: bool,
    pub locked: bool,
    pub hidden: bool,
    /// Outline colour, RGBA with red in the low byte.
    pub color: u32,
    pub mode: u8,
    pub parent: Option<Box<Node>>,
    /// The single bytes after the parent reference.
    pub tail: Vec<u8>,
    /// Its object-table index (what references to it name).
    pub index: u32,
}

/// A page's layers in stored order (bottom first), with references resolved: a layer
/// first named as another's parent is written there, inside that layer's record, and its
/// own place in the list holds a reference to it.
pub fn page_layers(p: &Page) -> Vec<&Layer> {
    fn collect<'a>(l: &'a Layer, by_index: &mut std::collections::HashMap<u32, &'a Layer>) {
        by_index.insert(l.index, l);
        if let Some(Node::Layer(p)) = l.parent.as_deref() {
            collect(p, by_index);
        }
    }
    let mut by_index = std::collections::HashMap::new();
    for n in &p.obj.children {
        if let Node::Layer(l) = n {
            collect(l, &mut by_index);
        }
    }
    p.obj
        .children
        .iter()
        .filter_map(|n| match n {
            Node::Layer(l) => Some(*by_index.get(&l.index).unwrap_or(&l)),
            Node::Ref(i) => by_index.get(i).copied(),
            _ => None,
        })
        .collect()
}

impl Layer {
    /// The layer type, from `mode` (corpus: checked against the same documents saved by legacy 5
    /// and against published SWFs' clip depths): 1 guide, 3 folder (its children include guides and
    /// masks; usually no frames), 4 mask, else normal. Masked and guided layers are normal layers
    /// with a parent.
    pub fn layer_type(&self) -> &'static str {
        match self.mode {
            1 => "guide",
            3 => "folder",
            4 => "mask",
            _ => "normal",
        }
    }

    /// The table index of its parent layer (a mask, guide or folder), if any.
    pub fn parent_index(&self) -> Option<u32> {
        match self.parent.as_deref()? {
            Node::Layer(p) => Some(p.index),
            Node::Ref(i) => Some(*i),
            _ => None,
        }
    }

    /// The layer's keyframes, in order.
    pub fn frames(&self) -> impl Iterator<Item = &Frame> {
        self.obj.children.iter().filter_map(|n| match n {
            Node::Frame(f) => Some(f),
            _ => None,
        })
    }
}

/// A classic tween's custom ease: one curve for all properties, and the six curves.
pub type CustomEase = (bool, Vec<Vec<(f64, f64)>>);

/// A keyframe: its own shape (drawn content), its elements (children), and its fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub shape: Shape,
    pub schema: u8,
    /// Frames the keyframe spans.
    pub duration: u16,
    pub key_mode: u16,
    /// The sound it starts: the media item's number (0 none).
    pub sound: u16,
    /// Envelope points: (position at 44 kHz, left level, right level).
    pub envelope: Vec<(u32, u16, u16)>,
    pub loops: u16,
    /// 0 event, 1 start, 2 stop, 3 stream.
    pub sync: u8,
    pub timeline: Option<Timeline>,
    /// The label first (empty for none).
    pub strings: Vec<String>,
    /// The `u16` before the label (schema > 7).
    pub word7: u16,
    /// The `u32` after the rotation (schema > 11).
    pub word11: u32,
    /// The `u32`s after the second string (schema > 19) and the sound effect (schema ≥ 22).
    pub word19: u32,
    pub word22: u32,
    /// The tween's ease, -100 (in) to 100 (out).
    pub acceleration: i16,
    /// A motion tween's rotation: (0 auto, 1 clockwise, 2 counter-clockwise; times).
    pub rotate: (u32, u32),
    /// A shape tween's blend: 1 angular.
    pub blend: u32,
    /// The sound's effect: 0 none, 1 left channel, 2 right channel, 3 fade left to right,
    /// 4 fade right to left, 5 fade in, 6 fade out, 7 custom (JSFL's order).
    pub sound_effect: u32,
    /// A shape tween's pairing of the two keyframes' outlines.
    pub morph: Option<Morph>,
    pub hints: Vec<MorphHint>,
    /// A classic tween's custom ease (frame schema >= 24): whether one curve serves every
    /// property, and the six curves (all, position, rotation, scale, color, filters), each
    /// as (in-control, anchor, out-control) per anchor (corpus Mutants episode2).
    pub custom_ease: Option<CustomEase>,
}

/// A shape tween's `CPicMorphShape`: the start keyframe's outlines paired curve by curve with the
/// next keyframe's, legacy 5.5's `<MorphShape>`. Points are in XFL's morph unit, 1/256 of what XFL
/// spells out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Morph {
    pub segments: Vec<MorphSegment>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MorphSegment {
    /// Stroke 1, stroke 2, fill 1, fill 2; -1 for none.
    pub styles: [i32; 4],
    pub start_a: (i32, i32),
    pub start_b: (i32, i32),
    pub curves: Vec<MorphCurve>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MorphCurve {
    pub control_a: (i32, i32),
    pub anchor_a: (i32, i32),
    pub control_b: (i32, i32),
    pub anchor_b: (i32, i32),
    pub line: bool,
}

/// A shape hint: its point in the start and the end shape.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphHint {
    pub start: (i32, i32),
    pub end: (i32, i32),
    pub key: u32,
}

/// The timeline sub-record (`FUN_8facd0`) of frames and instances, holding their
/// ActionScript.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timeline {
    pub kind: u32,
    pub format: u32,
    pub ids: Vec<u32>,
    /// The ActionScript: a frame's script; an instance's handlers.
    pub script: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shape {
    pub obj: Obj,
    pub schema: u8,
    pub matrix: Matrix,
    pub data: ShapeData,
    /// A rectangle or oval primitive's own fields (`CPicRect`, `CPicOval`: a shape, its
    /// outline drawn, then these).
    pub primitive: Option<Primitive>,
}

/// A primitive's fields after its shape (docs/binary-fla.md "Primitives").
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    /// `u8` 3, `u8` lock (1 in all 69 corpus rectangles), four `s32` corner radii (twips;
    /// equal in every corpus rectangle, so their order is assumed).
    Rect { lock: bool, radii: [i32; 4] },
    /// `u8` 3, `u8` close path, its box (left, right, top, bottom, twips), `f32` start angle, end
    /// angle and inner radius (degrees, percent).
    Oval {
        close_path: bool,
        bounds: [i32; 4],
        start: f32,
        end: f32,
        inner: f32,
    },
}

fn primitive_tail(r: &mut Reader<'_>, oval: bool) -> Result<Primitive> {
    if r.u8()? != 3 {
        r.p -= 1;
        return r.stop("primitive schema not known");
    }
    let flag = r.u8()?;
    let four = [r.s32()?, r.s32()?, r.s32()?, r.s32()?];
    Ok(if oval {
        Primitive::Oval {
            close_path: flag != 0,
            bounds: four,
            start: r.f32()?,
            end: r.f32()?,
            inner: r.f32()?,
        }
    } else {
        Primitive::Rect {
            lock: flag != 0,
            radii: four,
        }
    })
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShapeData {
    pub schema: u8,
    pub fills: Vec<Fill>,
    pub lines: Vec<Line>,
    pub edges: Vec<Edge>,
    pub cubics: Vec<Cubic>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    /// A colour (RGBA as stored).
    Solid(u32),
    Gradient {
        kind: u8,
        matrix: Matrix,
        /// The 8 bytes after the stop count (the last may be a focal point).
        extra: Vec<u8>,
        /// (position, RGBA).
        stops: Vec<(u8, u32)>,
    },
    Bitmap {
        kind: u8,
        matrix: Matrix,
        id: u16,
    },
    /// Subtype 0x20 (not identified): matrix, id, 8 bytes.
    Other {
        kind: u8,
        matrix: Matrix,
        id: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub color: u32,
    pub flags: u16,
    /// The 4-byte packed inline fill.
    pub inline: (i16, u16),
    /// Caps, joins and miter limit (shape record schema > 2).
    pub caps: Option<[u8; 6]>,
    pub fill: Option<Fill>,
}

/// One edge: quadratic, in 1/256 twip (XFL's edge unit: checked against the corpus SWFs;
/// FORMAT.md's 1/2560 px is twice too big); deltas from the previous point.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub flags: u8,
    /// The byte after a straight edge (shape records of schema 6 and later; 0 otherwise).
    pub tail: u8,
    /// (line, fill 0, fill 1), 1-based, when the edge changes styles.
    pub style: Option<(u16, u16, u16)>,
    pub from: (i32, i32),
    pub control: (i32, i32),
    pub to: (i32, i32),
}

impl Edge {
    pub fn is_straight(&self) -> bool {
        (self.flags >> 2) & 3 == 0
    }
}

/// One cubic-section entry (raw for now).
#[derive(Debug, Clone, PartialEq)]
pub struct Cubic {
    pub points: [(i32, i32); 4],
    pub list: Vec<((i32, i32), u16)>,
    pub flags: u8,
    pub extra: Vec<(i32, i32)>,
}

/// A placed symbol: `CPicSymbol` (graphic), `CPicSprite` (movie clip), `CPicButton`.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    pub class: InstanceClass,
    pub obj: Obj,
    pub symbol_schema: u8,
    pub matrix: Matrix,
    /// A graphic's first frame, then (?) loop mode.
    pub field_b0: u16,
    pub field_cc: u16,
    /// (multiplier / 256, offset) for alpha, red, green, blue.
    pub color: [(u16, i16); 4],
    /// 0 none, 3 advanced, 4 alpha.
    pub color_mode: u16,
    pub color_percent: u16,
    pub tint: u32,
    pub filters: Vec<Filter>,
    /// 1 normal, 3 multiply…
    pub blend: u32,
    pub section_schema: u8,
    pub timeline: Option<Timeline>,
    pub name: String,
    /// A component instance's parameters (FLA v6-era components; empty otherwise).
    pub parameters: Vec<crate::contents::Parameter>,
    /// The library symbol: N of `S N id` / `Symbol N`.
    pub library: Option<u32>,
    pub component_xml: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceClass {
    Graphic,
    MovieClip,
    Button,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub obj: Obj,
    pub schema: u8,
    pub matrix: Matrix,
    /// left, right, top, bottom in twips.
    pub bounds: [i32; 4],
    pub flags: u32,
    pub variable: String,
    /// Accessibility data follows the instance name (its contents aren't kept).
    pub accessible: bool,
    /// The characters embedded beside the ranges (flag 0x2000).
    pub embedded: String,
    /// The character ranges it embeds, by number ("17", "1|2|4|3"; schema 12 and later).
    pub ranges: String,
    pub master: Option<Run>,
    /// (run, characters) chunks.
    pub chunks: Vec<(Run, String)>,
    pub instance: String,
    pub filters: Vec<Filter>,
    /// Its bytes from the matrix to the first run (development aid).
    pub head: Vec<u8>,
    /// Its width follows the text (`autoExpand`; static single-line text, and dynamic).
    pub auto_expand: bool,
}

impl Text {
    pub fn text(&self) -> String {
        self.chunks.iter().map(|c| c.1.as_str()).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub schema: u8,
    /// Font size in twips.
    pub size: u16,
    pub font: String,
    pub color: u32,
    /// The rendering bytes: `mode[0]` non-zero for Anti-alias for animation (0x22, 0x03),
    /// `mode[1]` bit 0x80 for Bitmap text (run schema ≥ 3).
    pub mode: [u8; 2],
    pub bold: bool,
    pub italic: bool,
    /// Use screen spacing (`useScreenSpacing`).
    pub screen_spacing: bool,
    pub auto_kern: bool,
    pub align: u8,
    /// Line spacing in twips (40 = legacy 5.5's default 2 px).
    pub line_spacing: u16,
    /// The four `u16`s after the line spacing (not understood: indent, margins…).
    pub more: [u16; 4],
    /// Anti-alias for readability (run schema >= 11; `None` before).
    pub readability: Option<bool>,
    /// The face's PostScript name (run schema 15).
    pub postscript: Option<String>,
    /// Its bytes (development aid).
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bitmap {
    pub obj: Obj,
    pub schema: u8,
    pub matrix: Matrix,
    /// The media item's number.
    pub media: u16,
    pub filters: Vec<Filter>,
}

/// A video instance (`CPicVideoStream`).
#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub obj: Obj,
    pub schema: u8,
    pub matrix: Matrix,
    /// left, right, top, bottom in twips (160 × 120 px for a new video object).
    pub bounds: [i32; 4],
    pub name: String,
    /// The media item's number.
    pub media: u16,
}

/// An instance of a compiled clip (`CPicSwf`: a v2 component on the stage).
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledClipInstance {
    pub obj: Obj,
    pub schema: u8,
    pub matrix: Matrix,
    /// The compiled clip's media number.
    pub media: u16,
    pub name: String,
    /// The instance's parameters (`<Inspectable>` values).
    pub parameters: Vec<crate::contents::Parameter>,
    /// `dataBindingXML`.
    pub data_binding: String,
}

/// A filter on an instance, bitmap or text (docs/binary-fla.md "Filters").
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// Drop shadow (kind 0), blur (1) and glow (2) share one layout; each kind uses
    /// its own fields of it.
    Shadow {
        kind: u8,
        /// The six bytes after the kind (`04 01 01 00 00 00` in every corpus filter).
        head: [u8; 6],
        /// R, G, B, A.
        color: [u8; 4],
        distance: f32,
        blur_x: f32,
        blur_y: f32,
        /// Radians.
        angle: f32,
        inner: bool,
        knockout: bool,
        /// 1 low, 2 medium, 3 high.
        quality: u32,
        /// Percent.
        strength: u32,
        hide_object: bool,
    },
    /// Adjust Color (kind 6).
    Adjust {
        head: [u8; 6],
        brightness: f32,
        contrast: f32,
        saturation: f32,
        hue: f32,
    },
}

/// Reads a whole scene or symbol stream: a leading byte, then the root object.
pub fn read_stream(b: &[u8]) -> Result<Node> {
    let mut r = Reader::new(b);
    let mut t = Table::default();
    r.u8()?;
    let root = match object(&mut r, &mut t)? {
        Some(n) => n,
        None => return r.stop("empty stream"),
    };
    if r.p != b.len() {
        return r.stop(format!("{} bytes left over", b.len() - r.p));
    }
    Ok(root)
}

fn object(r: &mut Reader<'_>, t: &mut Table) -> Result<Option<Node>> {
    let at = r.p;
    let name = match t.read_tag(r)? {
        Tag::Null => return Ok(None),
        Tag::Ref(i) => return Ok(Some(Node::Ref(i))),
        Tag::New(name) => name,
    };
    r.stack.push(name.clone());
    let node = match name.as_str() {
        "CPicPage" => Node::Page(page(r, t)?),
        "CPicLayer" => {
            let index = t.last_index();
            let mut l = layer(r, t)?;
            l.index = index;
            Node::Layer(l)
        }
        "CPicFrame" => Node::Frame(frame(r, t)?),
        "CPicShape" => Node::Shape(shape(r, t)?),
        "CPicRect" => {
            let mut sh = shape(r, t)?;
            sh.primitive = Some(primitive_tail(r, false)?);
            Node::Shape(sh)
        }
        "CPicOval" => {
            let mut sh = shape(r, t)?;
            sh.primitive = Some(primitive_tail(r, true)?);
            Node::Shape(sh)
        }
        "CPicSymbol" => Node::Instance(instance(r, t, InstanceClass::Graphic)?),
        "CPicSprite" => Node::Instance(instance(r, t, InstanceClass::MovieClip)?),
        "CPicButton" => Node::Instance(instance(r, t, InstanceClass::Button)?),
        "CPicText" => Node::Text(text(r, t)?),
        "CPicBitmap" => Node::Bitmap(bitmap(r, t)?),
        "CPicVideoStream" => Node::Video(video(r, t)?),
        "CPicSwf" => Node::CompiledClip(compiled_clip(r, t)?),
        "CPicMorphShape" => Node::Morph(morph(r, t)?),
        "CObList" => {
            let n = count(r)?;
            let mut v = Vec::new();
            for _ in 0..n {
                if let Some(c) = object(r, t)? {
                    v.push(c);
                }
            }
            Node::List(v)
        }
        "CMorphHintItem" => Node::Hint(MorphHint {
            start: point(r)?,
            end: point(r)?,
            key: r.u32()?,
        }),
        _ => {
            r.p = at;
            r.stack.pop();
            return r.stop(format!("unknown class {name}"));
        }
    };
    r.stack.pop();
    Ok(Some(node))
}

fn obj(r: &mut Reader<'_>, t: &mut Table) -> Result<Obj> {
    let mut o = Obj {
        schema: r.u8()?,
        flags: r.u8()?,
        ..Obj::default()
    };
    while let Some(c) = object(r, t)? {
        o.children.push(c);
    }
    if o.schema > 0 {
        o.point = Some((r.s32()?, r.s32()?));
    }
    if o.schema > 2 {
        o.extra1 = Some(r.u8()?);
    }
    if o.schema > 3 {
        o.extra2 = Some(r.u8()?);
    }
    Ok(o)
}

fn matrix(r: &mut Reader<'_>) -> Result<Matrix> {
    let mut m = [0; 6];
    for v in &mut m {
        *v = r.s32()?;
    }
    Ok(m)
}

fn fill(r: &mut Reader<'_>, caps: bool) -> Result<Fill> {
    let color = r.u32()?;
    let kind = r.u8()?;
    let _more = r.u8()?;
    Ok(if kind & 0x10 != 0 {
        let matrix = matrix(r)?;
        let n = r.u8()?;
        let extra = if caps { r.raw(8)?.to_vec() } else { Vec::new() };
        let mut stops = Vec::with_capacity(n as usize);
        for _ in 0..n {
            stops.push((r.u8()?, r.u32()?));
        }
        Fill::Gradient {
            kind,
            matrix,
            extra,
            stops,
        }
    } else if kind & 0x20 != 0 {
        let matrix = matrix(r)?;
        let id = r.u32()?;
        r.skip(8)?;
        Fill::Other { kind, matrix, id }
    } else if kind & 0x40 != 0 {
        let matrix = matrix(r)?;
        Fill::Bitmap {
            kind,
            matrix,
            id: r.u16()?,
        }
    } else {
        Fill::Solid(color)
    })
}

fn line(r: &mut Reader<'_>, caps: bool) -> Result<Line> {
    let color = r.u32()?;
    let flags = r.u16()?;
    let inline = (r.s16()?, r.u16()?);
    let (caps_bytes, fill) = if caps {
        let c: [u8; 6] = r.raw(6)?.try_into().unwrap_or_default();
        (Some(c), Some(self::fill(r, caps)?))
    } else {
        (None, None)
    };
    Ok(Line {
        color,
        flags,
        inline,
        caps: caps_bytes,
        fill,
    })
}

fn delta(r: &mut Reader<'_>, kind: u8) -> Result<(i32, i32)> {
    Ok(match kind {
        1 => (i32::from(r.s16()?), i32::from(r.s16()?)),
        2 => (r.s32()?, r.s32()?),
        3 => (i32::from(r.s16()?) << 7, i32::from(r.s16()?) << 7),
        _ => (0, 0),
    })
}

fn point(r: &mut Reader<'_>) -> Result<(i32, i32)> {
    Ok((r.s32()?, r.s32()?))
}

fn shape_data(r: &mut Reader<'_>, caps: bool, record_schema: u8) -> Result<ShapeData> {
    let mut d = ShapeData {
        schema: r.u8()?,
        ..ShapeData::default()
    };
    let _edge_hint = r.u32()?;
    let nf = r.u16()?;
    for _ in 0..nf {
        d.fills.push(if d.schema < 3 {
            let c = r.u32()?;
            r.u16()?;
            Fill::Solid(c)
        } else {
            fill(r, caps)?
        });
    }
    let nl = r.u16()?;
    for _ in 0..nl {
        d.lines.push(line(r, caps)?);
    }
    if d.schema >= 2 {
        let mut cur = (0i32, 0i32);
        loop {
            let flags = r.u8()?;
            if flags == 0 {
                break;
            }
            let style = if flags & 0x40 != 0 {
                Some(if flags & 0x80 != 0 {
                    (u16::from(r.u8()?), u16::from(r.u8()?), u16::from(r.u8()?))
                } else {
                    (r.u16()? & 0x7FFF, r.u16()? & 0x7FFF, r.u16()? & 0x7FFF)
                })
            } else {
                None
            };
            let d1 = delta(r, flags & 3)?;
            let d2 = delta(r, (flags >> 2) & 3)?;
            let d3 = delta(r, (flags >> 4) & 3)?;
            let from = (cur.0.wrapping_add(d1.0), cur.1.wrapping_add(d1.1));
            let control = (from.0.wrapping_add(d2.0), from.1.wrapping_add(d2.1));
            let to = (from.0.wrapping_add(d3.0), from.1.wrapping_add(d3.1));
            cur = to;
            // Straight edges of shape records of schema >= 6 end with a byte.
            let tail = if record_schema >= 6 && (flags >> 2) & 3 == 0 {
                r.u8()?
            } else {
                0
            };
            d.edges.push(Edge {
                flags,
                tail,
                style,
                from,
                control,
                to,
            });
        }
    }
    if d.schema > 4 {
        let n = r.s32()?;
        if !(0..=1_000_000).contains(&n) {
            return r.stop(format!("bad cubic count {n}"));
        }
        for _ in 0..n {
            let points = [point(r)?, point(r)?, point(r)?, point(r)?];
            if record_schema < 6 {
                // Before FLA v9 (FLA v6's shapes): the four points only.
                d.cubics.push(Cubic {
                    points,
                    list: Vec::new(),
                    flags: 0,
                    extra: Vec::new(),
                });
                continue;
            }
            let k = r.u8()?;
            let mut list = Vec::with_capacity(k as usize);
            for _ in 0..k {
                list.push((point(r)?, r.u16()?));
            }
            let flags = r.u8()?;
            let mut extra = Vec::new();
            if flags & 1 != 0 {
                extra.push(point(r)?);
            }
            if flags & 2 != 0 {
                extra.push(point(r)?);
            }
            d.cubics.push(Cubic {
                points,
                list,
                flags,
                extra,
            });
        }
    }
    Ok(d)
}

fn shape(r: &mut Reader<'_>, t: &mut Table) -> Result<Shape> {
    let obj = obj(r, t)?;
    let schema = r.u8()?;
    let matrix = matrix(r)?;
    let data = shape_data(r, schema > 2, schema)?;
    Ok(Shape {
        obj,
        schema,
        matrix,
        data,
        primitive: None,
    })
}

fn page(r: &mut Reader<'_>, t: &mut Table) -> Result<Page> {
    let obj = obj(r, t)?;
    let schema = r.u8()?;
    if schema != 4 {
        r.u16()?;
    }
    if schema >= 5 {
        r.u16()?;
    }
    if schema >= 7 {
        r.u32()?;
    }
    if schema >= 3 {
        let n = r.u32()?;
        if n > 100_000 {
            return r.stop(format!("page count {n}"));
        }
        r.skip(8 * n as usize)?;
    }
    Ok(Page { obj, schema })
}

fn layer(r: &mut Reader<'_>, t: &mut Table) -> Result<Layer> {
    let obj = obj(r, t)?;
    let schema = r.u8()?;
    let name = r.cstr()?;
    if schema <= 3 {
        r.u8()?;
    }
    let (mut current, mut locked, mut hidden) = (false, false, false);
    if schema >= 4 {
        current = r.u8()? != 0;
        // Hidden first: 796 layers of the chumby control panel with one of the two, against legacy
        // 5.5 document merged from the same files.
        hidden = r.u8()? != 0;
        locked = r.u8()? != 0;
    }
    if schema >= 5 {
        r.u32()?;
    }
    // The outline colour (RGBA, red in the low byte): #4FFF4F is stored as 4F FF 4F.
    let mut color = 0;
    if schema >= 6 {
        color = r.u32()?;
        r.u32()?;
    }
    if schema >= 8 {
        r.u32()?;
    }
    let mode = r.u8()?;
    let parent = object(r, t)?.map(Box::new);
    if (7..9).contains(&schema) {
        object(r, t)?;
    }
    // The bytes after the parent, by schema (kept while their meaning is worked out).
    let mut tail = Vec::new();
    if (2..6).contains(&schema) {
        tail.push(r.u8()?);
    }
    if (3..9).contains(&schema) {
        tail.push(r.u8()?);
    }
    if schema >= 9 {
        tail.push(r.u8()?);
    }
    if schema >= 10 {
        tail.push(r.u8()?);
    }
    // FLA v10 saves (schema 13) have a third byte; FLA v9 (schema 11) doesn't.
    if schema >= 12 {
        tail.push(r.u8()?);
    }
    Ok(Layer {
        obj,
        schema,
        name,
        current,
        locked,
        hidden,
        color,
        mode,
        parent,
        tail,
        index: 0,
    })
}

fn timeline(r: &mut Reader<'_>) -> Result<Timeline> {
    let mut tl = Timeline {
        kind: r.u32()?,
        format: r.u32()?,
        ..Timeline::default()
    };
    if tl.kind >= 1 {
        r.u32()?;
        let n = r.u32()?;
        if n > 100_000 {
            return r.stop("timeline id count");
        }
        for _ in 0..n {
            tl.ids.push(r.u32()?);
        }
    }
    if tl.format == 1 {
        // Type 5 (FLA v10 saves and most FLA v9) has a u32 before the label.
        if tl.kind >= 5 {
            r.u32()?;
        }
        tl.script = Some(r.cstr()?);
    } else if tl.format == 0 {
        r.u32()?;
        let n = r.u32()?;
        if n > 100_000 {
            return r.stop("timeline per-frame count");
        }
        r.skip(4 * n as usize)?;
    }
    Ok(tl)
}

fn frame(r: &mut Reader<'_>, t: &mut Table) -> Result<Frame> {
    let shape = shape(r, t)?;
    let schema = r.u8()?;
    let mut f = Frame {
        shape,
        schema,
        duration: r.u16()?,
        key_mode: if schema > 2 {
            r.u16()?
        } else {
            u16::from(r.u8()?)
        },
        sound: 0,
        envelope: Vec::new(),
        loops: 1,
        sync: 0,
        timeline: None,
        strings: Vec::new(),
        word7: 0,
        word11: 0,
        word19: 0,
        word22: 0,
        acceleration: 0,
        rotate: (0, 0),
        blend: 0,
        sound_effect: 0,
        morph: None,
        hints: Vec::new(),
        custom_ease: None,
    };
    if schema > 1 {
        f.acceleration = r.s16()?;
    }
    if schema > 4 {
        f.sound = r.u16()?;
    }
    if schema > 5 {
        let n = r.u16()?;
        for _ in 0..n {
            f.envelope.push((r.u32()?, r.u16()?, r.u16()?));
        }
    }
    if schema > 6 {
        f.loops = r.u16()?;
        f.sync = r.u8()?;
        r.u32()?;
        r.s32()?;
    }
    if schema > 7 {
        f.word7 = r.u16()?;
    }
    if schema > 8 {
        // FORMAT.md's "threshold=23" is the string's encoding, not its presence.
        f.strings.push(r.cstr()?);
        if schema < 19 {
            return r.stop(format!("frame schema {schema} tail not known"));
        }
        f.timeline = Some(timeline(r)?);
        if schema > 10 {
            f.rotate = (r.u32()?, r.u32()?);
        }
        if schema > 11 {
            f.word11 = r.u32()?;
        }
        if schema > 12 {
            match object(r, t)? {
                Some(Node::Morph(m)) => f.morph = Some(m),
                None => {}
                Some(_) => return r.stop("a frame's morph isn't a CPicMorphShape"),
            }
        }
        if schema > 13 {
            f.blend = r.u32()?;
        }
        if schema > 14 {
            match object(r, t)? {
                Some(Node::List(l)) => {
                    for n in l {
                        match n {
                            Node::Hint(h) => f.hints.push(h),
                            _ => return r.stop("a frame's hint list holds something else"),
                        }
                    }
                }
                None => {}
                Some(_) => return r.stop("a frame's hints aren't a CObList"),
            }
        }
        if schema > 15 {
            f.strings.push(r.cstr()?);
        }
        if schema > 19 {
            f.word19 = r.u32()?;
        }
        if schema > 20 {
            f.sound_effect = r.u32()?;
        }
        if schema >= 22 {
            f.word22 = r.u32()?;
        }
        if schema >= 24 {
            // Uses one curve (1 by default), has a custom ease; then the six curves when it
            // has one (each a u32 anchor count, then three points of two f64 per anchor).
            let single = r.u32()? != 0;
            let has = r.u32()? != 0;
            if has {
                let mut curves = Vec::new();
                for _ in 0..6 {
                    let n = r.u32()? as usize;
                    if n > 1000 {
                        return r.stop(format!("custom ease of {n} points"));
                    }
                    let mut pts = Vec::new();
                    for _ in 0..3 * n {
                        let x = f64::from_le_bytes(r.raw(8)?.try_into().unwrap_or_default());
                        let y = f64::from_le_bytes(r.raw(8)?.try_into().unwrap_or_default());
                        pts.push((x, y));
                    }
                    curves.push(pts);
                }
                f.custom_ease = Some((single, curves));
            }
        }
    }
    Ok(f)
}

/// An MFC `WriteCount` count: u16, or `FFFF` and a u32.
fn count(r: &mut Reader<'_>) -> Result<u32> {
    let n = r.u16()?;
    Ok(if n == 0xFFFF { r.u32()? } else { u32::from(n) })
}

/// A nested object that must be a new `class`.
fn child<T>(
    r: &mut Reader<'_>,
    t: &mut Table,
    class: &str,
    f: impl FnOnce(&mut Reader<'_>, &mut Table) -> Result<T>,
) -> Result<T> {
    match t.read_tag(r)? {
        Tag::New(n) if n == class => {
            r.stack.push(n);
            let v = f(r, t)?;
            r.stack.pop();
            Ok(v)
        }
        other => r.stop(format!("expected a {class}, found {other:?}")),
    }
}

/// `CPicMorphShape` (docs/binary-fla.md "Shape tweens"): u8 schema 2, two matrices, two
/// u32s, the segments, u16, then fill and line styles (as in a shape record of schema < 3).
fn morph(r: &mut Reader<'_>, t: &mut Table) -> Result<Morph> {
    let schema = r.u8()?;
    if schema != 2 {
        return r.stop(format!("morph schema {schema} not known"));
    }
    matrix(r)?;
    matrix(r)?;
    r.u32()?;
    r.u32()?;
    let mut m = Morph::default();
    for _ in 0..count(r)? {
        m.segments
            .push(child(r, t, "CMorphSegment", morph_segment)?);
    }
    r.u16()?;
    for _ in 0..r.u16()? {
        fill(r, false)?;
    }
    for _ in 0..r.u16()? {
        line(r, false)?;
    }
    Ok(m)
}

fn morph_segment(r: &mut Reader<'_>, t: &mut Table) -> Result<MorphSegment> {
    let mut styles = [0; 4];
    for v in &mut styles {
        *v = r.s32()?;
    }
    let mut s = MorphSegment {
        styles,
        start_a: point(r)?,
        start_b: point(r)?,
        curves: Vec::new(),
    };
    for _ in 0..count(r)? {
        s.curves.push(child(r, t, "CMorphCurve", |r, _| {
            Ok(MorphCurve {
                control_a: point(r)?,
                anchor_a: point(r)?,
                control_b: point(r)?,
                anchor_b: point(r)?,
                line: r.u32()? != 0,
            })
        })?);
    }
    Ok(s)
}

fn instance(r: &mut Reader<'_>, t: &mut Table, class: InstanceClass) -> Result<Instance> {
    let obj = obj(r, t)?;
    let symbol_schema = r.u8()?;
    let matrix = matrix(r)?;
    if !matches!(symbol_schema, 10 | 14 | 19 | 22) {
        return r.stop(format!("symbol schema {symbol_schema} not known"));
    }
    let mut i = Instance {
        class,
        obj,
        symbol_schema,
        matrix,
        field_b0: r.u16()?,
        field_cc: r.u16()?,
        color: [(256, 0); 4],
        color_mode: 0,
        color_percent: 0,
        tint: 0,
        filters: Vec::new(),
        blend: 1,
        section_schema: 0,
        timeline: None,
        name: String::new(),
        parameters: Vec::new(),
        library: None,
        component_xml: String::new(),
    };
    r.u8()?;
    for c in &mut i.color {
        *c = (r.u16()?, r.s16()?);
    }
    i.color_mode = r.u16()?;
    i.color_percent = r.u16()?;
    i.tint = r.u32()?;
    r.cstr()?;
    // The library symbol (N of `S N` / `Symbol N`): corpus, every schema (FLA v8's
    // `dialclock.fla` names its hands 2, 3, 4 here).
    i.library = Some(u32::from(r.u16()?));
    if symbol_schema == 10 {
        // FLA v8: 2 more bytes.
        r.skip(2)?;
    } else if symbol_schema == 14 {
        // FLA v7: schema 19's 5 bytes, no filters or blend mode.
        r.skip(5)?;
    } else {
        r.skip(5)?;
        i.filters = filters(r)?;
        if symbol_schema == 19 {
            i.blend = u32::from(r.u8()?);
            r.u16()?;
        } else {
            i.blend = r.u32()?;
            r.skip(80)?; // 4 × 5 float colour matrix
            r.skip(7 + 8 + 6)?;
        }
    }
    match class {
        InstanceClass::Graphic => {}
        InstanceClass::MovieClip => {
            i.section_schema = r.u8()?;
            match i.section_schema {
                // After the name, a component parameter list (empty unless the clip is
                // a component's instance), then 12 or 17 bytes.
                6 => {
                    i.timeline = Some(timeline(r)?);
                    i.name = r.cstr()?;
                    i.parameters = crate::contents::parameters(r)?;
                    r.skip(12)?;
                }
                8 => {
                    i.timeline = Some(timeline(r)?);
                    i.name = r.cstr()?;
                    i.parameters = crate::contents::parameters(r)?;
                    // `u32` 1, then a `u32` that is 0, or 2 with a block after it (`u32`, five
                    // CStrings, two `u32`s: the corpus's uconstruction.fla, its
                    // wrecking_crane's data-bound instances; meaning not known), then
                    // `u32`, `u8`, `u32`.
                    r.u32()?;
                    if r.u32()? != 0 {
                        r.u32()?;
                        for _ in 0..5 {
                            r.cstr()?;
                        }
                        r.u32()?;
                        r.u32()?;
                    }
                    r.skip(9)?;
                    i.component_xml = r.cstr()?;
                }
                s => return r.stop(format!("sprite schema {s} not known")),
            }
        }
        InstanceClass::Button => {
            i.section_schema = r.u8()?;
            if !matches!(i.section_schema, 8 | 11) {
                return r.stop(format!("button schema {} not known", i.section_schema));
            }
            i.timeline = Some(timeline(r)?);
            r.u8()?;
            i.name = r.cstr()?;
            r.u32()?;
        }
    }
    Ok(i)
}

/// Schema 4 (corpus, FLA v8 to FLA v10): matrix, bounds, `u8`, CString, the instance name,
/// `u32` 1, the media number.
fn video(r: &mut Reader<'_>, t: &mut Table) -> Result<Video> {
    let obj = obj(r, t)?;
    let schema = r.u8()?;
    if schema != 4 {
        return r.stop(format!("video schema {schema} not known"));
    }
    let matrix = matrix(r)?;
    let bounds = [r.s32()?, r.s32()?, r.s32()?, r.s32()?];
    r.u8()?;
    r.cstr()?;
    let name = r.cstr()?;
    r.u32()?;
    let media = r.u16()?;
    Ok(Video {
        obj,
        schema,
        matrix,
        bounds,
        name,
        media,
    })
}

/// Schema 7 (corpus, FLA v9/v10): matrix, 26 bytes (the media number at 4), CString, the
/// instance name, the parameters (as a compiled clip's in `Contents`), 13 bytes,
/// `dataBindingXML`, `u8`.
fn compiled_clip(r: &mut Reader<'_>, t: &mut Table) -> Result<CompiledClipInstance> {
    let obj = obj(r, t)?;
    let schema = r.u8()?;
    if !(6..=7).contains(&schema) {
        return r.stop(format!("compiled clip schema {schema} not known"));
    }
    let matrix = matrix(r)?;
    // Schema 6 (FLA v7, the corpus's xmlrpc_tests.fla): 4 bytes fewer.
    let head = r.raw(if schema == 6 { 22 } else { 26 })?;
    let media = u16::from_le_bytes([head[4], head[5]]);
    r.cstr()?;
    let name = r.cstr()?;
    let parameters = crate::contents::parameters(r)?;
    r.skip(13)?;
    let data_binding = r.cstr()?;
    if schema > 6 {
        r.u8()?;
    }
    Ok(CompiledClipInstance {
        obj,
        schema,
        matrix,
        media,
        name,
        parameters,
        data_binding,
    })
}

fn bitmap(r: &mut Reader<'_>, t: &mut Table) -> Result<Bitmap> {
    let obj = obj(r, t)?;
    let schema = r.u8()?;
    let matrix = matrix(r)?;
    let media = r.u16()?;
    let filters = if schema >= 2 { filters(r)? } else { Vec::new() };
    Ok(Bitmap {
        obj,
        schema,
        matrix,
        media,
        filters,
    })
}

/// A filter list: `u8` flag; when set, `u32` count and the filters.
fn filters(r: &mut Reader<'_>) -> Result<Vec<Filter>> {
    if r.u8()? == 0 {
        return Ok(Vec::new());
    }
    let n = r.u32()?;
    if n > 100 {
        return r.stop(format!("filter count {n}"));
    }
    let mut out = Vec::new();
    for _ in 0..n {
        let kind = r.u8()?;
        let f = match kind {
            0..=2 => {
                if kind != 0 {
                    // Blur and glow: one more byte (3 in every corpus filter).
                    r.u8()?;
                }
                let head = r.raw(6)?.try_into().unwrap_or_default();
                let color = r.raw(4)?.try_into().unwrap_or_default();
                Filter::Shadow {
                    kind,
                    head,
                    color,
                    distance: r.f32()?,
                    blur_x: r.f32()?,
                    blur_y: r.f32()?,
                    angle: r.f32()?,
                    inner: r.u32()? != 0,
                    knockout: r.u32()? != 0,
                    quality: r.u32()?,
                    strength: r.u32()?,
                    hide_object: r.u32()? != 0,
                }
            }
            6 => Filter::Adjust {
                head: r.raw(6)?.try_into().unwrap_or_default(),
                brightness: r.f32()?,
                contrast: r.f32()?,
                saturation: r.f32()?,
                hue: r.f32()?,
            },
            k => return r.stop(format!("filter kind {k} not known")),
        };
        out.push(f);
    }
    Ok(out)
}

/// A CColorDef string (font names): u8 count, then UTF-16 (run schema >= 10) or bytes.
fn color_def(r: &mut Reader<'_>, schema: u8) -> Result<String> {
    let n = r.u8()? as usize;
    Ok(if schema >= 10 {
        utf16(r.raw(2 * n)?)
    } else {
        latin1(r.raw(n)?)
    })
}

/// A run's string: from run schema 15 a CString, before it a [`color_def`].
fn string(r: &mut Reader<'_>, schema: u8) -> Result<String> {
    if schema >= 15 {
        r.cstr()
    } else {
        color_def(r, schema)
    }
}

fn run(r: &mut Reader<'_>) -> Result<Run> {
    let at = r.p;
    let schema = r.u8()?;
    let size = r.u16()?;
    // Run schema 15 (text schema 14): the face as a CString, then its PostScript name and four
    // bytes (corpus BigOven teaserWidget2: "Myriad Pro Semibold", "MyriadPro-Semibold").
    let font = string(r, schema)?;
    let postscript = if schema >= 15 {
        let p = r.cstr()?;
        r.skip(4)?;
        Some(p)
    } else {
        None
    };
    let color = r.u32()?;
    let (mode, bold, italic, screen_spacing, auto_kern, align) = if schema >= 3 {
        // Two rendering bytes, bold, italic, use screen spacing, auto kern, a byte, the alignment
        // (0 left, 1 right, 2 center, 3 justify; it agrees with the published SWFs' DefineEditText
        // in all 196 corpus fields checked). Bold agrees with the SWF fonts' bold flag in 12 of 13
        // fields; the rest with legacy 5.5's saves of corpus files and its Common Libraries
        // (docs/binary-fla.md "Text").
        let mode = [r.u8()?, r.u8()?];
        let b = r.raw(5)?;
        (mode, b[0] != 0, b[1] != 0, b[2] != 0, b[3] != 0, r.u8()?)
    } else {
        let bold = r.u8()? != 0;
        let italic = r.u8()? != 0;
        let a = r.u8()? & 3;
        r.u8()?;
        r.u8()?;
        ([0, 0], bold, italic, false, true, a)
    };
    let line_spacing = r.u16()?;
    let more = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
    if schema >= 5 {
        string(r, schema)?;
    }
    if schema >= 6 {
        r.skip(3)?;
    }
    if schema >= 8 {
        r.u8()?;
    }
    if schema >= 7 {
        string(r, schema)?;
    }
    let mut readability = None;
    if schema >= 11 {
        // Ten bytes, then a string: the link's URL again when the run has one (corpus
        // Animoto/onevid_config.fla: "http://www.animoto.com" both times), else empty. The second
        // byte is 1 for Anti-alias for readability (legacy 5.5's saves of bounce.fla and
        // reversi_2p.fla).
        let b = r.raw(10)?;
        readability = Some(b[1] != 0);
        string(r, schema)?;
    }
    Ok(Run {
        schema,
        size,
        font,
        color,
        mode,
        bold,
        italic,
        screen_spacing,
        auto_kern,
        align,
        line_spacing,
        more,
        readability,
        postscript,
        raw: r.b[at..r.p].to_vec(),
    })
}

fn text(r: &mut Reader<'_>, t: &mut Table) -> Result<Text> {
    let obj = obj(r, t)?;
    let schema = r.u8()?;
    let head_at = r.p;
    let matrix = matrix(r)?;
    let bounds = [r.s32()?, r.s32()?, r.s32()?, r.s32()?];
    let auto_expand = r.u8()? != 0;
    if schema >= 3 {
        r.u8()?;
    }
    let flags = if schema >= 5 {
        r.u32()?
    } else if schema >= 4 {
        u32::from(r.u16()?)
    } else {
        0
    };
    let mut variable = String::new();
    let mut embedded = String::new();
    if schema >= 4 {
        r.u16()?;
        variable = r.cstr()?;
        if (flags >> 8) & 0x20 != 0 {
            embedded = r.cstr()?;
        }
    }
    let head = r.b[head_at..r.p].to_vec();
    // Text schema 14 (corpus BigOven teaserWidget2): a byte more.
    if schema >= 14 {
        r.u8()?;
    }
    let master = if (flags >> 8) & 0x40 != 0 {
        Some(run(r)?)
    } else {
        None
    };
    let mut chunks = Vec::new();
    loop {
        let n = r.u16()? as usize;
        if n == 0 {
            break;
        }
        let run = run(r)?;
        let s = if schema >= 10 {
            utf16(r.raw(2 * n)?)
        } else {
            latin1(r.raw(n)?)
        };
        chunks.push((run, s));
    }
    let instance = if schema >= 6 {
        r.cstr()?
    } else {
        String::new()
    };
    // Eight bytes; with bit 2 of the first, accessibility data follows: five strings and twelve
    // bytes (corpus ControlPanel2.7: all empty; legacy 5.5 saves the field with
    // `hasAccessibleData="true"`). (ControlPanel2.6, an older text
    // schema: bit 1, and ten bytes after the strings.)
    let accessible = r.u8()? & 3 != 0;
    r.skip(7)?;
    if accessible {
        for _ in 0..5 {
            r.cstr()?;
        }
        r.skip(if schema >= 11 { 12 } else { 10 })?;
    }
    if schema >= 11 {
        r.cstr()?;
    }
    let ranges = if schema >= 12 {
        r.cstr()?
    } else {
        String::new()
    };
    let filters = if schema >= 13 {
        let f = filters(r)?;
        r.u16()?;
        f
    } else {
        Vec::new()
    };
    if schema > 14 {
        return r.stop(format!("text schema {schema} tail not known"));
    }
    Ok(Text {
        obj,
        schema,
        matrix,
        bounds,
        flags,
        variable,
        embedded,
        ranges,
        master,
        chunks,
        instance,
        accessible,
        filters,
        head,
        auto_expand,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(b: &mut Vec<u8>, name: &str) {
        b.extend([0xFF, 0xFF, 1, 0]);
        b.extend((name.len() as u16).to_le_bytes());
        b.extend(name.as_bytes());
    }

    fn ints(b: &mut Vec<u8>, v: &[i32]) {
        for x in v {
            b.extend(x.to_le_bytes());
        }
    }

    /// A morph record laid out as GoogleSports.fla's loading_mc guide rectangle (two of its four
    /// curves): legacy 5.5 saves that rectangle as 25 × 18.75 px, filled on the right.
    #[test]
    fn morph_record() {
        let mut b = Vec::new();
        class(&mut b, "CPicMorphShape");
        b.push(2);
        let identity = [0x10000, 0, 0, 0x10000, 0, 0];
        ints(&mut b, &identity);
        ints(&mut b, &identity);
        ints(&mut b, &[0, 0]);
        b.extend(1u16.to_le_bytes());
        class(&mut b, "CMorphSegment");
        ints(&mut b, &[0, 0, 0, 1, 0, 0, 0, 0]);
        b.extend(2u16.to_le_bytes());
        class(&mut b, "CMorphCurve");
        ints(&mut b, &[3200, 0, 6400, 0, 3200, 0, 6400, 0, 1]);
        b.extend(0x8005u16.to_le_bytes()); // CMorphCurve again
        ints(&mut b, &[6400, 2400, 6400, 4800, 6400, 2400, 6400, 4800, 1]);
        b.extend(0u16.to_le_bytes());
        b.extend(1u16.to_le_bytes()); // one fill: #606164
        b.extend([0x60, 0x61, 0x64, 0xFF, 0, 0]);
        b.extend(1u16.to_le_bytes()); // one (empty) line style
        b.extend([0; 10]);
        let mut r = Reader::new(&b);
        let mut t = Table::default();
        let Some(Node::Morph(m)) = object(&mut r, &mut t).unwrap() else {
            panic!("not a morph");
        };
        assert_eq!(r.p, b.len());
        assert_eq!(m.segments.len(), 1);
        let s = &m.segments[0];
        assert_eq!(
            (s.styles, s.start_a, s.start_b),
            ([0, 0, 0, 1], (0, 0), (0, 0))
        );
        assert_eq!(
            s.curves[1],
            MorphCurve {
                control_a: (6400, 2400),
                anchor_a: (6400, 4800),
                control_b: (6400, 2400),
                anchor_b: (6400, 4800),
                line: true,
            }
        );
    }
}
