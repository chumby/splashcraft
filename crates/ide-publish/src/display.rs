//! What a frame shows, and the tags from one frame to the next.

use crate::*;

/// What a PlaceObject3 adds to a placement: the filter list (as written), blend mode,
/// Cache as Bitmap.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Display {
    pub(crate) filters: Option<Vec<u8>>,
    pub(crate) blend: Option<u8>,
    /// Off is written only where it was on.
    pub(crate) cache: Option<bool>,
    /// Cache as Bitmap with an Opaque background (SWF 11 on): its colour, `0xRRGGBB`.
    pub(crate) background: Option<u32>,
    /// Display ▸ Visible (SWF 11 on), where it is off at some time.
    pub(crate) visible: Option<bool>,
}

impl Display {
    pub(crate) fn of(i: &ide_model::element::SymbolInstance, v: u8) -> Display {
        // Filters and blend modes are SWF 8's.
        if v < 8 {
            return Display::default();
        }
        let fs: Vec<ide_model::style::Filter> =
            i.filters.iter().flat_map(|l| l.iter()).cloned().collect();
        Display {
            filters: filters::filter_list(&fs),
            blend: filters::blend_code(i.blend_mode.as_deref()),
            cache: (i.cache_as_bitmap == Some(true)).then_some(true),
            visible: (v >= 11 && hidden(i)).then_some(false),
            background: (v >= 11 && i.cache_as_bitmap == Some(true) && i.bits32 == Some(false))
                .then(|| u32::from_str_radix(i.matte().trim_start_matches('#'), 16).ok())
                .flatten(),
        }
    }

    /// A text field's: its filters (static, dynamic and input text alike, PlaceObject3 with the
    /// filter list).
    pub(crate) fn of_text(t: &ide_model::element::Text, v: u8) -> Display {
        if v < 8 {
            return Display::default();
        }
        let fs: Vec<ide_model::style::Filter> =
            t.filters.iter().flat_map(|l| l.iter()).cloned().collect();
        Display {
            filters: filters::filter_list(&fs),
            ..Display::default()
        }
    }

    pub(crate) fn is_some(&self) -> bool {
        self.filters.is_some()
            || self.blend.is_some()
            || self.cache.is_some()
            || self.visible.is_some()
    }
}

/// One thing on the display list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Leaf {
    pub(crate) display: Display,
    pub(crate) key: Key,
    /// The symbol instance it comes from (its address; 0 for other elements): its handlers.
    pub(crate) inst: usize,
    pub(crate) matrix: swf::Matrix,
    pub(crate) color: Option<swf::ColorTransform>,
    pub(crate) name: Option<String>,
    /// Embedded video: the video's frame shown (frames into its keyframe).
    pub(crate) video: Option<u16>,
    /// A shape tween: its ratio at the frame shown, counted in its
    /// own timeline (a graphic's frames are its own).
    pub(crate) ratio: Option<u16>,
    /// The graphic instance it comes from (its address; 0: none). Its shapes are drawn in the
    /// graphic's space and placed by `matrix`, merged with none but the same graphic's.
    pub(crate) graphic: usize,
    pub(crate) place: Place,
}

/// Where a display-list entry is in its layer, and what mask layers do to it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Place {
    /// Its number in the layer's keyframe; in a graphic the graphic's number, then the layer's
    /// and its own in there: the same entry at another frame has the same.
    pub(crate) path: Vec<u32>,
    /// The masks it is under, the innermost first: each one's symbol (none: a shape). Under
    /// another mask it is another object (h10).
    pub(crate) under: Vec<Option<String>>,
    pub(crate) clip: Clip,
    /// The matrix of the graphic it is in.
    pub(crate) outer: Option<swf::Matrix>,
}

/// A mask layer inside a graphic: its contents and what it masks are entries between two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Clip {
    #[default]
    No,
    /// The mask: it clips what follows, up to its `Ends`.
    Opens,
    /// Not placed: it holds the depth the mask clips up to (`Key::ClipEnd`).
    Ends,
}

/// Gives the entries added since the last call their numbers; the next number.
pub(crate) fn number(out: &mut [Leaf]) -> u32 {
    let mut next = 0;
    for l in out {
        match l.place.path.first() {
            Some(&n) => next = n + 1,
            None => {
                l.place.path.push(next);
                next += 1;
            }
        }
    }
    next
}

/// What is placed of a mask layer's contents at a frame, and whether they mask. As legacy 5.5 has
/// it: only the first thing masks, the others aren't there, but for the mask layers in graphics
/// among them (`m_gog`); with nothing first, or a graphic that has a mask of its own first, it is a
/// layer like others (`m_ge`, `m_ggo`); with no layer under it (`masks` false) it isn't there
/// (`m_go`).
pub(crate) fn mask_contents(mut leaves: Vec<Leaf>, masks: bool) -> (Vec<Leaf>, bool) {
    if !masks {
        return (Vec::new(), false);
    }
    if leaves.first().is_none_or(|l| l.place.clip == Clip::Opens) {
        return (leaves, false);
    }
    let mut n = 0;
    let mut inside = 0;
    leaves.retain(|l| {
        n += 1;
        inside += u32::from(l.place.clip == Clip::Opens);
        let keep = n == 1 || inside > 0;
        inside -= u32::from(l.place.clip == Clip::Ends);
        keep
    });
    (leaves, true)
}

/// What a placed character is, for a keyframe that changes it at the same depth: legacy 5.5 swaps a
/// shape for a shape, static text for static text and a morph for a morph in place (PlaceObject2
/// move + character), and removes anything else before placing the new one (the corpus's SWFs:
/// 12,953 shape, 3,983 text and 242 morph swaps; sprites, buttons, edit text and changes of kind
/// removed and placed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Swap {
    Shape,
    Text,
    Morph,
    No,
}

impl Swap {
    pub(crate) fn of(key: &Key) -> Self {
        match key {
            Key::Element(_) | Key::Merged(_) | Key::TextBorder(_) => Swap::Shape,
            Key::Text(_) => Swap::Text,
            Key::Morph(_) => Swap::Morph,
            _ => Swap::No,
        }
    }

    /// Whether `p` at a depth is swapped for `n` in place.
    pub(crate) fn in_place(p: &Placed, n: &Placed) -> bool {
        p.swap == n.swap && p.swap != Swap::No && p.clip_depth.is_none() && n.clip_depth.is_none()
    }
}

/// One placed character.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Placed {
    pub(crate) id: u16,
    /// Swapped in place by a later keyframe's character of the same kind.
    pub(crate) swap: Swap,
    pub(crate) matrix: swf::Matrix,
    pub(crate) color: Option<swf::ColorTransform>,
    pub(crate) name: Option<String>,
    pub(crate) clip_depth: Option<u16>,
    /// The matrix without the instance's or text's own (a button's mask: `Publisher::button`).
    pub(crate) outer: swf::Matrix,
    pub(crate) inst: usize,
    /// The element it shows (its address): a button's states showing copies of one shape
    /// are records of their own.
    pub(crate) source: usize,
    /// A morph's ratio (shape tweens).
    pub(crate) ratio: Option<u16>,
    /// Embedded video: the video's frame shown.
    pub(crate) video: Option<u16>,
    /// Filters, blend mode, Cache as Bitmap (PlaceObject3).
    pub(crate) display: Display,
    /// A compiled clip instance's `uniqueID`: another one at the same depth is another object
    /// (frame 5), as is one with its number in another scene (a duplicated scene's).
    pub(crate) unique: Option<(TimelineRef, String)>,
    /// On the main timeline: the definitions this placement is the first to use, written just
    /// before it (as legacy 5.5 does).
    pub(crate) pre: Vec<u8>,
    /// Imported for runtime sharing in ActionScript 3.0: its class, and whether it is a bitmap.
    pub(crate) class: Option<(String, bool)>,
}

/// Adjust Color's published matrix (its 20 floats' bits) for an `<AdjustColorFilter>` element: for
/// tests against legacy 5.5's output.
#[doc(hidden)]
pub fn adjust_color_bits(xml: &str) -> Vec<u32> {
    let Ok(e) = ide_xfl::xml::parse(xml.as_bytes()) else {
        return Vec::new();
    };
    let n = |k: &str| e.attr(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    filters::adjust_color(n("brightness"), n("contrast"), n("saturation"), n("hue"))
        .iter()
        .map(|v| v.to_bits())
        .collect()
}

pub(crate) fn tag_bytes(t: &Tag<'_>, version: u8) -> Vec<u8> {
    let mut v = Vec::new();
    // Every tag built here is well formed; a write to a Vec can't fail.
    let _ = swf::write::write_tag(t, version, &mut v);
    v
}

/// `tags` with the long header on the tags legacy 5.5 always gives it, however short:
/// DefineShape 1 to 4, DefineSprite (and inside it), DefineButton2, DoInitAction, SymbolClass and a
/// PlaceObject2 with a name or clip actions (every legacy 5.5 SWF compared). The
/// sprites in `copied` (compiled clips') are left as they are.
/// The characters in `flex` (AS3 compiled clips') are left as they are entirely.
pub(crate) fn long_headers(tags: &[u8], copied: &HashSet<u16>, flex: &HashSet<u16>) -> Vec<u8> {
    let mut out = Vec::with_capacity(tags.len() + 64);
    let mut i = 0;
    while i + 2 <= tags.len() {
        let cl = u16::from_le_bytes([tags[i], tags[i + 1]]);
        let (code, mut len, mut h) = (cl >> 6, (cl & 63) as usize, 2);
        if len == 63 {
            len = u32::from_le_bytes(tags[i + 2..i + 6].try_into().unwrap_or_default()) as usize;
            h = 6;
        }
        let end = (i + h + len).min(tags.len());
        let body = &tags[i + h..end];
        let id = body.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        match code {
            2 | 22 | 32 | 83 | 39 if id.is_some_and(|id| flex.contains(&id)) => {
                out.extend_from_slice(&tags[i..end]);
            }
            39 if body.len() >= 4 => {
                let mut b = body[..4].to_vec();
                if copied.contains(&u16::from_le_bytes([body[0], body[1]])) {
                    b.extend_from_slice(&body[4..]);
                } else {
                    b.extend(long_headers(&body[4..], copied, flex));
                }
                out.extend(raw_tag(code, &b));
            }
            2 | 22 | 32 | 83 | 34 | 59 | 76 => out.extend(raw_tag(code, body)),
            26 if body.first().is_some_and(|f| f & 0xa0 != 0) => out.extend(raw_tag(code, body)),
            _ => out.extend_from_slice(&tags[i..end]),
        }
        i = end;
    }
    out
}

/// A tag's header and body, the short form when it fits.
pub(crate) fn short_or_long(code: u16, body: &[u8]) -> Vec<u8> {
    if body.len() < 63 {
        let mut v = ((code << 6) | body.len() as u16).to_le_bytes().to_vec();
        v.extend_from_slice(body);
        v
    } else {
        raw_tag(code, body)
    }
}

/// A PlaceObject2 tag as legacy 5.5 encodes it: matrix and colour transform by legacy 5.5's field
/// sizes (`convert::matrix_record`), clip actions as the swf crate writes them.
/// A PlaceObject2, or with `display` a PlaceObject3 (filters, blend mode, Cache as Bitmap after the
/// clip depth, as legacy 5.5 writes them: m7-filters-pub).
///
/// With `class`, an ActionScript 3.0 symbol or bitmap (`true`) imported for runtime sharing: placed
/// by its class's name, without a character.
pub(crate) fn place_object(
    p: &swf::PlaceObject<'_>,
    display: Option<&Display>,
    class: Option<&(String, bool)>,
    v: u8,
) -> Vec<u8> {
    if let Some((name, image)) = class {
        let nothing = Display::default();
        // A PlaceObject3 (two flag bytes, the depth, the character, the rest) with the name
        // for the character.
        let t = place_object(p, Some(display.unwrap_or(&nothing)), None, v);
        let h = if t[0] & 0x3f == 0x3f { 6 } else { 2 };
        let mut all = t[h..].to_vec();
        all[0] &= !0x02;
        all[1] |= 0x08 | if *image { 0x10 } else { 0 };
        let mut n = name.clone().into_bytes();
        n.push(0);
        all.splice(4..6, n);
        return short_or_long(70, &all);
    }
    let Some(d) = display else {
        return place_object2(p, v);
    };
    let two = place_object2(p, v);
    let h = if two[0] & 0x3f == 0x3f { 6 } else { 2 };
    let (flags, body) = (two[h], &two[h + 1..]);
    // The clip actions end a PlaceObject2: their length, from one holding only them.
    let ca_len = p.clip_actions.as_ref().map_or(0, |ca| {
        let only = swf::PlaceObject {
            version: 2,
            action: swf::PlaceObjectAction::Modify,
            depth: 0,
            matrix: None,
            color_transform: None,
            ratio: None,
            name: None,
            clip_depth: None,
            class_name: None,
            filters: None,
            background_color: None,
            blend_mode: None,
            clip_actions: Some(ca.clone()),
            has_image: false,
            is_bitmap_cached: None,
            is_visible: None,
            amf_data: None,
        };
        let b = place_object2(&only, v);
        let hh = if b[0] & 0x3f == 0x3f { 6 } else { 2 };
        b.len() - hh - 3
    });
    let (rest, actions) = body.split_at(body.len() - ca_len);
    let mut flags2 = 0u8;
    let mut tail = Vec::new();
    if let Some(f) = &d.filters {
        flags2 |= 0x01;
        tail.extend(f);
    }
    if let Some(b) = d.blend {
        flags2 |= 0x02;
        tail.push(b);
    }
    if let Some(on) = d.cache {
        flags2 |= 0x04;
        tail.push(u8::from(on));
    }
    if let Some(shown) = d.visible {
        flags2 |= 0x20;
        tail.push(u8::from(shown));
    }
    // Its opaque background after the cache byte, RGBA (eab3: `01 ff00ffff`).
    if let Some(c) = d.background {
        flags2 |= 0x40;
        tail.extend(((c << 8) | 0xFF).to_be_bytes());
    }
    let mut all = vec![flags, flags2];
    all.extend_from_slice(rest);
    all.extend(tail);
    all.extend_from_slice(actions);
    short_or_long(70, &all)
}

pub(crate) fn place_object2(p: &swf::PlaceObject<'_>, v: u8) -> Vec<u8> {
    let mut flags = 0u8;
    let mut body = Vec::new();
    body.extend_from_slice(&p.depth.to_le_bytes());
    match p.action {
        swf::PlaceObjectAction::Place(id) => {
            flags |= 0x02;
            body.extend_from_slice(&id.to_le_bytes());
        }
        swf::PlaceObjectAction::Modify => flags |= 0x01,
        swf::PlaceObjectAction::None => {}
        swf::PlaceObjectAction::Replace(id) => {
            flags |= 0x03;
            body.extend_from_slice(&id.to_le_bytes());
        }
    }
    if let Some(m) = &p.matrix {
        flags |= 0x04;
        body.extend(convert::matrix_record(m));
    }
    if let Some(c) = &p.color_transform {
        flags |= 0x08;
        body.extend(convert::cxform_record(Some(c)));
    }
    if let Some(r) = p.ratio {
        flags |= 0x10;
        body.extend_from_slice(&r.to_le_bytes());
    }
    if let Some(n) = p.name {
        flags |= 0x20;
        body.extend_from_slice(n.as_bytes());
        body.push(0);
    }
    if let Some(d) = p.clip_depth {
        flags |= 0x40;
        body.extend_from_slice(&d.to_le_bytes());
    }
    if let Some(ca) = &p.clip_actions {
        flags |= 0x80;
        // The swf crate's encoding of a placement with only these clip actions.
        let only = swf::PlaceObject {
            version: 2,
            action: swf::PlaceObjectAction::Modify,
            depth: 0,
            matrix: None,
            color_transform: None,
            ratio: None,
            name: None,
            clip_depth: None,
            class_name: None,
            filters: None,
            background_color: None,
            blend_mode: None,
            clip_actions: Some(ca.clone()),
            has_image: false,
            is_bitmap_cached: None,
            is_visible: None,
            amf_data: None,
        };
        let t = tag_bytes(&Tag::PlaceObject(Box::new(only)), v);
        let skip = if t[0] & 0x3f == 0x3f { 6 } else { 2 } + 3;
        body.extend_from_slice(&t[skip..]);
    }
    let mut all = vec![flags];
    all.extend(body);
    short_or_long(26, &all)
}

pub(crate) fn raw_tag(code: u16, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 6);
    v.extend_from_slice(&((code << 6) | 0x3f).to_le_bytes());
    v.extend_from_slice(&(body.len() as u32).to_le_bytes());
    v.extend_from_slice(body);
    v
}

pub(crate) fn concat(a: &swf::Matrix, b: &swf::Matrix) -> swf::Matrix {
    // b then a: the point is mapped by b, then by a.
    let f = |x: swf::Fixed16| x.to_f64();
    let (aa, ab, ac, ad) = (f(a.a), f(a.b), f(a.c), f(a.d));
    let (ba, bb, bc, bd) = (f(b.a), f(b.b), f(b.c), f(b.d));
    let tx = aa * f64::from(b.tx.get()) + ac * f64::from(b.ty.get()) + f64::from(a.tx.get());
    let ty = ab * f64::from(b.tx.get()) + ad * f64::from(b.ty.get()) + f64::from(a.ty.get());
    swf::Matrix {
        a: swf::Fixed16::from_f64(aa * ba + ac * bb),
        b: swf::Fixed16::from_f64(ab * ba + ad * bb),
        c: swf::Fixed16::from_f64(aa * bc + ac * bd),
        d: swf::Fixed16::from_f64(ab * bc + ad * bd),
        tx: swf::Twips::new(tx.round() as i32),
        ty: swf::Twips::new(ty.round() as i32),
    }
}

/// An element's matrix as legacy 5.5 writes it: the scale and skew parts truncated to 16.16 fixed
/// point (`a="1.27436828613281"` is 83516, not 83517: shape publish batch, `matchmix_wh`), the
/// translation rounded to twips.
pub(crate) fn element_matrix(
    m: Option<&ide_model::node::Wrapped<ide_model::geom::Matrix>>,
) -> swf::Matrix {
    m.and_then(|w| w.get()).map_or(swf::Matrix::IDENTITY, |m| {
        let mut out = convert::matrix(&ide_render::shape::swf_matrix(m));
        let [a, b, c, d, _, _] = m.values();
        let f = |v: f64| swf::Fixed16::from_bits((v * 65536.0) as i32);
        (out.a, out.b, out.c, out.d) = (f(a), f(b), f(c), f(d));
        out
    })
}

/// `outer` applied after `inner`.
pub(crate) fn compose_color(
    outer: Option<&swf::ColorTransform>,
    inner: Option<&swf::ColorTransform>,
) -> Option<swf::ColorTransform> {
    match (outer, inner) {
        (None, x) | (x, None) => x.copied(),
        (Some(o), Some(i)) => {
            let m = |a: Fixed8, b: Fixed8| Fixed8::from_f64(a.to_f64() * b.to_f64());
            let a = |om: Fixed8, ia: i16, oa: i16| {
                (om.to_f64() * f64::from(ia) + f64::from(oa)).round() as i16
            };
            Some(swf::ColorTransform {
                r_multiply: m(o.r_multiply, i.r_multiply),
                g_multiply: m(o.g_multiply, i.g_multiply),
                b_multiply: m(o.b_multiply, i.b_multiply),
                a_multiply: m(o.a_multiply, i.a_multiply),
                r_add: a(o.r_multiply, i.r_add, o.r_add),
                g_add: a(o.g_multiply, i.g_add, o.g_add),
                b_add: a(o.b_multiply, i.b_add, o.b_add),
                a_add: a(o.a_multiply, i.a_add, o.a_add),
            })
        }
    }
}

pub(crate) fn color_of(
    t: Option<&ide_model::node::Wrapped<ide_model::geom::ColorTransform>>,
) -> Option<swf::ColorTransform> {
    let t = t.and_then(|w| w.get())?;
    let v = ide_render::color_terms(Some(t));
    if v == [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0] {
        return None;
    }
    let m = |x: f64| Fixed8::from_f64(x);
    let a = |x: f64| x.round() as i16;
    Some(swf::ColorTransform {
        r_multiply: m(v[0]),
        g_multiply: m(v[1]),
        b_multiply: m(v[2]),
        a_multiply: m(v[3]),
        r_add: a(v[4]),
        g_add: a(v[5]),
        b_add: a(v[6]),
        a_add: a(v[7]),
    })
}

/// A matrix as `shapes::transformed` takes it.
pub(crate) fn matrix_bits(m: &swf::Matrix) -> [i32; 6] {
    [
        m.a.get(),
        m.b.get(),
        m.c.get(),
        m.d.get(),
        m.tx.get(),
        m.ty.get(),
    ]
}

/// What makes shapes the same character: their geometry and styles, and the bitmaps they fill
/// with (by name).
pub(crate) fn same_key(def: &ide_render::rec::DefineShape, names: &[String]) -> Vec<u8> {
    format!("{}{names:?}", shapes::same_key(def)).into_bytes()
}

/// A shape as it is written when it is the copy shown: where it is, or at the origin when it
/// is in a group; with that origin.
pub(crate) fn written(
    def: ide_render::rec::DefineShape,
    grouped: bool,
) -> (ide_render::rec::DefineShape, (i32, i32)) {
    if grouped {
        let (ox, oy) = shapes::origin(&def);
        (shapes::shifted(&def, -ox, -oy), (0, 0))
    } else {
        let o = shapes::origin(&def);
        (def, o)
    }
}

/// The motion guide layer `layer` (one of `layers`) is under, if any.
pub(crate) fn guide_of<'a>(layers: &[&'a Layer], layer: &Layer) -> Option<&'a Layer> {
    let g = *layers.get(layer.parent_layer_index? as usize)?;
    (g.layer_type.as_deref() == Some("guide")).then_some(g)
}

/// The order layers get depths in: bottom up, each mask layer just below the layers it masks;
/// guide and folder layers take none.
pub(crate) fn depth_order<L: std::borrow::Borrow<Layer>>(layers: &[L]) -> Vec<usize> {
    let layers: Vec<&Layer> = layers.iter().map(|l| l.borrow()).collect();
    let masked_by = |i: usize| {
        layers[i]
            .parent_layer_index
            .map(|p| p as usize)
            .filter(|&p| {
                layers
                    .get(p)
                    .is_some_and(|l| l.layer_type.as_deref() == Some("mask"))
            })
    };
    let mut order = Vec::new();
    for i in (0..layers.len()).rev() {
        if matches!(layers[i].layer_type.as_deref(), Some("guide" | "folder")) {
            continue;
        }
        if masked_by(i).is_some() {
            continue;
        }
        order.push(i);
        if layers[i].layer_type.as_deref() == Some("mask") {
            for j in (0..layers.len()).rev() {
                if masked_by(j) == Some(i) {
                    order.push(j);
                }
            }
        }
    }
    order
}

/// Whether `n` is the object `p` was, changed at most. A mask that is another shape, or clips
/// another number of depths, is another object even with the same character (as in legacy 5.5).
pub(crate) fn same_object(p: &Placed, n: &Placed) -> bool {
    p.id == n.id
        && p.name == n.name
        && p.unique == n.unique
        && p.clip_depth == n.clip_depth
        && (n.clip_depth.is_none() || n.swap == Swap::No || p.source == n.source)
}

/// The tags turning display list `prev` into `now`.
/// The RemoveObject2 tags of a frame: written before its scripts (d2's frames 5 and 6).
pub(crate) fn removals(
    prev: &BTreeMap<u16, Placed>,
    now: &BTreeMap<u16, Placed>,
    v: u8,
    out: &mut Vec<u8>,
) {
    for (&depth, p) in prev {
        // Another name at the same depth is another object (legacy 5.5 removes the old one).
        if now.get(&depth).is_none_or(|n| {
            !same_object(p, n)
                && (n.id == p.id && n.clip_depth == p.clip_depth || !Swap::in_place(p, n))
        }) {
            out.extend(tag_bytes(
                &Tag::RemoveObject(swf::RemoveObject {
                    depth,
                    character_id: None,
                }),
                v,
            ));
        }
    }
}

/// The PlaceObject2 tags of a frame (its removals are written before, by `removals`).
pub(crate) fn diff(
    prev: &BTreeMap<u16, Placed>,
    now: &BTreeMap<u16, Placed>,
    v: u8,
    frame: u32,
    handlers: &HashMap<usize, Vec<as2c::HandlerOutput>>,
    out: &mut Vec<u8>,
) {
    for (&depth, n) in now {
        fn place<'a>(
            depth: u16,
            action: swf::PlaceObjectAction,
            matrix: Option<swf::Matrix>,
            color: Option<swf::ColorTransform>,
            name: Option<&'a str>,
            clip: Option<u16>,
        ) -> swf::PlaceObject<'a> {
            swf::PlaceObject {
                version: 2,
                action,
                depth,
                matrix,
                color_transform: color,
                ratio: None,
                name: name.map(swf::SwfStr::from_utf8_str),
                clip_depth: clip,
                class_name: None,
                filters: None,
                background_color: None,
                blend_mode: None,
                clip_actions: None,
                has_image: false,
                is_bitmap_cached: None,
                is_visible: None,
                amf_data: None,
            }
        }
        match prev.get(&depth) {
            Some(p) if same_object(p, n) => {
                let m = (p.matrix != n.matrix).then_some(n.matrix);
                let c =
                    (p.color != n.color).then(|| n.color.unwrap_or(swf::ColorTransform::IDENTITY));
                let r = (p.ratio != n.ratio).then_some(n.ratio).flatten();
                // A modify writes the display settings that changed (mt_fk_*: only the
                // filters).
                let d = p.display != n.display;
                if m.is_some() || c.is_some() || r.is_some() || d {
                    let mut pl = place(depth, swf::PlaceObjectAction::Modify, m, c, None, None);
                    pl.ratio = r;
                    let changed = Display {
                        filters: (p.display.filters != n.display.filters)
                            .then(|| n.display.filters.clone().unwrap_or_else(|| vec![0])),
                        blend: (p.display.blend != n.display.blend)
                            .then(|| n.display.blend.unwrap_or(1)),
                        cache: (p.display.cache != n.display.cache)
                            .then(|| n.display.cache.unwrap_or(false)),
                        visible: (p.display.visible != n.display.visible)
                            .then(|| n.display.visible.unwrap_or(true)),
                        background: (p.display.background != n.display.background)
                            .then_some(n.display.background)
                            .flatten(),
                    };
                    out.extend(place_object(&pl, d.then_some(&changed), None, v));
                }
            }
            // The same kind of character: swapped in place, with the matrix, colour and ratio
            // that changed (kitten_cs55's mute_mc: `03 0300 0400`).
            Some(p) if p.name == n.name && Swap::in_place(p, n) => {
                out.extend_from_slice(&n.pre);
                let m = (p.matrix != n.matrix).then_some(n.matrix);
                let c =
                    (p.color != n.color).then(|| n.color.unwrap_or(swf::ColorTransform::IDENTITY));
                let mut pl = place(
                    depth,
                    swf::PlaceObjectAction::Replace(n.id),
                    m,
                    c,
                    None,
                    None,
                );
                pl.ratio = (p.ratio != n.ratio).then_some(n.ratio).flatten();
                out.extend(place_object(&pl, None, None, v));
            }
            _ => {
                out.extend_from_slice(&n.pre);
                let mut p = place(
                    depth,
                    swf::PlaceObjectAction::Place(n.id),
                    Some(n.matrix),
                    n.color,
                    n.name.as_deref(),
                    n.clip_depth,
                );
                // Placed after the first frame: the frame as its ratio (legacy 5.5; a shape has
                // none), but not where it replaces a morph (a shape tween's end shape, m8-st-pub).
                // A morph at its own ratio.
                let after_morph = prev.get(&depth).is_some_and(|q| q.ratio.is_some());
                if let Some(r) = n.ratio {
                    p.ratio = (frame > 0 || r > 0).then_some(r);
                } else if frame > 0 && !after_morph && matches!(n.swap, Swap::No | Swap::Text) {
                    p.ratio = Some(frame.min(u32::from(u16::MAX)) as u16);
                }
                // A clip instance's handlers.
                if let Some(hs) = handlers.get(&n.inst).filter(|h| !h.is_empty()) {
                    let records: Vec<swf::ClipAction<'_>> = hs
                        .iter()
                        .map(|h| {
                            let events = swf::ClipEventFlag::from_bits_retain(h.events);
                            swf::ClipAction {
                                events,
                                key_code: h
                                    .key
                                    .filter(|_| events.contains(swf::ClipEventFlag::KEY_PRESS)),
                                action_data: &h.actions,
                            }
                        })
                        .collect();
                    p.clip_actions = Some(swf::ClipActions {
                        all_event_flags: records
                            .iter()
                            .fold(swf::ClipEventFlag::empty(), |a, r| a | r.events),
                        records,
                    });
                }
                out.extend(place_object(
                    &p,
                    n.display.is_some().then_some(&n.display),
                    n.class.as_ref(),
                    v,
                ));
            }
        }
    }
}
