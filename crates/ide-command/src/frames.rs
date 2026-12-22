//! Timeline frame editing: Insert ▸ Timeline ▸ Frame / Keyframe / Blank Keyframe, Edit ▸ Timeline ▸
//! Remove Frames, Clear Keyframe, Clear Frames, Convert to (Blank) Keyframes, Reverse Frames,
//! classic and shape tweens, and frame labels, as legacy 5.5 does them.
//!
//! What legacy 5.5 does, on a layer's keyframe spans:
//! - Insert frames at `at`: the span holding `at` grows; past the layer's end, its last span
//!   grows to reach `at + n`.
//! - Insert (blank) keyframe at `f`: the span holding `f` splits there; the new keyframe
//!   copies its content (none if blank) and tween settings. Inside a classic tween it holds
//!   the tweened instance at `f`, its position rounded to twips. On a keyframe it goes to
//!   the next frame instead; past the end, the last span grows to reach it.
//! - Remove frames: spans shrink; a keyframe whose first frames go keeps its content from
//!   where the removal starts; later frames move up.
//! - Clear keyframe: its frames join the span before; the first keyframe's join the next.
//! - Clear frames: the range becomes one blank keyframe (the rest of the span after it a
//!   keyframe with the old content).
//! - Convert to keyframes: each frame in the range a keyframe (tweened state, as above).
//!   Blank keyframes: each one empty, the rest of the span after the range too.
//! - Reverse frames: the keyframe spans the range touches, in the opposite order (each with
//!   its duration).
//! - Classic tween (Create Motion Tween in JSFL): `tweenType="motion"
//!   motionTweenSnap="true"`, keyMode 22017. A keyframe at either end that isn't one symbol
//!   instance becomes an instance of a new graphic symbol "Tween N" holding its elements,
//!   registered at the centre of their bounds (a raw shape floated inside with a matrix).
//!   Shape tween: `tweenType="shape"`, keyMode 17922.
//! - Motion tween spans: Insert Keyframe and Convert to Keyframes
//!   key every property at the frame and split nothing; the blank ones do nothing inside.
//!   Clear Keyframe on a span's first frame joins it to its neighbour as above; elsewhere, or
//!   over several frames, it takes the keys there out of the span holding the first of them.
//!   Insert and Remove Frames inside move the later keys along. Frames removed at the span's
//!   start or end, cleared, cut, copied or pasted over cut the span as Split Motion does.
//! - `keyMode` is a bit field ([`bits`]): tweened or not and the kind, and the classic
//!   tween's snap, sync, rotate (not "none"), scale and orient-to-path settings. Ease is
//!   stored negated as `acceleration`: JSFL's `tweenEasing` -50 (ease in) is
//!   `acceleration="50"`. An anchor label adds `bookmark="true"`.

use crate::symbol::Kind;
use crate::{Command, Error};
use crate::{ik, motion_span};
use ide_model::node::Wrapped;
use ide_model::{Document, Frame, Item, Layer, List, PageElement, TimelineRef};

/// A frame's `keyMode` with no tween.
pub const KEY_PLAIN: u32 = 9728;
/// With a classic tween.
pub const KEY_CLASSIC: u32 = 22017;
/// With a shape tween.
pub const KEY_SHAPE: u32 = 17922;

/// A tween to set on keyframes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tween {
    None,
    Classic,
    Shape,
}

/// What a frame label is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelType {
    Name,
    Comment,
    Anchor,
}

impl LabelType {
    pub fn attr(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Comment => "comment",
            Self::Anchor => "anchor",
        }
    }
}

/// Why a tween will not play: legacy 5.5 draws such a span dashed and shows a warning beside its
/// Ease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TweenWarning {
    Classic,
    Shape,
}

impl TweenWarning {
    /// The alert the warning opens (legacy 5.5's wording).
    pub fn message(self) -> &'static str {
        match self {
            Self::Classic => {
                "Motion tweening will not occur on layers with ungrouped shapes or on layers with more than one group or symbol."
            }
            Self::Shape => {
                "Shape tweening will not occur on layers containing symbols or grouped objects."
            }
        }
    }
}

/// Whether keyframe `k` of `layer` holds a classic or shape tween that cannot play: there is no
/// keyframe after its span, or either keyframe is empty; or, for a classic tween, either keyframe
/// holds an ungrouped shape (a raw shape: drawing objects and primitives are fine) or more than one
/// symbol instance (groups, text, bitmaps, drawing objects and primitives are not counted); or, for
/// a shape tween, either keyframe holds no shape (raw, drawing object or primitive), or a symbol
/// instance or group (text and bitmaps beside a shape are fine). Video counts as bitmaps do.
pub fn tween_warning(layer: &Layer, k: usize) -> Option<TweenWarning> {
    let frames: Vec<&Frame> = layer.frames.iter().flat_map(|l| l.iter()).collect();
    let fr = frames.get(k)?;
    let kind = match fr.tween_type.as_deref() {
        Some("motion") => TweenWarning::Classic,
        Some("shape") => TweenWarning::Shape,
        _ => return None,
    };
    let ok = |f: &Frame| {
        let els: Vec<&PageElement> = f.elements.iter().flat_map(|l| l.iter()).collect();
        if els.is_empty() {
            return false;
        }
        match kind {
            TweenWarning::Classic => {
                let raw = els.iter().any(
                    |e| matches!(e, PageElement::Shape(s) if s.is_drawing_object != Some(true)),
                );
                let symbols = els
                    .iter()
                    .filter(|e| matches!(e, PageElement::SymbolInstance(_)))
                    .count();
                !raw && symbols <= 1
            }
            TweenWarning::Shape => {
                els.iter()
                    .any(|e| matches!(e, PageElement::Shape(_) | PageElement::Primitive(_)))
                    && !els.iter().any(|e| {
                        matches!(e, PageElement::SymbolInstance(_) | PageElement::Group(_))
                    })
            }
        }
    };
    let good = match frames.get(k + 1) {
        Some(next) => ok(fr) && ok(next),
        None => false,
    };
    (!good).then_some(kind)
}

/// A frame operation on one layer; ranges are `from..to`, frame indices from 0.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    InsertFrames {
        n: u32,
        at: u32,
    },
    InsertKeyframe(u32),
    InsertBlankKeyframe(u32),
    RemoveFrames(u32, u32),
    ClearKeyframes(u32, u32),
    ClearFrames(u32, u32),
    ConvertToKeyframes(u32, u32),
    ConvertToBlankKeyframes(u32, u32),
    Reverse(u32, u32),
    Tween(u32, u32, Tween),
    /// The label of the keyframe holding the frame (`None` removes it).
    Label(u32, Option<(String, LabelType)>),
    /// The tween settings of the keyframe holding the frame.
    Props(u32, TweenProps),
    /// Paste Frames: `clips[k]` (from [`copy`]) into the `k`-th layer, at one frame (`to`
    /// `None`) or over `at..to`.
    Paste {
        clips: Vec<Clip>,
        at: u32,
        to: Option<u32>,
    },
    /// The frame script of the keyframe holding the frame (`None` or empty removes it).
    Script(u32, Option<String>),
    /// The sound of the keyframe holding the frame (`None` removes it).
    Sound(u32, Option<crate::sound::FrameSound>),
    /// The first half of moving frames `from..to`: keyframes starting there go, their
    /// frames joining the span before (the first keyframe of a layer is emptied instead).
    Vacate(u32, u32),
    /// Cmd/Ctrl-drag of a span's last frame: the span holding the first frame ends at the second.
    /// The layer's last span grows or shrinks (frames added or removed); a span followed by a
    /// keyframe moves the boundary, the next keyframe (with its content) keeping at least one frame
    /// and the layer its length.
    /// Motion tween spans are left alone: their edges drag without Cmd ([`crate::motion::drag_span`]).
    SpanEnd(u32, u32),
    /// Modify ▸ Timeline ▸ Synchronize Symbols over `from..to`: each keyframe starting there after
    /// the layer's first continues its graphic instances from where the keyframe before left them
    /// (a looping graphic's `firstFrame` becomes the previous one's plus that span's length, modulo
    /// the graphic's frames: 0 → 2 at frame 13, 0 → 4 at 25 for a 10-frame graphic), tweened or
    /// not. `motionTweenSync` is not set.
    SyncSymbols(u32, u32),
}

/// A graphic instance's frame `offset` frames on from `first`, by its looping ("loop" wraps
/// at `count`, "play once" stops at the last frame, "single frame" stays).
fn graphic_on(loop_mode: Option<&str>, first: u32, offset: u32, count: u32) -> u32 {
    let count = count.max(1);
    match loop_mode {
        Some("single frame") => first,
        Some("play once") => (first + offset).min(count - 1),
        _ => (first + offset) % count,
    }
}

/// The frame count of graphic symbol `name` (1 when unknown).
fn symbol_frames(doc: &Document, name: &str) -> u32 {
    frame_count(doc, &TimelineRef::Symbol(name.to_owned())).max(1)
}

/// Each graphic instance of `content` moved `offset` frames on (a new keyframe made from a span's
/// content `offset` frames in, as legacy 5.5's Insert Keyframe and Convert to Keyframes continue a
/// graphic: `firstFrame` 2 at frame 13 of a 10-frame graphic from frame 1).
fn continue_graphics(doc: &Document, content: &mut Option<List<PageElement>>, offset: u32) {
    for e in content.iter_mut().flat_map(|l| l.iter_mut()) {
        if let PageElement::SymbolInstance(i) = e
            && i.symbol_type.as_deref() == Some("graphic")
            && let Some(name) = i.library_item_name.clone()
        {
            let f = graphic_on(
                i.loop_mode.as_deref(),
                i.first_frame.unwrap_or(0),
                offset,
                symbol_frames(doc, &name),
            );
            i.first_frame = (f != 0).then_some(f);
        }
    }
}

/// Copied frames of one layer: keyframe spans counted from 0.
pub type Clip = Vec<Frame>;

/// Copy Frames: frames `from..to` of `layer` (past its end left out). A piece of a span that starts
/// inside it holds the span's keyframe content as it is, tween settings too.
pub fn copy(layer: &Layer, from: u32, to: u32) -> Clip {
    let to = to.min(end(layer));
    layer
        .frames
        .iter()
        .flat_map(List::iter)
        .filter_map(|f| {
            let (s, t) = (start(f), start(f) + f.duration());
            let (a, b) = (s.max(from), t.min(to));
            (a < b).then(|| {
                let mut x = piece(f, a - s, b - s);
                x.index = Some(a - from);
                set_duration(&mut x, b - a);
                x
            })
        })
        .collect()
}

/// Copied frames of one layer with the layer they came from (without its frames).
#[derive(Debug, Clone, PartialEq)]
pub struct LayerClip {
    pub layer: Layer,
    pub frames: Clip,
}

/// Copy Frames over several layers: `ranges` of (layer, from, to), top first; folders have
/// none.
pub fn copy_layers(
    doc: &Document,
    timeline: &TimelineRef,
    ranges: &[(usize, u32, u32)],
) -> Vec<LayerClip> {
    let all: Vec<&Layer> = doc
        .timeline(timeline)
        .iter()
        .flat_map(|t| t.layers.iter())
        .flat_map(List::iter)
        .collect();
    ranges
        .iter()
        .filter_map(|&(i, a, b)| Some((all.get(i)?, a, b)))
        .filter(|(l, ..)| l.layer_type.as_deref() != Some("folder"))
        .map(|(l, a, b)| LayerClip {
            layer: Layer {
                frames: None,
                parent_layer_index: None,
                current: None,
                is_selected: None,
                ..(*l).clone()
            },
            frames: copy(l, a, b),
        })
        .collect()
}

/// Whether nothing is on layer `l`: no elements, label or script.
fn is_blank(l: &Layer) -> bool {
    l.frames.iter().flat_map(List::iter).all(|f| {
        f.name.is_none()
            && f.script().is_none()
            && f.sound_name.is_none()
            && f.elements.as_ref().is_none_or(|e| e.items.is_empty())
    })
}

/// Paste Frames on the frames `at..to` selected on layers `targets` (top first), as legacy 5.5: a
/// clip to each layer, top first; clips left over go to new layers just below the last one, layers
/// left over are cleared there and as much longer. New layers are plain ones, blank up to `at`,
/// named as the copied ones unless those were named by themselves; so is a target that was and has
/// nothing on it. Returns the command and the layer then current, the last one pasted to.
pub fn paste_layers(
    doc: &Document,
    timeline: &TimelineRef,
    targets: &[usize],
    (at, to): (u32, u32),
    clips: &[LayerClip],
    now: u64,
) -> Result<(Command, usize), Error> {
    // Folders among them take no frames.
    let folder = |l: usize| {
        let layer = (doc.timeline(timeline)).and_then(|t| t.layers.as_ref()?.iter().nth(l));
        layer.is_some_and(|l| l.layer_type.as_deref() == Some("folder"))
    };
    let targets: Vec<usize> = targets.iter().copied().filter(|&l| !folder(l)).collect();
    let targets = targets.as_slice();
    let (Some(&last), false) = (targets.last(), clips.is_empty()) else {
        return Err(Error::NoElement);
    };
    let to = to.max(at + 1);
    let len: u32 = clips
        .iter()
        .map(|c| c.frames.iter().map(Frame::duration).sum())
        .max()
        .unwrap_or(0);
    let mut d = doc.clone();
    let mut cmds = Vec::new();
    let mut run = |d: &mut Document, which: &[usize], op: Op| -> Result<(), Error> {
        let c = apply(d, timeline, which, &op, now)?;
        crate::apply(d, &c)?;
        cmds.push(c);
        Ok(())
    };
    let layers_of = |d: &Document| -> Result<List<Layer>, Error> {
        let tl = d.timeline(timeline).ok_or(Error::NoTimeline)?;
        tl.layers.clone().ok_or(Error::NoElement)
    };
    let before = layers_of(doc)?;
    let named = |c: &LayerClip| {
        c.layer
            .name
            .clone()
            .filter(|_| c.layer.auto_named == Some(false))
    };
    // Onto one frame its span goes on after the clip; onto more, what follows them is a
    // keyframe of its own.
    let one = targets.len() == 1 && to == at + 1;
    for (k, &l) in targets.iter().enumerate() {
        if !one {
            let layer = before.iter().nth(l).ok_or(Error::NoElement)?;
            let fr = typed(layer)?;
            if let Some(i) = self::at(&fr, to)
                && start(&fr[i]) != to
                && ide_tween::xfl::motion_object(&fr[i]).is_none()
            {
                run(&mut d, &[l], Op::InsertKeyframe(to))?;
            }
        }
        match clips.get(k) {
            Some(c) => run(
                &mut d,
                &[l],
                Op::Paste {
                    clips: vec![c.frames.clone()],
                    at,
                    to: (!one).then_some(to),
                },
            )?,
            None => {
                run(&mut d, &[l], Op::ClearFrames(at, to))?;
                if len > to - at && frame_count_of(&d, timeline, l) > to {
                    let n = len - (to - at);
                    run(&mut d, &[l], Op::InsertFrames { n, at: to })?;
                }
            }
        }
    }
    let mut layers = layers_of(&d)?;
    for (c, &l) in clips.iter().zip(targets) {
        let was = before.iter().nth(l).ok_or(Error::NoElement)?;
        if let Some(name) = named(c)
            && was.auto_named != Some(false)
            && is_blank(was)
            && let Some(t) = layers.iter_mut().nth(l)
        {
            t.name = Some(name);
            t.auto_named = Some(false);
        }
    }
    let rest = clips.get(targets.len()..).unwrap_or_default();
    let parent = before.iter().nth(last).and_then(|l| l.parent_layer_index);
    for l in layers.iter_mut() {
        if let Some(p) = l.parent_layer_index.as_mut()
            && *p as usize > last
        {
            *p += rest.len() as u32;
        }
    }
    for (k, c) in rest.iter().enumerate() {
        let n = layers.items.len() as u32 + 1;
        let mut fr = Vec::new();
        if at > 0 || c.frames.is_empty() {
            fr.push(blank(0, at.max(1)));
        }
        fr.extend(c.frames.iter().map(|f| {
            let mut x = f.clone();
            x.index = Some(start(f) + at);
            x
        }));
        let name = named(c);
        let mut l = Layer {
            auto_named: name.is_some().then_some(false),
            name: Some(name.unwrap_or_else(|| crate::layers::fresh_name_in(&layers, n))),
            color: Some(crate::layers::color(n).to_owned()),
            parent_layer_index: parent,
            locked: c.layer.locked,
            outline: c.layer.outline,
            visible: c.layer.visible,
            ..Default::default()
        };
        put(&mut l, fr);
        layers.items.insert(last + 1 + k, Item::Typed(l));
    }
    let current = last + rest.len();
    for (k, l) in layers.iter_mut().enumerate() {
        l.current = (k == current).then_some(true);
        l.is_selected = (k == current).then_some(true);
    }
    cmds.push(Command::SetLayers {
        timeline: timeline.clone(),
        layers: Some(layers),
    });
    Ok((Command::Batch(cmds), current))
}

/// Puts `clip` into `frames` at `at`: before the span starting there, or splitting the
/// one holding it, whose later frames then continue the clip's last span (not a keyframe
/// of their own again); past the end, the last span reaches `at` first.
fn insert_clip(frames: &mut Vec<Frame>, clip: &Clip, pos: u32) {
    let len: u32 = clip.iter().map(Frame::duration).sum();
    if clip.is_empty() || len == 0 {
        return;
    }
    let mut pasted: Vec<Frame> = clip
        .iter()
        .map(|f| {
            let mut x = f.clone();
            x.index = Some(start(f) + pos);
            x
        })
        .collect();
    let end = frames.last().map_or(0, |l| start(l) + l.duration());
    if pos >= end {
        if let Some(last) = frames.last_mut() {
            if ide_tween::xfl::motion_object(last).is_some() {
                // A motion tween span isn't stretched: blank frames fill the gap.
                if pos > end {
                    frames.push(blank(end, pos - end));
                }
            } else {
                let s = start(last);
                set_duration(last, pos - s);
            }
        }
        frames.extend(pasted);
        return;
    }
    let k = at(frames, pos).expect("inside");
    let s = start(&frames[k]);
    let (ins, after) = if s == pos {
        (k, 0)
    } else {
        let after = s + frames[k].duration() - pos;
        set_duration(&mut frames[k], pos - s);
        (k + 1, after)
    };
    if let Some(last) = pasted.last_mut() {
        let d = last.duration() + after;
        set_duration(last, d);
    }
    for x in &mut frames[ins..] {
        x.index = Some(start(x) + len);
    }
    for (i, x) in pasted.into_iter().enumerate() {
        frames.insert(ins + i, x);
    }
}

/// A blank keyframe at `index`, `duration` frames long.
fn blank(index: u32, duration: u32) -> Frame {
    let mut f = Frame {
        index: Some(index),
        elements: empty(),
        ..Default::default()
    };
    set_duration(&mut f, duration);
    f
}

fn is_motion(f: &Frame) -> bool {
    ide_tween::xfl::motion_object(f).is_some()
}

fn is_armature(f: &Frame) -> bool {
    ik::tree(f).is_some()
}

/// A span whose frames differ without keyframes: a motion tween's or an armature's.
fn is_span(f: &Frame) -> bool {
    is_motion(f) || is_armature(f)
}

/// Frames `a..b` of span `f`, counted from its start: of a motion tween, cut out as Split
/// Motion does; of an armature, with poses at the cuts. The index and duration are the
/// caller's to set.
fn piece(f: &Frame, a: u32, b: u32) -> Frame {
    if is_armature(f) {
        return ik::part(f, a, b);
    }
    let head = motion_span::cut(f, b).map_or_else(|| f.clone(), |p| p.0);
    motion_span::cut(&head, a).map_or(head, |p| p.1)
}

/// The motion tween or armature span holding frame `f` cut there; whether there was one to
/// cut.
fn cut_span(frames: &mut Vec<Frame>, f: u32) -> bool {
    let Some(k) = at(frames, f) else { return false };
    if is_armature(&frames[k]) {
        let (s, d) = (start(&frames[k]), frames[k].duration());
        if f <= s {
            return false;
        }
        let a = ik::part(&frames[k], 0, f - s);
        let mut b = ik::part(&frames[k], f - s, d);
        b.index = Some(f);
        // What its keyframe says stays with the first part.
        (b.name, b.label_type, b.bookmark) = (None, None, None);
        b.set_script(None);
        crate::sound::FrameSound::apply(None, &mut b);
        frames[k] = a;
        frames.insert(k + 1, b);
        return true;
    }
    let Some((a, b)) = motion_span::cut(&frames[k], f - start(&frames[k])) else {
        return false;
    };
    frames[k] = a;
    frames.insert(k + 1, b);
    true
}

/// Paste Frames at one frame: that frame goes (a keyframe's later frames then belong to
/// the span before), and the clip goes in its place.
fn paste_one(frames: &mut Vec<Frame>, clip: &Clip, f: u32) {
    let Some(k) = at(frames, f) else {
        insert_clip(frames, clip, f);
        return;
    };
    let s = start(&frames[k]);
    let d = frames[k].duration();
    if is_span(&frames[k]) && !clip.is_empty() {
        // The span ends there; its later frames continue what is pasted.
        let len: u32 = clip.iter().map(Frame::duration).sum();
        for x in &mut frames[k + 1..] {
            x.index = Some(start(x) + len - 1);
        }
        let mut new: Vec<Frame> = clip.clone();
        for x in &mut new {
            x.index = Some(start(x) + f);
        }
        if let Some(last) = new.last_mut() {
            let d = last.duration() + s + d - f - 1;
            set_duration(last, d);
        }
        if s < f {
            new.insert(0, piece(&frames[k], 0, f - s));
        }
        frames.splice(k..=k, new);
        return;
    }
    if s == f && k > 0 {
        // Its later frames join the span before.
        let prev = frames[k - 1].duration() + d - 1;
        set_duration(&mut frames[k - 1], prev);
        frames.remove(k);
        for x in &mut frames[k..] {
            x.index = Some(start(x) - 1);
        }
    } else if d == 1 {
        frames.remove(k);
        for x in &mut frames[k..] {
            x.index = Some(start(x) - 1);
        }
    } else {
        set_duration(&mut frames[k], d - 1);
        for x in &mut frames[k + 1..] {
            x.index = Some(start(x) - 1);
        }
    }
    insert_clip(frames, clip, f);
}

/// Removes frames `a..b`: spans shrink; one losing its first frames keeps its content from
/// `a`; later frames move up.
fn remove(fr: &mut Vec<Frame>, a: u32, b: u32) {
    if a >= b {
        return;
    }
    let gone = b - a;
    *fr = std::mem::take(fr)
        .into_iter()
        .filter_map(|mut x| {
            let (s, t) = (start(&x), start(&x) + x.duration());
            let keep = t.min(a).saturating_sub(s) + t.saturating_sub(s.max(b));
            if keep == 0 {
                return None;
            }
            if is_span(&x) {
                let (from, to) = (a.saturating_sub(s), b.min(t).saturating_sub(s));
                if a <= s && b > s {
                    x = piece(&x, to, t - s);
                } else if b >= t && a < t {
                    x = piece(&x, 0, from);
                } else if a < t && b > s && is_armature(&x) {
                    ik::retime(&mut x, &|p| {
                        if p < from {
                            Some(p)
                        } else {
                            (p >= to).then(|| p - (to - from))
                        }
                    });
                } else if a < t && b > s {
                    let (from, to) = (f64::from(from), f64::from(to));
                    motion_span::retime(&mut x, &|k| {
                        if k < from {
                            Some(k)
                        } else {
                            (k >= to).then_some(k - (to - from))
                        }
                    });
                }
            }
            x.index = Some(if s < a {
                s
            } else if s >= b {
                s - gone
            } else {
                a
            });
            set_duration(&mut x, keep);
            Some(x)
        })
        .collect();
}

/// Keyframe `k` of `layer` made `want` frames long when it is shorter: frames inserted into its
/// span, the keyframes after it moved along (legacy 5.5's Expand timeline and "frames automatically
/// inserted into the timeline span").
pub fn lengthen(layer: &mut Layer, k: usize, want: u32) {
    let Some(frames) = layer.frames.as_mut() else {
        return;
    };
    let mut add = 0;
    for (j, f) in frames.iter_mut().enumerate() {
        if j == k {
            add = want.saturating_sub(f.duration());
            if add > 0 {
                f.duration = (want > 1).then_some(want);
            }
        } else if j > k && add > 0 {
            f.index = Some(f.index.unwrap_or(0) + add);
        }
    }
}

/// Where a layer's frames end (one past its last frame).
pub fn end(layer: &Layer) -> u32 {
    layer
        .frames
        .iter()
        .flat_map(List::iter)
        .map(|f| f.index.unwrap_or(0) + f.duration())
        .max()
        .unwrap_or(0)
}

/// The keyframe span of `frames` holding frame `f`.
fn at(frames: &[Frame], f: u32) -> Option<usize> {
    frames.iter().position(|x| {
        let i = x.index.unwrap_or(0);
        i <= f && f < i + x.duration()
    })
}

fn set_duration(f: &mut Frame, d: u32) {
    f.duration = (d > 1).then_some(d);
}

fn start(f: &Frame) -> u32 {
    f.index.unwrap_or(0)
}

/// A layer's frames, or `Unsupported` if some are kept as XML.
fn typed(layer: &Layer) -> Result<Vec<Frame>, Error> {
    layer
        .frames
        .iter()
        .flat_map(|l| l.items.iter())
        .map(|it| match it {
            Item::Typed(f) => Ok(f.clone()),
            _ => Err(Error::Unsupported),
        })
        .collect()
}

fn put(layer: &mut Layer, frames: Vec<Frame>) {
    let list = layer.frames.get_or_insert_with(|| List::new("frames"));
    list.items = frames.into_iter().map(Item::Typed).collect();
}

pub(crate) fn empty() -> Option<List<PageElement>> {
    Some(List::new("elements"))
}

/// What a keyframe copied at frame `f` holds: the tweened instance inside a classic tween,
/// else span `k`'s elements.
fn content_at(
    doc: &Document,
    layer: &Layer,
    guide: Option<&Layer>,
    frames: &[Frame],
    k: usize,
    f: u32,
) -> Option<List<PageElement>> {
    let mut c = tweened_at(layer, guide, frames, k, f);
    continue_graphics(doc, &mut c, f - start(&frames[k]));
    c
}

fn tweened_at(
    layer: &Layer,
    guide: Option<&Layer>,
    frames: &[Frame],
    k: usize,
    f: u32,
) -> Option<List<PageElement>> {
    let span = &frames[k];
    if span.tween_type.as_deref() == Some("motion")
        && let Some(mut inst) = ide_tween::xfl::classic_tween(layer, guide, span, f - start(span))
    {
        if let Some(m) = inst.matrix.as_mut().and_then(|w| w.get_mut()) {
            let tw = |v: Option<f64>| v.map(|v| (v * 20.0).round() / 20.0).filter(|v| *v != 0.0);
            m.tx = tw(m.tx);
            m.ty = tw(m.ty);
            // No negative zeros; legacy 5.5 leaves default terms out (a, d of 1; b, c of 0;
            // tg_key_in_tween).
            for v in [&mut m.a, &mut m.b, &mut m.c, &mut m.d] {
                *v = v.map(|x| x + 0.0);
            }
            m.a = m.a.filter(|&x| x != 1.0);
            m.d = m.d.filter(|&x| x != 1.0);
            m.b = m.b.filter(|&x| x != 0.0);
            m.c = m.c.filter(|&x| x != 0.0);
        }
        let mut l = List::new("elements");
        l.items.push(Item::Typed(PageElement::SymbolInstance(inst)));
        return Some(l);
    }
    span.elements.clone()
}

/// Splits the span holding `f` (not its first frame) there; the new keyframe holds
/// `content`.
fn split(frames: &mut Vec<Frame>, f: u32, content: Option<List<PageElement>>) {
    let Some(k) = at(frames, f) else { return };
    let s = start(&frames[k]);
    if s == f {
        frames[k].elements = content;
        return;
    }
    let total = frames[k].duration();
    let mut new = frames[k].clone();
    new.index = Some(f);
    set_duration(&mut new, s + total - f);
    new.elements = content;
    // A label, script or sound stays with the first keyframe.
    new.name = None;
    new.label_type = None;
    new.actionscript = None;
    new.sound_name = None;
    new.sound_sync = None;
    new.sound_effect = None;
    new.sound_loop = None;
    set_duration(&mut frames[k], f - s);
    frames.insert(k + 1, new);
}

/// A fresh keyframe at `index`.
pub(crate) fn keyframe(index: u32, elements: Option<List<PageElement>>) -> Frame {
    Frame {
        index: Some(index),
        key_mode: Some(KEY_PLAIN),
        elements,
        ..Default::default()
    }
}

/// Inserts a keyframe at `f` (blank or a copy), as Insert Keyframe does.
fn insert_key(
    doc: &Document,
    layer: &Layer,
    guide: Option<&Layer>,
    frames: &mut Vec<Frame>,
    f: u32,
    blank: bool,
) {
    let Some(last) = frames.last() else {
        frames.push(keyframe(f, empty()));
        return;
    };
    let end = start(last) + last.duration();
    let past = |frames: &mut Vec<Frame>, f: u32| {
        let last = frames.last_mut().expect("not empty");
        if !blank && is_motion(last) {
            // A motion tween grows to the frame and is keyed there.
            let s = start(last);
            set_duration(last, f + 1 - s);
            motion_span::fit(last);
            let _ = motion_span::key_at(last, f - s, None);
            return;
        }
        if !blank && is_armature(last) {
            // So does an armature, posed there.
            let s = start(last);
            set_duration(last, f + 1 - s);
            ik::pose_in(last, f - s);
            return;
        }
        let content = if blank {
            empty()
        } else {
            last.elements.clone()
        };
        let s = start(last);
        set_duration(last, f - s);
        frames.push(keyframe(f, content));
    };
    if f >= end {
        past(frames, f);
        return;
    }
    let Some(k) = at(frames, f) else { return };
    let mut f = f;
    if start(&frames[k]) == f {
        f += 1;
        if f >= start(&frames[k]) + frames[k].duration() {
            if k + 1 == frames.len() {
                past(frames, f);
            }
            return;
        }
    }
    if is_motion(&frames[k]) {
        if !blank {
            let s = start(&frames[k]);
            let _ = motion_span::key_at(&mut frames[k], f - s, None);
        }
        return;
    }
    // On an armature a pose; no blank keyframe.
    if is_armature(&frames[k]) {
        if !blank {
            let s = start(&frames[k]);
            ik::pose_in(&mut frames[k], f - s);
        }
        return;
    }
    let content = if blank {
        empty()
    } else {
        content_at(doc, layer, guide, frames, k, f)
    };
    split(frames, f, content);
}

/// The guide layer `layer` (at `li`) is guided by, if any.
fn guide_of<'a>(layers: &'a [&'a Layer], li: usize) -> Option<&'a Layer> {
    let p = layers.get(li)?.parent_layer_index? as usize;
    layers
        .get(p)
        .copied()
        .filter(|g| g.layer_type.as_deref() == Some("guide"))
}

/// `keyMode` bits: tweened (with the kind in the low bits) or not, and the classic tween's
/// settings.
mod bits {
    pub const TWEENED: u32 = 0x4000;
    pub const PLAIN: u32 = 0x2000;
    pub const KIND: u32 = 0x3;
    pub const CLASSIC: u32 = 0x1;
    pub const SHAPE: u32 = 0x2;
    pub const SNAP: u32 = 0x1000;
    pub const SYNC: u32 = 0x800;
    /// Rotate is not "none".
    pub const ROTATE: u32 = 0x400;
    pub const SCALE: u32 = 0x200;
    pub const ORIENT: u32 = 0x100;
}

fn key_mode(f: &Frame) -> u32 {
    f.key_mode.unwrap_or(KEY_PLAIN)
}

fn set_bit(f: &mut Frame, bit: u32, on: bool) {
    let k = key_mode(f);
    f.key_mode = Some(if on { k | bit } else { k & !bit });
}

/// The tween of a keyframe. Its other settings stay in `keyMode` (legacy 5.5 keeps them there when
/// a tween is removed, and only writes the attributes for a tween).
fn set_tween(f: &mut Frame, t: Tween) {
    let k = key_mode(f) & !(bits::TWEENED | bits::PLAIN | bits::KIND);
    if t != Tween::Shape {
        f.morph_shape = None;
    }
    match t {
        Tween::None => {
            f.tween_type = None;
            f.motion_tween_snap = None;
            f.motion_tween_sync = None;
            f.motion_tween_scale = None;
            f.motion_tween_rotate = None;
            f.motion_tween_rotate_times = None;
            f.motion_tween_orient_to_path = None;
            f.shape_tween_blend = None;
            f.acceleration = None;
            f.key_mode = Some(k | bits::PLAIN);
        }
        Tween::Classic => {
            f.tween_type = Some("motion".into());
            f.motion_tween_snap = Some(true);
            f.key_mode = Some(k | bits::TWEENED | bits::CLASSIC | bits::SNAP);
        }
        Tween::Shape => {
            f.tween_type = Some("shape".into());
            f.motion_tween_snap = None;
            f.key_mode = Some(k | bits::TWEENED | bits::SHAPE);
        }
    }
}

/// A keyframe's tween settings (Properties panel ▸ Tweening); `None` leaves one as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TweenProps {
    /// Ease, -100 (in) to 100 (out); legacy 5.5 stores the opposite as `acceleration`.
    pub ease: Option<i32>,
    /// "auto", "none", "clockwise" or "counter-clockwise", and how many turns.
    pub rotate: Option<(String, u32)>,
    pub scale: Option<bool>,
    pub sync: Option<bool>,
    pub snap: Option<bool>,
    pub orient: Option<bool>,
    /// A shape tween's blend: "distributive" or "angular".
    pub blend: Option<String>,
}

fn set_props(f: &mut Frame, p: &TweenProps) {
    if let Some(e) = p.ease {
        f.acceleration = (e != 0).then_some(-e.clamp(-100, 100));
    }
    if let Some((r, times)) = &p.rotate {
        let turns = matches!(r.as_str(), "clockwise" | "counter-clockwise");
        f.motion_tween_rotate = (r != "auto").then(|| r.clone());
        f.motion_tween_rotate_times = (turns && *times != 1).then_some(*times);
        set_bit(f, bits::ROTATE, r != "none");
        if r != "none" {
            f.motion_tween_orient_to_path = None;
            set_bit(f, bits::ORIENT, false);
        }
    }
    if let Some(v) = p.scale {
        f.motion_tween_scale = (!v).then_some(false);
        set_bit(f, bits::SCALE, v);
    }
    if let Some(v) = p.sync {
        f.motion_tween_sync = v.then_some(true);
        set_bit(f, bits::SYNC, v);
    }
    if let Some(v) = p.snap {
        f.motion_tween_snap = v.then_some(true);
        set_bit(f, bits::SNAP, v);
    }
    if let Some(v) = p.orient {
        f.motion_tween_orient_to_path = v.then_some(true);
        set_bit(f, bits::ORIENT, v);
        if v {
            // Orient to path turns rotation off.
            f.motion_tween_rotate = Some("none".into());
            f.motion_tween_rotate_times = None;
            set_bit(f, bits::ROTATE, false);
        }
    }
    if let Some(b) = &p.blend {
        f.shape_tween_blend = (b != "distributive").then(|| b.clone());
    }
}

/// A classic tween's settings as a Motion XML file gives them.
pub(crate) struct ClassicSettings {
    /// "auto", "none", "clockwise" or "counter-clockwise".
    pub rotate: &'static str,
    pub times: u32,
    pub scale: bool,
    pub sync: bool,
    pub snap: bool,
    pub orient: bool,
}

/// A keyframe made a classic tween with all of its settings. Both a rotation and Orient to path are
/// kept (the Properties panel has one or the other), as legacy 5.5 imports them.
pub(crate) fn set_classic(f: &mut Frame, s: &ClassicSettings) {
    set_tween(f, Tween::Classic);
    set_props(
        f,
        &TweenProps {
            rotate: Some((s.rotate.to_owned(), s.times)),
            scale: Some(s.scale),
            sync: Some(s.sync),
            snap: Some(s.snap),
            ..Default::default()
        },
    );
    f.motion_tween_orient_to_path = s.orient.then_some(true);
    set_bit(f, bits::ORIENT, s.orient);
}

/// A library name "Tween N" not yet taken.
fn tween_name(doc: &Document) -> String {
    (1..)
        .map(|n| format!("Tween {n}"))
        .find(|n| !crate::symbol::name_taken(doc, n))
        .unwrap_or_default()
}

/// A keyframe's elements as one symbol instance for a classic tween: as they are if they
/// already are one; else a new graphic symbol "Tween N" holding them (added to `work`'s
/// library, its command pushed to `cmds`), registered at the centre of their bounds.
fn tween_instance(
    work: &mut Document,
    cmds: &mut Vec<Command>,
    elements: Option<List<PageElement>>,
    now: u64,
) -> Result<Option<List<PageElement>>, Error> {
    let Some(list) = elements else {
        return Ok(None);
    };
    let items: Vec<&PageElement> = list.iter().collect();
    if items.is_empty() || matches!(items[..], [PageElement::SymbolInstance(_)]) {
        return Ok(Some(list));
    }
    if items.len() != list.items.len() {
        // Kinds the model keeps as XML can't be moved into a symbol yet.
        return Err(Error::Unsupported);
    }
    let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let b = items
        .iter()
        .filter_map(|e| crate::symbol::element_bounds(work, e, ident, 0))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        .unwrap_or((0.0, 0.0, 0.0, 0.0));
    let tw = |v: f64| (v * 20.0).round();
    let cx = ((tw(b.0) + tw(b.2)) / 2.0).floor() / 20.0;
    let cy = ((tw(b.1) + tw(b.3)) / 2.0).floor() / 20.0;
    let by = [1.0, 0.0, 0.0, 1.0, -cx, -cy];
    let mut content = List::new("elements");
    for e in list.items {
        let Item::Typed(mut e) = e else { continue };
        match &mut e {
            // A raw shape keeps its edges, floated with a matrix.
            PageElement::Shape(s) if s.is_drawing_object != Some(true) && s.matrix.is_none() => {
                crate::set_matrix(&mut s.matrix, by);
                s.is_floating = Some(true);
            }
            _ => crate::transform(&mut e, by, false),
        }
        content.items.push(Item::Typed(e));
    }
    let name = tween_name(work);
    let id = crate::symbol::item_id(work, now);
    let file = crate::symbol::symbol_file(&name, Kind::Graphic, &id, now, content);
    let c = crate::symbol::add_symbol(work, &name, Kind::Graphic, id, now, file);
    crate::apply(work, &c)?;
    cmds.push(c);
    let mut inst = ide_model::element::SymbolInstance {
        library_item_name: Some(name),
        symbol_type: Some("graphic".into()),
        loop_mode: Some("loop".into()),
        transformation_point: Some(Wrapped::new(
            "transformationPoint",
            ide_model::geom::Point::default(),
        )),
        ..Default::default()
    };
    crate::set_matrix(&mut inst.matrix, [1.0, 0.0, 0.0, 1.0, cx, cy]);
    let mut out = List::new("elements");
    out.items
        .push(Item::Typed(PageElement::SymbolInstance(inst)));
    Ok(Some(out))
}

/// The most frames a timeline has: what a SWF can hold.
pub const MAX_FRAMES: u32 = 65_535;

/// `op` on layers up to `end` frames long, its range within [`MAX_FRAMES`]; an error when it
/// would make a longer timeline.
fn bounded(op: &Op, end: u32) -> Result<std::borrow::Cow<'_, Op>, Error> {
    use std::borrow::Cow;
    let fits = match op {
        Op::InsertFrames { n, at } => {
            *n == 0 || end.max(*at).saturating_add(*n) <= MAX_FRAMES.max(end)
        }
        Op::InsertKeyframe(f) | Op::InsertBlankKeyframe(f) => *f < MAX_FRAMES.max(end),
        Op::Paste { at, to, .. } => (*at).max(to.unwrap_or(0)) <= MAX_FRAMES.max(end),
        _ => true,
    };
    if !fits {
        return Err(Error::TooLong);
    }
    let b = |b: u32| b.min(MAX_FRAMES.max(end));
    Ok(Cow::Owned(match *op {
        Op::RemoveFrames(f, t) => Op::RemoveFrames(f, b(t)),
        Op::ClearKeyframes(f, t) => Op::ClearKeyframes(f, b(t)),
        Op::ClearFrames(f, t) => Op::ClearFrames(f, b(t)),
        Op::ConvertToKeyframes(f, t) => Op::ConvertToKeyframes(f, b(t)),
        Op::ConvertToBlankKeyframes(f, t) => Op::ConvertToBlankKeyframes(f, b(t)),
        Op::Reverse(f, t) => Op::Reverse(f, b(t)),
        Op::Tween(f, t, w) => Op::Tween(f, b(t), w),
        _ => return Ok(Cow::Borrowed(op)),
    }))
}

/// Applies `op` to layers `which` of `timeline` (Insert Frames takes several; the others
/// act on each in turn). `now` (Unix seconds) stamps any symbol a tween makes.
pub fn apply(
    doc: &Document,
    timeline: &TimelineRef,
    which: &[usize],
    op: &Op,
    now: u64,
) -> Result<Command, Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let originals: Vec<Layer> = layers.iter().cloned().collect();
    let refs: Vec<&Layer> = originals.iter().collect();
    let longest = which.iter().filter_map(|&i| refs.get(i)).map(|l| end(l));
    let op = &*bounded(op, longest.max().unwrap_or(0))?;
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    for &li in which {
        let layer = refs.get(li).copied().ok_or(Error::NoElement)?;
        if layer.layer_type.as_deref() == Some("folder") {
            continue;
        }
        let guide = guide_of(&refs, li);
        let mut fr = typed(layer)?;
        let end = end(layer);
        match op {
            Op::InsertFrames { n, at: a } => {
                let Some(last) = fr.last_mut() else { continue };
                if *a >= end {
                    let s = start(last);
                    set_duration(last, a + n - s);
                } else if let Some(k) = at(&fr, *a) {
                    let (here, n_) = (f64::from(*a - start(&fr[k])), f64::from(*n));
                    motion_span::retime(&mut fr[k], &|k| {
                        Some(if k > here + 1e-6 { k + n_ } else { k })
                    });
                    if is_armature(&fr[k]) {
                        let here = *a - start(&fr[k]);
                        ik::retime(&mut fr[k], &|p| {
                            Some(if p > 0 && p >= here { p + n } else { p })
                        });
                    }
                    let d = fr[k].duration() + n;
                    set_duration(&mut fr[k], d);
                    for x in &mut fr[k + 1..] {
                        x.index = Some(start(x) + n);
                    }
                }
            }
            Op::InsertKeyframe(f) => insert_key(doc, layer, guide, &mut fr, *f, false),
            Op::InsertBlankKeyframe(f) => insert_key(doc, layer, guide, &mut fr, *f, true),
            Op::RemoveFrames(a, b) => {
                let (a, b) = (*a, (*b).min(end));
                if a >= b {
                    continue;
                }
                remove(&mut fr, a, b);
                if fr.is_empty() {
                    fr.push(keyframe(0, empty()));
                }
            }
            Op::ClearKeyframes(a, b)
                if at(&fr, *a)
                    .is_some_and(|k| is_motion(&fr[k]) && (start(&fr[k]) != *a || *b > a + 1)) =>
            {
                let k = at(&fr, *a).expect("checked");
                let s = start(&fr[k]);
                let (a, b) = (f64::from(*a - s), f64::from(*b - s));
                // The keys at its first frame stay.
                motion_span::retime(&mut fr[k], &|t| {
                    (t < 1e-6 || t < a - 1e-6 || t > b - 1.0 + 1e-6).then_some(t)
                });
            }
            Op::ClearKeyframes(a, b)
                if at(&fr, *a).is_some_and(|k| {
                    is_armature(&fr[k]) && (start(&fr[k]) != *a || *b > a + 1)
                }) =>
            {
                let k = at(&fr, *a).expect("checked");
                let s = start(&fr[k]);
                let (a, b) = (*a - s, *b - s);
                // Its first pose stays.
                ik::retime(&mut fr[k], &|p| (p == 0 || p < a || p >= b).then_some(p));
            }
            Op::ClearKeyframes(a, b) => {
                for k in (0..fr.len()).rev() {
                    let s = start(&fr[k]);
                    if s < *a || s >= *b {
                        continue;
                    }
                    if k > 0 {
                        let d = fr[k - 1].duration() + fr[k].duration();
                        set_duration(&mut fr[k - 1], d);
                        fr.remove(k);
                    } else if fr.len() > 1 {
                        // The first keyframe's frames join the next one.
                        let d = fr[0].duration() + fr[1].duration();
                        fr[1].index = Some(s);
                        set_duration(&mut fr[1], d);
                        fr.remove(0);
                    } else if is_span(&fr[0]) {
                        fr[0] = blank(s, fr[0].duration());
                        fr[0].key_mode = Some(KEY_PLAIN);
                    }
                }
            }
            Op::ClearFrames(a, b) => {
                let (a, b) = (*a, (*b).min(end));
                if a >= b {
                    continue;
                }
                if b < end
                    && !cut_span(&mut fr, b)
                    && at(&fr, b).is_some_and(|k| start(&fr[k]) != b)
                {
                    let k = at(&fr, b).expect("checked");
                    let c = content_at(doc, layer, guide, &fr, k, b);
                    split(&mut fr, b, c);
                }
                cut_span(&mut fr, a);
                split(&mut fr, a, empty());
                let k = at(&fr, a).expect("split there");
                if is_span(&fr[k]) {
                    fr[k] = blank(a, fr[k].duration());
                }
                set_tween(&mut fr[k], Tween::None);
                fr[k].key_mode = Some(KEY_PLAIN);
                // Keyframes inside the range join the blank one.
                while k + 1 < fr.len() && start(&fr[k + 1]) < b {
                    let d = fr[k].duration() + fr[k + 1].duration();
                    set_duration(&mut fr[k], d);
                    fr.remove(k + 1);
                }
            }
            Op::ConvertToKeyframes(a, b) => {
                // Tweened states from the layer as it was.
                if fr.last().is_some_and(is_motion) && *b > end {
                    let last = fr.last_mut().expect("checked");
                    let d = *b - start(last);
                    set_duration(last, d);
                    motion_span::fit(last);
                }
                // An armature: the first of the frames a pose, no others.
                if fr.last().is_some_and(is_armature) && *b > end {
                    let last = fr.last_mut().expect("checked");
                    let d = *b - start(last);
                    set_duration(last, d);
                }
                if let Some(k) = at(&fr, *a).filter(|&k| is_armature(&fr[k])) {
                    let s = start(&fr[k]);
                    ik::pose_in(&mut fr[k], *a - s);
                }
                for f in *a..*b {
                    if let Some(k) = at(&fr, f)
                        && is_motion(&fr[k])
                    {
                        let s = start(&fr[k]);
                        let _ = motion_span::key_at(&mut fr[k], f - s, None);
                    }
                }
                let states: Vec<(u32, Option<List<PageElement>>)> = (*a..(*b).min(end))
                    .filter_map(|f| {
                        let k = at(&fr, f).filter(|&k| !is_span(&fr[k]))?;
                        (start(&fr[k]) != f).then(|| (f, content_at(doc, layer, guide, &fr, k, f)))
                    })
                    .collect();
                for (f, c) in states {
                    split(&mut fr, f, c);
                }
            }
            Op::ConvertToBlankKeyframes(a, b) => {
                // Keyframes already there keep what they hold (legacy 5.5).
                for f in *a..(*b).min(end) {
                    if at(&fr, f).is_some_and(|k| start(&fr[k]) != f && !is_span(&fr[k])) {
                        split(&mut fr, f, empty());
                    }
                }
            }
            Op::Reverse(a, b) => {
                let b = (*b).min(end);
                if *a >= b {
                    continue;
                }
                let (Some(k0), Some(k1)) = (at(&fr, *a), at(&fr, b - 1)) else {
                    continue;
                };
                let mut s = start(&fr[k0]);
                fr[k0..=k1].reverse();
                for x in &mut fr[k0..=k1] {
                    x.index = Some(s);
                    s += x.duration();
                }
            }
            Op::Tween(a, b, t) => {
                let ks: Vec<usize> = (0..fr.len())
                    .filter(|&k| !is_armature(&fr[k]))
                    .filter(|&k| start(&fr[k]) < *b && start(&fr[k]) + fr[k].duration() > *a)
                    .collect();
                for &k in &ks {
                    set_tween(&mut fr[k], *t);
                    // A shape tween pairs this keyframe's shapes with the next's.
                    if *t == Tween::Shape {
                        let angular = fr[k].shape_tween_blend.as_deref() == Some("angular");
                        fr[k].morph_shape = fr
                            .get(k + 1)
                            .map(|b| crate::morph::morph_shape(&fr[k], b, angular));
                    }
                    if *t == Tween::Classic {
                        for j in [k, k + 1] {
                            if j < fr.len() {
                                let els = fr[j].elements.take();
                                fr[j].elements = tween_instance(&mut work, &mut cmds, els, now)?;
                            }
                        }
                        // Put on its guide at once (y).
                        if let Some(g) = guide {
                            ide_tween::xfl::snap_frame(&mut fr[k], g);
                        }
                    }
                }
            }
            Op::Label(f, label) => {
                let Some(k) = at(&fr, *f) else { continue };
                match label {
                    Some((name, t)) => {
                        fr[k].name = Some(name.clone());
                        fr[k].label_type = Some(t.attr().to_owned());
                        // An anchor is a named anchor for the browser's history.
                        fr[k].bookmark = (*t == LabelType::Anchor).then_some(true);
                    }
                    None => {
                        fr[k].name = None;
                        fr[k].label_type = None;
                        fr[k].bookmark = None;
                    }
                }
            }
            Op::Props(f, p) => {
                let Some(k) = at(&fr, *f) else { continue };
                set_props(&mut fr[k], p);
                crate::morph::set_blend(&mut fr[k]);
            }
            Op::Script(f, text) => {
                let Some(k) = at(&fr, *f) else { continue };
                fr[k].set_script(text.as_deref());
            }
            Op::Sound(f, s) => {
                let Some(k) = at(&fr, *f) else { continue };
                crate::sound::FrameSound::apply(s.as_ref(), &mut fr[k]);
            }
            Op::SpanEnd(f, new_end) => {
                let Some(k) = at(&fr, *f) else { continue };
                if ide_tween::xfl::motion_object(&fr[k]).is_some() {
                    continue;
                }
                let s = start(&fr[k]);
                let mut e = (*new_end).max(s);
                if let Some(next) = fr.get(k + 1) {
                    let (ns, nd) = (start(next), next.duration());
                    let next_end = ns + nd - 1;
                    e = e.min(next_end - 1);
                    fr[k + 1].index = Some(e + 1);
                    set_duration(&mut fr[k + 1], next_end - e);
                }
                // An armature's poses spread with it.
                if is_armature(&fr[k]) {
                    let (old, new) = (u64::from(fr[k].duration()), u64::from(e - s + 1));
                    ik::retime(&mut fr[k], &|p| {
                        let q = (u64::from(p) * new * 2 + old) / (old * 2);
                        Some(q.min(new - 1) as u32)
                    });
                }
                set_duration(&mut fr[k], e - s + 1);
            }
            Op::Vacate(a, b) => {
                for k in (0..fr.len()).rev() {
                    let s = start(&fr[k]);
                    if s < *a || s >= *b {
                        continue;
                    }
                    if is_span(&fr[k]) {
                        // A motion tween or armature span (split at the edges first: `drag_frames`)
                        // leaves a blank keyframe.
                        fr[k] = blank(s, fr[k].duration());
                        let merge = fr.get(k + 1).is_some_and(|n| {
                            start(n) < *b
                                && n.elements
                                    .as_ref()
                                    .is_none_or(|e| e.iter().next().is_none())
                                && !is_span(n)
                        });
                        if merge {
                            let d = fr[k].duration() + fr[k + 1].duration();
                            set_duration(&mut fr[k], d);
                            fr.remove(k + 1);
                        }
                    } else if k > 0 {
                        let d = fr[k - 1].duration() + fr[k].duration();
                        set_duration(&mut fr[k - 1], d);
                        fr.remove(k);
                    } else {
                        fr[0].elements = empty();
                        set_tween(&mut fr[0], Tween::None);
                    }
                }
            }
            Op::SyncSymbols(a, b) => {
                for k in 1..fr.len() {
                    let s = start(&fr[k]);
                    if s < *a || s >= *b {
                        continue;
                    }
                    let dur = fr[k - 1].duration();
                    let before: Vec<(String, Option<String>, u32)> = fr[k - 1]
                        .elements
                        .iter()
                        .flat_map(|l| l.iter())
                        .filter_map(|e| match e {
                            PageElement::SymbolInstance(i)
                                if i.symbol_type.as_deref() == Some("graphic") =>
                            {
                                Some((
                                    i.library_item_name.clone()?,
                                    i.loop_mode.clone(),
                                    i.first_frame.unwrap_or(0),
                                ))
                            }
                            _ => None,
                        })
                        .collect();
                    for e in fr[k].elements.iter_mut().flat_map(|l| l.iter_mut()) {
                        let PageElement::SymbolInstance(i) = e else {
                            continue;
                        };
                        if i.symbol_type.as_deref() != Some("graphic") {
                            continue;
                        }
                        let Some((name, mode, first)) = before
                            .iter()
                            .find(|(n, _, _)| Some(n) == i.library_item_name.as_ref())
                        else {
                            continue;
                        };
                        let f = graphic_on(mode.as_deref(), *first, dur, symbol_frames(doc, name));
                        i.first_frame = (f != 0).then_some(f);
                    }
                }
            }
            Op::Paste { clips, at: a, to } => {
                let pos = which.iter().position(|&w| w == li).unwrap_or(0);
                let Some(clip) = clips.get(pos) else { continue };
                let mut clip = clip.clone();
                crate::ik_follow::mark_copies(doc, clip.iter_mut());
                let clip = &clip;
                match to {
                    None => paste_one(&mut fr, clip, *a),
                    Some(b) => {
                        // Behind a motion tween pasted, what is left of the span there stays a
                        // span of its own; otherwise it continues what was pasted.
                        let b = &(*b).max(*a);
                        if !cut_span(&mut fr, *b)
                            && clip.last().is_some_and(is_span)
                            && let Some(k) = at(&fr, *b)
                            && start(&fr[k]) < *a
                        {
                            let c = content_at(doc, layer, guide, &fr, k, *b);
                            split(&mut fr, *b, c);
                        }
                        cut_span(&mut fr, *a);
                        remove(&mut fr, *a, (*b).min(end));
                        insert_clip(&mut fr, clip, *a);
                    }
                }
            }
        }
        let l = layers.iter_mut().nth(li).ok_or(Error::NoElement)?;
        fr.iter_mut().for_each(motion_span::fit);
        // Armatures changed here: their frames worked out again.
        let was = typed(layer)?;
        for f in fr.iter_mut().filter(|f| is_armature(f)) {
            if !was.contains(f) {
                ik::settle(f, doc.dom.frame_rate());
            }
        }
        let kind = if fr.iter().any(is_armature) {
            Some("IK pose")
        } else {
            fr.iter().any(is_motion).then_some("motion object")
        };
        if matches!(
            l.animation_type.as_deref(),
            None | Some("motion object" | "IK pose")
        ) {
            l.animation_type = kind.map(str::to_owned);
        }
        put(l, fr);
    }
    cmds.push(Command::SetLayers {
        timeline: timeline.clone(),
        layers: Some(layers),
    });
    Ok(if cmds.len() == 1 {
        cmds.pop().expect("one")
    } else {
        Command::Batch(cmds)
    })
}

/// The frame count of a timeline: where its longest layer ends.
pub fn frame_count(doc: &Document, timeline: &TimelineRef) -> u32 {
    doc.timeline(timeline).map_or(0, |tl| {
        tl.layers
            .iter()
            .flat_map(List::iter)
            .map(end)
            .max()
            .unwrap_or(0)
    })
}

/// Where layer `layer` of a timeline ends (its frame count).
pub fn frame_count_of(doc: &Document, timeline: &TimelineRef, layer: usize) -> u32 {
    doc.timeline(timeline)
        .and_then(|tl| tl.layers.as_ref()?.iter().nth(layer).map(end))
        .unwrap_or(0)
}

/// The index (in the layer's list) of the keyframe holding frame `frame`.
pub fn keyframe_index(
    doc: &Document,
    timeline: &TimelineRef,
    layer: usize,
    frame: u32,
) -> Option<usize> {
    let l = doc.timeline(timeline)?.layers.as_ref()?.iter().nth(layer)?;
    l.frames.as_ref()?.iter().position(|f| {
        let s = f.index.unwrap_or(0);
        s <= frame && frame < s + f.duration()
    })
}

/// Frame `f` of `layer` made a keyframe for an imported image, as a numbered-file import does: a
/// keyframe starting there stays as it is, a span is split with an empty keyframe from `f` on, and
/// past the layer's end its last span reaches up to an empty keyframe at `f`.
pub fn blank_keyframe_at(
    doc: &Document,
    timeline: &TimelineRef,
    layer: usize,
    f: u32,
) -> Result<Command, Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let l = layers.iter_mut().nth(layer).ok_or(Error::NoElement)?;
    let mut fr = typed(l)?;
    match fr.last_mut() {
        None => fr.push(keyframe(f, empty())),
        Some(last) if f >= start(last) + last.duration() => {
            let s = start(last);
            set_duration(last, f - s);
            fr.push(keyframe(f, empty()));
        }
        Some(_) => {
            if at(&fr, f).is_some_and(|k| start(&fr[k]) != f) {
                split(&mut fr, f, empty());
            }
        }
    }
    put(l, fr);
    Ok(Command::SetLayers {
        timeline: timeline.clone(),
        layers: Some(layers),
    })
}

/// Where moved frames went: layers `layers.0..=layers.1`, frames `frames.0..frames.1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub layers: (usize, usize),
    pub frames: (u32, u32),
}

/// Dragging selected frames in the Timeline: frames `from..to` of layers `layers` move `by_layers`
/// layers down and `by_frames` frames on. Keyframes that started in the moved frames leave (their
/// frames joining the span before), and the frames are pasted over as many frames at the
/// destination; past a layer's end its last span reaches them first. Returns the command and where
/// the frames went.
pub fn move_frames(
    doc: &Document,
    timeline: &TimelineRef,
    layers: (usize, usize),
    frames: (u32, u32),
    by_layers: isize,
    by_frames: i64,
) -> Result<(Command, Placed), Error> {
    drag_frames(doc, timeline, layers, frames, by_layers, by_frames, false)
}

/// The armature span of `layer` holding `frame` cut in two there.
fn split_armature(
    doc: &Document,
    timeline: &TimelineRef,
    layer: usize,
    frame: u32,
) -> Result<Command, Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let l = layers.iter_mut().nth(layer).ok_or(Error::NoElement)?;
    let mut fr = typed(l)?;
    let k = at(&fr, frame)
        .filter(|&k| is_armature(&fr[k]))
        .ok_or(Error::Unsupported)?;
    if !cut_span(&mut fr, frame) {
        return Err(Error::Unsupported);
    }
    for f in &mut fr[k..k + 2] {
        ik::settle(f, doc.dom.frame_rate());
    }
    put(l, fr);
    Ok(Command::SetLayers {
        timeline: timeline.clone(),
        layers: Some(layers),
    })
}

/// [`move_frames`], or with `keep` an Option-drag: the frames are pasted at the destination as a
/// move puts them, and stay where they were.
pub fn drag_frames(
    doc: &Document,
    timeline: &TimelineRef,
    layers: (usize, usize),
    (from, to): (u32, u32),
    by_layers: isize,
    by_frames: i64,
    keep: bool,
) -> Result<(Command, Placed), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let all: Vec<&Layer> = tl.layers.iter().flat_map(List::iter).collect();
    let n = all.len();
    let src: Vec<usize> = (layers.0..=layers.1.min(n.saturating_sub(1))).collect();
    if src.is_empty() || from >= to {
        return Err(Error::NoElement);
    }
    // Motion tween spans are split at the range's edges first: the frames moved take their part of
    // the span, and leave the rest as spans of their own.
    let mut work = doc.clone();
    let mut splits = Vec::new();
    for &i in &src {
        for edge in [to, from] {
            let cut = crate::motion_span::split(&work, timeline, i, edge)
                .or_else(|_| split_armature(&work, timeline, i, edge));
            if let Ok(c) = cut {
                crate::apply(&mut work, &c)?;
                splits.push(c);
            }
        }
    }
    let split_doc = work.clone();
    let tl = split_doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let all: Vec<&Layer> = tl.layers.iter().flat_map(List::iter).collect();
    let clips: Vec<Clip> = src.iter().map(|&i| copy(all[i], from, to)).collect();
    let l0 = (layers.0 as isize + by_layers).clamp(0, n as isize - 1) as usize;
    let l1 = (l0 + src.len() - 1).min(n - 1);
    let at = (i64::from(from) + by_frames).max(0) as u32;
    let len = to - from;
    if keep {
        // A copy leaves the source as it was.
        work = doc.clone();
        splits.clear();
    }
    let a = if keep {
        Command::Batch(Vec::new())
    } else {
        apply(&work, timeline, &src, &Op::Vacate(from, to), 0)?
    };
    crate::apply(&mut work, &a)?;
    let dst: Vec<usize> = (l0..=l1).collect();
    let b = apply(
        &work,
        timeline,
        &dst,
        &Op::Paste {
            clips,
            at,
            to: Some(at + len),
        },
        0,
    )?;
    splits.extend([a, b]);
    Ok((
        Command::Batch(splits),
        Placed {
            layers: (l0, l1),
            frames: (at, at + len),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lengthening a keyframe pushes the later ones along (a 497-frame video onto keyframe 1 of 4
    /// moves the keyframe at 5 to 498).
    #[test]
    fn lengthen_pushes_later_frames() {
        let mut layer = Layer::default();
        let mut list = List::new("frames");
        for (i, d) in [(0, 4), (4, 1)] {
            list.push(Frame {
                index: (i > 0).then_some(i),
                duration: (d > 1).then_some(d),
                ..Default::default()
            });
        }
        layer.frames = Some(list);
        lengthen(&mut layer, 0, 497);
        let fs: Vec<_> = layer.frames.iter().flat_map(List::iter).collect();
        assert_eq!((fs[0].duration(), fs[1].index), (497, Some(497)));
        lengthen(&mut layer, 0, 10);
        let fs: Vec<_> = layer.frames.iter().flat_map(List::iter).collect();
        assert_eq!((fs[0].duration(), fs[1].index), (497, Some(497)));
    }
}
