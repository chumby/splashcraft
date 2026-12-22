//! Layers: new layers' names and colours, and Modify ▸ Timeline ▸ Distribute to Layers, as legacy
//! 5.5 does them.
//!
//! What legacy 5.5 does:
//! - Layer N is coloured from an eight-colour cycle by N ([`COLORS`]).
//! - Distribute to Layers gives each selected element (a frame's raw shape too) a layer of
//!   its own, inserted below the topmost layer with selected elements: the top layer's
//!   elements first, each layer's from the top down. An instance's layer is named after
//!   the instance, else after its library item, with `autoNamed="false"`; the others are
//!   "Layer N", N counting on from the number of layers. The first new layer becomes the
//!   current one. The elements' old layers stay, without them. The first element
//!   distributed, if a movie clip instance, gets `centerPoint3DX/Y` as when it is moved
//!   (the others don't).

use crate::{Command, Error, FramePath};
use ide_model::{Document, Item, Layer, List, PageElement};

/// The colours legacy 5.5 gives layers 1, 2, 3, … in turn.
pub const COLORS: [&str; 8] = [
    "#4FFF4F", "#9933CC", "#FF800A", "#FF4FFF", "#4FFFFF", "#808080", "#4F80FF", "#FF4F4F",
];

/// The colour of layer `n` (1-based).
pub fn color(n: u32) -> &'static str {
    COLORS[(n.max(1) as usize - 1) % COLORS.len()]
}

/// A new layer with one keyframe at `index` lasting `duration` frames (an empty keyframe
/// before it if it doesn't start at 0) holding `elements`.
fn layer(
    name: String,
    auto: bool,
    n: u32,
    index: u32,
    duration: u32,
    elements: Vec<PageElement>,
) -> Layer {
    let mut frames = List::new("frames");
    if index > 0 {
        frames.items.push(Item::Typed(ide_model::Frame {
            index: Some(0),
            duration: (index > 1).then_some(index),
            key_mode: Some(9728),
            elements: Some(List::new("elements")),
            ..Default::default()
        }));
    }
    let mut list = List::new("elements");
    list.items.extend(elements.into_iter().map(Item::Typed));
    frames.items.push(Item::Typed(ide_model::Frame {
        index: Some(index),
        duration: (duration > 1).then_some(duration),
        key_mode: Some(9728),
        elements: Some(list),
        ..Default::default()
    }));
    Layer {
        name: Some(name),
        color: Some(color(n).to_owned()),
        auto_named: (!auto).then_some(false),
        frames: Some(frames),
        ..Default::default()
    }
}

/// Modify ▸ Timeline ▸ Distribute to Layers: the elements `sel` (per keyframe, one timeline) each
/// onto a new layer, a raw shape in the pieces that hang together. Returns the command and the new
/// layers' first index and number.
pub fn distribute(
    doc: &Document,
    sel: &[(FramePath, Vec<usize>)],
) -> Result<(Command, usize, usize), Error> {
    let first = sel.first().ok_or(Error::NoElement)?;
    let timeline = first.0.timeline.clone();
    // (Inside a group legacy 5.5 makes empty layers and leaves the objects where they are: not
    // done here.)
    if sel
        .iter()
        .any(|(f, _)| f.timeline != timeline || !f.group.is_empty())
    {
        return Err(Error::Unsupported);
    }
    let tl = doc.timeline(&timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let names: std::collections::HashSet<String> =
        layers.iter().filter_map(|l| l.name.clone()).collect();
    let mut n = layers.items.len() as u32;
    // The sources, top layer first.
    let mut srcs: Vec<&(FramePath, Vec<usize>)> =
        sel.iter().filter(|(_, w)| !w.is_empty()).collect();
    srcs.sort_by_key(|(f, _)| (f.layer, f.keyframe));
    let top = srcs.first().ok_or(Error::NoElement)?.0.layer;
    let parent = layers
        .iter()
        .nth(top)
        .ok_or(Error::NoElement)?
        .parent_layer_index;
    let mut new = Vec::new();
    for (f, which) in srcs {
        let l = layers.iter_mut().nth(f.layer).ok_or(Error::NoElement)?;
        let fr = l
            .frames
            .as_mut()
            .and_then(|x| x.iter_mut().nth(f.keyframe))
            .ok_or(Error::NoElement)?;
        let (index, duration) = (fr.index.unwrap_or(0), fr.duration());
        let list = fr.elements.as_mut().ok_or(Error::NoElement)?;
        let mut idx: Vec<usize> = which
            .iter()
            .copied()
            .filter(|&i| i < list.items.len())
            .collect();
        idx.sort_unstable();
        idx.dedup();
        // From the top down; kinds kept as XML stay where they are.
        for &i in idx.iter().rev() {
            let Item::Typed(e) = list.items[i].clone() else {
                continue;
            };
            list.items.remove(i);
            for mut e in split_raw(e) {
                // Only the first one distributed (the topmost) gets its 3D centre written
                // (jobs m4-distlayers, m4-distlayers2: named or not).
                if new.is_empty() {
                    crate::align::set_center_3d(&mut e);
                }
                n += 1;
                let named = match &e {
                    PageElement::SymbolInstance(s) => s
                        .name
                        .clone()
                        .filter(|x| !x.is_empty())
                        .or_else(|| s.library_item_name.clone()),
                    PageElement::BitmapInstance(b) => b.library_item_name.clone(),
                    // A text's instance name, else what it says, its line ends as spaces.
                    PageElement::Text(t) => {
                        t.name.clone().filter(|x| !x.is_empty()).or_else(|| {
                            let s: String = crate::text::chars(t)
                                .iter()
                                .map(|c| if matches!(c.0, '\r' | '\n') { ' ' } else { c.0 })
                                .collect();
                            Some(s.trim_end().to_owned()).filter(|x| !x.is_empty())
                        })
                    }
                    _ => None,
                };
                let (name, auto) = match named {
                    Some(x) => (x, false),
                    None => {
                        while names.contains(&format!("Layer {n}")) {
                            n += 1;
                        }
                        (format!("Layer {n}"), true)
                    }
                };
                let mut l = layer(name, auto, n, index, duration, vec![e]);
                l.parent_layer_index = parent;
                new.push(l);
            }
        }
    }
    if new.is_empty() {
        return Err(Error::NoElement);
    }
    let made = new.len();
    let count = made as u32;
    // Folder links below the insertion point move down.
    for l in layers.iter_mut() {
        if let Some(p) = l.parent_layer_index.as_mut()
            && *p as usize > top
        {
            *p += count;
        }
        l.current = None;
        l.is_selected = None;
    }
    new[0].current = Some(true);
    new[0].is_selected = Some(true);
    for (k, l) in new.into_iter().enumerate() {
        layers.items.insert(top + 1 + k, Item::Typed(l));
    }
    Ok((
        Command::SetLayers {
            timeline,
            layers: Some(layers),
        },
        top + 1,
        made,
    ))
}

/// A raw shape in the pieces that hang together; anything else as it is.
fn split_raw(e: PageElement) -> Vec<PageElement> {
    let PageElement::Shape(s) = &e else {
        return vec![e];
    };
    if s.is_drawing_object == Some(true) {
        return vec![e];
    }
    let pieces = ide_geom::select::pieces(&ide_geom::xfl::from_shape(s));
    let mut whole = s.clone();
    whole.is_floating = None;
    if pieces.len() < 2 {
        return vec![PageElement::Shape(whole)];
    }
    pieces
        .iter()
        .map(|m| {
            let mut p = whole.clone();
            ide_geom::xfl::store(&mut p, m);
            PageElement::Shape(p)
        })
        .collect()
}

/// What kind of layer to add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Guide,
    Folder,
    Mask,
}

impl Kind {
    fn attr(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Guide => Some("guide"),
            Self::Folder => Some("folder"),
            Self::Mask => Some("mask"),
        }
    }
}

/// A layer setting, as `timeline.setLayerProperty` and the layer list's columns set them.
#[derive(Debug, Clone, PartialEq)]
pub enum Prop {
    Name(String),
    Visible(bool),
    Locked(bool),
    /// Outline view (legacy 5.5 also writes `useOutlineView`).
    Outline(bool),
    Color(String),
    /// "normal", "guide", "guided", "mask", "masked" or "folder". Masked and guided layers
    /// hang from the nearest mask or guide layer above.
    Type(String),
    /// Layer height in percent (100, 200 or 300): `heightMultiplier` 2 or 3, none for 100.
    Height(u32),
    /// A folder open (its layers shown) or closed: closed is `open="false"`.
    Open(bool),
}

fn typed_layers(tl: &ide_model::Timeline) -> Result<Vec<Layer>, Error> {
    tl.layers
        .iter()
        .flat_map(|l| l.items.iter())
        .map(|it| match it {
            Item::Typed(l) => Ok(l.clone()),
            _ => Err(Error::Unsupported),
        })
        .collect()
}

fn command(timeline: &ide_model::TimelineRef, layers: Vec<Layer>) -> Command {
    let mut list = List::new("layers");
    list.items = layers.into_iter().map(Item::Typed).collect();
    Command::SetLayers {
        timeline: timeline.clone(),
        layers: Some(list),
    }
}

fn make_current(layers: &mut [Layer], i: usize) {
    for (k, l) in layers.iter_mut().enumerate() {
        l.current = (k == i).then_some(true);
        l.is_selected = (k == i).then_some(true);
    }
}

/// After inserting a layer at `at`, links to layers at or below it move down one.
fn shift_parents(layers: &mut [Layer], at: usize, by: i64) {
    for l in layers.iter_mut() {
        if let Some(p) = l.parent_layer_index.as_mut()
            && (*p as usize) >= at
        {
            *p = (i64::from(*p) + by).max(0) as u32;
        }
    }
}

/// Puts armature layer `new` just above layer `at`, under the same mask, guide or folder (legacy
/// 5.5), the other layers' links following.
pub(crate) fn insert_above(layers: &mut List<Layer>, at: usize, mut new: Layer) {
    let parent = layers.iter().nth(at).and_then(|l| l.parent_layer_index);
    for l in layers.iter_mut() {
        shift_parents(std::slice::from_mut(l), at, 1);
    }
    new.parent_layer_index = parent;
    let item = |it: &Item<Layer>| matches!(it, Item::Typed(_));
    let pos = (layers.items.iter().enumerate())
        .filter(|(_, it)| item(it))
        .nth(at)
        .map_or(0, |(i, _)| i);
    layers.items.insert(pos, Item::Typed(new));
}

/// A layer name not yet used in `layers`: "Layer N" counting on from `n`.
pub(crate) fn fresh_name_in(layers: &List<Layer>, n: u32) -> String {
    let layers: Vec<Layer> = layers.iter().cloned().collect();
    fresh_name(&layers, n).0
}

/// A layer name not yet used: "Layer N" counting on from `n`.
fn fresh_name(layers: &[Layer], mut n: u32) -> (String, u32) {
    while layers
        .iter()
        .any(|l| l.name.as_deref() == Some(&format!("Layer {n}")))
    {
        n += 1;
    }
    (format!("Layer {n}"), n)
}

/// Insert ▸ Timeline ▸ Layer (and Folder): a new layer above (or below) layer `current`,
/// with one blank keyframe as long as the timeline, made current. `name` given, it is not
/// auto-named. Returns the command and the new layer's index.
/// Add Classic Motion Guide (`timeline.addMotionGuide`): a guide layer named "Guide: <name>"
/// above layer `current`, which it then guides. Returns the command and the guide's index.
pub fn add_motion_guide(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    current: usize,
) -> Result<(Command, usize), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let name = typed_layers(tl)?
        .get(current)
        .ok_or(Error::NoElement)?
        .name
        .clone()
        .unwrap_or_default();
    let (c1, at) = new_layer(
        doc,
        timeline,
        current,
        Some(&format!("Guide: {name}")),
        Kind::Guide,
        true,
    )?;
    let mut d = doc.clone();
    crate::apply(&mut d, &c1)?;
    // The guided layer is now just below the guide.
    let c2 = set_layer(&d, timeline, &[at + 1], &Prop::Type("guided".into()))?;
    Ok((Command::Batch(vec![c1, c2]), at))
}

/// The folders `timeline.expandFolder` opens or closes: folder `index` (`None`: every one),
/// with `recurse` the folders inside it too.
pub fn folders_of(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    index: Option<usize>,
    recurse: bool,
) -> Vec<usize> {
    let Some(tl) = doc.timeline(timeline) else {
        return Vec::new();
    };
    let Ok(layers) = typed_layers(tl) else {
        return Vec::new();
    };
    let folder = |i: usize| layers[i].layer_type.as_deref() == Some("folder");
    let inside = |mut i: usize, f: usize| {
        while let Some(p) = layers[i].parent_layer_index {
            if p as usize == f {
                return true;
            }
            i = p as usize;
        }
        false
    };
    (0..layers.len())
        .filter(|&i| folder(i))
        .filter(|&i| match index {
            None => true,
            Some(f) => i == f || (recurse && inside(i, f)),
        })
        .collect()
}

pub fn new_layer(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    current: usize,
    name: Option<&str>,
    kind: Kind,
    above: bool,
) -> Result<(Command, usize), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = typed_layers(tl)?;
    let count = layers.len() as u32;
    let given = name.is_some();
    let (name, n) = match name {
        Some(x) => (x.to_owned(), count + 1),
        None => fresh_name(&layers, count + 1),
    };
    let len = crate::frames::frame_count(doc, timeline).max(1);
    let mut l = Layer {
        name: Some(name),
        color: Some(color(n).to_owned()),
        auto_named: given.then_some(false),
        layer_type: kind.attr().map(str::to_owned),
        ..Default::default()
    };
    if kind != Kind::Folder {
        let mut frames = List::new("frames");
        frames.items.push(Item::Typed(ide_model::Frame {
            index: Some(0),
            duration: (len > 1).then_some(len),
            key_mode: Some(crate::frames::KEY_PLAIN),
            elements: Some(List::new("elements")),
            ..Default::default()
        }));
        l.frames = Some(frames);
    }
    let at = if layers.is_empty() {
        0
    } else if above {
        current.min(layers.len())
    } else {
        (current + 1).min(layers.len())
    };
    // In the current layer's folder (one below a folder that is open goes inside it).
    l.parent_layer_index = layers.get(current).and_then(|c| c.parent_layer_index);
    shift_parents(&mut layers, at, 1);
    layers.insert(at, l);
    make_current(&mut layers, at);
    Ok((command(timeline, layers), at))
}

/// Deletes layer `i` (a folder with the layers in it); the layer now at its place (else
/// the one above) becomes current.
pub fn delete_layer(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    i: usize,
) -> Result<Command, Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = typed_layers(tl)?;
    if i >= layers.len() || layers.len() == 1 {
        return Err(Error::NoElement);
    }
    // The layer, and a folder's contents with it. Under a mask or a guide the layers stay, as
    // normal ones, in the folder it was in.
    let outer = layers[i].parent_layer_index;
    if layers[i].layer_type.as_deref() != Some("folder") {
        for l in layers.iter_mut() {
            if l.parent_layer_index == Some(i as u32) {
                l.parent_layer_index = outer;
                l.layer_type = l
                    .layer_type
                    .take()
                    .filter(|t| t != "guided" && t != "masked");
            }
        }
    }
    let mut gone = vec![i];
    for (k, l) in layers.iter().enumerate().skip(i + 1) {
        if l.parent_layer_index
            .is_some_and(|p| gone.contains(&(p as usize)))
        {
            gone.push(k);
        }
    }
    if gone.len() == layers.len() {
        return Err(Error::NoElement);
    }
    for &k in gone.iter().rev() {
        layers.remove(k);
        for l in layers.iter_mut() {
            match l.parent_layer_index {
                Some(p) if p as usize == k => l.parent_layer_index = None,
                Some(p) if p as usize > k => l.parent_layer_index = Some(p - 1),
                _ => {}
            }
        }
    }
    // The current layer stays so unless it went.
    if !layers.iter().any(|l| l.current == Some(true)) {
        let cur = i.min(layers.len() - 1);
        make_current(&mut layers, cur);
    }
    Ok(command(timeline, layers))
}

/// Duplicate Layers: a copy of layer `i` just above it, named "<name> copy" (then "copy 2",
/// …), not auto-named, made current.
pub fn duplicate_layer(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    i: usize,
) -> Result<(Command, usize), Error> {
    duplicate_layers(doc, timeline, &[i]).map(|(c, r)| (c, r.start))
}

/// Duplicate Layers on layers `idx`, a folder with what is in it: copies of them all, in their
/// order, above the topmost, each named "<name> copy" (then "copy 2", …). Returns the command and
/// where the copies are.
pub fn duplicate_layers(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    idx: &[usize],
) -> Result<(Command, std::ops::Range<usize>), Error> {
    let at = *idx.iter().min().ok_or(Error::NoElement)?;
    let mut clip = copy_layers(doc, timeline, idx)?;
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut names: Vec<String> = typed_layers(tl)?
        .into_iter()
        .filter_map(|l| l.name)
        .collect();
    for l in &mut clip {
        let base = format!("{} copy", l.name.as_deref().unwrap_or(""));
        let name = std::iter::once(base.clone())
            .chain((2..).map(|k| format!("{base} {k}")))
            .find(|n| !names.contains(n))
            .unwrap_or_default();
        names.push(name.clone());
        l.name = Some(name);
        l.auto_named = Some(false);
    }
    let (c, at) = paste_layers(doc, timeline, at, &clip)?;
    Ok((c, at..at + clip.len()))
}

/// Copy Layers / Cut Layers: layers `idx` (each with a folder's contents), top first, their
/// parent links made relative to the copied block (as JSFL `copyLayers` keeps them).
pub fn copy_layers(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    idx: &[usize],
) -> Result<Vec<Layer>, Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let layers = typed_layers(tl)?;
    let mut take: Vec<usize> = Vec::new();
    let mut sorted = idx.to_vec();
    sorted.sort_unstable();
    for i in sorted {
        if i >= layers.len() {
            return Err(Error::NoElement);
        }
        for k in block(&layers, i) {
            if !take.contains(&k) {
                take.push(k);
            }
        }
    }
    take.sort_unstable();
    Ok(take
        .iter()
        .map(|&k| {
            let mut l = layers[k].clone();
            l.parent_layer_index = l
                .parent_layer_index
                .and_then(|p| take.iter().position(|&t| t == p as usize))
                .map(|p| p as u32);
            l.current = None;
            l.is_selected = None;
            l
        })
        .collect())
}

/// Paste Layers: `clip` (from `copy_layers`) inserted above layer `at` (legacy 5.5, jobs
/// m7-copylayers: names and colours as they were), its top layer current. Returns where it went.
pub fn paste_layers(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    at: usize,
    clip: &[Layer],
) -> Result<(Command, usize), Error> {
    if clip.is_empty() {
        return Err(Error::NoElement);
    }
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = typed_layers(tl)?;
    let at = at.min(layers.len());
    let parent = layers.get(at).and_then(|l| l.parent_layer_index);
    shift_parents(&mut layers, at, clip.len() as i64);
    for (k, l) in clip.iter().enumerate() {
        let mut l = l.clone();
        let frames = l.frames.iter_mut().flat_map(|f| f.iter_mut());
        crate::ik_follow::mark_copies(doc, frames);
        l.parent_layer_index = match l.parent_layer_index {
            Some(p) => Some(at as u32 + p),
            None => parent.map(|p| {
                if p as usize >= at {
                    p + clip.len() as u32
                } else {
                    p
                }
            }),
        };
        layers.insert(at + k, l);
    }
    make_current(&mut layers, at);
    Ok((command(timeline, layers), at))
}

/// Cut Layers: layers `idx` (and what is in them) deleted; one layer always stays.
pub fn delete_layers(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    idx: &[usize],
) -> Result<Command, Error> {
    let mut sorted = idx.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut d = doc.clone();
    let mut cmds = Vec::new();
    for &i in sorted.iter().rev() {
        let c = delete_layer(&d, timeline, i)?;
        crate::apply(&mut d, &c)?;
        cmds.push(c);
    }
    Ok(Command::Batch(cmds))
}

/// Layer `i` and the layers inside it (a folder's contents, nested), as indices.
fn block(layers: &[Layer], i: usize) -> std::ops::Range<usize> {
    let mut inside = vec![i];
    let mut end = i + 1;
    while end < layers.len()
        && layers[end]
            .parent_layer_index
            .is_some_and(|p| inside.contains(&(p as usize)))
        && layers[i].layer_type.as_deref() == Some("folder")
    {
        inside.push(end);
        end += 1;
    }
    i..end
}

/// Moves `from` (a folder with its contents) to new position `at` among the layers left
/// once it is taken out, with `parent` (an old index) as its parent; beside a layer of its
/// own (one it masks or guides), that is the parent it has. Returns the layers and where it
/// landed.
fn move_block(
    mut layers: Vec<Layer>,
    from: usize,
    at: impl FnOnce(&[usize]) -> usize,
    parent: Option<u32>,
) -> (Vec<Layer>, usize) {
    let r = block(&layers, from);
    let parent = match parent {
        Some(p) if r.contains(&(p as usize)) => layers[from].parent_layer_index,
        p => p,
    };
    let mut ids: Vec<usize> = (0..layers.len()).collect();
    let moved: Vec<Layer> = layers.drain(r.clone()).collect();
    let moved_len = moved.len();
    let moved_ids: Vec<usize> = ids.drain(r).collect();
    let at = at(&ids);
    for (k, (l, id)) in moved.into_iter().zip(moved_ids).enumerate() {
        layers.insert(at + k, l);
        ids.insert(at + k, id);
    }
    layers[at].parent_layer_index = parent;
    // Indices before the move, renumbered. A layer left behind loses its link to a folder
    // that moved without it (one not next to its folder: tl_fold_move_down).
    let moved_set: Vec<usize> = ids[at..at + moved_len].to_vec();
    for (k, l) in layers.iter_mut().enumerate() {
        if let Some(p) = l.parent_layer_index {
            let left_behind =
                !(at..at + moved_len).contains(&k) && moved_set.contains(&(p as usize));
            l.parent_layer_index = if left_behind {
                None
            } else {
                ids.iter().position(|&x| x == p as usize).map(|x| x as u32)
            };
        }
    }
    (layers, at)
}

/// `timeline.reorderLayer(from, to, before)`: layer `from` next to layer `to` (before it: above).
/// As legacy 5.5: a folder moves with its contents; the layer takes `to`'s parent, so next to a
/// folder's layer it joins the folder and next to the folder it stays outside; after a folder means
/// after its contents.
pub fn reorder_layer(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    from: usize,
    to: usize,
    before: bool,
) -> Result<(Command, usize), Error> {
    reorder_layer_with(doc, timeline, from, to, before, None)
}

/// The parent a layer dropped on the line just below layer `upper` takes by a mask or guide layer,
/// as legacy 5.5's Timeline drag; `None`: `reorder_layer`'s rule. `join`: the pointer is right of
/// the child indent.
/// - Below a mask or guide layer itself: with `join`, masked by it or guided by it (a plain
///   guide becomes a motion guide); else beside it.
/// - Below the last layer masked (guided) by one: with `join`, one more of them; else beside
///   the mask (guide).
pub fn drop_parent<L: std::borrow::Borrow<Layer>>(
    layers: &[L],
    upper: usize,
    join: bool,
) -> Option<Option<u32>> {
    let layers: Vec<&Layer> = layers.iter().map(L::borrow).collect();
    let leads = |i: usize| {
        matches!(
            layers.get(i).and_then(|l| l.layer_type.as_deref()),
            Some("mask" | "guide")
        )
    };
    let u = layers.get(upper)?;
    if leads(upper) {
        return Some(if join {
            Some(upper as u32)
        } else {
            u.parent_layer_index
        });
    }
    let p = u.parent_layer_index? as usize;
    let last = layers
        .get(upper + 1)
        .is_none_or(|n| n.parent_layer_index != Some(p as u32));
    (leads(p) && last).then(|| {
        if join {
            Some(p as u32)
        } else {
            layers[p].parent_layer_index
        }
    })
}

/// [`reorder_layer`], the parent decided by [`drop_parent`] when `join` is given (the
/// Timeline's drag): the line is below `to` (`before` false) or above it.
pub fn reorder_layer_with(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    from: usize,
    to: usize,
    before: bool,
    join: Option<bool>,
) -> Result<(Command, usize), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let layers = typed_layers(tl)?;
    if from >= layers.len() || to >= layers.len() || block(&layers, from).contains(&to) {
        return Err(Error::NoElement);
    }
    // The line below `upper`: the same place as below it.
    let upper = if before { to.checked_sub(1) } else { Some(to) };
    if let (Some(join), Some(upper)) = (join, upper)
        && upper != from
        && !block(&layers, from).contains(&upper)
        && let Some(parent) = drop_parent(&layers, upper, join)
    {
        let (layers, at) = move_block(
            layers,
            from,
            |ids| ids.iter().position(|&x| x == upper).map_or(0, |p| p + 1),
            parent,
        );
        return Ok((command(timeline, layers), at));
    }
    let parent = layers[to].parent_layer_index;
    let to_end = block(&layers, to).end - 1;
    let (layers, at) = move_block(
        layers,
        from,
        |ids| {
            if before {
                ids.iter().position(|&x| x == to).unwrap_or(0)
            } else {
                ids.iter()
                    .position(|&x| x == to_end)
                    .map_or(ids.len(), |p| p + 1)
            }
        },
        parent,
    );
    Ok((command(timeline, layers), at))
}

/// Several layers dragged together next to layer `to` (before it: above), keeping their order, as
/// legacy 5.5: each moved as `reorder_layer` moves one. Returns where each of `which` ends up (in
/// `which`'s order).
pub fn reorder_layers(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    which: &[usize],
    to: usize,
    before: bool,
) -> Result<(Command, Vec<usize>), Error> {
    let place = if before { Place::Above } else { Place::Below };
    drag_layers(doc, timeline, which, to, place)
}

/// Several layers dropped on folder `folder`: its first layers, in their order.
pub fn move_layers_into_folder(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    which: &[usize],
    folder: usize,
) -> Result<(Command, Vec<usize>), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let layers = typed_layers(tl)?;
    if layers.get(folder).and_then(|l| l.layer_type.as_deref()) != Some("folder") {
        return Err(Error::NoElement);
    }
    drag_layers(doc, timeline, which, folder, Place::Into)
}

/// Where dragged layers go from the one they are dropped at.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Above,
    Below,
    Into,
}

fn drag_layers(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    which: &[usize],
    to: usize,
    place: Place,
) -> Result<(Command, Vec<usize>), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = typed_layers(tl)?;
    let n = layers.len();
    if to >= n || which.is_empty() || which.iter().any(|&w| w >= n || w == to) {
        return Err(Error::NoElement);
    }
    // Which layer each place holds (its index before the move).
    let mut id: Vec<usize> = (0..n).collect();
    // A layer whose folder moves too goes with it.
    let inside_moved = |w: usize| {
        let mut p = layers[w].parent_layer_index;
        while let Some(f) = p {
            if which.contains(&(f as usize)) {
                return true;
            }
            p = layers.get(f as usize).and_then(|l| l.parent_layer_index);
        }
        false
    };
    let mut order: Vec<usize> = which
        .iter()
        .copied()
        .filter(|&w| !inside_moved(w))
        .collect();
    order.sort_unstable();
    order.dedup();
    // Above: from the top down, each just above `to`; below: from the bottom up, each just
    // below it. Either way they end up in their old order.
    if place != Place::Above {
        order.reverse();
    }
    for w in order {
        let from = id.iter().position(|&x| x == w).ok_or(Error::NoElement)?;
        let t = id.iter().position(|&x| x == to).ok_or(Error::NoElement)?;
        let r = block(&layers, from);
        // `to` inside this folder: it stays.
        if r.contains(&t) {
            continue;
        }
        let parent = match place {
            Place::Into => Some(t as u32),
            _ => layers[t].parent_layer_index,
        };
        let to_end = block(&layers, t).end - 1;
        let (moved, at) = move_block(
            layers,
            from,
            |ids| {
                let find = |l: usize| ids.iter().position(|&x| x == l);
                match place {
                    Place::Above => find(t).unwrap_or(0),
                    Place::Below => find(to_end).map_or(ids.len(), |p| p + 1),
                    Place::Into => find(t).map_or(0, |p| p + 1),
                }
            },
            parent,
        );
        layers = moved;
        let ids: Vec<usize> = id.drain(r).collect();
        for (k, x) in ids.into_iter().enumerate() {
            id.insert(at + k, x);
        }
    }
    let at = which
        .iter()
        .map(|w| id.iter().position(|x| x == w).unwrap_or(0))
        .collect();
    Ok((command(timeline, layers), at))
}

/// Layer `i` into folder `folder`, as its first layer (a drop on the folder in the
/// Timeline).
pub fn move_into_folder(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    i: usize,
    folder: usize,
) -> Result<(Command, usize), Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let layers = typed_layers(tl)?;
    if i >= layers.len()
        || layers.get(folder).and_then(|l| l.layer_type.as_deref()) != Some("folder")
        || block(&layers, i).contains(&folder)
    {
        return Err(Error::NoElement);
    }
    let (layers, at) = move_block(
        layers,
        i,
        |ids| ids.iter().position(|&x| x == folder).map_or(0, |p| p + 1),
        Some(folder as u32),
    );
    Ok((command(timeline, layers), at))
}

/// `layer.parentLayer = …`: layer `i`'s parent set (`None`: none). Legacy 5.5 ignores a parent
/// below the layer (tl_fold_nested).
pub fn set_parent(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    i: usize,
    parent: Option<usize>,
) -> Result<Option<Command>, Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = typed_layers(tl)?;
    if i >= layers.len() || parent.is_some_and(|p| p >= layers.len() || p >= i) {
        return Ok(None);
    }
    let new = parent.map(|p| p as u32);
    if layers[i].parent_layer_index == new {
        return Ok(None);
    }
    layers[i].parent_layer_index = new;
    Ok(Some(command(timeline, layers)))
}

/// Sets a property of layers `which`.
pub fn set_layer(
    doc: &Document,
    timeline: &ide_model::TimelineRef,
    which: &[usize],
    prop: &Prop,
) -> Result<Command, Error> {
    let tl = doc.timeline(timeline).ok_or(Error::NoTimeline)?;
    let mut layers = typed_layers(tl)?;
    for &i in which {
        if i >= layers.len() {
            return Err(Error::NoElement);
        }
        // The nearest layer of `kind` above `i`.
        let above = |layers: &[Layer], kind: &str| {
            (0..i)
                .rev()
                .find(|&k| layers[k].layer_type.as_deref() == Some(kind))
                .map(|k| k as u32)
        };
        let parent = match prop {
            Prop::Type(t) if t == "masked" => Some(above(&layers, "mask")),
            Prop::Type(t) if t == "guided" => Some(above(&layers, "guide")),
            _ => None,
        };
        let l = &mut layers[i];
        match prop {
            Prop::Name(n) => {
                l.name = Some(n.clone());
                l.auto_named = Some(false);
            }
            Prop::Visible(v) => l.visible = (!v).then_some(false),
            Prop::Locked(v) => l.locked = v.then_some(true),
            Prop::Outline(v) => {
                l.outline = v.then_some(true);
                l.use_outline_view = v.then_some(true);
            }
            Prop::Color(c) => l.color = Some(c.clone()),
            Prop::Open(v) => l.open = (!v).then_some(false),
            Prop::Type(t) => match t.as_str() {
                "masked" | "guided" => {
                    l.layer_type = None;
                    l.parent_layer_index = parent.flatten();
                }
                "normal" => {
                    l.layer_type = None;
                    l.parent_layer_index = None;
                }
                other => l.layer_type = Some(other.to_owned()),
            },
            Prop::Height(h) => {
                let attrs = &mut l.extra.attrs;
                attrs.retain(|(k, _)| k != "heightMultiplier");
                let m = (h / 100).clamp(1, 3);
                if m > 1 {
                    attrs.push(("heightMultiplier".into(), m.to_string()));
                }
            }
        }
    }
    Ok(command(timeline, layers))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mask or guide layer dropped beside a layer of its own isn't its own parent.
    #[test]
    fn a_mask_beside_its_own_layers() {
        let tl = ide_model::TimelineRef::Scene(0);
        let layer = |name: &str, kind: Option<&str>, parent: Option<u32>| Layer {
            name: Some(name.into()),
            layer_type: kind.map(str::to_owned),
            parent_layer_index: parent,
            ..Default::default()
        };
        for kind in ["mask", "guide"] {
            let mut doc = Document::new_blank("a");
            let layers = vec![
                layer("folder", Some("folder"), None),
                layer("lead", Some(kind), Some(0)),
                layer("a", None, Some(1)),
                layer("b", None, Some(1)),
            ];
            crate::apply(&mut doc, &command(&tl, layers)).unwrap();
            for to in [2, 3] {
                for before in [true, false] {
                    for join in [None, Some(true), Some(false)] {
                        let mut d = doc.clone();
                        let (c, at) = reorder_layer_with(&d, &tl, 1, to, before, join).unwrap();
                        crate::apply(&mut d, &c).unwrap();
                        let ls = typed_layers(d.timeline(&tl).unwrap()).unwrap();
                        assert_eq!(ls[at].name.as_deref(), Some("lead"));
                        for (i, l) in ls.iter().enumerate() {
                            assert!(
                                l.parent_layer_index.is_none_or(|p| (p as usize) < i),
                                "{kind} {to} {before} {join:?}: {:?}",
                                ls.iter().map(|l| l.parent_layer_index).collect::<Vec<_>>()
                            );
                        }
                        assert_eq!(ls[at].parent_layer_index, Some(0));
                    }
                }
            }
        }
    }
}
