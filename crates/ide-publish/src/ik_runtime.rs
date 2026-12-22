//! Runtime armatures (`<IKTree exportType="runtime">`): the `<BridgeTree>` description a published
//! movie hands to the runtime IK library (`fl.ik.IKManager.loadXMLFromStringForArmature`), as
//! legacy 5.5 writes it (`ik5`, `p1r`, `p2r`, `p3r`, `c2s`), and the set-up method's name. Shape
//! armatures get a `<ShapeTree>` instead (their nodes, outline, fill, stroke and point bindings).
//!
//! One `<symbolNode>` per `ChildNode`, nested as they are, its attributes in byte order (as legacy
//! 5.5's): the joint's settings from the node itself (joint settings live on a bone's head node,
//! springs on its tail, both the same node as in the XFL), its instance's transformation point and
//! its one state in pixels. Legacy 5.5 was seen to write the x translation's limits, Wire and
//! Line, and the ease types "dual quintic" and "simple quadratic".

use ide_model::PageElement;
use ide_model::timeline::{Frame, Layer, Timeline};
use ide_xfl::xml::{Element, Node};

/// A runtime armature on an armature layer's keyframe: its set-up method's name and its XML.
pub(crate) struct RuntimeArmature {
    pub method: String,
    pub xml: String,
    /// The root instance's name.
    pub root: String,
    /// The armature span's first frame (0-based) and its length.
    pub index: u32,
    pub duration: u32,
}

/// The keyframe's `<IKTree>`, when it is a runtime armature's.
fn runtime_tree(f: &Frame) -> Option<&Element> {
    f.extra.children.iter().find_map(|(_, n)| match n {
        Node::Element(e) if e.name == "IKTree" && e.attr("exportType") == Some("runtime") => {
            Some(e)
        }
        _ => None,
    })
}

/// `%f`, as legacy 5.5 prints numbers.
fn f6(v: f64) -> String {
    format!("{v:.6}")
}

/// A number as written in the XFL (no trailing zeros).
fn plain(v: f64) -> String {
    let s = format!("{v}");
    s.strip_suffix(".0").map_or(s.clone(), str::to_owned)
}

fn xml_attr(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn num(e: &Element, k: &str, otherwise: f64) -> f64 {
    e.attr(k).and_then(|v| v.parse().ok()).unwrap_or(otherwise)
}

/// A boolean attribute as written, `false` when absent.
fn fl_of(e: &Element, k: &str) -> String {
    e.attr(k).unwrap_or("false").to_owned()
}

fn flag(e: &Element, k: &str) -> bool {
    e.attr(k) == Some("true")
}

/// Child elements named `name`.
fn children<'a>(e: &'a Element, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
    e.elements().filter(move |c| c.name == name)
}

/// The tree's root `ChildNode` (`IKTree` → `IKNode` → `childNodes` → `ChildNode`).
fn root_node(tree: &Element) -> Option<&Element> {
    let ik = children(tree, "IKNode").next()?;
    children(ik.child("childNodes")?, "ChildNode").next()
}

/// An ease type's number in `<state easeType>`.
fn ease_type(name: Option<&str>) -> u32 {
    let Some(n) = name else { return 0 };
    let degree = ["quadratic", "cubic", "quartic", "quintic"]
        .iter()
        .position(|d| n.ends_with(d))
        .map_or(1, |i| i as u32 + 1);
    if n.starts_with("dual") {
        degree + 4
    } else {
        degree
    }
}

/// The classes of the bitmaps runtime shape armatures fill with, by library path.
pub(crate) type BitmapClasses = std::collections::HashMap<String, String>;

/// The library paths of the bitmaps the runtime shape armatures on `layer` fill with, in the
/// order met.
pub(crate) fn bitmap_fills(layer: &Layer) -> Vec<String> {
    fn walk(c: &Element, out: &mut Vec<String>) {
        for e in c.elements() {
            match e.name.as_str() {
                "BitmapFill" => {
                    if let Some(p) = e.attr("bitmapPath")
                        && !out.iter().any(|o| o == p)
                    {
                        out.push(p.to_owned());
                    }
                }
                "IKContainedContour" => walk(e, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    if layer.layer_type.as_deref() == Some("guide") {
        return out;
    }
    for f in layer.frames.iter().flat_map(|l| l.iter()) {
        if let Some(c) = runtime_tree(f).and_then(|t| t.child("IKContour")) {
            walk(c, &mut out);
        }
    }
    out
}

/// The class legacy 5.5 makes for a bitmap a runtime shape armature fills with when the bitmap has
/// no linkage class: `<package>._<n><name>`, `n` counting the movie's exports in the session (0 for
/// the first: SplashCraft's), the name its library name's leaf up to the first character that can't
/// be in a name, spaces left out, `_` before a leading digit (`chk.png` → `_0chk`, `9 a-b.c d.png`
/// → `_1_9a`).
pub(crate) fn bitmap_class(pkg: &str, n: usize, path: &str) -> String {
    let leaf = path.rsplit('/').next().unwrap_or(path);
    let mut name: String = leaf
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ' ')
        .filter(|c| *c != ' ')
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    format!("{pkg}._{n}{name}")
}

/// A runtime armature as a timeline's class has it: on one of its layers, or in a graphic
/// there.
pub(crate) struct Held<'d> {
    /// The timeline's layer it is on or its graphic is on.
    pub at: usize,
    /// The armature's own layer and keyframe.
    layer: &'d Layer,
    pub frame: &'d Frame,
    /// The timeline's frames it shows on.
    frames: std::collections::BTreeSet<u32>,
}

/// The runtime armatures timeline `t`'s class sets up: those on its layers, and those in the
/// graphics on them, in graphics too (`lookup`: a symbol's timeline), each once whatever the number
/// of instances. None on guide layers and none in buttons.
pub(crate) fn held<'d>(
    t: &'d Timeline,
    lookup: &dyn Fn(&str) -> Option<&'d Timeline>,
) -> Vec<Held<'d>> {
    held_in(t, lookup, &mut Default::default(), 0)
}

type Seen<'d> = std::collections::HashMap<String, std::rc::Rc<Vec<Held<'d>>>>;

fn held_in<'d>(
    t: &'d Timeline,
    lookup: &dyn Fn(&str) -> Option<&'d Timeline>,
    seen: &mut Seen<'d>,
    deep: u32,
) -> Vec<Held<'d>> {
    let mut out: Vec<Held<'d>> = Vec::new();
    for (at, layer) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
        if matches!(layer.layer_type.as_deref(), Some("guide" | "folder")) {
            continue;
        }
        for f in layer.frames.iter().flat_map(|l| l.iter()) {
            let start = f.index.unwrap_or(0);
            if runtime_tree(f).is_some() {
                out.push(Held {
                    at,
                    layer,
                    frame: f,
                    frames: (start..start + f.duration()).collect(),
                });
                continue;
            }
            for e in crate::parts(f) {
                let PageElement::SymbolInstance(i) = e else {
                    continue;
                };
                if i.symbol_type.as_deref() != Some("graphic") || deep > 64 {
                    continue;
                }
                let name = i.library_item_name.clone().unwrap_or_default();
                let Some(inner) = lookup(&name) else {
                    continue;
                };
                let inside = match seen.get(&name) {
                    Some(h) => std::rc::Rc::clone(h),
                    None => {
                        let h = std::rc::Rc::new(held_in(inner, lookup, seen, deep + 1));
                        seen.insert(name, std::rc::Rc::clone(&h));
                        h
                    }
                };
                for h in inside.iter() {
                    let frames = (0..f.duration())
                        .filter(|&o| h.frames.contains(&crate::three_d::shown(i, o, inner)))
                        .map(|o| start + o);
                    match out.iter_mut().find(|x| std::ptr::eq(x.frame, h.frame)) {
                        Some(x) => x.frames.extend(frames),
                        None => out.push(Held {
                            at,
                            layer: h.layer,
                            frame: h.frame,
                            frames: frames.collect(),
                        }),
                    }
                }
            }
        }
    }
    out.retain(|h| !h.frames.is_empty());
    out
}

impl Held<'_> {
    /// The first frame it shows on.
    pub fn first(&self) -> u32 {
        self.frames.first().copied().unwrap_or(0)
    }

    /// Its set-up by the class of timeline `scene`, for the first run of frames it shows on (legacy
    /// 5.5's: frames after a gap aren't covered). `bitmaps`: the classes of the bitmaps shapes fill
    /// with.
    pub fn setup(&self, scene: &str, bitmaps: &BitmapClasses) -> Option<RuntimeArmature> {
        let tree = runtime_tree(self.frame)?;
        let root = root_node(tree)?;
        let index = *self.frames.first()?;
        let run = (index..).take_while(|f| self.frames.contains(f)).count() as u32;
        let root_name = root.attr("name").unwrap_or("");
        let layer_name = self.layer.name.clone().unwrap_or_default();
        Some(RuntimeArmature {
            root: root_name.to_owned(),
            index,
            duration: run,
            method: format!(
                "__setIK_{root_name}_{}_{}_{index}",
                scene.replace(' ', ""),
                layer_name.replace(' ', ""),
            ),
            xml: bridge_tree(self.layer, self.frame, tree, root, bitmaps),
        })
    }
}

fn bridge_tree(
    layer: &Layer,
    f: &Frame,
    tree: &Element,
    root: &Element,
    bitmaps: &BitmapClasses,
) -> String {
    let tree_name = tree.attr("treeName").unwrap_or("");
    let root_name = root.attr("name").unwrap_or("");
    let color = layer
        .color
        .clone()
        .unwrap_or_else(|| "#000000".into())
        .to_lowercase();
    let style = match tree.attr("displayStyle") {
        Some("line") => 2,
        Some("wire") => 0,
        _ => 1,
    };
    let state = tree
        .child("states")
        .and_then(|s| children(s, "IKState").next());
    let (ease_value, ease) = state.map_or((0.0, 0), |s| {
        (num(s, "easeValue", 0.0), ease_type(s.attr("easeType")))
    });
    let states = format!(
        "<_ikTreeStates startFrame=\"{}\"><state duration=\"1\" easeIn=\"0\" easeOut=\"0\" easeType=\"{ease}\" easeValue=\"{}\" index=\"0\" name=\"state\"/></_ikTreeStates>",
        f.index.unwrap_or(0),
        f6(ease_value),
    );
    if let Some(contour) = tree.child("IKContour") {
        let mut s = format!(
            "<BridgeTree color=\"{}\" displayStyle=\"{style}\" name=\"{}\"><BridgeNodes><BridgeNode subTreeName=\"{}\" subTreeType=\"shape\"><ShapeTree instanceName=\"{}\" name=\"{}\" springsEnabled=\"{}\">",
            xml_attr(&color),
            xml_attr(layer.name.as_deref().unwrap_or("")),
            xml_attr(tree_name),
            xml_attr(root_name),
            xml_attr(tree_name),
            tree.attr("physicsEnabled") == Some("true"),
        );
        let at = matrix_of(contour.child("matrix").and_then(|m| m.child("Matrix")));
        shape_node(root, at, &mut 0, &mut s);
        s.push_str(&states);
        shape_contour(contour, tree_name, bitmaps, &mut 0, &mut s);
        connections(tree, &mut s);
        s.push_str("</ShapeTree></BridgeNode></BridgeNodes></BridgeTree>");
        return s;
    }
    let mut s = format!(
        "<BridgeTree color=\"{}\" displayStyle=\"{style}\" name=\"{}\"><BridgeNodes><BridgeNode subTreeName=\"{}\" subTreeType=\"symbol\"><SymbolTree name=\"{}\" rootInstanceName=\"{}\" rootName=\"{}\" springsEnabled=\"{}\"><_ikTreeStates startFrame=\"{}\"><state duration=\"1\" easeIn=\"0\" easeOut=\"0\" easeType=\"{ease}\" easeValue=\"{}\" index=\"0\" name=\"state\"/></_ikTreeStates>",
        xml_attr(&color),
        xml_attr(layer.name.as_deref().unwrap_or("")),
        xml_attr(tree_name),
        xml_attr(tree_name),
        xml_attr(root_name),
        xml_attr(root_name),
        tree.attr("physicsEnabled") == Some("true"),
        f.index.unwrap_or(0),
        f6(ease_value),
    );
    symbol_node(f, tree_name, root, None, &mut s);
    s.push_str("</SymbolTree></BridgeNode></BridgeNodes></BridgeTree>");
    s
}

/// The instance named `name` on the keyframe: its transformation point (pixels).
fn transformation_point(f: &Frame, name: &str) -> (f64, f64) {
    f.elements
        .iter()
        .flat_map(|l| l.iter())
        .find_map(|e| match e {
            PageElement::SymbolInstance(i) if i.name.as_deref() == Some(name) => {
                let p = i.transformation_point.as_ref().and_then(|w| w.get());
                Some((
                    p.and_then(|p| p.x).unwrap_or(0.0),
                    p.and_then(|p| p.y).unwrap_or(0.0),
                ))
            }
            _ => None,
        })
        .unwrap_or((0.0, 0.0))
}

/// A node's joint settings as `<symbolNode>` and `<shapeNode>` attributes: `ikBoneName`,
/// `motionConstraints`, `rotation`, `speed`, the spring and the constraints set.
fn joint_attrs(n: &Element) -> Vec<(&'static str, String)> {
    let rot = !matches!(n.attr("rotationEnabled"), Some("false"));
    let rot_c = flag(n, "rotationConstrained");
    let (xt, yt) = (
        flag(n, "xTranslationEnabled"),
        flag(n, "yTranslationEnabled"),
    );
    let (xc, yc) = (
        flag(n, "xTranslationConstrained"),
        flag(n, "yTranslationConstrained"),
    );
    let lim = |k: &str| num(n, k, 0.0);
    let speed = num(n, "speed", 1.0);
    let motion = format!(
        "motionType=rotation,rotEnabled={rot},rotConstrained={rot_c},rotMin={},rotMax={},motionType=xtrans,xtransEnabled={xt},xtransConstrained={xc},xtransMin={},xtransMax={},motionType=ytrans,ytransEnabled={yt},ytransConstrained={yc},ytransMin={},ytransMax={},speed={}",
        f6(lim("rotationMin")),
        f6(lim("rotationMax")),
        f6(lim("xTranslationMin")),
        f6(lim("xTranslationMax")),
        f6(lim("yTranslationMin")),
        f6(lim("yTranslationMax")),
        f6(speed),
    );
    let mut attrs: Vec<(&str, String)> = vec![
        ("ikBoneName", n.attr("boneName").unwrap_or("").to_owned()),
        ("motionConstraints", motion),
        ("speed", f6(speed)),
        ("springDamping", plain(num(n, "dampingValue", 0.0))),
        ("springStrength", plain(num(n, "springStrength", 0.0))),
    ];
    // Left out when the joint doesn't turn.
    if rot {
        attrs.push(("rotation", "true".into()));
    }
    if rot_c {
        attrs.push(("rotationconstrained", "true".into()));
        attrs.push(("rotminval", f6(lim("rotationMin"))));
        attrs.push(("rotmaxval", f6(lim("rotationMax"))));
    }
    if xt {
        attrs.push(("xtrans", "true".into()));
    }
    if xc {
        attrs.push(("xconstrained", "true".into()));
        attrs.push(("xminval", f6(lim("xTranslationMin"))));
        attrs.push(("xmaxval", f6(lim("xTranslationMax"))));
    }
    if yt {
        attrs.push(("ytrans", "true".into()));
    }
    if yc {
        attrs.push(("yconstrained", "true".into()));
        attrs.push(("yminval", f6(lim("yTranslationMin"))));
        attrs.push(("ymaxval", f6(lim("yTranslationMax"))));
    }
    attrs
}

/// A node's one state: offset (the root's place) and angle, in pixels and radians.
fn push_state(n: &Element, out: &mut String) {
    let st = n.child("states").and_then(|s| children(s, "State").next());
    let g = |k: &str| st.map_or(0.0, |s| num(s, k, 0.0));
    out.push_str(&format!(
        "<states><state angle=\"{}\" index=\"0\" x=\"{}\" xRel=\"{}\" y=\"{}\" yRel=\"{}\"/></states>",
        f6(g("angle")),
        f6(g("x") / 20.0),
        f6(g("xRel") / 20.0),
        f6(g("y") / 20.0),
        f6(g("yRel") / 20.0),
    ));
}

/// The attributes as legacy 5.5 writes them: in byte order.
fn push_attrs(out: &mut String, mut attrs: Vec<(&str, String)>) {
    attrs.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    for (k, v) in &attrs {
        out.push_str(&format!(" {k}=\"{}\"", xml_attr(v)));
    }
}

fn symbol_node(f: &Frame, tree_name: &str, n: &Element, parent: Option<&str>, out: &mut String) {
    let name = n.attr("name").unwrap_or("");
    let kids: Vec<&Element> = n
        .child("childNodes")
        .map(|c| children(c, "ChildNode").collect())
        .unwrap_or_default();
    let kid_names = kids
        .iter()
        .map(|k| k.attr("name").unwrap_or(""))
        .collect::<Vec<_>>()
        .join(",");
    let tp = transformation_point(f, name);
    let mut attrs = joint_attrs(n);
    attrs.extend([
        ("ikNode", name.to_owned()),
        ("ikTreeName", tree_name.to_owned()),
        ("instanceName", name.to_owned()),
        ("xformPtX", f6(tp.0)),
        ("xformPtY", f6(tp.1)),
    ]);
    if !kids.is_empty() {
        attrs.push(("childInstances", kid_names.clone()));
        attrs.push(("ikNode_children", kid_names));
    }
    if let Some(p) = parent {
        attrs.push(("ikNode_parent", p.to_owned()));
        attrs.push(("parentInstanceName", p.to_owned()));
    }
    out.push_str("<symbolNode");
    push_attrs(out, attrs);
    out.push('>');
    push_state(n, out);
    for k in kids {
        symbol_node(f, tree_name, k, Some(name), out);
    }
    out.push_str("</symbolNode>");
}

/// An XFL `<Matrix>` as (a, b, c, d, tx, ty).
fn matrix_of(m: Option<&Element>) -> [f64; 6] {
    m.map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| {
        [
            num(m, "a", 1.0),
            num(m, "b", 0.0),
            num(m, "c", 0.0),
            num(m, "d", 1.0),
            num(m, "tx", 0.0),
            num(m, "ty", 0.0),
        ]
    })
}

fn push_matrix(m: [f64; 6], out: &mut String) {
    out.push_str(&format!(
        "<Matrix a=\"{}\" b=\"{}\" c=\"{}\" d=\"{}\" tx=\"{}\" ty=\"{}\"/>",
        f6(m[0]),
        f6(m[1]),
        f6(m[2]),
        f6(m[3]),
        f6(m[4]),
        f6(m[5])
    ));
}

/// A shape armature's node: its joint settings, `buildID` (its number in document order),
/// `xPt`/`yPt` (its joint in its parent joint's saved frame, the root's from the outline's centre,
/// in whole twips), its state and its saved frame (`<worldMatrix>`).
fn shape_node(n: &Element, parent: [f64; 6], id: &mut u32, out: &mut String) {
    let world = matrix_of(n.child("worldMatrix").and_then(|m| m.child("Matrix")));
    let (dx, dy) = (world[4] - parent[4], world[5] - parent[5]);
    // The parent frame's axes are its matrix's columns (a, b) and (c, d).
    // In whole twips (`r1g`).
    let twip = |v: f64| (v * 20.0).round() / 20.0;
    let pt = (
        twip(dx * parent[0] + dy * parent[1]),
        twip(dx * parent[2] + dy * parent[3]),
    );
    let mut attrs = joint_attrs(n);
    attrs.extend([
        ("buildID", id.to_string()),
        ("name", n.attr("name").unwrap_or("").to_owned()),
        ("xPt", f6(pt.0)),
        ("yPt", f6(pt.1)),
    ]);
    *id += 1;
    out.push_str("<shapeNode");
    push_attrs(out, attrs);
    out.push('>');
    push_state(n, out);
    push_matrix(world, out);
    if let Some(c) = n.child("childNodes") {
        for k in children(c, "ChildNode") {
            shape_node(k, world, id, out);
        }
    }
    out.push_str("</shapeNode>");
}

/// A colour as legacy 5.5 writes it: `#rrggbb`, `aa` added when not opaque.
fn color_of(c: Option<&Element>) -> String {
    let Some(c) = c else {
        return "#00000000".into();
    };
    let rgb = c.attr("color").unwrap_or("#000000").to_lowercase();
    let alpha = num(c, "alpha", 1.0);
    if alpha < 1.0 {
        format!("{rgb}{:02x}", (alpha * 255.0).round() as u8)
    } else {
        rgb
    }
}

/// A number of the outline's data: pixels, as short as they print.
fn short(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    if v == 0.0 { "0".into() } else { format!("{v}") }
}

/// A made-up contour `id` (legacy 5.5's look like addresses).
fn contour_id(tree_name: &str, k: u32) -> String {
    let mut h: u32 = 2_166_136_261;
    for b in tree_name.bytes().chain(k.to_le_bytes()) {
        h = (h ^ u32::from(b)).wrapping_mul(16_777_619);
    }
    f6(f64::from(h % 900_000_000 + 100_000_000))
}

/// `<IKContour>` / `<IKContainedContour>` as a `<Contour>`: its data points (anchor,
/// control, control, anchor, … in pixels about its centre), fill, stroke and bounds, its
/// contained contours (holes) inside it. Gradients are written as seen once
/// (`colorArray` "0,#rrggbb" and `posArray` "0,0" per entry: unexplained).
fn shape_contour(
    c: &Element,
    tree_name: &str,
    bitmaps: &BitmapClasses,
    k: &mut u32,
    out: &mut String,
) {
    let data = c
        .child("dataPoints")
        .map(|d| {
            children(d, "DataPoint")
                .filter_map(|p| {
                    let (x, y) = p.attr("integerPoint")?.split_once(',')?;
                    let x = ide_command::ik_shape::coord(x)? / 20.0;
                    let y = ide_command::ik_shape::coord(y)? / 20.0;
                    Some(format!("{},{}", short(x), short(y)))
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    let fl = |a: &str| c.attr(a).unwrap_or("false").to_owned();
    // The fill: the element that isn't the stroke or the data.
    let fill = c.elements().find(|e| {
        !e.name.ends_with("Stroke")
            && !matches!(
                e.name.as_str(),
                "dataPoints" | "matrix" | "IKContainedContour"
            )
    });
    // A bitmap fill's class, for the runtime to make the bitmap with (`className` on the contour).
    let class = fill
        .filter(|g| g.name == "BitmapFill")
        .and_then(|g| g.attr("bitmapPath"))
        .and_then(|p| bitmaps.get(p));
    out.push_str("<Contour");
    let mut attrs: Vec<(&str, String)> = class
        .map(|c| ("className", c.clone()))
        .into_iter()
        .collect();
    attrs.extend([
        ("closed", "true".into()),
        ("data", data),
        ("fillSelected", fl("fillSelected")),
        ("id", contour_id(tree_name, *k)),
        ("interior", c.attr("interior").unwrap_or("true").to_owned()),
        ("strokeFullySelected", fl("strokeFullySelected")),
        ("strokeHasSelection", fl("strokeHasSelection")),
    ]);
    push_attrs(out, attrs);
    *k += 1;
    out.push('>');
    let mut attrs: Vec<(&str, String)> = Vec::new();
    let mut m = [0.0; 6];
    match fill {
        Some(g) if g.name.ends_with("Gradient") => {
            let entries: Vec<&Element> = children(g, "GradientEntry").collect();
            attrs.push(("color", "#00000000".into()));
            attrs.push((
                "colorArray",
                entries
                    .iter()
                    .map(|e| format!("0,{}", color_of(Some(e))))
                    .collect::<Vec<_>>()
                    .join(","),
            ));
            attrs.push(("focalPoint", f6(num(g, "focalPointRatio", 0.0))));
            attrs.push((
                "linearRGB",
                (g.attr("interpolationMethod") == Some("linearRGB")).to_string(),
            ));
            attrs.push((
                "overflow",
                match g.attr("spreadMethod") {
                    Some("reflect") => "Reflect",
                    Some("repeat") => "Repeat",
                    _ => "Extend",
                }
                .into(),
            ));
            attrs.push(("posArray", vec!["0,0"; entries.len()].join(",")));
            attrs.push((
                "style",
                if g.name == "RadialGradient" {
                    "radialGradient"
                } else {
                    "linearGradient"
                }
                .into(),
            ));
            m = matrix_of(g.child("matrix").and_then(|m| m.child("Matrix")));
        }
        Some(g) if g.name == "BitmapFill" => {
            // Library path and clipping, no colour.
            attrs.push(("bitmapIsClipped", fl_of(g, "bitmapIsClipped")));
            attrs.push(("bitmapPath", g.attr("bitmapPath").unwrap_or("").to_owned()));
            attrs.push(("style", "bitmap".into()));
            m = matrix_of(g.child("matrix").and_then(|m| m.child("Matrix")));
        }
        other => {
            attrs.push(("color", color_of(other)));
            attrs.push(("style", "solid".into()));
        }
    }
    out.push_str("<fill");
    push_attrs(out, attrs);
    out.push('>');
    push_matrix(m, out);
    out.push_str("</fill>");
    // The stroke.
    let stroke = c.elements().find(|e| e.name.ends_with("Stroke"));
    let mut attrs: Vec<(&str, String)> = vec![
        ("breakAtCorners", "false".into()),
        ("capType", "round".into()),
        ("joinType", "round".into()),
        ("miterLimit", f6(3.0)),
        ("scaleType", "normal".into()),
        ("strokeHinting", "false".into()),
        ("style", "solid".into()),
    ];
    let color = match stroke {
        Some(st) => {
            let set = |attrs: &mut Vec<(&str, String)>, k: &str, v: String| {
                if let Some(a) = attrs.iter_mut().find(|a| a.0 == k) {
                    a.1 = v;
                }
            };
            set(
                &mut attrs,
                "breakAtCorners",
                flag(st, "sharpCorners").to_string(),
            );
            set(
                &mut attrs,
                "capType",
                st.attr("caps").unwrap_or("round").to_owned(),
            );
            set(
                &mut attrs,
                "joinType",
                st.attr("joints").unwrap_or("round").to_owned(),
            );
            set(&mut attrs, "miterLimit", f6(num(st, "miterLimit", 3.0)));
            set(
                &mut attrs,
                "scaleType",
                st.attr("scaleMode").unwrap_or("normal").to_owned(),
            );
            set(
                &mut attrs,
                "strokeHinting",
                flag(st, "pixelHinting").to_string(),
            );
            let style = st.name.trim_end_matches("Stroke").to_lowercase();
            if style == "dashed" {
                attrs.push(("dash1", f6(num(st, "dash1", 6.0))));
                attrs.push(("dash2", f6(num(st, "dash2", 6.0))));
            }
            set(&mut attrs, "style", style);
            attrs.push(("thickness", f6(num(st, "weight", 1.0))));
            let solid = st
                .child("fill")
                .and_then(|f| children(f, "SolidColor").next());
            color_of(Some(solid.unwrap_or(st)))
        }
        None => {
            attrs.push(("thickness", f6(0.0)));
            "#00000000".into()
        }
    };
    attrs.push(("color", color.clone()));
    attrs.push(("originalcolor", color));
    out.push_str("<stroke");
    push_attrs(out, attrs);
    out.push_str("/>");
    out.push_str(&format!(
        "<Rect xMax=\"{}\" xMin=\"{}\" yMax=\"{}\" yMin=\"{}\"/>",
        f6(num(c, "rectRight", 0.0) / 20.0),
        f6(num(c, "rectLeft", 0.0) / 20.0),
        f6(num(c, "rectBottom", 0.0) / 20.0),
        f6(num(c, "rectTop", 0.0) / 20.0),
    ));
    for h in children(c, "IKContainedContour") {
        shape_contour(h, tree_name, bitmaps, k, out);
    }
    out.push_str("</Contour>");
}

/// Which bones each anchor follows, with the numbers (`param`, `pdist`, `dist`, `weight`) for
/// the anchor and the controls before and after it (`connectionIndices`, `connectionData`).
fn connections(tree: &Element, out: &mut String) {
    let nums = |k: &str| -> Vec<f64> {
        tree.attr(k)
            .unwrap_or("")
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect()
    };
    let (ci, cd) = (nums("connectionIndices"), nums("connectionData"));
    out.push_str("<connections>");
    let n = ci.first().copied().unwrap_or(0.0) as usize;
    let mut k = 1;
    let quad = |slot: f64| -> Option<&[f64]> { cd.get(slot as usize..slot as usize + 4) };
    let attrs = |q: &[f64]| {
        format!(
            "dist=\"{}\" param=\"{}\" pdist=\"{}\" weight=\"{}\"",
            f6(q[2]),
            f6(q[0]),
            f6(q[1]),
            f6(q[3])
        )
    };
    for _ in 0..n {
        let Some(&index) = ci.get(k) else { break };
        k += 1;
        out.push_str(&format!("<pt index=\"{}\">", index as i64));
        while ci.get(k).is_some_and(|v| *v != -1.0) {
            if let (Some(a), Some(p), Some(x)) = (
                ci.get(k + 1).and_then(|s| quad(*s)),
                ci.get(k + 3).and_then(|s| quad(*s)),
                ci.get(k + 4).and_then(|s| quad(*s)),
            ) {
                let ad = attrs(a);
                let (dist, rest) = ad.split_at(ad.find(" param").unwrap_or(0));
                out.push_str(&format!(
                    "<line {dist} id=\"{}\"{rest}><prev {}/><next {}/></line>",
                    ci[k] as i64,
                    attrs(p),
                    attrs(x)
                ));
            }
            k += 5;
        }
        k += 1;
        out.push_str("</pt>");
    }
    out.push_str("</connections>");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The classes legacy 5.5 made for bitmaps without linkage classes (`h3bmp`, `n1`, `n2`, the
    /// counter going on through the session).
    #[test]
    fn bitmap_classes_as_legacy() {
        assert_eq!(bitmap_class("h3bmp_fla", 0, "chk.png"), "h3bmp_fla._0chk");
        assert_eq!(bitmap_class("n1_fla", 1, "9 a-b.c d.png"), "n1_fla._1_9a");
        assert_eq!(bitmap_class("n2_fla", 2, "F/9 a-b.c d.png"), "n2_fla._2_9a");
    }
}
