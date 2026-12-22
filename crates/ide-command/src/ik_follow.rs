//! Armatures brought in line after any edit, in the same step (legacy 5.5): their instances moved,
//! put in another order, taken away or replaced by something else; copies of them, which get names
//! and an outline of their own; and a shape armature's outline bent again after its frames or poses
//! changed.
//!
//! Whatever runs commands (the program, scripts, the MCP server) calls [`follow`] after one.

use crate::ik;
use crate::{Command, Error, FramePath};
use ide_model::{Document, Frame, Item, Layer, List, PageElement, TimelineRef};
use std::collections::{HashMap, HashSet};

/// Why nothing can be added to an armature's layer: legacy 5.5's words for Paste there.
pub const NO_OBJECTS: &str = "Objects cannot be added to an inverse kinematics frame.";

/// Why nothing can be drawn on armature keyframe `fp` (legacy 5.5's alert); `None` if it isn't one.
pub fn no_drawing(doc: &Document, fp: &FramePath) -> Option<String> {
    if !is_span(doc, fp) {
        return None;
    }
    let l = (doc.timeline(&fp.timeline)?.layers.as_ref()?.iter()).nth(fp.layer)?;
    Some(format!(
        "The current layer '{}' is an inverse kinematics pose layer, which does not support \
         drawing.",
        l.name.as_deref().unwrap_or_default()
    ))
}

/// Ends the name of a pasted armature's tree until [`follow`] gives it one of its own.
const COPY: &str = " copy";

/// Pasted armatures among `frames` whose names `doc` has marked as the copies ([`follow`]
/// gives them others): the one already there keeps its names.
pub(crate) fn mark_copies<'a>(doc: &Document, frames: impl Iterator<Item = &'a mut Frame>) {
    let mut have: Option<HashSet<String>> = None;
    for f in frames {
        let Some(t) = ik::tree_mut(f) else { continue };
        let Some(n) = t.attr("treeName").map(str::to_owned) else {
            continue;
        };
        let have = have.get_or_insert_with(|| {
            (spans(doc))
                .filter_map(|(_, _, f)| Some(ik::tree(f)?.attr("treeName")?.to_owned()))
                .collect()
        });
        if have.contains(&n) {
            t.set_attr("treeName", n + COPY);
        }
    }
}

/// Element `index` of `frame` as it is shown `at` frames into its timeline: an armature's
/// part posed, any other as it is.
pub fn shown(doc: &Document, frame: &FramePath, index: usize, at: u32) -> Option<PageElement> {
    let f = crate::frame_ref_pub(doc, frame)?;
    let e = || match f.elements.as_ref()?.items.get(index)? {
        Item::Typed(e) => Some(e.clone()),
        Item::Other(_) => None,
    };
    if !frame.group.is_empty() || ik::tree(f).is_none() {
        return e();
    }
    let o = at.saturating_sub(f.index.unwrap_or(0));
    let posed = ide_tween::xfl::ik_pose(f, o).and_then(|p| p.get(index)?.clone());
    posed.or_else(e)
}

fn timelines(doc: &Document) -> impl Iterator<Item = (TimelineRef, &ide_model::Timeline)> {
    let scenes = (doc.scenes().enumerate()).map(|(i, t)| (TimelineRef::Scene(i), t));
    let symbols = doc.symbols.values().filter_map(|s| {
        let t = TimelineRef::Symbol(s.item.name.clone()?);
        Some((t, s.item.timeline.as_ref()?.iter().next()?))
    });
    scenes.chain(symbols)
}

/// Every armature span of `doc`: where, its layer and frame.
fn spans(doc: &Document) -> impl Iterator<Item = (FramePath, &Layer, &Frame)> {
    timelines(doc).flat_map(|(timeline, t)| {
        (t.layers.iter().flat_map(List::iter).enumerate()).flat_map(move |(layer, l)| {
            let timeline = timeline.clone();
            (l.frames.iter().flat_map(List::iter).enumerate())
                .filter(|(_, f)| ik::tree(f).is_some())
                .map(move |(keyframe, f)| {
                    let at = FramePath {
                        timeline: timeline.clone(),
                        layer,
                        keyframe,
                        group: Vec::new(),
                    };
                    (at, l, f)
                })
        })
    })
}

/// Whether `doc` has an armature anywhere.
pub fn any(doc: &Document) -> bool {
    spans(doc).next().is_some()
}

/// Whether `doc` has armatures or shape tweens: what an edit leaves to do for them
/// ([`follow`], [`crate::morph::refresh`]) takes the document as it was before it.
pub fn watched(doc: &Document) -> bool {
    timelines(doc).any(|(_, t)| {
        (t.layers.iter().flat_map(List::iter))
            .flat_map(|l| l.frames.iter().flat_map(List::iter))
            .any(|f| f.tween_type.as_deref() == Some("shape") || ik::tree(f).is_some())
    })
}

/// Whether `fp` is a keyframe of an armature.
pub fn is_span(doc: &Document, fp: &FramePath) -> bool {
    fp.group.is_empty() && crate::frame_ref_pub(doc, fp).is_some_and(|f| ik::tree(f).is_some())
}

/// The name of the `ik container` symbol shape armature `f` shows its outline by.
fn outline<'a>(doc: &Document, f: &'a Frame) -> Option<&'a str> {
    f.elements.as_ref()?.iter().find_map(|e| match e {
        PageElement::SymbolInstance(s) => {
            let name = s.library_item_name.as_deref()?;
            symbol(doc, name)
                .is_some_and(|x| x.1.item.symbol_type.as_deref() == Some("ik container"))
                .then_some(name)
        }
        _ => None,
    })
}

fn symbol<'a>(doc: &'a Document, name: &str) -> Option<(&'a String, &'a ide_model::SymbolFile)> {
    (doc.symbols.iter())
        .find(|(_, s)| s.item.name.as_deref() == Some(name))
        .map(|(k, s)| (k, &**s))
}

/// The frame that stands for every pose in [`follow`]: each takes the change where it has the
/// instance (Edit Multiple Frames).
pub const EVERY_POSE: u32 = u32::MAX;

/// What the document still needs after an edit took it from `old` to `new`: run as part of
/// the same step. `frame` is the frame shown on a timeline (an instance edited there changes
/// the armature's pose there). `None` when nothing is to do.
pub fn follow(
    old: &Document,
    new: &Document,
    frame: &dyn Fn(&TimelineRef) -> u32,
) -> Option<Command> {
    if !any(new) {
        return None;
    }
    let mut work = std::borrow::Cow::Borrowed(new);
    let mut cmds = Vec::new();
    let mut run = |work: &mut std::borrow::Cow<Document>, c: Command| {
        if crate::apply(work.to_mut(), &c).is_ok() {
            cmds.push(c);
        }
    };
    let was: HashMap<String, (FramePath, &Layer, &Frame)> = {
        let mut m = HashMap::new();
        for (p, l, f) in spans(old) {
            if let Some(n) = ik::tree(f).and_then(|t| t.attr("treeName")) {
                m.entry(n.to_owned()).or_insert((p, l, f));
            }
        }
        m
    };
    // Its parts, then its instances' places. Spans undone here change no other's path.
    let all: Vec<FramePath> = spans(new).map(|s| s.0).collect();
    for at in &all {
        let Some(f) = crate::frame_ref_pub(&work, at) else {
            continue;
        };
        let before = crate::frame_ref_pub(old, at);
        if before.is_some_and(|b| b.elements == f.elements && ik::tree(b) == ik::tree(f)) {
            continue;
        }
        if let Some(c) = parts(&work, at, before) {
            run(&mut work, c);
        }
        let moved = crate::frame_ref_pub(&work, at).is_some_and(|f| {
            before.is_some_and(|b| {
                ik::tree(f).is_some() && ik::tree(b).is_some() && places(b) != places(f)
            }) && before.and_then(ik::tree).is_some_and(|b| {
                // A pose edit moves them itself, its tree with them.
                crate::frame_ref_pub(new, at).and_then(ik::tree) == Some(b)
            })
        });
        if !moved {
            continue;
        }
        let start = before.map_or(0, |b| b.index.unwrap_or(0));
        let offset = frame(&at.timeline).saturating_sub(start);
        let c = match turned(&work, old, at) {
            Some(c) => Some(c),
            None => match if frame(&at.timeline) == EVERY_POSE {
                every_pose(&work, old, at)
            } else {
                ik::sync_poses(&work, old, at, offset)
            } {
                Ok(Some(c)) => Some(c),
                _ => ik::sync(&work, at).ok().flatten(),
            },
        };
        if let Some(c) = c {
            run(&mut work, c);
        }
    }
    // Copies.
    for at in copies(&work, &was) {
        if let Some(c) = rename(&work, &at) {
            run(&mut work, c);
        }
    }
    for at in shared_outlines(&work, &was) {
        if let Some(c) = own_outline(&work, &at) {
            run(&mut work, c);
        }
    }
    // Outlines bent again.
    let bent: Vec<Command> = spans(&work)
        .filter_map(|(_, _, f)| {
            let name = outline(&work, f)?;
            let frames = |d: &Document| {
                let t = d.timeline(&TimelineRef::Symbol(name.to_owned()))?;
                t.layers.as_ref()?.iter().next()?.frames.clone()
            };
            let now = frames(&work)?;
            // Never posed, the shape as drawn.
            if ik::poses(f).len() <= 1 && now.items.len() <= 1 {
                return None;
            }
            let t = ik::tree(f)?;
            let same = was.get(t.attr("treeName")?).is_some_and(|(_, _, b)| {
                b.duration() == f.duration()
                    && ik::tree(b) == Some(t)
                    && outline(old, b) == Some(name)
            });
            // The edit bent it itself.
            if same || frames(old).is_some_and(|b| b != now) {
                return None;
            }
            crate::ik_shape::shape_command(&work, f)?.ok()
        })
        .collect();
    for c in bent {
        run(&mut work, c);
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(Command::Batch(cmds)),
    }
}

/// [`ik::sync_poses`] for every pose of the armature at `at`, the last first: the first
/// leaves the instances as the edit made them.
fn every_pose(
    new: &Document,
    old: &Document,
    at: &FramePath,
) -> Result<Option<Command>, crate::Error> {
    let edited = crate::frame_ref_pub(new, at).ok_or(crate::Error::NoElement)?;
    let poses = ik::poses(edited);
    let elements = edited.elements.clone();
    let mut work = new.clone();
    let mut last = None;
    for &p in poses.iter().rev() {
        let Some(c) = ik::sync_poses(&work, old, at, p)? else {
            return Ok(last);
        };
        crate::apply(&mut work, &c)?;
        last = Some(c);
        if p > 0 && crate::frame_ref_pub(&work, at).is_some_and(|f| ik::tree(f).is_some()) {
            let back = crate::frame_mut(&mut work, at)?;
            back.elements = elements.clone();
        }
    }
    Ok(last)
}

/// An instance's name, matrix and transformation point.
type Place<'a> = (Option<&'a str>, [f64; 6], (f64, f64));

/// The instances of `f` by name.
fn places(f: &Frame) -> Vec<Place<'_>> {
    let mut v: Vec<_> = (f.elements.iter().flat_map(List::iter))
        .filter_map(|e| match e {
            PageElement::SymbolInstance(s) => {
                let m = (s.matrix.as_ref().and_then(|w| w.get())).map_or(
                    [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                    ide_model::geom::Matrix::values,
                );
                let p = s.transformation_point.as_ref().and_then(|w| w.get());
                let p = p.map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
                Some((s.name.as_deref(), m, p))
            }
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn frame_mut<'a>(layers: &'a mut List<Layer>, at: &FramePath) -> Option<&'a mut Frame> {
    let l = layers.iter_mut().nth(at.layer)?;
    l.frames.as_mut()?.iter_mut().nth(at.keyframe)
}

/// Armature span `at` changed by `edit` (whether to keep the change).
fn change(
    doc: &Document,
    at: &FramePath,
    edit: impl FnOnce(&mut Frame) -> bool,
) -> Option<Command> {
    let mut layers = doc.timeline(&at.timeline)?.layers.clone()?;
    if !edit(frame_mut(&mut layers, at)?) {
        return None;
    }
    // A layer without an armature left is an ordinary one.
    let l = layers.iter_mut().nth(at.layer)?;
    if !l
        .frames
        .iter()
        .flat_map(List::iter)
        .any(|f| ik::tree(f).is_some())
    {
        l.animation_type = None;
    }
    Some(Command::SetLayers {
        timeline: at.timeline.clone(),
        layers: Some(layers),
    })
}

/// The tree made to fit the elements there: a gone end of the armature takes its node along;
/// any other, or something that isn't a part (an instance broken apart or converted), turns
/// it back into plain instances. Parts in another order are worked out in it.
fn parts(doc: &Document, at: &FramePath, before: Option<&Frame>) -> Option<Command> {
    let f = crate::frame_ref_pub(doc, at)?;
    let t = ik::tree(f)?;
    let els: Vec<&PageElement> = f.elements.iter().flat_map(List::iter).collect();
    let name = |e: &PageElement| match e {
        PageElement::SymbolInstance(s) => s.name.clone(),
        _ => None,
    };
    if ik::is_shape(f) {
        let whole = els.len() == 1
            && matches!(els[0], PageElement::SymbolInstance(s)
            if s.library_item_name.as_deref().is_some_and(|n| {
                symbol(doc, n).is_none_or(|x| x.1.item.symbol_type.as_deref() == Some("ik container"))
            }));
        if whole {
            return None;
        }
        return change(doc, at, |f| {
            ik::unrig(f);
            true
        });
    }
    let nodes: Vec<String> = ik::pose_nodes(t).into_iter().map(|n| n.0).collect();
    let have: Vec<String> = els.iter().filter_map(|e| name(e)).collect();
    if let Some(c) = before.and_then(|b| renamed(doc, at, b, f, &nodes)) {
        return Some(c);
    }
    let others = els
        .iter()
        .any(|e| name(e).is_none_or(|n| !nodes.contains(&n)));
    let gone = nodes.iter().any(|n| !have.contains(n));
    if !others && !gone {
        let order = |f: &Frame| -> Vec<Option<String>> {
            f.elements.iter().flat_map(List::iter).map(&name).collect()
        };
        let moved = before.is_some_and(|b| {
            let (a, b) = (order(b), order(f));
            a != b && a.len() == b.len() && a.iter().all(|n| b.contains(n))
        });
        return if moved {
            change(doc, at, |f| {
                ik::bake(f, doc.dom.frame_rate());
                true
            })
        } else {
            None
        };
    }
    change(doc, at, |f| {
        let mut broken = others;
        if !others && let Some(t) = ik::tree_mut(f) {
            ik::prune(t, &|n| have.iter().any(|m| m == n), &mut broken);
            // The root with a bone must stay.
            broken |= ik::pose_nodes(t).len() < 2;
        }
        if broken {
            ik::unrig(f);
        } else {
            ik::bake(f, doc.dom.frame_rate());
        }
        true
    })
}

/// Parts given another name: the tree calls them by it too. One without a name, or with
/// another part's, keeps its own (the tree finds them by it).
fn renamed(
    doc: &Document,
    at: &FramePath,
    before: &Frame,
    now: &Frame,
    nodes: &[String],
) -> Option<Command> {
    type Part = (Option<String>, Option<String>);
    let parts = |f: &Frame| -> Option<Vec<Part>> {
        (f.elements.iter().flat_map(List::iter))
            .map(|e| match e {
                PageElement::SymbolInstance(s) => {
                    Some((s.name.clone(), s.library_item_name.clone()))
                }
                _ => None,
            })
            .collect()
    };
    let (a, b) = (parts(before)?, parts(now)?);
    if a.len() != b.len() || ik::tree(before) != ik::tree(now) {
        return None;
    }
    let was = |n: &Option<String>| a.iter().any(|x| x.0 == *n);
    let mut names = HashMap::new();
    let mut back = HashMap::new();
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        if x.0 == y.0 {
            continue;
        }
        let old = x.0.clone().filter(|n| nodes.contains(n))?;
        // Parts in another order, or another instance.
        if x.1 != y.1 || b.iter().any(|z| z.0.as_ref() == Some(&old)) {
            return None;
        }
        match &y.0 {
            Some(n) if !n.is_empty() && !was(&y.0) && !names.values().any(|v| v == n) => {
                names.insert(old, n.clone());
            }
            _ => {
                back.insert(i, old);
            }
        }
    }
    if names.is_empty() && back.is_empty() {
        return None;
    }
    change(doc, at, |f| {
        if let Some(t) = ik::tree_mut(f) {
            rename_nodes(t, &[("name", &names)]);
        }
        for (i, e) in f.elements.iter_mut().flat_map(|l| l.iter_mut()).enumerate() {
            if let PageElement::SymbolInstance(s) = e
                && let Some(n) = back.remove(&i)
            {
                s.name = Some(n);
            }
        }
        true
    })
}

/// Attributes of `e`'s nodes replaced by `maps` (attribute, old to new).
fn rename_nodes(e: &mut ide_xfl::xml::Element, maps: &[(&str, &HashMap<String, String>)]) {
    if e.name == "IKNode" || e.name == "ChildNode" {
        for (k, map) in maps {
            if let Some(v) = e.attr(k).and_then(|v| map.get(v)).cloned() {
                e.set_attr(k, v);
            }
        }
    }
    for c in &mut e.children {
        if let ide_xfl::xml::Node::Element(c) = c {
            rename_nodes(c, maps);
        }
    }
}

/// A shape armature turned, scaled or skewed as an element: put back, as legacy 5.5 leaves it alone
/// (it can only be moved).
fn turned(doc: &Document, old: &Document, at: &FramePath) -> Option<Command> {
    let f = crate::frame_ref_pub(doc, at).filter(|f| ik::is_shape(f))?;
    let b = crate::frame_ref_pub(old, at)?;
    let (a, b_) = (places(f), places(b));
    let (m, o) = (a.first()?.1, b_.first()?.1);
    if (0..4).all(|i| (m[i] - o[i]).abs() < 1e-9) {
        return None;
    }
    let els = b.elements.clone();
    change(doc, at, |f| {
        f.elements = els;
        true
    })
}

/// Which of the spans sharing `name`d things is the one that had them: the one as it was, on
/// the layer it was on; else the first.
fn first_of(
    doc: &Document,
    spans: &[FramePath],
    was: Option<&(FramePath, &Layer, &Frame)>,
) -> usize {
    let Some((p, l, f)) = was else { return 0 };
    let score = |at: &FramePath| {
        let t = doc.timeline(&at.timeline);
        let layer = t.and_then(|t| t.layers.as_ref()?.iter().nth(at.layer));
        let frame = crate::frame_ref_pub(doc, at);
        u32::from(at.timeline == p.timeline) * 4
            + u32::from(layer.is_some_and(|x| x.name == l.name)) * 2
            + u32::from(frame.is_some_and(|x| ik::tree(x) == ik::tree(f))) * 8
    };
    let best = spans.iter().map(score).max().unwrap_or(0);
    spans.iter().position(|s| score(s) == best).unwrap_or(0)
}

type Was<'a> = HashMap<String, (FramePath, &'a Layer, &'a Frame)>;

/// The armatures that have another's name: new copies of it.
fn copies(doc: &Document, was: &Was) -> Vec<FramePath> {
    let mut by: Vec<(String, Vec<FramePath>)> = Vec::new();
    for (p, _, f) in spans(doc) {
        let Some(n) = ik::tree(f).and_then(|t| t.attr("treeName")) else {
            continue;
        };
        match by.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1.push(p),
            None => by.push((n.to_owned(), vec![p])),
        }
    }
    let mut out = Vec::new();
    for (n, mut v) in by {
        if n.ends_with(COPY) {
            out.extend(v);
        } else if v.len() > 1 {
            v.remove(first_of(doc, &v, was.get(&n)));
            out.extend(v);
        }
    }
    out
}

/// The shape armatures whose outline symbol another one shows.
fn shared_outlines(doc: &Document, was: &Was) -> Vec<FramePath> {
    let mut by: HashMap<&str, Vec<(FramePath, Option<&str>)>> = HashMap::new();
    for (p, _, f) in spans(doc) {
        if let Some(n) = outline(doc, f) {
            let tree = ik::tree(f).and_then(|t| t.attr("treeName"));
            by.entry(n).or_default().push((p, tree));
        }
    }
    let mut out = Vec::new();
    for mut v in by.into_values().filter(|v| v.len() > 1) {
        // The one there was before keeps it.
        let keep = (v
            .iter()
            .position(|x| x.1.is_some_and(|n| was.contains_key(n))))
        .unwrap_or(0);
        v.remove(keep);
        out.extend(v.into_iter().map(|x| x.0));
    }
    out.sort_by_key(|p| (p.layer, p.keyframe));
    out
}

/// Whether a part has the name its armature gave it. One typed in stays in a copy: scripts in
/// a duplicated symbol use it.
fn numbered(name: &str) -> bool {
    (name.strip_prefix("ikNode_")).is_some_and(|n| n.parse::<u32>().is_ok())
}

/// Copy `at` with names and reference ids of its own, counted on from the document's.
fn rename(doc: &Document, at: &FramePath) -> Option<Command> {
    let mut n = ik::counters(doc);
    let armature = format!("Armature_{}", n.tree + 1);
    let tree_name = format!("ikTreeName{}", n.tree + 2);
    n.tree += 2;
    let mut names: HashMap<String, String> = HashMap::new();
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut bones: HashSet<String> = HashSet::new();
    let f = crate::frame_ref_pub(doc, at)?;
    ik::tree(f)?.walk(&mut |e| {
        if e.name != "IKNode" && e.name != "ChildNode" {
            return;
        }
        if let Some(b) = e.attr("boneName")
            && b.strip_prefix("ikBoneName")
                .is_some_and(|b| b.parse::<u32>().is_ok())
        {
            bones.insert(b.to_owned());
        }
        if e.name == "ChildNode"
            && let Some(x) = e.attr("name")
            && numbered(x)
            && !names.contains_key(x)
        {
            n.node += 1;
            names.insert(x.to_owned(), format!("ikNode_{}", n.node));
        }
        if let Some(x) = e.attr("referenceID") {
            let new = ik::reference_id(&format!("{tree_name}/{x}"));
            ids.insert(x.to_owned(), new);
        }
    });
    // A shape's first node isn't one of its bones' ends.
    if let Some(x) = ik::tree(f)?.child("IKNode").and_then(|e| e.attr("name"))
        && numbered(x)
        && !names.contains_key(x)
    {
        n.node += 1;
        names.insert(x.to_owned(), format!("ikNode_{}", n.node));
    }
    let mut bones: Vec<String> = bones.into_iter().collect();
    bones.sort_by_key(|b| b["ikBoneName".len()..].parse::<u32>().unwrap_or(0));
    let bones: HashMap<String, String> = bones
        .into_iter()
        .map(|b| {
            n.bone += 1;
            (b, format!("ikBoneName{}", n.bone))
        })
        .collect();
    let c = change(doc, at, |f| {
        if let Some(t) = ik::tree_mut(f) {
            t.set_attr("name", armature);
            t.set_attr("treeName", tree_name);
            rename_nodes(
                t,
                &[
                    ("name", &names),
                    ("boneName", &bones),
                    ("referenceID", &ids),
                ],
            );
        }
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            let PageElement::SymbolInstance(s) = e else {
                continue;
            };
            if let Some(v) = s.name.as_ref().and_then(|v| names.get(v)) {
                s.name = Some(v.clone());
            }
            if let Some(r) = s.extra.attrs.iter_mut().find(|(k, _)| k == "referenceID")
                && let Some(v) = ids.get(&r.1)
            {
                r.1 = v.clone();
            }
        }
        true
    })?;
    Some(Command::Batch(vec![c, ik::counters_command(doc, n)]))
}

/// Shape armature `at` with an outline symbol of its own, "lsd_1 copy" beside "lsd_1".
fn own_outline(doc: &Document, at: &FramePath) -> Option<Command> {
    let f = crate::frame_ref_pub(doc, at)?;
    let name = outline(doc, f)?.to_owned();
    let (_, file) = symbol(doc, &name)?;
    let new = crate::library::copy_name(doc, &name);
    let now = file.item.last_modified.unwrap_or(0);
    let icon = (doc.dom.symbols.iter().flat_map(List::iter))
        .find(|i| i.href.as_deref() == Some(&crate::symbol::href(&name)))
        .and_then(|i| i.item_icon.clone());
    let mut add = crate::library::duplicate_as(doc, &name, &new, now).ok()?;
    if let Command::SetSymbols {
        includes: Some(list),
        ..
    } = &mut add
        && let Some(i) = (list.items.iter_mut()).find_map(|it| match it {
            Item::Typed(i) if i.href.as_deref() == Some(&crate::symbol::href(&new)) => Some(i),
            _ => None,
        })
    {
        i.item_icon = icon;
    }
    let point = change(doc, at, |f| {
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            if let PageElement::SymbolInstance(s) = e {
                s.library_item_name = Some(new.clone());
            }
        }
        true
    })?;
    Some(Command::Batch(vec![add, point]))
}

/// Before armatures' instances are converted, broken apart or distributed to layers: the spans of
/// `frames` that are armatures made plain keyframes holding what they show at frame `frame` of
/// their timeline, as legacy 5.5 does, the elements in their places in the list. `None` when none
/// is one.
pub fn undone(doc: &Document, frames: &[FramePath], frame: u32) -> Result<Option<Command>, Error> {
    let mut cmds = Vec::new();
    let mut done: Vec<&FramePath> = Vec::new();
    for at in frames.iter().filter(|f| is_span(doc, f)) {
        if done.contains(&at) {
            continue;
        }
        done.push(at);
        let f = crate::frame_ref_pub(doc, at).ok_or(Error::NoElement)?;
        let offset = frame
            .saturating_sub(f.index.unwrap_or(0))
            .min(f.duration() - 1);
        let els = ik::posed(doc, f, offset)?;
        let c = change(doc, at, |f| {
            f.elements = els;
            ik::unrig(f);
            true
        });
        cmds.extend(c);
    }
    Ok(match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(Command::Batch(cmds)),
    })
}

/// The armature `sel` is all of, for the clipboard: its layer with that one span, from frame 0.
/// Legacy 5.5 pastes such a copy as an armature on a layer of its own.
pub fn copied(doc: &Document, sel: &[(FramePath, Vec<usize>)]) -> Option<Layer> {
    let [(at, which)] = sel else { return None };
    let f = crate::frame_ref_pub(doc, at).filter(|f| ik::tree(f).is_some())?;
    let n = f.elements.as_ref()?.items.len();
    if !at.group.is_empty() || !(0..n).all(|i| which.contains(&i)) {
        return None;
    }
    let l = doc
        .timeline(&at.timeline)?
        .layers
        .as_ref()?
        .iter()
        .nth(at.layer)?;
    let mut f = f.clone();
    f.index = Some(0);
    (f.name, f.label_type, f.bookmark) = (None, None, None);
    f.set_script(None);
    crate::sound::FrameSound::apply(None, &mut f);
    let mut frames = List::new("frames");
    frames.items.push(Item::Typed(f));
    Some(Layer {
        name: l.name.clone(),
        color: l.color.clone(),
        auto_named: l.auto_named,
        animation_type: l.animation_type.clone(),
        frames: Some(frames),
        ..Default::default()
    })
}

/// Paste of an armature ([`copied`]) as a layer above layer `layer`, from frame `start`,
/// moved by `by` pixels. Its names are put right by [`follow`]. Returns the command and where
/// the span is.
pub fn paste(
    doc: &Document,
    timeline: &TimelineRef,
    layer: usize,
    start: u32,
    clip: &Layer,
    by: (f64, f64),
) -> Result<(Command, FramePath), Error> {
    let mut l = clip.clone();
    let mut frames: Vec<Frame> = l.frames.iter().flat_map(List::iter).cloned().collect();
    let f = frames.first_mut().ok_or(Error::NoElement)?;
    ik::shift(f, (by.0 * 20.0, by.1 * 20.0), doc.dom.frame_rate());
    f.index = Some(start);
    if start > 0 {
        frames.insert(
            0,
            Frame {
                index: Some(0),
                duration: (start > 1).then_some(start),
                key_mode: Some(9728),
                elements: Some(List::new("elements")),
                ..Default::default()
            },
        );
    }
    let mut list = List::new("frames");
    list.items = frames.into_iter().map(Item::Typed).collect();
    l.frames = Some(list);
    let (c, at) = crate::layers::paste_layers(doc, timeline, layer, &[l])?;
    Ok((
        c,
        FramePath {
            timeline: timeline.clone(),
            layer: at,
            keyframe: usize::from(start > 0),
            group: Vec::new(),
        },
    ))
}
