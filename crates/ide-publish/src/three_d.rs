//! 3D movie clips in ActionScript 3.0 movies: code on a layer of its own sets each clip's
//! `transform.matrix3D`.

use super::{PageElement, TimelineRef, depth_order, guide_of, instances, is_3d, parts_mut};
use ide_model::element::SymbolInstance;
use ide_model::three_d::Matrix3D;
use ide_model::{Document, Layer, Timeline};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

type Matrix2D = [f64; 6];

const FLAT: Matrix2D = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// What the names given here begin with: a graphic's (a prefix to those of the 3D clips in
/// it) and a button's.
const GRAPHIC: &str = "__3dg";
const BUTTON: &str = "__3db";

/// The name instance `i`, inside the graphic named `prefix`, is placed by: a 3D clip or a button
/// with 3D clips that was given its name here has the graphic's before it, for a graphic can
/// be there several times. `name`: what it has so far.
pub(crate) fn placed_name(
    prefix: &str,
    i: &SymbolInstance,
    name: Option<String>,
) -> Option<String> {
    let name = name.filter(|n| !n.is_empty())?;
    let given = name.starts_with(GRAPHIC)
        || name.starts_with(BUTTON)
        || name.starts_with("__id") && is_3d(i);
    Some(if prefix.starts_with(GRAPHIC) && given {
        format!("{prefix}{name}")
    } else {
        name
    })
}

/// `a`, then `b`.
fn then(a: Matrix2D, b: Matrix2D) -> Matrix2D {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn flat_matrix(i: &SymbolInstance) -> Matrix2D {
    let m = i.matrix.as_ref().and_then(|w| w.get());
    m.map_or(FLAT, ide_model::geom::Matrix::values)
}

/// A 3D clip found on a frame.
struct Clip {
    name: Option<String>,
    /// How many movie clips are placed below it.
    nth: usize,
    matrix: Matrix3D,
}

/// What a frame places that has to be set by code.
#[derive(Default)]
struct Found {
    /// Each with whether its keyframe starts here or a tween moves it.
    clips: Vec<(Clip, bool)>,
    /// Buttons with 3D clips: name, symbol, whether the keyframe starts here.
    buttons: Vec<(String, String, bool)>,
    movie_clips: usize,
}

/// Where a timeline is: the matrix of the graphics it is in, the name of the last one, whether
/// it is placed anew on this frame, and how many symbols deep it is.
#[derive(Clone, Copy)]
struct Within<'a> {
    outer: Matrix2D,
    prefix: &'a str,
    starts: bool,
    deep: u32,
}

const TOP: Within<'_> = Within {
    outer: FLAT,
    prefix: "",
    starts: true,
    deep: 0,
};

struct Finder<'d> {
    timelines: HashMap<&'d str, &'d Timeline>,
    /// The graphic and button symbols with 3D clips in them.
    with: HashSet<&'d str>,
}

impl<'d> Finder<'d> {
    fn new(doc: &'d Document) -> Self {
        let timelines: HashMap<&str, &Timeline> = (doc.symbols.values())
            .filter_map(|s| Some((s.item.name.as_deref()?, s.item.timeline()?)))
            .collect();
        let mut with: HashSet<&str> = HashSet::new();
        loop {
            let before = with.len();
            for (n, t) in &timelines {
                if !with.contains(n) && all(t).iter().any(|i| is_3d(i) || holds(&with, i)) {
                    with.insert(n);
                }
            }
            if with.len() == before {
                return Self { timelines, with };
            }
        }
    }

    /// What timeline `t` places at `frame`.
    fn find(&self, t: &Timeline, frame: u32, within: Within<'_>, out: &mut Found) {
        let Within {
            outer,
            prefix,
            starts,
            deep,
        } = within;
        // (A symbol in itself isn't placed.)
        if deep > 64 {
            return;
        }
        let layers: Vec<&Layer> = t.layers.iter().flat_map(|l| l.iter()).collect();
        for k in depth_order(&layers) {
            let layer = layers[k];
            let Some(f) = layer.frames.iter().flat_map(|l| l.iter()).find(|f| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            }) else {
                continue;
            };
            let off = frame - f.index.unwrap_or(0);
            let tweened = ide_tween::xfl::motion_tween(f, off).or_else(|| {
                (off > 0 && f.tween_type.as_deref() == Some("motion"))
                    .then(|| ide_tween::xfl::classic_tween(layer, guide_of(&layers, layer), f, off))
                    .flatten()
            });
            let mut here = Vec::new();
            match &tweened {
                Some(i) => here.push(i),
                None => {
                    for e in f.elements.iter().flat_map(|l| l.iter()) {
                        instances(e, &mut here);
                    }
                }
            }
            for i in here {
                let starts = starts && off == 0;
                let name = placed_name(prefix, i, i.name.clone());
                let m = then(flat_matrix(i), outer);
                let symbol = i.library_item_name.as_deref().unwrap_or_default();
                match i.symbol_type.as_deref() {
                    Some("graphic") => {
                        let (true, Some(t)) = (holds(&self.with, i), self.timelines.get(symbol))
                        else {
                            // Its movie clips count all the same.
                            if let Some(t) = self.timelines.get(symbol) {
                                let at = shown(i, off, t);
                                let within = Within {
                                    starts: false,
                                    deep: deep + 1,
                                    ..TOP
                                };
                                self.find(t, at, within, out);
                            }
                            continue;
                        };
                        let prefix = name.as_deref().unwrap_or_default();
                        let anew = starts || off > 0 && shown(i, off, t) == 0;
                        let within = Within {
                            outer: m,
                            prefix,
                            starts: anew,
                            deep: deep + 1,
                        };
                        self.find(t, shown(i, off, t), within, out);
                    }
                    Some("button") => {
                        if let (true, Some(n)) = (holds(&self.with, i), name) {
                            out.buttons.push((n, symbol.to_owned(), starts));
                        }
                    }
                    _ => {
                        if is_3d(i)
                            && let Some(m3) = i.matrix_3d.as_deref().and_then(Matrix3D::parse)
                        {
                            // Its own 2D matrix, its 3D one, then the graphics' it is in.
                            let matrix = m3.after_2d(flat_matrix(i)).then_2d(outer);
                            let nth = out.movie_clips;
                            let moved = tweened.is_some();
                            out.clips
                                .push((Clip { name, nth, matrix }, starts || moved));
                        }
                        out.movie_clips += 1;
                    }
                }
            }
        }
    }
}

/// The frame graphic `i` of timeline `t` shows, `off` frames into its keyframe.
pub(crate) fn shown(i: &SymbolInstance, off: u32, t: &Timeline) -> u32 {
    let count = t.frame_count().max(1);
    let first = i.first_frame.unwrap_or(0);
    match i.loop_mode.as_deref() {
        Some("single frame") => first.min(count - 1),
        Some("play once") => (first + off).min(count - 1),
        _ => (first + off) % count,
    }
}

/// Every instance on timeline `t`.
fn all(t: &Timeline) -> Vec<&SymbolInstance> {
    let mut out = Vec::new();
    for l in t.layers.iter().flat_map(|l| l.iter()) {
        for f in l.frames.iter().flat_map(|l| l.iter()) {
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                instances(e, &mut out);
            }
        }
    }
    out
}

/// Whether `i` is a graphic or button whose symbol is one of `with`.
fn holds(with: &HashSet<&str>, i: &SymbolInstance) -> bool {
    matches!(i.symbol_type.as_deref(), Some("graphic" | "button"))
        && (i.library_item_name.as_deref()).is_some_and(|n| with.contains(n))
}

/// The 3D clips, and buttons with them, in `e` when it is a graphic (and in graphics in it),
/// each with the name it is placed by.
pub(crate) fn in_graphics<'d>(
    doc: &'d Document,
    symbols: &HashMap<String, String>,
    e: &'d PageElement,
) -> Vec<(&'d PageElement, String)> {
    fn walk<'d>(
        doc: &'d Document,
        symbols: &HashMap<String, String>,
        e: &'d PageElement,
        prefix: &str,
        out: &mut Vec<(&'d PageElement, String)>,
        deep: u32,
    ) {
        let PageElement::SymbolInstance(i) = e else {
            return;
        };
        let name = placed_name(prefix, i, i.name.clone()).unwrap_or_default();
        if i.symbol_type.as_deref() != Some("graphic") {
            let ours = is_3d(i) && !name.is_empty() || name.starts_with(GRAPHIC);
            if deep > 0 && ours && !out.iter().any(|o| o.1 == name) {
                out.push((e, name));
            }
            return;
        }
        let symbol = i.library_item_name.clone().unwrap_or_default();
        // Only graphics with 3D clips in them have a name of ours.
        if deep > 64 || !name.starts_with(GRAPHIC) {
            return;
        }
        let Some(t) = super::timeline_in(doc, symbols, &TimelineRef::Symbol(symbol)) else {
            return;
        };
        for l in t.layers.iter().flat_map(|l| l.iter()) {
            for f in l.frames.iter().flat_map(|l| l.iter()) {
                for e in super::parts(f) {
                    walk(doc, symbols, e, &name, out, deep + 1);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(doc, symbols, e, "", &mut out, 0);
    out
}

/// Names the graphics and the unnamed buttons with 3D clips in them: a graphic's name isn't in
/// the movie, it only tells its clips from those of the symbol's other instances. One that
/// stays from a keyframe to the next keeps its name.
fn name_holders(doc: &mut Arc<Document>, refs: &[TimelineRef]) {
    let with: HashSet<String> = {
        let f = Finder::new(doc);
        f.with.iter().map(|&n| n.to_owned()).collect()
    };
    if with.is_empty() {
        return;
    }
    let with: HashSet<&str> = with.iter().map(String::as_str).collect();
    let d = Arc::make_mut(doc);
    let mut n = 0;
    for r in refs {
        let Some(t) = d.timeline_mut(r) else { continue };
        for l in t.layers.iter_mut().flat_map(|l| l.iter_mut()) {
            // The keyframe before's: (place, symbol) → name.
            let mut before: HashMap<(usize, Option<String>), String> = HashMap::new();
            for f in l.frames.iter_mut().flat_map(|l| l.iter_mut()) {
                let mut now = HashMap::new();
                for (ei, e) in parts_mut(f).into_iter().enumerate() {
                    let PageElement::SymbolInstance(i) = e else {
                        continue;
                    };
                    let graphic = i.symbol_type.as_deref() == Some("graphic");
                    let named = i.name.as_deref().is_some_and(|n| !n.is_empty());
                    if !holds(&with, i) || (!graphic && named) {
                        continue;
                    }
                    let key = (ei, i.library_item_name.clone());
                    let name = before.get(&key).cloned().unwrap_or_else(|| {
                        n += 1;
                        format!("{}{n}_", if graphic { GRAPHIC } else { BUTTON })
                    });
                    i.name = Some(name.clone());
                    now.insert(key, name);
                }
                before = now;
            }
        }
    }
}

/// The function that sets the matrix of the `k`th movie clip in state `s` of the button `n`: a
/// state of one thing is that thing, else a sprite with them.
const BUTTON_CODE: &str = "function __button3D(n:String, s:int, k:int, m:Matrix3D):void {
	var b:SimpleButton = getChildByName(n) as SimpleButton;
	if (b == null) return;
	var d:DisplayObject = s == 0 ? b.upState : s == 1 ? b.overState : s == 2 ? b.downState : b.hitTestState;
	if (!(d is MovieClip)) {
		var c:DisplayObjectContainer = d as DisplayObjectContainer;
		d = null;
		if (c != null) {
			for (var i:int = 0; i < c.numChildren; i++) {
				if (c.getChildAt(i) is MovieClip && k-- == 0) d = c.getChildAt(i);
			}
		}
	}
	if (d != null) d.transform.matrix3D = m;
}
";

/// ActionScript 3.0 timelines with 3D movie clips: code that sets each clip's
/// `transform.matrix3D` (its 2D matrix, then its 3D one) on each frame that places it in 3D
/// (a keyframe, and every frame of a 3D motion tween), on a layer of its own added at the
/// bottom (its scripts run after the timeline's own); on the main timeline's first frame the
/// document's perspective too, when it isn't the player's default (55°, the stage's centre).
/// Legacy 5.5 publishes this through its motion library instead (tw.swf); we don't ship that.
///
/// What is in graphics is placed by the timeline they are on, so it is set there too, through the
/// graphic's matrix, on each frame it changes (legacy 5.5 does so with its library). What is in a
/// button is set by the button's timeline, in each of its states (legacy 5.5 gives the button a
/// class for it).
pub(crate) fn scripts(mut doc: Arc<Document>) -> Arc<Document> {
    let mut refs: Vec<TimelineRef> = (0..doc.scenes().count()).map(TimelineRef::Scene).collect();
    let mut names: Vec<(String, bool)> = (doc.symbols.values())
        .filter_map(|s| Some((s.item.name.clone()?, s.item.symbol_type() == "movie clip")))
        .collect();
    names.sort();
    refs.extend(names.iter().map(|(n, _)| TimelineRef::Symbol(n.clone())));
    name_holders(&mut doc, &refs);
    // Graphics' and buttons' own timelines run no code.
    let clip = |r: &TimelineRef| match r {
        TimelineRef::Symbol(n) => names.iter().any(|(m, clip)| m == n && *clip),
        TimelineRef::Scene(_) => true,
    };
    refs.retain(clip);
    let num = |v: f64| {
        let v = if v.abs() < 1e-12 { 0.0 } else { v };
        format!("{v}")
    };
    let matrix = |m: &Matrix3D| {
        let v = [
            m.r[0][0], m.r[0][1], m.r[0][2], 0.0, m.r[1][0], m.r[1][1], m.r[1][2], 0.0, m.r[2][0],
            m.r[2][1], m.r[2][2], 0.0, m.t[0], m.t[1], m.t[2], 1.0,
        ]
        .map(num)
        .join(",");
        format!("new Matrix3D(Vector.<Number>([{v}]))")
    };
    let quoted = |name: &str| name.replace('\\', "\\\\").replace('"', "\\\"");
    // Per timeline: frame index → code.
    let mut code: Vec<(TimelineRef, BTreeMap<u32, String>)> = Vec::new();
    let finder = Finder::new(&doc);
    for r in &refs {
        let Some(t) = doc.timeline(r) else { continue };
        if !all(t).iter().any(|i| is_3d(i) || holds(&finder.with, i)) {
            continue;
        }
        let mut at: BTreeMap<u32, String> = BTreeMap::new();
        let mut with_buttons = false;
        let mut before: HashMap<String, Matrix3D> = HashMap::new();
        for frame in 0..t.frame_count() {
            let mut found = Found::default();
            finder.find(t, frame, TOP, &mut found);
            let mut now = HashMap::new();
            for (c, anew) in found.clips {
                let Some(name) = c.name else { continue };
                if anew || before.get(&name) != Some(&c.matrix) {
                    let q = quoted(&name);
                    at.entry(frame).or_default().push_str(&format!(
                        "if (getChildByName(\"{q}\") != null) getChildByName(\"{q}\").transform.matrix3D = {};\n",
                        matrix(&c.matrix)
                    ));
                }
                now.insert(name, c.matrix);
            }
            for (name, symbol, starts) in found.buttons {
                let Some(b) = finder.timelines.get(symbol.as_str()) else {
                    continue;
                };
                if !starts && before.contains_key(&name) {
                    now.insert(name, Matrix3D::IDENTITY);
                    continue;
                }
                for state in 0..4 {
                    let mut inside = Found::default();
                    let of = state.min(b.frame_count().max(1) - 1);
                    finder.find(b, of, TOP, &mut inside);
                    for (c, _) in inside.clips {
                        with_buttons = true;
                        at.entry(frame).or_default().push_str(&format!(
                            "__button3D(\"{}\", {state}, {}, {});\n",
                            quoted(&name),
                            c.nth,
                            matrix(&c.matrix)
                        ));
                    }
                }
                now.insert(name, Matrix3D::IDENTITY);
            }
            before = now;
        }
        if with_buttons && let Some(first) = at.values_mut().next() {
            first.insert_str(0, BUTTON_CODE);
        }
        if !at.is_empty() {
            code.push((r.clone(), at));
        }
    }
    if code.is_empty() {
        return doc;
    }
    let dom = &doc.dom;
    let p = dom.perspective();
    let default = ide_model::three_d::Perspective::new(
        dom.width(),
        ide_model::document::DEFAULT_VIEW_ANGLE,
        (dom.width() / 2.0, dom.height() / 2.0),
    );
    if p != default {
        let pc = format!(
            "var __perspective3D:PerspectiveProjection = new PerspectiveProjection();\n__perspective3D.fieldOfView = {};\n__perspective3D.projectionCenter = new Point({}, {});\ntransform.perspectiveProjection = __perspective3D;\n",
            num(dom.view_angle_3d()),
            num(p.vanishing.0),
            num(p.vanishing.1)
        );
        match code.iter_mut().find(|(r, _)| *r == TimelineRef::Scene(0)) {
            Some((_, at)) => {
                let e = at.entry(0).or_default();
                *e = pc + e;
            }
            None => code.push((TimelineRef::Scene(0), std::iter::once((0, pc)).collect())),
        }
    }
    let d = Arc::make_mut(&mut doc);
    for (r, at) in code {
        let Some(t) = d.timeline_mut(&r) else {
            continue;
        };
        let mut layer = ide_model::Layer {
            name: Some("3D".into()),
            ..Default::default()
        };
        let mut frames = ide_model::List::new("frames");
        let idx: Vec<u32> = at.keys().copied().collect();
        for (k, (&i, c)) in at.iter().enumerate() {
            let mut f = ide_model::Frame {
                index: Some(i),
                ..Default::default()
            };
            let next = idx.get(k + 1).copied().unwrap_or(i + 1);
            f.duration = (next - i != 1).then_some(next - i);
            f.set_script(Some(&format!(
                "import flash.display.*;\nimport flash.geom.*;\n{c}"
            )));
            frames.push(f);
        }
        // Frames before the first: an empty keyframe.
        if idx.first().is_some_and(|&i| i > 0) {
            let f = ide_model::Frame {
                index: Some(0),
                duration: Some(idx[0]),
                ..Default::default()
            };
            frames.items.insert(0, ide_model::node::Item::Typed(f));
        }
        layer.frames = Some(frames);
        t.layers
            .get_or_insert_with(|| ide_model::List::new("layers"))
            .push(layer);
    }
    doc
}
