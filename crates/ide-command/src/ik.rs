//! IK armatures of symbol instances: the Bone tool joining two instances, as legacy 5.5 writes it.
//!
//! What legacy 5.5 does when a bone is drawn from one instance to another:
//! - The first bone makes an armature layer above the instances' layer, named
//!   `Armature_<n>` where `n` is what the next new layer would be numbered (the number of
//!   layers plus one), coloured as that layer, `autoNamed="false"`,
//!   `animationType="IK pose"`, current and selected. Its one frame is an `IK pose` span
//!   (`keyMode="9732" isIKPose="true" poseLocations="0"`).
//! - The two instances move there (out of their own layers), named `ikNode_<k>` in the
//!   order they join, each with a `referenceID` (a GUID), selected, and its transformation
//!   point on its joint: where the bone starts on the first one, where it ends on the
//!   other.
//! - A later bone from an instance of the armature (it starts at that instance's joint) to
//!   one outside it adds that one as a child joint.
//! - The frame gets `<betweenFrameMatrixList>` (an identity per element per frame) and the
//!   `<IKTree>`: an `IKNode` for the root joint holding a `ChildNode` per instance, nested
//!   as the bones go. A `ChildNode` has its `location` (the joint in units of 256 twips,
//!   spelled as edge coordinates), `xArray`/`yArray` (the instance's origin in twips) and
//!   `angleArray`, and one `<State>` per pose: the root's joint in twips, a child's offset
//!   from its parent's joint (whole twips, a zero `y` left out). `boneName`s count on as
//!   nodes are made (the `IKNode` and the root's `ChildNode` take the first two).
//!
//! Not modelled yet: the bone's end snapping to an instance's edge (Snap to Objects), bones
//! drawn on an armature with more than one pose, shapes (`lsd`) armatures.

use crate::{Command, ElementPath, Error, element};
use ide_model::node::Wrapped;
use ide_model::{Document, Frame, Item, Layer, List, PageElement, SymbolInstance, TimelineRef};
use ide_xfl::xml::{Element, Node};

/// A GUID as legacy 5.5 writes a `referenceID`: 8-4-4-4-12 upper-case hex.
pub(crate) fn reference_id(seed: &str) -> String {
    let h = ide_model::xmp::fresh_guid(seed);
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// A joint's `location`: twips / 256, spelled as an edge coordinate, except that quarters are
/// decimal too (`16.25`, `18.75`: legacy 5.5's files).
fn location((x, y): (i64, i64)) -> String {
    fn one(v: i64) -> String {
        if v & 0x3F == 0 && v & 0x7F != 0 {
            let q = v as f64 / 256.0;
            format!("{q}")
        } else {
            ide_xfl::edges::Coord(v as i32).to_string()
        }
    }
    format!("{}, {}", one(x), one(y))
}

/// Twips, rounded.
fn tw(px: f64) -> i64 {
    (px * 20.0).round() as i64
}

pub(crate) fn el(name: &str, attrs: &[(&str, String)]) -> Element {
    let mut e = Element::new(name);
    for (k, v) in attrs {
        e.set_attr(k, v.clone());
    }
    e
}

pub(crate) fn push(parent: &mut Element, child: Element) {
    parent.children.push(Node::Element(child));
}

pub(crate) fn child_mut<'a>(e: &'a mut Element, name: &str) -> Option<&'a mut Element> {
    e.children.iter_mut().find_map(|n| match n {
        Node::Element(c) if c.name == name => Some(c),
        _ => None,
    })
}

/// The `ChildNode` for instance `name` anywhere under `e`.
pub(crate) fn find_node<'a>(e: &'a mut Element, name: &str) -> Option<&'a mut Element> {
    if e.name == "ChildNode" && e.attr("name") == Some(name) {
        return Some(e);
    }
    e.children.iter_mut().find_map(|n| match n {
        Node::Element(c) => find_node(c, name),
        _ => None,
    })
}

/// A `ChildNode` for an instance with origin `origin` and joint `joint` (twips), its pose
/// state `state` (attributes).
fn child_node(
    name: &str,
    bone: usize,
    reference: &str,
    joint: (i64, i64),
    origin: (i64, i64),
    state: Vec<(&str, String)>,
) -> Element {
    let mut n = el(
        "ChildNode",
        &[
            ("name", name.to_owned()),
            ("boneName", format!("ikBoneName{bone}")),
            ("location", location(joint)),
            ("xArray", format!("{:.6}", origin.0 as f64)),
            ("yArray", format!("{:.6}", origin.1 as f64)),
            ("angleArray", "0.000000".to_owned()),
            ("referenceID", reference.to_owned()),
            ("speed", "1".to_owned()),
        ],
    );
    let mut states = Element::new("states");
    let mut s = el("State", &[("duration", "1".to_owned())]);
    for (k, v) in state {
        s.set_attr(k, v);
    }
    push(&mut states, s);
    push(&mut n, states);
    n
}

/// `inst` as a joint of an armature: named, given a `referenceID`, selected, its
/// transformation point on the joint (`at`, the timeline's pixels).
fn as_node(
    inst: &SymbolInstance,
    name: &str,
    reference: &str,
    at: (f64, f64),
    auto_point: bool,
) -> SymbolInstance {
    let mut i = inst.clone();
    i.name = Some(name.to_owned());
    i.selected = Some(true);
    // `name referenceID selected`, as legacy 5.5 writes them.
    i.meta.place_before(&["name", "referenceID"], "selected");
    i.meta.place_before(&["selected"], "symbolType");
    i.extra.attrs.retain(|(k, _)| k != "referenceID");
    i.extra
        .attrs
        .push(("referenceID".to_owned(), reference.to_owned()));
    let [a, b, c, d, tx, ty] = i.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let det = a * d - b * c;
    let (x, y) = (at.0 - tx, at.1 - ty);
    let (lx, ly) = if det.abs() < 1e-12 {
        (x, y)
    } else {
        ((d * x - c * y) / det, (a * y - b * x) / det)
    };
    let r = |v: f64| (v * 20.0).round() / 20.0;
    let mut p = ide_model::geom::Point::default();
    (p.x, p.y) = (
        Some(r(lx)).filter(|v| *v != 0.0),
        Some(r(ly)).filter(|v| *v != 0.0),
    );
    if auto_point {
        i.transformation_point = Some(Wrapped::new("transformationPoint", p));
    }
    i
}

fn origin_tw(i: &SymbolInstance) -> (i64, i64) {
    let m = i.matrix.as_ref().and_then(|w| w.get());
    (
        tw(m.and_then(|m| m.tx).unwrap_or(0.0)),
        tw(m.and_then(|m| m.ty).unwrap_or(0.0)),
    )
}

fn instance(doc: &Document, p: &ElementPath) -> Result<SymbolInstance, Error> {
    match element(doc, p) {
        Some(PageElement::SymbolInstance(i)) if p.element.len() == 1 => Ok(i.clone()),
        _ => Err(Error::Unsupported),
    }
}

/// The document's IK name counters (`<persistentData>` `ikTreeCount`, `ikBoneCount`,
/// `ikNodeCount`): the next tree's number, and the last `ikBoneName<n>` and
/// `ikNode_<n>` given out. They only grow: removing bones or armatures leaves them, so names aren't
/// used twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counters {
    pub tree: i64,
    pub bone: i64,
    pub node: i64,
}

/// The document's [`Counters`]: as saved, and at least past every name its armatures use
/// (a document saved without them).
pub fn counters(doc: &Document) -> Counters {
    use crate::persistent::{Value, get};
    let int = |n: &str| match get(doc, n) {
        Some(Value::Integer(v)) => v,
        _ => 0,
    };
    let mut c = Counters {
        tree: int("ikTreeCount").max(1),
        bone: int("ikBoneCount"),
        node: int("ikNodeCount"),
    };
    let num = |v: &str, prefix: &str| v.strip_prefix(prefix).and_then(|n| n.parse::<i64>().ok());
    let mut seen = |t: &ide_model::Timeline| {
        for l in t.layers.iter().flat_map(List::iter) {
            for f in l.frames.iter().flat_map(List::iter) {
                let Some(tree) = tree(f) else { continue };
                if let Some(n) = tree.attr("treeName").and_then(|v| num(v, "ikTreeName")) {
                    c.tree = c.tree.max(n + 1);
                }
                tree.walk(&mut |e| {
                    if let Some(n) = e.attr("boneName").and_then(|v| num(v, "ikBoneName")) {
                        c.bone = c.bone.max(n);
                    }
                    if e.name.ends_with("Node")
                        && let Some(n) = e.attr("name").and_then(|v| num(v, "ikNode_"))
                    {
                        c.node = c.node.max(n);
                    }
                });
            }
        }
    };
    for t in doc.scenes() {
        seen(t);
    }
    for s in doc.symbols.values() {
        for t in s.item.timeline.iter().flat_map(List::iter) {
            seen(t);
        }
    }
    c
}

/// The command saving `c` as the document's counters.
pub fn counters_command(doc: &Document, c: Counters) -> Command {
    crate::persistent::set_integers(
        doc,
        &[
            ("ikTreeCount", c.tree),
            ("ikBoneCount", c.bone),
            ("ikNodeCount", c.node),
        ],
    )
}

/// Whether layer `l` is an armature's.
pub fn is_armature(l: &Layer) -> bool {
    l.animation_type.as_deref() == Some("IK pose")
}

/// An armature frame's `<IKTree>`.
pub fn tree(f: &Frame) -> Option<&Element> {
    f.extra.children.iter().find_map(|(_, n)| match n {
        Node::Element(e) if e.name == "IKTree" => Some(e),
        _ => None,
    })
}

/// The Bone tool: a bone from `head` (an instance and the point the drag started, the
/// timeline's pixels) to `tail` (another instance and where the drag ended). A new
/// armature when `head` isn't in one yet; else `tail` joins `head`'s armature, the bone
/// starting at `head`'s joint. `seed` makes the new `referenceID`s (the time, say).
pub fn bone(
    doc: &Document,
    head: (&ElementPath, (f64, f64)),
    tail: (&ElementPath, (f64, f64)),
    seed: &str,
) -> Result<Command, Error> {
    bone_at(doc, head, tail, seed, 0)
}

/// [`bone`] drawn `offset` frames into the head's armature span. The new joint's state is its
/// offset and turn from its head in the head's frame where it is drawn, the instance as it stands
/// there (no turn of its own), and the same in every pose (`g1` at the first pose: `y` 960 alone;
/// `g2` at a later one: x 81.17, y 957.29, angle −0.0844 for a head turned 0.0844). The instance is
/// saved where that puts it in the first pose, and the armature's frames are worked out again.
pub fn bone_at(
    doc: &Document,
    head: (&ElementPath, (f64, f64)),
    tail: (&ElementPath, (f64, f64)),
    seed: &str,
    offset: u32,
) -> Result<Command, Error> {
    bone_with(doc, head, tail, seed, offset, true)
}

/// [`bone_at`]; `auto_point`: the joined instances' transformation points go on their joints
/// (legacy 5.5's Preferences ▸ IK Bone tool ▸ Auto Set Transformation Point, on by default); off,
/// they keep their own.
pub fn bone_with(
    doc: &Document,
    head: (&ElementPath, (f64, f64)),
    tail: (&ElementPath, (f64, f64)),
    seed: &str,
    offset: u32,
    auto_point: bool,
) -> Result<Command, Error> {
    let (hp, hat) = head;
    let (tp, tat) = tail;
    let timeline: TimelineRef = hp.timeline.clone();
    if tp.timeline != timeline
        || (hp.layer, hp.keyframe, &hp.element) == (tp.layer, tp.keyframe, &tp.element)
    {
        return Err(Error::Unsupported);
    }
    let hi = instance(doc, hp)?;
    let ti = instance(doc, tp)?;
    let tl = doc.timeline(&timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let layer = |i: usize| {
        layers
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Typed(l) => Some(l),
                _ => None,
            })
            .nth(i)
    };
    if layer(tp.layer).is_some_and(is_armature) {
        return Err(Error::Unsupported);
    }
    let head_in = layer(hp.layer).is_some_and(is_armature);
    let n_layers = layers.iter().count();
    // Take `tail` out of its layer.
    let take = |layers: &mut List<Layer>, p: &ElementPath| {
        if let Some(l) = layers.iter_mut().nth(p.layer)
            && let Some(f) = l
                .frames
                .as_mut()
                .and_then(|fs| fs.iter_mut().nth(p.keyframe))
            && let Some(list) = f.elements.as_mut()
        {
            list.items.remove(p.element[0]);
        }
    };
    if head_in {
        let name = hi.name.clone().ok_or(Error::Unsupported)?;
        let l = layers.iter_mut().nth(hp.layer).ok_or(Error::NoElement)?;
        let f = l
            .frames
            .as_mut()
            .and_then(|fs| fs.iter_mut().nth(hp.keyframe))
            .ok_or(Error::NoElement)?;
        let offset = offset.min(f.duration().saturating_sub(1));
        let nodes = tree(f).map(pose_nodes).ok_or(Error::Unsupported)?;
        let h = nodes
            .iter()
            .position(|n| n.0 == name)
            .ok_or(Error::Unsupported)?;
        // The head joint where the bone is drawn and in the first pose (twips, radians).
        let (ho, who) = *joint_frames(f, offset).get(h).ok_or(Error::Unsupported)?;
        let (h1, w1) = *joint_frames(f, 0).get(h).ok_or(Error::Unsupported)?;
        let posed = poses(f).len() > 1 || who != 0.0 || w1 != 0.0;
        let mut tree = f
            .extra
            .children
            .iter()
            .find_map(|(_, n)| match n {
                Node::Element(e) if e.name == "IKTree" => Some(e.clone()),
                _ => None,
            })
            .ok_or(Error::Unsupported)?;
        let mut cn = counters(doc);
        let parent = find_node(&mut tree, &name).ok_or(Error::Unsupported)?;
        // The joint in twips (its `location` spelled as edge coordinates of 256 twips).
        let pj = parent
            .attr("location")
            .and_then(ide_xfl::edges::morph_point)
            .ok_or(Error::Unsupported)?;
        let tj = (tw(tat.0), tw(tat.1));
        cn.node += 1;
        cn.bone += 1;
        let node_name = format!("ikNode_{}", cn.node);
        let reference = reference_id(&format!("{seed} {node_name}"));
        let mut state = Vec::new();
        let mut joined = as_node(&ti, &node_name, &reference, tat, auto_point);
        let node = if posed {
            // In the head's frame where drawn; the joint turned back to the world's axes.
            let d = (tj.0 as f64 - ho.0, tj.1 as f64 - ho.1);
            let (sn, cs) = who.sin_cos();
            let off = (cs * d.0 + sn * d.1, -sn * d.0 + cs * d.1);
            let rel = -who;
            if rel != 0.0 {
                state.push(("angle", g15(rel)));
            }
            for (k, v) in [("x", off.0), ("y", off.1)] {
                if v.abs() > 1e-9 {
                    state.push((k, g15(v)));
                }
            }
            // The joint in the first pose, and the instance moved there with it.
            let (s1, c1) = w1.sin_cos();
            let j1 = (
                h1.0 + c1 * off.0 - s1 * off.1,
                h1.1 + s1 * off.0 + c1 * off.1,
            );
            let turn = w1 + rel;
            let (st, ct) = turn.sin_cos();
            let [a, b, c, dd, tx, ty] = joined.matrix.as_ref().and_then(|w| w.get()).map_or(
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                ide_model::geom::Matrix::values,
            );
            let (jx, jy) = (tj.0 as f64 / 20.0, tj.1 as f64 / 20.0);
            let (kx, ky) = (j1.0 / 20.0, j1.1 / 20.0);
            let rot = |x: f64, y: f64| (ct * x - st * y, st * x + ct * y);
            let (na, nb) = rot(a, b);
            let (nc, nd) = rot(c, dd);
            let (px, py) = rot(tx - jx, ty - jy);
            crate::set_matrix(&mut joined.matrix, [na, nb, nc, nd, kx + px, ky + py]);
            let mut n = child_node(
                &node_name,
                cn.bone as usize,
                &reference,
                (j1.0.round() as i64, j1.1.round() as i64),
                origin_tw(&joined),
                state,
            );
            // The same state in every pose (the head's poses' lengths).
            if nodes[h].2.len() > 1
                && let Some(ss) = child_mut(&mut n, "states")
            {
                let one = ss.elements().next().cloned().ok_or(Error::Unsupported)?;
                ss.children.clear();
                for (dur, ..) in &nodes[h].2 {
                    let mut x = one.clone();
                    x.set_attr("duration", dur.to_string());
                    push(ss, x);
                }
            }
            n
        } else {
            let (dx, dy) = (tj.0 - pj.0, tj.1 - pj.1);
            if dx != 0 {
                state.push(("x", dx.to_string()));
            }
            if dy != 0 {
                state.push(("y", dy.to_string()));
            }
            child_node(
                &node_name,
                cn.bone as usize,
                &reference,
                tj,
                origin_tw(&ti),
                state,
            )
        };
        match child_mut(parent, "childNodes") {
            Some(c) => push(c, node),
            None => {
                let mut c = Element::new("childNodes");
                push(&mut c, node);
                push(parent, c);
            }
        }
        let n = f.elements.as_ref().map_or(0, |l| l.items.len()) + 1;
        let frames = f.duration() as usize;
        f.elements
            .get_or_insert_with(|| List::new("elements"))
            .items
            .push(Item::Typed(PageElement::SymbolInstance(joined)));
        set_extra(f, between(n * frames));
        set_extra(f, tree);
        if posed {
            bake(f, doc.dom.frame_rate());
        }
        take(&mut layers, tp);
        return Ok(Command::Batch(vec![
            Command::SetLayers {
                timeline,
                layers: Some(layers),
            },
            counters_command(doc, cn),
        ]));
    }
    // A new armature.
    let n = n_layers as u32 + 1;
    let name = format!("Armature_{n}");
    // Names from the document's counters (`ikNode_1`, `ikNode_2`, `ikBoneName1…3`,
    // `ikTreeName1` in a document without armatures).
    let mut cn = counters(doc);
    let (n1, n2) = (
        format!("ikNode_{}", cn.node + 1),
        format!("ikNode_{}", cn.node + 2),
    );
    let b = cn.bone as usize;
    let tree_name = format!("ikTreeName{}", cn.tree);
    cn.node += 2;
    cn.bone += 3;
    cn.tree += 1;
    let r1 = reference_id(&format!("{seed} {n1}"));
    let r2 = reference_id(&format!("{seed} {n2}"));
    let (hj, tj) = ((tw(hat.0), tw(hat.1)), (tw(tat.0), tw(tat.1)));
    let mut state = Vec::new();
    let (dx, dy) = (tj.0 - hj.0, tj.1 - hj.1);
    if dx != 0 {
        state.push(("x", dx.to_string()));
    }
    if dy != 0 {
        state.push(("y", dy.to_string()));
    }
    let tail_node = child_node(&n2, b + 3, &r2, tj, origin_tw(&ti), state);
    let mut root_child = child_node(
        &n1,
        b + 2,
        &r1,
        hj,
        origin_tw(&hi),
        vec![("x", hj.0.to_string()), ("y", hj.1.to_string())],
    );
    let mut c = Element::new("childNodes");
    push(&mut c, tail_node);
    push(&mut root_child, c);
    let mut root = el(
        "IKNode",
        &[
            ("name", n1.clone()),
            ("boneName", format!("ikBoneName{}", b + 1)),
            ("location", location(hj)),
            ("referenceID", r1.clone()),
            ("speed", "1".to_owned()),
        ],
    );
    let mut c = Element::new("childNodes");
    push(&mut c, root_child);
    push(&mut root, c);
    let mut tree = el(
        "IKTree",
        &[
            ("name", name),
            ("treeName", tree_name),
            ("physicsEnabled", "true".to_owned()),
        ],
    );
    push(&mut tree, root);
    let mut states = Element::new("states");
    push(&mut states, el("IKState", &[("duration", "1".to_owned())]));
    push(&mut tree, states);
    // The keyframe the head instance is on: the armature starts there.
    let start = layer(hp.layer)
        .and_then(|l| l.frames.as_ref()?.iter().nth(hp.keyframe))
        .and_then(|f| f.index)
        .unwrap_or(0);
    let mut elements = List::new("elements");
    elements
        .items
        .push(Item::Typed(PageElement::SymbolInstance(as_node(
            &hi, &n1, &r1, hat, auto_point,
        ))));
    elements
        .items
        .push(Item::Typed(PageElement::SymbolInstance(as_node(
            &ti, &n2, &r2, tat, auto_point,
        ))));
    let new = armature_layer(n, armature_frame(start, elements, 2, tree));
    // Out of their layers (the later one first, when they share a keyframe).
    let (first, second) =
        if (tp.layer, tp.keyframe, tp.element[0]) > (hp.layer, hp.keyframe, hp.element[0]) {
            (tp, hp)
        } else {
            (hp, tp)
        };
    take(&mut layers, first);
    take(&mut layers, second);
    for l in layers.iter_mut() {
        l.current = None;
        l.is_selected = None;
    }
    // Above the upper of the two layers.
    let above = hp.layer.min(tp.layer);
    crate::layers::insert_above(&mut layers, above, new);
    Ok(Command::Batch(vec![
        Command::SetLayers {
            timeline,
            layers: Some(layers),
        },
        counters_command(doc, cn),
    ]))
}

/// An armature's keyframe from frame `start`: an `IK pose` span holding `elements`, with
/// `between` identity matrices in `<betweenFrameMatrixList>` and `tree`.
pub(crate) fn armature_frame(
    start: u32,
    elements: List<PageElement>,
    between_n: usize,
    tree: Element,
) -> Frame {
    let mut f = Frame {
        index: Some(start),
        tween_type: Some("IK pose".to_owned()),
        key_mode: Some(9732),
        elements: Some(elements),
        ..Default::default()
    };
    f.extra.attrs = vec![
        ("isIKPose".to_owned(), "true".to_owned()),
        ("poseLocations".to_owned(), "0".to_owned()),
    ];
    set_extra(&mut f, between(between_n));
    set_extra(&mut f, tree);
    f
}

/// A new armature layer `Armature_<n>` (coloured as layer `n`, current and selected)
/// holding keyframe `f`, an empty keyframe before it when it starts later.
pub(crate) fn armature_layer(n: u32, f: Frame) -> Layer {
    let start = f.index.unwrap_or(0);
    let mut frames = List::new("frames");
    if start > 0 {
        frames.items.push(Item::Typed(Frame {
            index: Some(0),
            duration: (start > 1).then_some(start),
            key_mode: Some(9728),
            elements: Some(List::new("elements")),
            ..Default::default()
        }));
    }
    frames.items.push(Item::Typed(f));
    Layer {
        name: Some(format!("Armature_{n}")),
        color: Some(crate::layers::color(n).to_owned()),
        current: Some(true),
        is_selected: Some(true),
        auto_named: Some(false),
        animation_type: Some("IK pose".to_owned()),
        frames: Some(frames),
        ..Default::default()
    }
}

/// `<betweenFrameMatrixList>` of `n` identities.
pub(crate) fn between(n: usize) -> Element {
    let mut l = Element::new("betweenFrameMatrixList");
    for _ in 0..n {
        push(&mut l, Element::new("Matrix"));
    }
    l
}

/// Puts `e` among the frame's kept children, replacing one of its name.
pub(crate) fn set_extra(f: &mut Frame, e: Element) {
    let at = f
        .extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(c) if c.name == e.name));
    match at {
        Some(i) => f.extra.children[i].1 = Node::Element(e),
        None => {
            let i = f.extra.children.len() + 1;
            f.extra.children.push((i, Node::Element(e)));
        }
    }
}

/// One joint of an armature at a frame: the frame's element it belongs to, where it is
/// (the timeline's pixels: the instance's transformation point through its matrix then),
/// and its parent joint (an index into the list; `None` for the root).
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    /// Its node's name (`ikNode_<k>`, also its instance's): a bone is named by its tail.
    pub node: String,
    pub element: usize,
    pub at: (f64, f64),
    pub parent: Option<usize>,
}

/// The joints of armature frame `f`, `offset` frames into its span, root first and each
/// before its children (the tree's order).
pub fn joints(f: &Frame, offset: u32) -> Vec<Joint> {
    let Some(tree) = tree(f) else {
        return Vec::new();
    };
    // A shape armature: its joints where its frames put them, on the shape's instance.
    if is_shape(f) {
        let element = f
            .elements
            .as_ref()
            .and_then(|l| {
                l.items
                    .iter()
                    .position(|it| matches!(it, Item::Typed(PageElement::SymbolInstance(_))))
            })
            .unwrap_or(0);
        let nodes = pose_nodes(tree);
        let at = joint_frames(f, offset);
        return nodes
            .iter()
            .zip(&at)
            .map(|((name, parent, _), ((x, y), _))| Joint {
                node: name.clone(),
                element,
                at: (x / 20.0, y / 20.0),
                parent: *parent,
            })
            .collect();
    }
    let posed = ide_tween::xfl::ik_pose(f, offset);
    let items = f.elements.as_ref().map(|l| &l.items[..]).unwrap_or(&[]);
    let at = |name: &str| -> Option<(usize, (f64, f64))> {
        items.iter().enumerate().find_map(|(i, it)| {
            let Item::Typed(e) = it else {
                return None;
            };
            let e = posed.as_ref().and_then(|p| p.get(i)?.as_ref()).unwrap_or(e);
            let PageElement::SymbolInstance(s) = e else {
                return None;
            };
            if s.name.as_deref() != Some(name) {
                return None;
            }
            let [a, b, c, d, tx, ty] = s.matrix.as_ref().and_then(|w| w.get()).map_or(
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                ide_model::geom::Matrix::values,
            );
            let p = s.transformation_point.as_ref().and_then(|w| w.get());
            let (x, y) = (
                p.and_then(|p| p.x).unwrap_or(0.0),
                p.and_then(|p| p.y).unwrap_or(0.0),
            );
            Some((i, (a * x + c * y + tx, b * x + d * y + ty)))
        })
    };
    let mut out = Vec::new();
    /// A joint's instance (its element index) and position, by the instance's name.
    type Find<'a> = dyn Fn(&str) -> Option<(usize, (f64, f64))> + 'a;
    fn walk(e: &Element, parent: Option<usize>, at: &Find<'_>, out: &mut Vec<Joint>) {
        for c in e.elements() {
            let mut next = parent;
            if c.name == "ChildNode"
                && let Some((element, p)) = c.attr("name").and_then(at)
            {
                out.push(Joint {
                    node: c.attr("name").unwrap_or("").to_owned(),
                    element,
                    at: p,
                    parent,
                });
                next = Some(out.len() - 1);
            }
            walk(c, next, at, out);
        }
    }
    walk(tree, None, &at, &mut out);
    out
}

/// One axis of a joint's motion (rotation in degrees, translations in pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Axis {
    pub enabled: bool,
    pub constrained: bool,
    pub min: f64,
    pub max: f64,
}

/// A bone's settings as the Properties panel shows them: its name (its tail node's `boneName`); its
/// head joint's speed (0–1), rotation and translations (shared by bones branching from that joint);
/// its tail's pin and spring.
#[derive(Debug, Clone, PartialEq)]
pub struct BoneSettings {
    pub name: String,
    pub speed: f64,
    pub pin: bool,
    pub rotation: Axis,
    pub x: Axis,
    pub y: Axis,
    pub strength: f64,
    pub damping: f64,
}

/// A number as legacy 5.5 writes these attributes: up to 15 significant digits.
pub(crate) fn g15(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let digits = 14 - v.abs().log10().floor() as i32;
    let s = format!("{:.*}", digits.max(0) as usize, v);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Degrees as a saved angle: single-precision radians, a negative one plus single-precision 2π
/// (−45° → 5.497787296772, as legacy 5.5 saves it).
fn radians(deg: f64) -> String {
    let r = f64::from(deg.to_radians() as f32);
    let tau = f64::from(std::f32::consts::TAU);
    g15(if r < 0.0 { r + tau } else { r })
}

/// A saved angle in degrees in (−180, 180].
fn degrees(rad: f64) -> f64 {
    let d = rad.to_degrees().rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// The tail node of bone `tail` (its node's name) and its parent node in `tree`.
fn bone_nodes<'a>(tree: &'a Element, tail: &str) -> Option<(&'a Element, &'a Element)> {
    fn find<'a>(
        e: &'a Element,
        parent: Option<&'a Element>,
        tail: &str,
    ) -> Option<(&'a Element, &'a Element)> {
        for c in e.elements() {
            if c.name == "ChildNode" {
                if c.attr("name") == Some(tail) {
                    return parent.map(|p| (c, p));
                }
                if let Some(r) = find(c, Some(c), tail) {
                    return Some(r);
                }
            } else if let Some(r) = find(c, parent, tail) {
                return Some(r);
            }
        }
        None
    }
    find(tree, None, tail)
}

/// IK Bone Properties' navigation from the bone ending at node `tail`: the previous and next bones
/// from the same joint, the first bone from its tail joint, and the bone ending at its head joint;
/// each by its tail node's name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoneNav {
    pub previous: Option<String>,
    pub next: Option<String>,
    pub child: Option<String>,
    pub parent: Option<String>,
}

/// The `ChildNode`s directly under `e` (through any wrapping elements).
fn child_nodes(e: &Element) -> Vec<&Element> {
    let mut out = Vec::new();
    for c in e.elements() {
        if c.name == "ChildNode" {
            out.push(c);
        } else {
            out.extend(child_nodes(c));
        }
    }
    out
}

/// See [`BoneNav`].
pub fn bone_nav(f: &Frame, tail: &str) -> Option<BoneNav> {
    let t = tree(f)?;
    let (c, h) = bone_nodes(t, tail)?;
    let name = |e: &Element| e.attr("name").map(str::to_owned);
    let sibs = child_nodes(h);
    let at = sibs.iter().position(|e| e.attr("name") == Some(tail))?;
    let head = h.attr("name").unwrap_or("");
    Some(BoneNav {
        previous: at.checked_sub(1).and_then(|i| name(sibs[i])),
        next: sibs.get(at + 1).and_then(|e| name(e)),
        child: child_nodes(c).first().and_then(|e| name(e)),
        // The head joint ends a bone when it has a joint above it.
        parent: bone_nodes(t, head).map(|_| head.to_owned()),
    })
}

/// The settings of the bone ending at node `tail` of armature frame `f`.
pub fn bone_settings(f: &Frame, tail: &str) -> Option<BoneSettings> {
    let (t, h) = bone_nodes(tree(f)?, tail)?;
    let num = |e: &Element, k: &str, d: f64| e.attr(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let flag = |e: &Element, k: &str, d: bool| e.attr(k).map_or(d, |v| v == "true");
    let axis = |p: &str, rot: bool| Axis {
        enabled: flag(h, &format!("{p}Enabled"), rot),
        constrained: flag(h, &format!("{p}Constrained"), false),
        min: if rot {
            degrees(num(h, &format!("{p}Min"), 0.0))
        } else {
            num(h, &format!("{p}Min"), 0.0)
        },
        max: if rot {
            degrees(num(h, &format!("{p}Max"), 0.0))
        } else {
            num(h, &format!("{p}Max"), 0.0)
        },
    };
    Some(BoneSettings {
        name: t.attr("boneName").unwrap_or("").to_owned(),
        speed: num(h, "speed", 1.0),
        pin: flag(t, "locked", false),
        rotation: axis("rotation", true),
        x: axis("xTranslation", false),
        y: axis("yTranslation", false),
        strength: num(t, "springStrength", 0.0),
        damping: num(t, "dampingValue", 0.0),
    })
}

/// Sets attribute `k` (or removes it, for `None`), a new one just after the last of
/// `after` the element has.
fn put(e: &mut Element, k: &str, v: Option<String>, after: &[&str]) {
    let at = e.attrs.iter().position(|(n, _)| n == k);
    match (at, v) {
        (Some(i), Some(v)) => e.attrs[i].1 = v,
        (Some(i), None) => {
            e.attrs.remove(i);
        }
        (None, Some(v)) => {
            let i = after
                .iter()
                .rev()
                .find_map(|a| e.attrs.iter().position(|(n, _)| n == a))
                .map_or(e.attrs.len(), |i| i + 1);
            e.attrs.insert(i, (k.to_owned(), v));
        }
        (None, None) => {}
    }
}

/// Sets the bone ending at node `tail` of the armature keyframe `frame` to `s`, as legacy 5.5
/// writes the settings: rotation limits only while constrained, translation limits likewise,
/// defaults left out.
pub fn set_bone_settings(
    doc: &Document,
    frame: &crate::FramePath,
    tail: &str,
    s: &BoneSettings,
) -> Result<Command, Error> {
    let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let f = layers
        .iter_mut()
        .nth(frame.layer)
        .and_then(|l| l.frames.as_mut()?.iter_mut().nth(frame.keyframe))
        .ok_or(Error::NoElement)?;
    let idx = f
        .extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
        .ok_or(Error::Unsupported)?;
    let Node::Element(tree) = &mut f.extra.children[idx].1 else {
        return Err(Error::Unsupported);
    };
    // The parent's name, to find it again mutably.
    let head = {
        let (_, h) = bone_nodes(tree, tail).ok_or(Error::Unsupported)?;
        h.attr("name").unwrap_or("").to_owned()
    };
    let yes = |b: bool| b.then(|| "true".to_owned());
    {
        let h = find_node(tree, &head).ok_or(Error::Unsupported)?;
        put(h, "speed", Some(g15(s.speed)), &["referenceID"]);
        // Rotation is on unless said otherwise (the attribute's name is a guess:
        // switching rotation off wasn't probed).
        let order = [
            "speed",
            "rotationEnabled",
            "rotationConstrained",
            "rotationMin",
            "rotationMax",
            "xTranslationEnabled",
            "xTranslationConstrained",
            "xTranslationMin",
            "xTranslationMax",
            "yTranslationEnabled",
            "yTranslationConstrained",
            "yTranslationMin",
            "yTranslationMax",
        ];
        let mut set = |k: &str, v: Option<String>| {
            let i = order.iter().position(|o| *o == k).unwrap_or(0);
            put(h, k, v, &order[..i]);
        };
        set(
            "rotationEnabled",
            (!s.rotation.enabled).then(|| "false".to_owned()),
        );
        set("rotationConstrained", yes(s.rotation.constrained));
        let c = s.rotation.constrained;
        set("rotationMin", c.then(|| radians(s.rotation.min)));
        set("rotationMax", c.then(|| radians(s.rotation.max)));
        for (p, a) in [("xTranslation", s.x), ("yTranslation", s.y)] {
            set(&format!("{p}Enabled"), yes(a.enabled));
            set(&format!("{p}Constrained"), yes(a.constrained));
            set(&format!("{p}Min"), a.constrained.then(|| g15(a.min)));
            set(&format!("{p}Max"), a.constrained.then(|| g15(a.max)));
        }
    }
    let t = find_node(tree, tail).ok_or(Error::Unsupported)?;
    // The bone's name (its tail's `boneName`, duplicates allowed).
    if !s.name.trim().is_empty() {
        put(t, "boneName", Some(s.name.trim().to_owned()), &["name"]);
    }
    put(t, "locked", yes(s.pin), &["location"]);
    put(
        t,
        "springStrength",
        (s.strength != 0.0).then(|| g15(s.strength)),
        &["speed"],
    );
    put(
        t,
        "dampingValue",
        (s.damping != 0.0).then(|| g15(s.damping)),
        &["speed", "springStrength"],
    );
    // The pin: `<pins><Pin integerPoint>` (the tail's location) after its states.
    t.children
        .retain(|n| !matches!(n, Node::Element(e) if e.name == "pins"));
    if s.pin {
        let mut pins = Element::new("pins");
        let mut pin = Element::new("Pin");
        pin.set_attr(
            "integerPoint",
            t.attr("location").unwrap_or("0, 0").to_owned(),
        );
        push(&mut pins, pin);
        let at = t
            .children
            .iter()
            .position(|n| matches!(n, Node::Element(e) if e.name == "states"))
            .map_or(t.children.len(), |i| i + 1);
        t.children.insert(at, Node::Element(pins));
    }
    // A spring changed: the frames swing afresh.
    bake(f, doc.dom.frame_rate());
    Ok(Command::SetLayers {
        timeline: frame.timeline.clone(),
        layers: Some(layers),
    })
}

/// An armature's settings (legacy 5.5's IK Armature panel), for the pose span holding a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmatureSettings {
    pub name: String,
    /// The pose's ease: strength (−100 … 100) and type (`None` for none, else
    /// `simple`/`dual` and `quadratic` … `quintic`: [`pose_ease`]).
    pub ease: f64,
    pub ease_type: Option<String>,
    /// Runtime (else Authortime).
    pub runtime: bool,
    /// `wire`, `solid`, `line` or `none` (saved as `line`).
    pub style: String,
    pub springs: bool,
}

/// The settings of armature frame `f` for its pose `pose` (0-based).
pub fn armature_settings(f: &Frame, pose: usize) -> Option<ArmatureSettings> {
    let t = tree(f)?;
    let state = t
        .child("states")
        .and_then(|s| s.children_named("IKState").nth(pose));
    Some(ArmatureSettings {
        name: t.attr("name").unwrap_or("").to_owned(),
        ease: state
            .and_then(|s| s.attr("easeValue"))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0),
        ease_type: state.and_then(|s| s.attr("easeType")).map(str::to_owned),
        runtime: t.attr("exportType") == Some("runtime"),
        style: t.attr("displayStyle").unwrap_or("solid").to_owned(),
        springs: t.attr("physicsEnabled") == Some("true"),
    })
}

/// Whether `name` can name an armature (Properties ▸ IK Armature): legacy 5.5's alert asks for no
/// whitespace, no leading digit and no reserved word; an empty name is refused.
pub fn valid_armature_name(name: &str) -> bool {
    const RESERVED: &[&str] = &[
        "as",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "delete",
        "do",
        "dynamic",
        "each",
        "else",
        "extends",
        "false",
        "final",
        "finally",
        "for",
        "function",
        "get",
        "if",
        "implements",
        "import",
        "in",
        "include",
        "instanceof",
        "interface",
        "internal",
        "is",
        "namespace",
        "native",
        "new",
        "null",
        "override",
        "package",
        "private",
        "protected",
        "public",
        "return",
        "set",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "to",
        "true",
        "try",
        "typeof",
        "use",
        "var",
        "void",
        "while",
        "with",
    ];
    !name.is_empty()
        && !name.chars().any(char::is_whitespace)
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && !RESERVED.contains(&name)
}

/// Legacy 5.5's alert for a name [`valid_armature_name`] refuses.
pub fn armature_name_alert(name: &str) -> String {
    format!(
        "'{name}' is not a valid inverse kinematics Armature name. Please enter a name that \
         contains alphanumeric characters,\nsupported symbols, not a reserved keyword or \
         function, and no whitespace. The name must not begin with a number."
    )
}

/// Sets armature keyframe `frame`'s settings, pose `pose`'s ease among them.
pub fn set_armature_settings(
    doc: &Document,
    frame: &crate::FramePath,
    pose: usize,
    s: &ArmatureSettings,
) -> Result<Command, Error> {
    let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let f = layers
        .iter_mut()
        .nth(frame.layer)
        .and_then(|l| l.frames.as_mut()?.iter_mut().nth(frame.keyframe))
        .ok_or(Error::NoElement)?;
    let idx = f
        .extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
        .ok_or(Error::Unsupported)?;
    let Node::Element(t) = &mut f.extra.children[idx].1 else {
        return Err(Error::Unsupported);
    };
    let was_runtime = t.attr("exportType") == Some("runtime");
    let shape_root = t
        .child("IKContour")
        .and_then(|_| t.child("IKNode")?.child("childNodes")?.child("ChildNode"))
        .and_then(|n| n.attr("name"))
        .map(str::to_owned);
    let order = [
        "name",
        "treeName",
        "exportType",
        "displayStyle",
        "physicsEnabled",
    ];
    put(
        t,
        "exportType",
        s.runtime.then(|| "runtime".to_owned()),
        &order[..2],
    );
    put(
        t,
        "displayStyle",
        (s.style != "solid").then(|| s.style.clone()),
        &order[..3],
    );
    put(
        t,
        "physicsEnabled",
        s.springs.then(|| "true".to_owned()),
        &order[..4],
    );
    if let Some(st) = child_mut(t, "states").and_then(|ss| {
        ss.children
            .iter_mut()
            .filter_map(|n| match n {
                Node::Element(e) if e.name == "IKState" => Some(e),
                _ => None,
            })
            .nth(pose)
    }) {
        // Strength 0 isn't saved, nor a strength without a type.
        let eased = s.ease_type.is_some() && s.ease != 0.0;
        put(st, "easeValue", eased.then(|| g15(s.ease)), &["duration"]);
        put(
            st,
            "easeType",
            s.ease_type.clone(),
            &["duration", "easeValue"],
        );
    }
    // A shape armature's `ik container` instance: a movie clip named after the root joint at
    // runtime (the runtime library finds it by that name), a looping graphic otherwise.
    if let Some(root) = shape_root.filter(|_| s.runtime != was_runtime) {
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            if let PageElement::SymbolInstance(i) = e {
                if s.runtime {
                    i.name = Some(root.clone());
                    i.symbol_type = None;
                    i.loop_mode = None;
                } else {
                    i.name = None;
                    i.symbol_type = Some("graphic".into());
                    i.loop_mode = Some("loop".into());
                }
            }
        }
    }
    // The frames between poses follow the ease.
    bake(f, doc.dom.frame_rate());
    // The armature's name (Properties ▸ IK Armature), on its tree in each keyframe of the layer;
    // the layer keeps its own name.
    if let Some(l) = layers.iter_mut().nth(frame.layer) {
        for f in l.frames.iter_mut().flat_map(|fs| fs.iter_mut()) {
            for (_, n) in &mut f.extra.children {
                if let Node::Element(t) = n
                    && t.name == "IKTree"
                    && t.attr("name") != Some(s.name.as_str())
                {
                    t.set_attr("name", s.name.clone());
                }
            }
        }
    }
    let cmd = Command::SetLayers {
        timeline: frame.timeline.clone(),
        layers: Some(layers),
    };
    Ok(with_shape(doc, frame, cmd))
}

/// Bone `tail`'s Angle as the Properties panel shows it (LOCATION, read only): its node's saved
/// angle in the pose `offset` frames into the span, in degrees (none saved: 0).
pub fn bone_angle(f: &Frame, tail: &str, offset: u32) -> f64 {
    fn find<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
        e.elements().find_map(|c| {
            if c.name == "ChildNode" && c.attr("name") == Some(name) {
                Some(c)
            } else {
                find(c, name)
            }
        })
    }
    let k = pose_at(f, offset);
    tree(f)
        .and_then(|t| find(t, tail))
        .and_then(|n| n.child("states"))
        .and_then(|ss| ss.children_named("State").nth(k))
        .and_then(|st| st.attr("angle"))
        .and_then(|a| a.parse::<f64>().ok())
        .map_or(0.0, degrees)
}

/// Which pose of armature frame `f` holds `offset` frames into its span (by `IKState`
/// durations).
pub fn pose_at(f: &Frame, offset: u32) -> usize {
    let Some(states) = tree(f).and_then(|t| t.child("states")) else {
        return 0;
    };
    let mut at = 0u32;
    for (i, st) in states.children_named("IKState").enumerate() {
        at += st
            .attr("duration")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1);
        if offset < at {
            return i;
        }
    }
    states.children_named("IKState").count().saturating_sub(1)
}

/// Brings armature keyframe `frame`'s tree in line with its instances after they were edited the
/// ordinary way, as legacy 5.5 does: a moved or transformed instance takes its joint along (its
/// `location`, `xArray`/`yArray`, `angleArray` and pose state: the offset from its parent's joint
/// in the parent's frame, in whole twips, and its angle relative to the parent). A deleted end of
/// the armature takes its node along; deleting any other instance turns the armature back into
/// plain instances on a normal layer (`g2.fla`). `None` when there is nothing to do, or the
/// armature has more than one pose ([`sync_poses`]'s).
pub fn sync(doc: &Document, frame: &crate::FramePath) -> Result<Option<Command>, Error> {
    let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let l = layers.iter_mut().nth(frame.layer).ok_or(Error::NoElement)?;
    if !is_armature(l) {
        return Ok(None);
    }
    let f = l
        .frames
        .as_mut()
        .and_then(|fs| fs.iter_mut().nth(frame.keyframe))
        .ok_or(Error::NoElement)?;
    // A shape armature follows its instance when that moves: the whole tree shifts with it.
    if is_shape(f) {
        let Some(at) = f
            .elements
            .iter()
            .flat_map(|l| l.iter())
            .find_map(|e| match e {
                PageElement::SymbolInstance(s) => {
                    Some(s.matrix.as_ref().and_then(|w| w.get()).map_or(
                        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                        ide_model::geom::Matrix::values,
                    ))
                }
                _ => None,
            })
        else {
            return Ok(None);
        };
        let Some(mut t) = tree(f).cloned() else {
            return Ok(None);
        };
        let Some(was) = crate::ik_shape::contour_at(&t) else {
            return Ok(None);
        };
        let d = (
            (at[4] * 20.0).round() - was.0,
            (at[5] * 20.0).round() - was.1,
        );
        if d == (0.0, 0.0) {
            return Ok(None);
        }
        crate::ik_shape::shift_tree(&mut t, d);
        set_extra(f, t);
        return Ok(Some(Command::SetLayers {
            timeline: frame.timeline.clone(),
            layers: Some(layers),
        }));
    }
    let Some(idx) = f
        .extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
    else {
        return Ok(None);
    };
    let poses = f
        .extra
        .attrs
        .iter()
        .find(|(k, _)| k == "poseLocations")
        .map_or(1, |(_, v)| v.split(',').count());
    if poses > 1 {
        return Ok(None);
    }
    // The instances by name: matrix and joint (transformation point through the matrix).
    let mut inst: Vec<(String, [f64; 6], (f64, f64))> = Vec::new();
    for e in f.elements.iter().flat_map(|l| l.iter()) {
        if let PageElement::SymbolInstance(s) = e
            && let Some(name) = &s.name
        {
            let m = s.matrix.as_ref().and_then(|w| w.get()).map_or(
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                ide_model::geom::Matrix::values,
            );
            let p = s.transformation_point.as_ref().and_then(|w| w.get());
            let (x, y) = (
                p.and_then(|p| p.x).unwrap_or(0.0),
                p.and_then(|p| p.y).unwrap_or(0.0),
            );
            inst.push((
                name.clone(),
                m,
                (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]),
            ));
        }
    }
    let Node::Element(tree) = &mut f.extra.children[idx].1 else {
        return Ok(None);
    };
    // Gone instances: an end of the armature takes its node along; any other breaks it.
    let mut broken = false;
    let names: Vec<String> = inst.iter().map(|i| i.0.clone()).collect();
    prune(tree, &|n| names.iter().any(|m| m == n), &mut broken);
    // The root joint's node (the IKNode's ChildNode) must stay, with a bone.
    let root_ok = tree
        .child("IKNode")
        .and_then(|n| n.child("childNodes"))
        .and_then(|c| c.child("ChildNode"))
        .is_some_and(|r| {
            r.child("childNodes")
                .is_some_and(|k| k.elements().next().is_some())
        });
    if broken || !root_ok {
        // Back to plain instances on a normal layer.
        unrig(f);
        l.animation_type = None;
        return Ok(Some(Command::SetLayers {
            timeline: frame.timeline.clone(),
            layers: Some(layers),
        }));
    }
    // Each node from its instance.
    let angle = |m: &[f64; 6]| m[1].atan2(m[0]);
    fn walk(
        e: &mut Element,
        parent: Option<((f64, f64), f64)>,
        inst: &[(String, [f64; 6], (f64, f64))],
        angle: &dyn Fn(&[f64; 6]) -> f64,
    ) {
        for n in &mut e.children {
            let Node::Element(c) = n else { continue };
            let mut next = parent;
            if c.name == "ChildNode"
                && let Some((_, m, j)) = c
                    .attr("name")
                    .and_then(|nm| inst.iter().find(|i| i.0 == nm))
            {
                let th = angle(m);
                c.set_attr("location", location((tw(j.0), tw(j.1))));
                c.set_attr("xArray", format!("{:.6}", m[4] * 20.0));
                c.set_attr("yArray", format!("{:.6}", m[5] * 20.0));
                c.set_attr("angleArray", format!("{:.6}", th));
                let (dx, dy, da) = match parent {
                    None => (j.0, j.1, th),
                    Some((pj, pa)) => {
                        let (vx, vy) = (j.0 - pj.0, j.1 - pj.1);
                        let (s, co) = (-pa).sin_cos();
                        (co * vx - s * vy, s * vx + co * vy, th - pa)
                    }
                };
                if let Some(st) = child_mut(c, "states").and_then(|s| child_mut(s, "State")) {
                    let (x, y) = (tw(dx), tw(dy));
                    let order = ["duration", "angle", "x", "y"];
                    put(st, "angle", (da.abs() > 1e-9).then(|| g15(da)), &order[..1]);
                    put(st, "x", (x != 0).then(|| x.to_string()), &order[..2]);
                    put(st, "y", (y != 0).then(|| y.to_string()), &order[..3]);
                }
                next = Some((*j, th));
            }
            walk(c, next, inst, angle);
        }
    }
    walk(tree, None, &inst, &angle);
    // The IKNode's location is its root joint's.
    if let Some(root) = child_mut(tree, "IKNode") {
        let loc = root
            .child("childNodes")
            .and_then(|c| c.child("ChildNode"))
            .and_then(|r| r.attr("location"))
            .map(str::to_owned);
        if let Some(loc) = loc {
            root.set_attr("location", loc);
        }
    }
    let n = f.elements.as_ref().map_or(0, |l| l.items.len());
    set_extra(f, between(n * f.duration() as usize));
    Ok(Some(Command::SetLayers {
        timeline: frame.timeline.clone(),
        layers: Some(layers),
    }))
}

/// The instances of armature frame `f` by name: matrix and transformation point (pixels).
fn instances(f: &Frame) -> Vec<(String, [f64; 6], (f64, f64))> {
    let mut out = Vec::new();
    for e in f.elements.iter().flat_map(|l| l.iter()) {
        if let PageElement::SymbolInstance(s) = e
            && let Some(name) = &s.name
        {
            let m = s.matrix.as_ref().and_then(|w| w.get()).map_or(
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                ide_model::geom::Matrix::values,
            );
            let p = s.transformation_point.as_ref().and_then(|w| w.get());
            out.push((
                name.clone(),
                m,
                (
                    p.and_then(|p| p.x).unwrap_or(0.0),
                    p.and_then(|p| p.y).unwrap_or(0.0),
                ),
            ));
        }
    }
    out
}

/// [`sync`] for an armature with more than one pose, after an ordinary edit made `offset` frames
/// into its span (`old`: the document before it): the change the edit made
/// to an instance's own matrix (which holds the first pose) is put on the instance as the armature
/// shows it there, so a nudge moves it and a turn turns it about its first pose's joint (legacy 5.5
/// does that, even where the joint is elsewhere by then); that pose's states follow from where the
/// instances are (a pose is made first when there is none, as Insert Pose); the other poses stay.
/// Off the first pose the instances' own matrices stay as they were. Gone instances leave every
/// pose, as with one pose.
pub fn sync_poses(
    doc: &Document,
    old: &Document,
    frame: &crate::FramePath,
    offset: u32,
) -> Result<Option<Command>, Error> {
    let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let l = layers.iter_mut().nth(frame.layer).ok_or(Error::NoElement)?;
    if !is_armature(l) {
        return Ok(None);
    }
    let f = l
        .frames
        .as_mut()
        .and_then(|fs| fs.iter_mut().nth(frame.keyframe))
        .ok_or(Error::NoElement)?;
    if tree(f).is_none() || poses(f).len() < 2 || is_shape(f) {
        return Ok(None);
    }
    let Some(was) = old
        .timeline(&frame.timeline)
        .and_then(|t| t.layers.as_ref()?.iter().nth(frame.layer))
        .and_then(|l| l.frames.as_ref()?.iter().nth(frame.keyframe))
        .filter(|w| tree(w).is_some())
        .cloned()
    else {
        return Ok(None);
    };
    let now = instances(f);
    let before = instances(&was);
    let idx = f
        .extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
        .ok_or(Error::Unsupported)?;
    // Gone instances.
    let mut changed_tree = false;
    {
        let Node::Element(t) = &mut f.extra.children[idx].1 else {
            return Err(Error::Unsupported);
        };
        let names: Vec<String> = now.iter().map(|i| i.0.clone()).collect();
        let before_nodes = pose_nodes(t).len();
        let mut broken = false;
        prune(t, &|n| names.iter().any(|m| m == n), &mut broken);
        let root_ok = t
            .child("IKNode")
            .and_then(|n| n.child("childNodes"))
            .and_then(|c| c.child("ChildNode"))
            .is_some_and(|r| {
                r.child("childNodes")
                    .is_some_and(|k| k.elements().next().is_some())
            });
        if broken || !root_ok {
            unrig(f);
            l.animation_type = None;
            return Ok(Some(Command::SetLayers {
                timeline: frame.timeline.clone(),
                layers: Some(layers),
            }));
        }
        changed_tree |= pose_nodes(t).len() != before_nodes;
    }
    // Instances whose own matrix the edit changed: (name, D = new · old⁻¹, old matrix).
    let moved: Vec<(String, [f64; 6], [f64; 6])> = now
        .iter()
        .filter_map(|(n, m, _)| {
            let (_, o, _) = before.iter().find(|b| &b.0 == n)?;
            if m.iter().zip(o).all(|(a, b)| (a - b).abs() < 1e-9) {
                return None;
            }
            let det = o[0] * o[3] - o[1] * o[2];
            if det.abs() < 1e-12 {
                return None;
            }
            let inv = [
                o[3] / det,
                -o[1] / det,
                -o[2] / det,
                o[0] / det,
                (o[2] * o[5] - o[3] * o[4]) / det,
                (o[1] * o[4] - o[0] * o[5]) / det,
            ];
            let d = [
                m[0] * inv[0] + m[2] * inv[1],
                m[1] * inv[0] + m[3] * inv[1],
                m[0] * inv[2] + m[2] * inv[3],
                m[1] * inv[2] + m[3] * inv[3],
                m[0] * inv[4] + m[2] * inv[5] + m[4],
                m[1] * inv[4] + m[3] * inv[5] + m[5],
            ];
            Some((n.clone(), d, *o))
        })
        .collect();
    if moved.is_empty() {
        if !changed_tree {
            return Ok(None);
        }
        bake(f, doc.dom.frame_rate());
        return Ok(Some(Command::SetLayers {
            timeline: frame.timeline.clone(),
            layers: Some(layers),
        }));
    }
    if offset >= f.duration() {
        return Ok(None);
    }
    if !poses(f).contains(&offset) {
        insert_pose_in(f, offset)?;
    }
    let k = poses(f)
        .iter()
        .position(|&p| p == offset)
        .ok_or(Error::Unsupported)?;
    let Node::Element(t) = &mut f.extra.children[idx].1 else {
        return Err(Error::Unsupported);
    };
    let nodes = pose_nodes(t);
    let st: Vec<(f64, f64, f64)> = nodes
        .iter()
        .map(|(_, _, s)| s.get(k).map_or((0.0, 0.0, 0.0), |s| (s.1, s.2, s.3)))
        .collect();
    // Where each joint is shown (twips) and its angle; the moved ones moved.
    let mut at = forward(&nodes, &st);
    for (name, d, _) in &moved {
        let Some(i) = nodes.iter().position(|n| &n.0 == name) else {
            continue;
        };
        let ((jx, jy), th) = at[i];
        let (x, y) = (jx / 20.0, jy / 20.0);
        at[i] = (
            (
                (d[0] * x + d[2] * y + d[4]) * 20.0,
                (d[1] * x + d[3] * y + d[5]) * 20.0,
            ),
            th + d[1].atan2(d[0]),
        );
    }
    // That pose's states from them.
    for (i, (name, parent, _)) in nodes.iter().enumerate() {
        let ((jx, jy), th) = at[i];
        let (x, y, a) = match parent {
            None => (jx, jy, th),
            Some(p) => {
                let ((px, py), pa) = at[*p];
                let (s, c) = pa.sin_cos();
                let (dx, dy) = (jx - px, jy - py);
                (c * dx + s * dy, -s * dx + c * dy, th - pa)
            }
        };
        let Some(node) = find_node(t, name) else {
            continue;
        };
        if moved.iter().any(|m| &m.0 == name) {
            node.set_attr("location", location((jx.round() as i64, jy.round() as i64)));
        }
        let Some(Node::Element(s)) = child_mut(node, "states").and_then(|ss| {
            ss.children
                .iter_mut()
                .filter(|c| matches!(c, Node::Element(e) if e.name == "State"))
                .nth(k)
        }) else {
            continue;
        };
        let root = parent.is_none();
        put(s, "angle", (a.abs() > 1e-12).then(|| g15(a)), &["duration"]);
        put(
            s,
            "x",
            (x.abs() > 1e-9 || root).then(|| g15(x)),
            &["duration", "angle"],
        );
        put(
            s,
            "y",
            (y.abs() > 1e-9 || root).then(|| g15(y)),
            &["duration", "angle", "x"],
        );
    }
    // Off the first pose the instances keep their own (first pose) matrices.
    if k > 0 {
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            if let PageElement::SymbolInstance(s) = e
                && let Some(n) = &s.name
                && let Some((_, _, o)) = moved.iter().find(|m| &m.0 == n)
                && let Some(m) = s.matrix.as_mut().and_then(|w| w.get_mut())
            {
                let f = |v: f64, id: f64| Some(v).filter(|v| (*v - id).abs() > 1e-12);
                (m.a, m.b, m.c, m.d, m.tx, m.ty) = (
                    f(o[0], 1.0),
                    f(o[1], 0.0),
                    f(o[2], 0.0),
                    f(o[3], 1.0),
                    f(o[4], 0.0),
                    f(o[5], 0.0),
                );
            }
        }
    }
    bake(f, doc.dom.frame_rate());
    Ok(Some(Command::SetLayers {
        timeline: frame.timeline.clone(),
        layers: Some(layers),
    }))
}

/// Drops the `ChildNode`s of instances `have` doesn't name: an end of the armature takes its
/// node along; any other sets `broken`.
pub(crate) fn prune(e: &mut Element, have: &dyn Fn(&str) -> bool, broken: &mut bool) {
    e.children.retain_mut(|n| {
        let Node::Element(c) = n else {
            return true;
        };
        if c.name == "ChildNode" && !c.attr("name").is_some_and(have) {
            let leaf = c
                .child("childNodes")
                .is_none_or(|k| k.elements().next().is_none());
            if !leaf {
                *broken = true;
            }
            return false;
        }
        prune(c, have, broken);
        true
    });
    // An emptied `<childNodes>` goes.
    e.children.retain(|n| !matches!(n, Node::Element(c) if c.name == "childNodes" && c.elements().next().is_none()));
}

/// One node's pose states: (duration, x, y, angle) per pose (twips, radians).
pub(crate) type States = Vec<(u32, f64, f64, f64)>;

/// The tree's nodes in order (parent before child): name, parent index, states.
pub(crate) fn pose_nodes(tree: &Element) -> Vec<(String, Option<usize>, States)> {
    let mut out = Vec::new();
    fn walk(e: &Element, parent: Option<usize>, out: &mut Vec<(String, Option<usize>, States)>) {
        for c in e.elements() {
            let mut next = parent;
            if c.name == "ChildNode" {
                let num =
                    |s: &Element, k: &str| s.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let states = c
                    .child("states")
                    .map(|ss| {
                        ss.children_named("State")
                            .map(|s| {
                                (
                                    s.attr("duration").and_then(|v| v.parse().ok()).unwrap_or(1),
                                    num(s, "x"),
                                    num(s, "y"),
                                    num(s, "angle"),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                out.push((c.attr("name").unwrap_or("").to_owned(), parent, states));
                next = Some(out.len() - 1);
            }
            walk(c, next, out);
        }
    }
    walk(tree, None, &mut out);
    // After a frame command legacy 5.5 leaves the old durations in the nodes' `<State>`s; the
    // tree's own `<IKState>`s are right.
    let poses: Vec<u32> = (tree.child("states").into_iter())
        .flat_map(|s| s.children_named("IKState"))
        .filter_map(|s| s.attr("duration")?.parse().ok())
        .collect();
    for (_, _, st) in &mut out {
        if st.len() == poses.len() {
            for (s, d) in st.iter_mut().zip(&poses) {
                s.0 = *d;
            }
        }
    }
    out
}

/// Each `ChildNode`'s spring (strength, damping), in [`pose_nodes`]'s order; all zero when
/// the armature's springs are off (no `physicsEnabled`).
fn node_springs(tree: &Element) -> Vec<(f64, f64)> {
    let on = tree.attr("physicsEnabled") == Some("true");
    let mut out = Vec::new();
    tree.walk(&mut |e| {
        if e.name == "ChildNode" {
            let num = |k: &str| e.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.0);
            out.push(if on {
                (num("springStrength"), num("dampingValue"))
            } else {
                (0.0, 0.0)
            });
        }
    });
    out
}

/// Each pose's ease (`IKState` `easeValue`, `easeType`) of an armature's tree.
fn pose_eases(tree: &Element) -> Vec<(f64, Option<String>)> {
    tree.child("states").map_or(Vec::new(), |ss| {
        ss.children_named("IKState")
            .map(|s| {
                (
                    s.attr("easeValue")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0.0),
                    s.attr("easeType").map(str::to_owned),
                )
            })
            .collect()
    })
}

/// Legacy 5.5's pose ease: how far (0 … 1) the frames have got at `t` (0 … 1) of a pose, for
/// strength `value` (−100 … 100) and type `kind`: `simple` eases out (in for a negative strength)
/// with power 2 … 5 (`quadratic` … `quintic`); `dual` eases out to the middle and in from it (in to
/// the middle and out for a negative strength).
/// Below full strength the curve only holds the frames back where it is under the straight
/// line, by the strength's share: where it is over the line the frames move evenly.
pub fn pose_ease(t: f64, value: f64, kind: Option<&str>) -> f64 {
    let Some(kind) = kind else { return t };
    let k = (value / 100.0).clamp(-1.0, 1.0);
    if k == 0.0 {
        return t;
    }
    let (dual, power) = match kind.split_once(' ') {
        Some((d, p)) => (
            d == "dual",
            match p {
                "quadratic" => 2,
                "cubic" => 3,
                "quartic" => 4,
                "quintic" => 5,
                _ => return t,
            },
        ),
        None => return t,
    };
    let out = |u: f64| 1.0 - (1.0 - u).powi(power);
    let inn = |u: f64| u.powi(power);
    let e = match (dual, k > 0.0) {
        (false, true) => out(t),
        (false, false) => inn(t),
        (true, true) if t < 0.5 => 0.5 * out(2.0 * t),
        (true, true) => 0.5 + 0.5 * inn(2.0 * t - 1.0),
        (true, false) if t < 0.5 => 0.5 * inn(2.0 * t),
        (true, false) => 0.5 + 0.5 * out(2.0 * t - 1.0),
    };
    if k.abs() >= 1.0 {
        e
    } else {
        t + k.abs() * (e - t).min(0.0)
    }
}

/// The states at `offset` frames into the span: each node's (x, y, angle) moved from one
/// pose to the next by the pose's ease ([`pose_ease`]), held after the last pose.
fn states_at(
    nodes: &[(String, Option<usize>, States)],
    eases: &[(f64, Option<String>)],
    offset: u32,
) -> Vec<(f64, f64, f64)> {
    nodes
        .iter()
        .map(|(_, _, st)| {
            let mut at = 0u32;
            for (i, s) in st.iter().enumerate() {
                if offset < at + s.0 {
                    let Some(n) = st.get(i + 1) else {
                        return (s.1, s.2, s.3);
                    };
                    let t = f64::from(offset - at) / f64::from(s.0.max(1));
                    let t = eases
                        .get(i)
                        .map_or(t, |(v, k)| pose_ease(t, *v, k.as_deref()));
                    return (
                        s.1 + (n.1 - s.1) * t,
                        s.2 + (n.2 - s.2) * t,
                        s.3 + (n.3 - s.3) * t,
                    );
                }
                at += s.0;
            }
            st.last().map_or((0.0, 0.0, 0.0), |s| (s.1, s.2, s.3))
        })
        .collect()
}

/// Works out a pose span's frames from its poses, as legacy 5.5 saves them (within 0.01 twip): each
/// instance's origin (`xArray`, `yArray`, twips) and angle (`angleArray`) for every frame up to the
/// last pose, the joints placed down the tree (a child's state is its offset from its parent's
/// joint in the parent's frame); and `<betweenFrameMatrixList>` for every frame of the span.
pub(crate) fn bake(f: &mut Frame, fps: f64) {
    align(f);
    let Some(idx) = f
        .extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
    else {
        return;
    };
    let Node::Element(tree) = &f.extra.children[idx].1 else {
        return;
    };
    let nodes = pose_nodes(tree);
    let eases = pose_eases(tree);
    // Each node's instance: its first pose's matrix and transformation point (twips).
    let inst = |name: &str| -> Option<([f64; 6], (f64, f64))> {
        f.elements
            .iter()
            .flat_map(|l| l.iter())
            .find_map(|e| match e {
                PageElement::SymbolInstance(s) if s.name.as_deref() == Some(name) => {
                    let m = s.matrix.as_ref().and_then(|w| w.get()).map_or(
                        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                        ide_model::geom::Matrix::values,
                    );
                    let p = s.transformation_point.as_ref().and_then(|w| w.get());
                    Some((
                        m,
                        (
                            p.and_then(|p| p.x).unwrap_or(0.0) * 20.0,
                            p.and_then(|p| p.y).unwrap_or(0.0) * 20.0,
                        ),
                    ))
                }
                _ => None,
            })
    };
    let duration = f.duration();
    let last_pose: u32 = nodes
        .first()
        .map_or(0, |(_, _, st)| st.iter().rev().skip(1).map(|s| s.0).sum());
    let poses = nodes.first().map_or(1, |n| n.2.len());
    // Springs: the bones' angles worked out frame by frame.
    let sprung = {
        let springs = node_springs(tree);
        let sim: Vec<crate::ik_spring::Node> = nodes
            .iter()
            .enumerate()
            .map(|(i, (_, parent, _))| crate::ik_spring::Node {
                parent: *parent,
                spring: springs.get(i).copied().unwrap_or((0.0, 0.0)),
            })
            .collect();
        let posed: Vec<Vec<crate::ik_spring::Posed>> = (0..duration)
            .map(|k| {
                states_at(&nodes, &eases, k)
                    .into_iter()
                    .map(|(x, y, a)| (x / 20.0, y / 20.0, a))
                    .collect()
            })
            .collect();
        // A single pose has nothing to swing toward.
        if poses > 1 {
            crate::ik_spring::angles(&sim, &posed, duration as usize, fps)
        } else {
            None
        }
    };
    // Per frame, per node: origin (twips) and angle.
    let mut frames: Vec<Vec<((f64, f64), f64)>> = Vec::new();
    for k in 0..duration {
        let mut st = states_at(&nodes, &eases, k);
        if let Some(rel) = sprung.as_ref().and_then(|s| s.get(k as usize)) {
            for (s, a) in st.iter_mut().zip(rel) {
                s.2 = *a;
            }
        }
        let mut joints: Vec<((f64, f64), f64)> = Vec::with_capacity(nodes.len());
        let mut out = Vec::with_capacity(nodes.len());
        for (i, (name, parent, _)) in nodes.iter().enumerate() {
            let (x, y, a) = st[i];
            let (j, th) = match parent {
                None => ((x, y), a),
                Some(p) => {
                    let ((px, py), pa) = joints[*p];
                    let (s, c) = pa.sin_cos();
                    ((px + c * x - s * y, py + s * x + c * y), pa + a)
                }
            };
            joints.push((j, th));
            let (m, tp) = inst(name).unwrap_or(([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], (0.0, 0.0)));
            // The instance's own linear part turned by the joint's angle (from its first pose's).
            let th0 = m[1].atan2(m[0]);
            let (s, c) = (th - th0).sin_cos();
            let (la, lb, lc, ld) = (
                c * m[0] - s * m[1],
                s * m[0] + c * m[1],
                c * m[2] - s * m[3],
                s * m[2] + c * m[3],
            );
            let o = (j.0 - (la * tp.0 + lc * tp.1), j.1 - (lb * tp.0 + ld * tp.1));
            out.push((o, th));
        }
        frames.push(out);
    }
    let Node::Element(tree) = &mut f.extra.children[idx].1 else {
        return;
    };
    // The arrays: every frame up to the last pose (one value for a single pose); with
    // springs every frame of the span (the motion goes on after the last pose).
    let stored = if sprung.is_some() {
        duration as usize
    } else if poses > 1 {
        last_pose as usize + 1
    } else {
        1
    };
    for (i, (name, _, _)) in nodes.iter().enumerate() {
        let Some(n) = find_node(tree, name) else {
            continue;
        };
        /// One frame's origin and angle of a node.
        type At = ((f64, f64), f64);
        let col = |g: &dyn Fn(&At) -> f64| {
            frames
                .iter()
                .take(stored)
                .map(|fr| format!("{:.6}", g(&fr[i])))
                .collect::<Vec<_>>()
                .join(",")
        };
        n.set_attr("xArray", col(&|v| v.0.0));
        n.set_attr("yArray", col(&|v| v.0.1));
        // Total angles in (−π, π], as legacy 5.5 saves them.
        n.set_attr(
            "angleArray",
            col(&|v| {
                let r = v.1.rem_euclid(std::f64::consts::TAU);
                if r > std::f64::consts::PI {
                    r - std::f64::consts::TAU
                } else {
                    r
                }
            }),
        );
    }
    // `<betweenFrameMatrixList>`: each element's frames, element by element.
    let mut list = Element::new("betweenFrameMatrixList");
    let items: Vec<Option<String>> = f
        .elements
        .iter()
        .flat_map(|l| l.items.iter())
        .map(|it| match it {
            Item::Typed(PageElement::SymbolInstance(s)) => s.name.clone(),
            _ => None,
        })
        .collect();
    for name in &items {
        let i = name
            .as_ref()
            .and_then(|n| nodes.iter().position(|(m, ..)| m == n));
        for fr in &frames {
            let mut m = Element::new("Matrix");
            if let Some(i) = i
                && let Some((base, _)) = inst(&nodes[i].0)
            {
                let ((ox, oy), th) = fr[i];
                let d = th - base[1].atan2(base[0]);
                if d != 0.0 || (ox, oy) != (base[4] * 20.0, base[5] * 20.0) {
                    // 16.16 as legacy 5.5 saves them (the scale a unit short).
                    let (s, c) = d.sin_cos();
                    let a = ((c * 65536.0).trunc() - 1.0) / 65536.0;
                    let b = (s * 65536.0).trunc() / 65536.0;
                    // The moved origin less the turned original one, in whole twips.
                    let tx = ((ox - (a * base[4] * 20.0 - b * base[5] * 20.0)).round()) / 20.0;
                    let ty = ((oy - (b * base[4] * 20.0 + a * base[5] * 20.0)).round()) / 20.0;
                    for (k, v) in [("a", a), ("b", b), ("c", -b), ("d", a)] {
                        m.set_attr(k, g15(v));
                    }
                    if tx != 0.0 {
                        m.set_attr("tx", g15(tx));
                    }
                    if ty != 0.0 {
                        m.set_attr("ty", g15(ty));
                    }
                }
            }
            push(&mut list, m);
        }
    }
    set_extra(f, list);
}

/// Armature frame `f` made an ordinary keyframe: its tree, frames' matrices and pose marks
/// go, its instances stay as they are.
pub(crate) fn unrig(f: &mut Frame) {
    f.extra.children.retain(|(_, n)| {
        !matches!(n, Node::Element(e) if e.name == "IKTree" || e.name == "betweenFrameMatrixList")
    });
    f.extra
        .attrs
        .retain(|(k, _)| k != "isIKPose" && k != "poseLocations");
    f.tween_type = None;
    f.key_mode = Some(9728);
}

/// The armature span `frame` replaced by `out`, the layer no longer an armature's when no
/// armature span is left on it.
fn replace_span(
    doc: &Document,
    frame: &crate::FramePath,
    out: Vec<Frame>,
) -> Result<Command, Error> {
    let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let l = layers.iter_mut().nth(frame.layer).ok_or(Error::NoElement)?;
    let frames = l.frames.as_mut().ok_or(Error::NoElement)?;
    if frame.keyframe >= frames.items.len() {
        return Err(Error::NoElement);
    }
    frames.items.remove(frame.keyframe);
    for (n, k) in out.into_iter().enumerate() {
        frames.items.insert(frame.keyframe + n, Item::Typed(k));
    }
    if !frames.iter().any(|f| tree(f).is_some()) {
        l.animation_type = None;
    }
    Ok(Command::SetLayers {
        timeline: frame.timeline.clone(),
        layers: Some(layers),
    })
}

/// The armature span `frame` of a timeline.
fn span<'a>(doc: &'a Document, frame: &crate::FramePath) -> Result<&'a Frame, Error> {
    let f = doc
        .timeline(&frame.timeline)
        .and_then(|t| t.layers.as_ref()?.iter().nth(frame.layer))
        .and_then(|l| l.frames.as_ref()?.iter().nth(frame.keyframe))
        .ok_or(Error::NoElement)?;
    tree(f).ok_or(Error::Unsupported)?;
    Ok(f)
}

/// The armature span menu's Remove Armature: the span stays one keyframe holding its instances as
/// they are (the first pose), without bones.
pub fn remove_armature(doc: &Document, frame: &crate::FramePath) -> Result<Command, Error> {
    let mut f = span(doc, frame)?.clone();
    // A shape armature leaves its shape.
    if is_shape(&f) {
        let shape = crate::ik_shape::unrigged_shape(doc, &f).ok_or(Error::Unsupported)?;
        let mut l = List::new("elements");
        l.items.push(Item::Typed(PageElement::Shape(shape)));
        f.elements = Some(l);
    }
    unrig(&mut f);
    replace_span(doc, frame, vec![f])
}

/// The armature span menu's Convert to Frame by Frame Animation: a keyframe per frame of the span
/// (`keyMode` 9728), each holding the instances as the armature has them there, their matrices cut
/// to 16.16 and twips; the layer becomes an ordinary one. `seed` makes the copies' `referenceID`s.
pub fn to_frame_by_frame(
    doc: &Document,
    frame: &crate::FramePath,
    seed: &str,
) -> Result<Command, Error> {
    let f = span(doc, frame)?;
    let start = f.index.unwrap_or(0);
    let mut out = Vec::new();
    for o in 0..f.duration() {
        let mut k = f.clone();
        unrig(&mut k);
        k.duration = None;
        k.index = Some(start + o);
        if o > 0 {
            k.extra.attrs.clear();
            k.extra.children.clear();
            k.name = None;
            k.label_type = None;
            k.actionscript = None;
            k.sound_name = None;
            k.sound_sync = None;
            k.sound_effect = None;
            k.sound_loop_mode = None;
            k.sound_loop = None;
            k.sound_envelope = None;
        }
        k.elements = posed(doc, f, o)?;
        if o > 0 && !is_shape(f) {
            for (i, e) in (k.elements.iter_mut().flat_map(|l| l.iter_mut())).enumerate() {
                if let PageElement::SymbolInstance(s) = e {
                    if let Some(r) = s.extra.attrs.iter_mut().find(|(k, _)| k == "referenceID") {
                        r.1 = reference_id(&format!("{seed}/{o}/{i}"));
                    }
                    s.selected = None;
                }
            }
        }
        out.push(k);
    }
    replace_span(doc, frame, out)
}

/// What armature frame `f` shows `offset` frames into its span, as plain elements: its instances
/// there, their matrices cut to 16.16 and twips, or a shape armature's shape.
pub(crate) fn posed(
    doc: &Document,
    f: &Frame,
    offset: u32,
) -> Result<Option<List<PageElement>>, Error> {
    if is_shape(f) {
        let shape = crate::ik_shape::shape_at(doc, f, offset).ok_or(Error::Unsupported)?;
        let mut l = List::new("elements");
        l.items.push(Item::Typed(PageElement::Shape(shape)));
        return Ok(Some(l));
    }
    let fixed = |v: f64| (v * 65536.0).round() / 65536.0;
    let twips = |v: f64| (v * 20.0).round() / 20.0;
    let posed = ide_tween::xfl::ik_pose(f, offset).unwrap_or_default();
    let mut els = f.elements.clone();
    for (i, it) in (els.iter_mut().flat_map(|l| l.items.iter_mut())).enumerate() {
        let Item::Typed(e) = it else { continue };
        if let Some(Some(p)) = posed.get(i) {
            *e = p.clone();
        }
        if let PageElement::SymbolInstance(s) = e
            && let Some(m) = s.matrix.as_mut().and_then(|w| w.get_mut())
        {
            for v in [&mut m.a, &mut m.b, &mut m.c, &mut m.d] {
                *v = v.map(fixed);
            }
            m.tx = m.tx.map(twips);
            m.ty = m.ty.map(twips);
        }
    }
    Ok(els)
}

/// Armature frame `f` moved as a whole by `d` (twips): its root's poses, its instances, or
/// its outline.
pub(crate) fn shift(f: &mut Frame, d: (f64, f64), fps: f64) {
    let d = (d.0.round(), d.1.round());
    if d == (0.0, 0.0) {
        return;
    }
    for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
        if let PageElement::SymbolInstance(s) = e {
            let mut m = (s.matrix.as_ref().and_then(|w| w.get()).cloned()).unwrap_or_default();
            m.tx = Some(((m.tx.unwrap_or(0.0) * 20.0 + d.0) / 20.0 * 100.0).round() / 100.0);
            m.ty = Some(((m.ty.unwrap_or(0.0) * 20.0 + d.1) / 20.0 * 100.0).round() / 100.0);
            s.matrix = Some(ide_model::node::Wrapped::new("matrix", m));
        }
    }
    if is_shape(f) {
        if let Some(t) = tree_mut(f) {
            crate::ik_shape::shift_tree(t, d);
        }
        bake(f, fps);
        return;
    }
    let root = tree(f)
        .and_then(|t| pose_nodes(t).into_iter().next())
        .map(|n| n.0);
    if let Some(t) = tree_mut(f)
        && let Some(n) = root.and_then(|r| find_node(t, &r))
        && let Some(list) = child_mut(n, "states")
    {
        for c in &mut list.children {
            let Node::Element(s) = c else { continue };
            for (k, by) in [("x", d.0), ("y", d.1)] {
                let v: f64 = s.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                s.set_attr(k, g15(v + by));
            }
        }
    }
    // Where each joint is at the first pose.
    let at = joint_frames(f, 0);
    if let Some(t) = tree_mut(f) {
        let names: Vec<String> = pose_nodes(t).into_iter().map(|n| n.0).collect();
        for (n, ((x, y), _)) in names.iter().zip(&at) {
            if let Some(e) = find_node(t, n) {
                e.set_attr("location", location((x.round() as i64, y.round() as i64)));
            }
        }
        if let (Some(e), Some(((x, y), _))) = (child_mut(t, "IKNode"), at.first()) {
            e.set_attr("location", location((x.round() as i64, y.round() as i64)));
        }
    }
    bake(f, fps);
}

/// The pose frames (`poseLocations`) of armature frame `f`.
pub fn poses(f: &Frame) -> Vec<u32> {
    f.extra
        .attrs
        .iter()
        .find(|(k, _)| k == "poseLocations")
        .map_or(vec![0], |(_, v)| {
            v.split(',').filter_map(|p| p.trim().parse().ok()).collect()
        })
}

/// The index of armature frame `f`'s `<IKTree>` among its kept children, for changing it.
fn tree_index(f: &Frame) -> Option<usize> {
    (f.extra.children.iter()).position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
}

/// The tree of armature frame `f`, to change.
pub(crate) fn tree_mut(f: &mut Frame) -> Option<&mut Element> {
    let i = tree_index(f)?;
    match &mut f.extra.children[i].1 {
        Node::Element(e) => Some(e),
        _ => None,
    }
}

/// Calls `edit` on every list of poses in `e`: the tree's `<IKState>`s, each node's
/// `<State>`s.
fn each_states(e: &mut Element, edit: &mut dyn FnMut(&mut Element)) {
    for n in &mut e.children {
        let Node::Element(c) = n else { continue };
        if c.name == "states" {
            edit(c);
        } else {
            each_states(c, edit);
        }
    }
}

/// Each pose's `duration` of armature frame `f` from where its poses are: up to the next.
/// The last one's stays as it is.
fn align(f: &mut Frame) {
    let p = poses(f);
    let Some(t) = tree_mut(f) else { return };
    each_states(t, &mut |list| {
        let mut i = 0;
        for n in &mut list.children {
            let Node::Element(s) = n else { continue };
            if let (Some(a), Some(b)) = (p.get(i), p.get(i + 1)) {
                let d = b.saturating_sub(*a).max(1).to_string();
                if s.attr("duration") != Some(&d) {
                    s.set_attr("duration", d);
                }
            }
            i += 1;
        }
    });
}

/// Moves the poses of armature frame `f` (`new`: a pose's frame in the span to its new one,
/// `None` to drop it); of two on one frame the first stays, and there is always one at the
/// span's start. The frames aren't worked out again ([`bake`]).
pub(crate) fn retime(f: &mut Frame, new: &dyn Fn(u32) -> Option<u32>) {
    align(f);
    let mut kept: Vec<(usize, u32)> = Vec::new();
    for (i, p) in poses(f).into_iter().enumerate() {
        if let Some(q) = new(p)
            && kept.last().is_none_or(|k| k.1 < q)
        {
            kept.push((i, q));
        }
    }
    if kept.is_empty() {
        kept.push((0, 0));
    }
    kept[0].1 = 0;
    if let Some(t) = tree_mut(f) {
        each_states(t, &mut |list| {
            let mut i = 0;
            list.children.retain(|n| {
                if !matches!(n, Node::Element(_)) {
                    return true;
                }
                i += 1;
                kept.iter().any(|k| k.0 == i - 1)
            });
        });
    }
    let p: Vec<u32> = kept.iter().map(|k| k.1).collect();
    set_poses(f, &p);
    align(f);
}

/// Frames `a..b` of armature frame `f` as a span of their own, as legacy 5.5 cuts one: its first
/// frame is a pose, and so is its last when a pose came after it. The index is the caller's to set;
/// not worked out again ([`bake`]).
pub(crate) fn part(f: &Frame, a: u32, b: u32) -> Frame {
    let mut x = f.clone();
    let b = b.max(a + 1);
    if b > x.duration() {
        x.duration = Some(b);
    }
    align(&mut x);
    if poses(&x).iter().any(|&q| q >= b) && !poses(&x).contains(&(b - 1)) {
        let _ = insert_pose_in(&mut x, b - 1);
    }
    if !poses(&x).contains(&a) {
        let _ = insert_pose_in(&mut x, a);
    }
    if a > 0 {
        start_at(&mut x, a);
    }
    retime(&mut x, &|q| (q >= a && q < b).then(|| q - a));
    x.duration = (b - a > 1).then_some(b - a);
    x
}

/// The instances of armature frame `f` (or its outline) brought to the pose at `offset`,
/// which is about to be its first.
fn start_at(f: &mut Frame, offset: u32) {
    let Some(old) = tree(f).cloned() else { return };
    let nodes = pose_nodes(&old);
    let Some(k) = poses(f).iter().position(|&p| p == offset) else {
        return;
    };
    let states = |k: usize| -> Vec<(f64, f64, f64)> {
        (nodes.iter())
            .map(|n| n.2.get(k).map_or((0.0, 0.0, 0.0), |s| (s.1, s.2, s.3)))
            .collect()
    };
    let (rest, st) = (forward(&nodes, &states(0)), states(k));
    if is_shape(f) {
        let at = forward(&nodes, &st);
        if let Some(t) = tree_mut(f) {
            crate::ik_shape::resave_outline(t, &old, &rest, &at);
        }
    } else {
        let base: Vec<f64> = rest.iter().map(|w| w.1).collect();
        first_pose_to_instances(f, &nodes, &base, &st);
    }
}

/// Armature frame `f` after its duration changed: poses past its end go, its last frame then
/// a pose; the frames worked out again.
pub(crate) fn settle(f: &mut Frame, fps: f64) {
    let d = f.duration();
    if poses(f).iter().any(|&p| p >= d) {
        let (mut x, index) = (part(f, 0, d), f.index);
        x.index = index;
        *f = x;
    }
    bake(f, fps);
}

/// Insert Keyframe, Convert to Keyframes at frame `offset` of armature frame `f`: a pose
/// there, unless there is one. Not worked out again.
pub(crate) fn pose_in(f: &mut Frame, offset: u32) {
    align(f);
    let _ = insert_pose_in(f, offset);
}

fn set_poses(f: &mut Frame, p: &[u32]) {
    let v = p.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    match f.extra.attrs.iter_mut().find(|(k, _)| k == "poseLocations") {
        Some(a) => a.1 = v,
        None => f.extra.attrs.push(("poseLocations".to_owned(), v)),
    }
}

/// `cmd` (a [`Command::SetLayers`] holding armature keyframe `frame`) with, for a shape
/// armature, its `ik container` symbol's frames bent to match.
fn with_shape(doc: &Document, frame: &crate::FramePath, cmd: Command) -> Command {
    let Command::SetLayers {
        layers: Some(layers),
        ..
    } = &cmd
    else {
        return cmd;
    };
    let Some(f) = layers
        .iter()
        .nth(frame.layer)
        .and_then(|l| l.frames.as_ref()?.iter().nth(frame.keyframe))
    else {
        return cmd;
    };
    match crate::ik_shape::shape_command(doc, f) {
        Some(Ok(c)) => Command::Batch(vec![cmd, c]),
        _ => cmd,
    }
}

/// Whether armature frame `f` bends a shape (its tree has an `<IKContour>`).
pub fn is_shape(f: &Frame) -> bool {
    tree(f).is_some_and(|t| t.child("IKContour").is_some())
}

/// The armature keyframe `frame` with `edit` applied to its frame and tree, then baked.
fn edit_poses(
    doc: &Document,
    frame: &crate::FramePath,
    edit: impl FnOnce(&mut Frame) -> Result<(), Error>,
) -> Result<Command, Error> {
    let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let f = layers
        .iter_mut()
        .nth(frame.layer)
        .and_then(|l| l.frames.as_mut()?.iter_mut().nth(frame.keyframe))
        .ok_or(Error::NoElement)?;
    align(f);
    edit(f)?;
    bake(f, doc.dom.frame_rate());
    let cmd = Command::SetLayers {
        timeline: frame.timeline.clone(),
        layers: Some(layers),
    };
    Ok(with_shape(doc, frame, cmd))
}

/// The timeline menu's Insert Pose, `offset` frames into armature keyframe `frame`: a pose holding
/// the armature as it is there (each node's state moved evenly between its neighbours, so nothing
/// moves; legacy 5.5 works the new pose out afresh, a fraction of a twip off this.fla`).
pub fn insert_pose(
    doc: &Document,
    frame: &crate::FramePath,
    offset: u32,
) -> Result<Command, Error> {
    edit_poses(doc, frame, |f| insert_pose_in(f, offset))
}

/// [`insert_pose`] on the frame itself.
fn insert_pose_in(f: &mut Frame, offset: u32) -> Result<(), Error> {
    {
        let mut p = poses(f);
        if p.contains(&offset) || offset >= f.duration() {
            return Err(Error::Unsupported);
        }
        let Some(idx) = f
            .extra
            .children
            .iter()
            .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
        else {
            return Err(Error::Unsupported);
        };
        let Node::Element(tree) = &mut f.extra.children[idx].1 else {
            return Err(Error::Unsupported);
        };
        let nodes = pose_nodes(tree);
        let now = states_at(&nodes, &pose_eases(tree), offset);
        // Which pose holds `offset`, and how far into it.
        let i = p.iter().rposition(|&q| q <= offset).unwrap_or(0);
        let into = offset - p[i];
        let split = |list: &mut Element, name: &str, new: Element| {
            let mut kids: Vec<usize> = list
                .children
                .iter()
                .enumerate()
                .filter(|(_, n)| matches!(n, Node::Element(e) if e.name == name))
                .map(|(k, _)| k)
                .collect();
            kids.truncate(i + 1);
            let Some(&at) = kids.get(i) else { return };
            if let Node::Element(s) = &mut list.children[at] {
                let d: u32 = s.attr("duration").and_then(|v| v.parse().ok()).unwrap_or(1);
                s.set_attr("duration", into.to_string());
                let mut new = new;
                new.set_attr("duration", d.saturating_sub(into).max(1).to_string());
                list.children.insert(at + 1, Node::Element(new));
            }
        };
        for (n, (name, parent, _)) in nodes.iter().enumerate() {
            let Some(node) = find_node(tree, name) else {
                continue;
            };
            let (x, y, a) = now[n];
            let mut s = el("State", &[("duration", "1".to_owned())]);
            if a != 0.0 {
                s.set_attr("angle", g15(a));
            }
            if x != 0.0 || parent.is_none() {
                s.set_attr("x", g15(x));
            }
            if y != 0.0 || parent.is_none() {
                s.set_attr("y", g15(y));
            }
            if let Some(states) = child_mut(node, "states") {
                split(states, "State", s);
            }
        }
        if let Some(states) = child_mut(tree, "states") {
            split(states, "IKState", Element::new("IKState"));
        }
        p.insert(i + 1, offset);
        set_poses(f, &p);
        Ok(())
    }
}

/// The timeline menu's Clear Pose on the pose `offset` frames into armature keyframe `frame` (not
/// the first): its frames join the pose before.
pub fn clear_pose(doc: &Document, frame: &crate::FramePath, offset: u32) -> Result<Command, Error> {
    edit_poses(doc, frame, |f| {
        let mut p = poses(f);
        let Some(i) = p.iter().position(|&q| q == offset).filter(|&i| i > 0) else {
            return Err(Error::Unsupported);
        };
        let Some(idx) = f
            .extra
            .children
            .iter()
            .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
        else {
            return Err(Error::Unsupported);
        };
        let Node::Element(tree) = &mut f.extra.children[idx].1 else {
            return Err(Error::Unsupported);
        };
        let merge = |list: &mut Element, name: &str| {
            let kids: Vec<usize> = list
                .children
                .iter()
                .enumerate()
                .filter(|(_, n)| matches!(n, Node::Element(e) if e.name == name))
                .map(|(k, _)| k)
                .collect();
            let (Some(&prev), Some(&gone)) = (kids.get(i - 1), kids.get(i)) else {
                return;
            };
            let dur = |n: &Node| match n {
                Node::Element(e) => e
                    .attr("duration")
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(1),
                _ => 0,
            };
            let total = dur(&list.children[prev]) + dur(&list.children[gone]);
            if let Node::Element(e) = &mut list.children[prev] {
                e.set_attr("duration", total.to_string());
            }
            list.children.remove(gone);
        };
        let names: Vec<String> = pose_nodes(tree).into_iter().map(|n| n.0).collect();
        for name in &names {
            if let Some(states) = find_node(tree, name).and_then(|n| child_mut(n, "states")) {
                merge(states, "State");
            }
        }
        if let Some(states) = child_mut(tree, "states") {
            merge(states, "IKState");
        }
        p.remove(i);
        set_poses(f, &p);
        Ok(())
    })
}

/// The instances of armature frame `f` moved to its new first pose `st` (each node's x, y,
/// angle, in `nodes`' order) from the one their matrices show, whose joint angles are
/// `base`: the first pose is also the instances' own matrices.
fn first_pose_to_instances(
    f: &mut Frame,
    nodes: &[(String, Option<usize>, States)],
    base: &[f64],
    st: &[(f64, f64, f64)],
) {
    let w = forward(nodes, st);
    for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
        let PageElement::SymbolInstance(s) = e else {
            continue;
        };
        let Some(i) = s
            .name
            .as_ref()
            .and_then(|n| nodes.iter().position(|x| &x.0 == n))
        else {
            continue;
        };
        let m = s.matrix.as_ref().and_then(|w| w.get()).map_or(
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            ide_model::geom::Matrix::values,
        );
        let p = s.transformation_point.as_ref().and_then(|w| w.get());
        let tp = (
            p.and_then(|p| p.x).unwrap_or(0.0),
            p.and_then(|p| p.y).unwrap_or(0.0),
        );
        let ((jx, jy), th) = w[i];
        let (sn, c) = (th - base[i]).sin_cos();
        let l = [
            c * m[0] - sn * m[1],
            sn * m[0] + c * m[1],
            c * m[2] - sn * m[3],
            sn * m[2] + c * m[3],
        ];
        let o = (
            jx / 20.0 - (l[0] * tp.0 + l[2] * tp.1),
            jy / 20.0 - (l[1] * tp.0 + l[3] * tp.1),
        );
        let fx = |v: f64| (v * 65536.0).round() / 65536.0;
        let tw = |v: f64| (v * 20.0).round() / 20.0;
        let mut mx = ide_model::geom::Matrix::default();
        (mx.a, mx.b, mx.c, mx.d, mx.tx, mx.ty) = (
            Some(fx(l[0])).filter(|v| *v != 1.0),
            Some(fx(l[1])).filter(|v| *v != 0.0),
            Some(fx(l[2])).filter(|v| *v != 0.0),
            Some(fx(l[3])).filter(|v| *v != 1.0),
            Some(tw(o.0)).filter(|v| *v != 0.0),
            Some(tw(o.1)).filter(|v| *v != 0.0),
        );
        s.matrix = Some(ide_model::node::Wrapped::new("matrix", mx));
    }
}

/// A pose on the pose clipboard (the armature span menu's Copy Pose and Cut Pose): each
/// node's state (name, x, y in twips, angle in radians).
#[derive(Debug, Clone, PartialEq)]
pub struct Pose(pub Vec<(String, f64, f64, f64)>);

/// Copy Pose: the pose `offset` frames into armature frame `f`; `None` off a pose (legacy 5.5 greys
/// Copy Pose and Cut Pose there).
pub fn copy_pose(f: &Frame, offset: u32) -> Option<Pose> {
    let pose = poses(f).iter().position(|&p| p == offset)?;
    let nodes = pose_nodes(tree(f)?);
    Some(Pose(
        nodes
            .into_iter()
            .filter_map(|(name, _, st)| st.get(pose).map(|s| (name, s.1, s.2, s.3)))
            .collect(),
    ))
}

/// Paste Pose: the pose `offset` frames into armature keyframe `frame` (a pose: legacy 5.5 greys
/// Paste Pose elsewhere) takes `clip`'s states, node by node by name; on the first pose the
/// instances move with it.
pub fn paste_pose(
    doc: &Document,
    frame: &crate::FramePath,
    offset: u32,
    clip: &Pose,
) -> Result<Command, Error> {
    edit_poses(doc, frame, |f| {
        let pose = poses(f)
            .iter()
            .position(|&p| p == offset)
            .ok_or(Error::Unsupported)?;
        let idx = f
            .extra
            .children
            .iter()
            .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
            .ok_or(Error::Unsupported)?;
        let Node::Element(tree) = &mut f.extra.children[idx].1 else {
            return Err(Error::Unsupported);
        };
        let nodes = pose_nodes(tree);
        if !clip.0.iter().any(|c| nodes.iter().any(|n| n.0 == c.0)) {
            return Err(Error::Unsupported);
        }
        let first = |nodes: &[(String, Option<usize>, States)]| -> Vec<(f64, f64, f64)> {
            nodes
                .iter()
                .map(|(_, _, s)| s.first().map_or((0.0, 0.0, 0.0), |s| (s.1, s.2, s.3)))
                .collect()
        };
        let base: Vec<f64> = forward(&nodes, &first(&nodes))
            .iter()
            .map(|w| w.1)
            .collect();
        for (name, parent, _) in &nodes {
            let Some(&(_, x, y, a)) = clip.0.iter().find(|c| &c.0 == name) else {
                continue;
            };
            let Some(Node::Element(s)) = find_node(tree, name)
                .and_then(|n| child_mut(n, "states"))
                .and_then(|ss| {
                    ss.children
                        .iter_mut()
                        .filter(|c| matches!(c, Node::Element(e) if e.name == "State"))
                        .nth(pose)
                })
            else {
                continue;
            };
            let root = parent.is_none();
            put(s, "angle", (a != 0.0).then(|| g15(a)), &["duration"]);
            put(
                s,
                "x",
                (x != 0.0 || root).then(|| g15(x)),
                &["duration", "angle"],
            );
            put(
                s,
                "y",
                (y != 0.0 || root).then(|| g15(y)),
                &["duration", "angle", "x"],
            );
        }
        if pose == 0 {
            let nodes = pose_nodes(tree);
            let st = first(&nodes);
            first_pose_to_instances(f, &nodes, &base, &st);
        }
        Ok(())
    })
}

/// A joint's rotation limits (radians, relative to its parent) from its node: `None` when it
/// turns freely; rotation off gives an empty range.
fn rotation_limits(n: &Element) -> Option<(f64, f64)> {
    if n.attr("rotationEnabled") == Some("false") {
        return Some((0.0, 0.0));
    }
    if n.attr("rotationConstrained") != Some("true") {
        return None;
    }
    let r = |k: &str| {
        let v: f64 = n.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let v = v.rem_euclid(std::f64::consts::TAU);
        if v > std::f64::consts::PI {
            v - std::f64::consts::TAU
        } else {
            v
        }
    };
    Some((r("rotationMin"), r("rotationMax")))
}

/// Each `ChildNode`'s joint (twips) and angle `offset` frames into armature frame `f`'s
/// span, in the tree's order.
pub fn joint_frames(f: &Frame, offset: u32) -> Vec<((f64, f64), f64)> {
    let Some(t) = tree(f) else {
        return Vec::new();
    };
    let nodes = pose_nodes(t);
    forward(&nodes, &states_at(&nodes, &pose_eases(t), offset))
}

/// Where a pose drag on a shape armature takes hold, `offset` frames into armature frame `f`'s
/// span, pressed at `p` (the timeline's pixels): the tail node of the bone nearest `p` (the bone
/// itself is what turns), and `p` in that node's frame there (pixels), as
/// [`drag_pose`] takes them. A bone reaches a tenth of its length about it, on the stage at any
/// zoom; a press out of every bone's reach takes hold of nothing. Beside the bone its own axis is
/// what follows the pointer, not the point pressed; behind its head, the point itself.
pub fn shape_grab(f: &Frame, offset: u32, p: (f64, f64)) -> Option<(String, (f64, f64))> {
    if !is_shape(f) {
        return None;
    }
    let nodes = pose_nodes(tree(f)?);
    let at = joint_frames(f, offset);
    let px = |k: usize| (at[k].0.0 / 20.0, at[k].0.1 / 20.0);
    // How far `p` is from the bone, how far along it (1 its tail), and its length.
    let near = |a: (f64, f64), b: (f64, f64)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx * dx + dy * dy;
        let along = if l < 1e-12 {
            0.0
        } else {
            ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l
        };
        let t = along.clamp(0.0, 1.0);
        let d = (a.0 + dx * t - p.0).hypot(a.1 + dy * t - p.1);
        (d, along, l.sqrt())
    };
    let (tail, head, (d, along, len)) = nodes
        .iter()
        .enumerate()
        .filter_map(|(k, n)| n.1.map(|h| (k, h, near(px(h), px(k)))))
        .min_by(|a, b| a.2.0.total_cmp(&b.2.0))?;
    if d > len / 10.0 {
        return None;
    }
    let p = if along > 0.0 {
        let (a, b) = (px(head), px(tail));
        (a.0 + (b.0 - a.0) * along, a.1 + (b.1 - a.1) * along)
    } else {
        p
    };
    let (j, th) = (px(tail), at[tail].1);
    let (sn, c) = th.sin_cos();
    let (dx, dy) = (p.0 - j.0, p.1 - j.1);
    Some((nodes[tail].0.clone(), (c * dx + sn * dy, -sn * dx + c * dy)))
}

/// What the stage marks on joint `index` of [`joints`]: a pin, and each constrained translation
/// range as a line (the timeline's pixels) along its parent's axis.
#[derive(Debug, Clone, PartialEq)]
pub struct JointMark {
    pub index: usize,
    pub pinned: bool,
    pub ranges: Vec<((f64, f64), (f64, f64))>,
}

/// The pins and translation ranges of armature frame `f` at `offset` frames into its span.
pub fn joint_marks(f: &Frame, offset: u32) -> Vec<JointMark> {
    let Some(t) = tree(f) else {
        return Vec::new();
    };
    let js = joints(f, offset);
    let nodes = pose_nodes(t);
    let st = states_at(&nodes, &pose_eases(t), offset);
    let w = forward(&nodes, &st);
    let mut out = Vec::new();
    for (i, j) in js.iter().enumerate() {
        let Some(n) = node_named(t, &j.node) else {
            continue;
        };
        let Some(k) = nodes.iter().position(|x| x.0 == j.node) else {
            continue;
        };
        let pinned = n.attr("locked") == Some("true");
        let pa = nodes[k].1.map_or(0.0, |p| w[p].1);
        let (sn, c) = pa.sin_cos();
        let first = nodes[k].2.first().map_or((0.0, 0.0), |s| (s.1, s.2));
        let mut ranges = Vec::new();
        for (ax, dir, now, at) in [
            ("x", (c, sn), st[k].0, first.0),
            ("y", (-sn, c), st[k].1, first.1),
        ] {
            let Some((lo, hi)) = translation_range(n, ax, at) else {
                continue;
            };
            if !lo.is_finite() || !hi.is_finite() {
                continue;
            }
            let (a, b) = ((lo - now) / 20.0, (hi - now) / 20.0);
            ranges.push((
                (j.at.0 + dir.0 * a, j.at.1 + dir.1 * a),
                (j.at.0 + dir.0 * b, j.at.1 + dir.1 * b),
            ));
        }
        if pinned || !ranges.is_empty() {
            out.push(JointMark {
                index: i,
                pinned,
                ranges,
            });
        }
    }
    out
}

/// The range (twips) a node's offset from its parent's joint may slide along `axis` (`x`,
/// `y`), `None` when it doesn't: unconstrained, or `…TranslationMin` / `Max` pixels about
/// `at`, its first pose's offset (what the range is measured from wasn't probed).
fn translation_range(n: &Element, axis: &str, at: f64) -> Option<(f64, f64)> {
    if n.attr(&format!("{axis}TranslationEnabled")) != Some("true") {
        return None;
    }
    if n.attr(&format!("{axis}TranslationConstrained")) != Some("true") {
        return Some((f64::NEG_INFINITY, f64::INFINITY));
    }
    let v = |k: &str| {
        n.attr(&format!("{axis}Translation{k}"))
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
            * 20.0
    };
    let (lo, hi) = (v("Min"), v("Max"));
    Some((at + lo.min(hi), at + hi.max(lo)))
}

/// The `ChildNode` named `name` (read-only).
fn node_named<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    if e.name == "ChildNode" && e.attr("name") == Some(name) {
        return Some(e);
    }
    e.elements().find_map(|c| node_named(c, name))
}

/// An instance's matrix and transformation point (its own pixels) by its name.
fn instance_of(f: &Frame, name: &str) -> Option<([f64; 6], (f64, f64))> {
    // A shape armature's node: its joint's frame at the first pose, the joint its origin.
    if is_shape(f) {
        let t = tree(f)?;
        let k = pose_nodes(t).iter().position(|n| n.0 == name)?;
        let ((x, y), a) = *joint_frames(f, 0).get(k)?;
        let (sn, c) = a.sin_cos();
        return Some(([c, sn, -sn, c, x / 20.0, y / 20.0], (0.0, 0.0)));
    }
    f.elements
        .iter()
        .flat_map(|l| l.iter())
        .find_map(|e| match e {
            PageElement::SymbolInstance(s) if s.name.as_deref() == Some(name) => {
                let m = s.matrix.as_ref().and_then(|w| w.get()).map_or(
                    [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                    ide_model::geom::Matrix::values,
                );
                let p = s.transformation_point.as_ref().and_then(|w| w.get());
                Some((
                    m,
                    (
                        p.and_then(|p| p.x).unwrap_or(0.0),
                        p.and_then(|p| p.y).unwrap_or(0.0),
                    ),
                ))
            }
            _ => None,
        })
}

/// Joint positions (twips) and total angles from each node's (x, y, angle) state.
fn forward(
    nodes: &[(String, Option<usize>, States)],
    st: &[(f64, f64, f64)],
) -> Vec<((f64, f64), f64)> {
    let mut out: Vec<((f64, f64), f64)> = Vec::with_capacity(st.len());
    for (i, (_, parent, _)) in nodes.iter().enumerate() {
        let (x, y, a) = st[i];
        out.push(match parent {
            None => ((x, y), a),
            Some(p) => {
                let ((px, py), pa) = out[*p];
                let (s, c) = pa.sin_cos();
                ((px + c * x - s * y, py + s * x + c * y), pa + a)
            }
        });
    }
    out
}

/// Dragging an armature's instance with the Selection tool: the point `grab` of instance `node`
/// (its own pixels) pulled to `target` (the timeline's pixels), `offset` frames into armature
/// keyframe `frame` (a pose is made there first when there is none, as legacy 5.5 does). The joints
/// from that instance's up to the root turn to bring the point there: cyclic coordinate descent,
/// the instance's own joint first, ten passes; at a branch joint only the dragged bone swings and
/// nothing above moves. Legacy 5.5 also works step by step as the pointer moves (a drag in small
/// steps turns mostly the last joint and reaches the point, as this does; its own solver isn't
/// known, so angles differ a little). The root joint stays put; a joint that doesn't rotate is
/// left, a constrained one kept within its limits. A joint with X / Y translation slides along its
/// parent's axes after it turns (within its range); a pinned joint and everything between it and
/// the root stay (legacy 5.5's slides fall a little short of the pointer on a long stretch, these
/// reach it).
pub fn drag_pose(
    doc: &Document,
    frame: &crate::FramePath,
    offset: u32,
    node: &str,
    grab: (f64, f64),
    target: (f64, f64),
) -> Result<Command, Error> {
    drag_pose_from(doc, frame, offset, node, grab, target, None)
}

/// [`drag_pose`] as one step of a drag that began with armature keyframe `start` (as it was at the
/// press): a shape's outline is saved bent from there to where the drag has brought it, as legacy
/// 5.5 saves it (one bend from the start, not one per pointer move, which would differ where points
/// follow several bones).
pub fn drag_pose_from(
    doc: &Document,
    frame: &crate::FramePath,
    offset: u32,
    node: &str,
    grab: (f64, f64),
    target: (f64, f64),
    start: Option<&Frame>,
) -> Result<Command, Error> {
    drag_pose_with(doc, frame, offset, node, grab, target, start, false)
}

/// [`drag_pose_from`], or with `single` (Shift held) one joint turning alone, as legacy 5.5 turns
/// it: an instance's own joint when bones leave it, else (an end of the armature) its parent's;
/// everything below that joint turns with it as one piece, by the pointer's angle about the joint.
/// On a shape the grabbed bone turns alone.
#[allow(clippy::too_many_arguments)]
pub fn drag_pose_with(
    doc: &Document,
    frame: &crate::FramePath,
    offset: u32,
    node: &str,
    grab: (f64, f64),
    target: (f64, f64),
    start: Option<&Frame>,
    single: bool,
) -> Result<Command, Error> {
    edit_poses(doc, frame, |f| {
        if !poses(f).contains(&offset) {
            insert_pose_in(f, offset)?;
        }
        let pose = poses(f)
            .iter()
            .position(|&p| p == offset)
            .ok_or(Error::Unsupported)?;
        let idx = f
            .extra
            .children
            .iter()
            .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "IKTree"))
            .ok_or(Error::Unsupported)?;
        let Node::Element(tree) = &f.extra.children[idx].1 else {
            return Err(Error::Unsupported);
        };
        let nodes = pose_nodes(tree);
        let me = nodes
            .iter()
            .position(|n| n.0 == node)
            .ok_or(Error::Unsupported)?;
        let (m, tp) = instance_of(f, node).ok_or(Error::Unsupported)?;
        // A shape's outline is saved bent to the first pose: kept so when that pose moves.
        let shape_start = if is_shape(f) && pose == 0 {
            let from = start.unwrap_or(f);
            crate::ik::tree(from).map(|t| (t.clone(), joint_frames(from, 0)))
        } else {
            None
        };
        // The grabbed point from the instance's joint, in its first pose's frame (twips).
        let (gx, gy) = (grab.0 - tp.0, grab.1 - tp.1);
        let v = (
            (m[0] * gx + m[2] * gy) * 20.0,
            (m[1] * gx + m[3] * gy) * 20.0,
        );
        let mut st: Vec<(f64, f64, f64)> = nodes
            .iter()
            .map(|(_, _, s)| s.get(pose).map_or((0.0, 0.0, 0.0), |s| (s.1, s.2, s.3)))
            .collect();
        // The first pose's angle of this instance is its matrix's.
        let base: Vec<f64> = forward(
            &nodes,
            &nodes
                .iter()
                .map(|(_, _, s)| s.first().map_or((0.0, 0.0, 0.0), |s| (s.1, s.2, s.3)))
                .collect::<Vec<_>>(),
        )
        .iter()
        .map(|w| w.1)
        .collect();
        let effector = |w: &[((f64, f64), f64)]| {
            let ((jx, jy), th) = w[me];
            let (s, c) = (th - base[me]).sin_cos();
            (jx + c * v.0 - s * v.1, jy + s * v.0 + c * v.1)
        };
        // The walk up from the grabbed joint: an instance's own joint turns first (a shape's
        // grabbed node is the bone's tail: nothing of its own turns); then each bone up: its head
        // joint turns while that joint starts no other bone, else (a branch) the bone alone swings
        // about it, the tail's offset and angle turning together, and nothing above moves.
        #[derive(Clone, Copy)]
        enum Step {
            Turn(usize),
            Swing(usize, usize),
        }
        let kids = |h: usize| nodes.iter().filter(|n| n.1 == Some(h)).count();
        let mut chain = Vec::new();
        if single && !is_shape(f) {
            let pivot = if kids(me) > 0 {
                me
            } else {
                nodes[me].1.unwrap_or(me)
            };
            chain.push(Step::Turn(pivot));
        } else if !is_shape(f) {
            chain.push(Step::Turn(me));
        }
        // Shift: on an instance armature that one joint only, on a shape the grabbed bone.
        let walk = !single || is_shape(f);
        let mut c = me;
        while walk && let Some(h) = nodes[c].1 {
            if kids(h) > 1 {
                chain.push(Step::Swing(c, h));
                break;
            }
            chain.push(Step::Turn(h));
            if single {
                break;
            }
            c = h;
        }
        let mut swung = vec![false; nodes.len()];
        let mut limits: Vec<Option<(f64, f64)>> = nodes
            .iter()
            .map(|(name, ..)| node_named(tree, name).and_then(rotation_limits))
            .collect();
        // Translation ranges (twips) of each node's offset from its parent's joint.
        let mut slides: Vec<[Option<(f64, f64)>; 2]> = nodes
            .iter()
            .map(|(name, _, s)| {
                let first = s.first().map_or((0.0, 0.0), |s| (s.1, s.2));
                node_named(tree, name).map_or([None, None], |n| {
                    [("x", first.0), ("y", first.1)].map(|(ax, at)| translation_range(n, ax, at))
                })
            })
            .collect();
        // A pinned joint stays where it is: nothing between it and the root moves, and it doesn't
        // slide.
        for (i, (name, ..)) in nodes.iter().enumerate() {
            if node_named(tree, name).and_then(|n| n.attr("locked")) != Some("true") {
                continue;
            }
            slides[i] = [None, None];
            let mut up = nodes[i].1;
            while let Some(p) = up {
                limits[p] = Some((st[p].2, st[p].2));
                slides[p] = [None, None];
                up = nodes[p].1;
            }
        }
        let t = (target.0 * 20.0, target.1 * 20.0);
        let pi = std::f64::consts::PI;
        for _ in 0..10 {
            for &step in &chain {
                let j = match step {
                    Step::Turn(j) => j,
                    Step::Swing(c, h) => {
                        // The bone's turn is its head joint's: none when it doesn't rotate.
                        if matches!(limits[h], Some((lo, hi)) if lo == hi) {
                            continue;
                        }
                        let w = forward(&nodes, &st);
                        let e = effector(&w);
                        let (o, _) = w[h];
                        if (e.0 - o.0).hypot(e.1 - o.1) >= 1e-6 {
                            let d = ((t.1 - o.1).atan2(t.0 - o.0) - (e.1 - o.1).atan2(e.0 - o.0)
                                + pi)
                                .rem_euclid(2.0 * pi)
                                - pi;
                            let (sn, cs) = d.sin_cos();
                            let (x, y) = (st[c].0, st[c].1);
                            st[c] = (cs * x - sn * y, sn * x + cs * y, st[c].2 + d);
                            swung[c] = true;
                        }
                        continue;
                    }
                };
                let w = forward(&nodes, &st);
                let e = effector(&w);
                let (o, _) = w[j];
                if (e.0 - o.0).hypot(e.1 - o.1) >= 1e-6 {
                    let d = ((t.1 - o.1).atan2(t.0 - o.0) - (e.1 - o.1).atan2(e.0 - o.0) + pi)
                        .rem_euclid(2.0 * pi)
                        - pi;
                    let mut a = st[j].2 + d;
                    if let Some((lo, hi)) = limits[j] {
                        a = a.clamp(lo.min(hi), hi.max(lo));
                    }
                    st[j].2 = a;
                }
                // Then the joint slides along its parent's axes towards the point.
                if slides[j].iter().any(Option::is_some) {
                    let w = forward(&nodes, &st);
                    let e = effector(&w);
                    let pa = nodes[j].1.map_or(0.0, |p| w[p].1);
                    let (sn, c) = pa.sin_cos();
                    let (dx, dy) = (t.0 - e.0, t.1 - e.1);
                    let along = [c * dx + sn * dy, -sn * dx + c * dy];
                    for (k, r) in slides[j].iter().enumerate() {
                        let Some((lo, hi)) = r else { continue };
                        let v = if k == 0 { &mut st[j].0 } else { &mut st[j].1 };
                        *v = (*v + along[k]).clamp(*lo, *hi);
                    }
                }
            }
        }
        // The new angles into the pose's states.
        let Node::Element(tree) = &mut f.extra.children[idx].1 else {
            return Err(Error::Unsupported);
        };
        for (i, (name, ..)) in nodes.iter().enumerate() {
            let Some(states) = find_node(tree, name).and_then(|n| child_mut(n, "states")) else {
                continue;
            };
            let Some(Node::Element(s)) = states
                .children
                .iter_mut()
                .filter(|c| matches!(c, Node::Element(e) if e.name == "State"))
                .nth(pose)
            else {
                continue;
            };
            put(
                s,
                "angle",
                (st[i].2 != 0.0).then(|| g15(st[i].2)),
                &["duration"],
            );
            // Slid or swung joints: their offsets (the root's are always written).
            if slides[i].iter().any(Option::is_some) || swung[i] {
                let root = nodes[i].1.is_none();
                let (x, y) = (st[i].0, st[i].1);
                put(
                    s,
                    "x",
                    (x != 0.0 || root).then(|| g15(x)),
                    &["duration", "angle"],
                );
                put(
                    s,
                    "y",
                    (y != 0.0 || root).then(|| g15(y)),
                    &["duration", "angle", "x"],
                );
            }
        }
        // The first pose is also the instances' own matrices.
        if pose == 0 {
            first_pose_to_instances(f, &nodes, &base, &st);
        }
        if let Some((from, rest)) = shape_start {
            let at = joint_frames(f, 0);
            if let Some(Node::Element(tree)) = f.extra.children.get_mut(idx).map(|c| &mut c.1) {
                crate::ik_shape::resave_outline(tree, &from, &rest, &at);
            }
        }
        Ok(())
    })
}
