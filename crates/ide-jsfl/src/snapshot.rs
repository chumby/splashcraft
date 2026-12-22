//! A document as the JSFL object model sees it: each object's properties with legacy 5.5's names,
//! defaults and presence per object type (measured with legacy 5.5's `dump.jsfl`).
//!
//! Positions (`x`, `y`, `left`, `top`, `width`, `height`, `transformX`, `transformY`) are in whole
//! twips, as legacy 5.5 reports them. Shape geometry (`vertices`, `edges`, `contours`) is left
//! empty until the planar map exists (M4).

use serde_json::{Map, Value, json};

use ide_model::element::{Text, TextAttrs};
use ide_model::geom::ColorTransform;
use ide_model::{Document, Frame, Layer, PageElement, SymbolItem, Timeline};

use crate::bounds::{self, Rect};

type Obj = Map<String, Value>;

thread_local! {
    /// Where the snapshot is (timeline key, layer, keyframe, element, group members…), so
    /// shapes can say where their geometry comes from.
    static LOC: std::cell::RefCell<Vec<Value>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `f` one level deeper in the location.
fn at<T>(step: Value, f: impl FnOnce() -> T) -> T {
    LOC.with(|l| l.borrow_mut().push(step));
    let r = f();
    LOC.with(|l| l.borrow_mut().pop());
    r
}

thread_local! {
    /// The fonts text faces are looked up in while a snapshot is built.
    static FONTS: std::cell::RefCell<Option<std::sync::Arc<ide_render::fonts::FontDb>>> =
        const { std::cell::RefCell::new(None) };
}

/// Legacy 5.5 reports a text run's face as the font's family, with bold and italic as flags
/// (`Arial-BoldMT` → `Arial`, bold). Unknown faces stay as stored.
fn face_of(stored: &str, bold: bool, italic: bool) -> (String, bool, bool) {
    FONTS
        .with(|f| {
            f.borrow()
                .as_ref()
                .and_then(|db| Some((db, db.find(stored, bold, italic)?)))
                .map(|(db, face)| {
                    // On a Mac, a face outside the suitcase families is its own family,
                    // named by its full name (`Myriad Pro Bold`).
                    let name = if db.has_suitcases() && !db.in_suitcase(face) {
                        face.mac_full.clone()
                    } else {
                        face.legacy_family.clone()
                    };
                    (name, bold || face.bold, italic || face.italic)
                })
        })
        .unwrap_or_else(|| (stored.to_owned(), bold, italic))
}

/// Like [`document`], with `fonts` for reporting text faces as legacy 5.5 does.
pub fn document_with_fonts(
    doc: &Document,
    name: &str,
    id: usize,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
) -> Value {
    with_fonts(fonts, || document(doc, name, id))
}

/// Runs `f`, which takes snapshots, with `fonts` for reporting text faces.
pub(crate) fn with_fonts<T>(
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
    f: impl FnOnce() -> T,
) -> T {
    FONTS.with(|f| *f.borrow_mut() = fonts);
    let v = f();
    FONTS.with(|f| *f.borrow_mut() = None);
    v
}

/// Scripts as JSFL returns them: as they are (legacy 5.5 gave every CR or LF as CRLF: jsfl-gaps
/// B32).
fn crlf(s: &str) -> String {
    s.to_owned()
}

/// Rounds to whole twips, as legacy 5.5 reports positions.
fn tw(v: f64) -> f64 {
    let r = (v * 20.0).round() / 20.0;
    if r == 0.0 { 0.0 } else { r }
}

fn num(v: f64) -> Value {
    // Integral values print without a fraction, like JavaScript numbers.
    serde_json::Number::from_f64(v).map_or(Value::Null, |n| {
        if v.fract() == 0.0 && v.abs() < 1e15 {
            Value::from(v as i64)
        } else {
            Value::Number(n)
        }
    })
}

fn lower_color(c: Option<&str>, default: &str) -> String {
    c.unwrap_or(default).to_ascii_lowercase()
}

fn extra_attr<'a>(extra: &'a ide_model::xmlmap::Extra, name: &str) -> Option<&'a str> {
    extra
        .attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// An AS3 compiler switch of the current publish profile.
fn publish_flag(doc: &Document, s: (&str, u32)) -> bool {
    doc.publish_settings
        .as_ref()
        .is_some_and(|x| ide_command::publish_settings::as3_switch(x, s))
}

/// A SWF setting (`PublishFlashProperties`) of the current publish profile, trimmed.
fn publish_value(doc: &Document, key: &str) -> Option<String> {
    use ide_command::publish_settings as ps;
    ps::get(doc.publish_settings.as_ref()?, ps::SWF, key).map(|v| v.trim().to_owned())
}

/// The whole document: `{ document, timelines, items }`.
pub fn document(doc: &Document, name: &str, id: usize) -> Value {
    json!({
        "document": own_values(doc, name, id),
        "timelines": scenes(doc),
        "items": items(doc, true),
    })
}

/// The document's own properties.
pub(crate) fn own_values(doc: &Document, name: &str, id: usize) -> Value {
    let d = &doc.dom;
    let ps = publish(doc);
    json!({
        "name": name,
        "width": num(d.width()),
        "height": num(d.height()),
        "frameRate": num(d.frame_rate()),
        "backgroundColor": d.background_color().to_ascii_lowercase(),
        // Modify ▸ Document's ruler units and Auto-Save (SplashCraft extensions, A23).
        "rulerUnits": ide_model::document::RULER_UNITS[d.ruler_units().min(5)].0.to_ascii_lowercase(),
        "autoSave": d.auto_save_enabled == Some(true),
        "autoSaveMinutes": d.auto_save_minutes(),
        // The 3D perspective (a SplashCraft extension, jsfl-gaps A4).
        "viewAngle3D": num(d.view_angle_3d.as_deref().and_then(|v| v.parse().ok()).unwrap_or(ide_model::document::DEFAULT_VIEW_ANGLE)),
        "vanishingPoint3D": {
            "x": num(d.vanishing_point_3d_x.unwrap_or(d.width() / 2.0)),
            "y": num(d.vanishing_point_3d_y.unwrap_or(d.height() / 2.0)),
        },
        "asVersion": ps.as_version,
        "currentPublishProfile": ps.profile,
        "as3StrictMode": publish_flag(doc, ide_command::publish_settings::AS3_STRICT),
        "as3WarningsMode": publish_flag(doc, ide_command::publish_settings::AS3_WARNINGS),
        "as3AutoDeclare": publish_flag(doc, ide_command::publish_settings::AS3_AUTO_DECLARE),
        "as3ExportFrame": publish_value(doc, "AS3ExportFrame")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1),
        "as3Dialect": publish_value(doc, "AS3Dialect").unwrap_or_else(|| "AS3".into()),
        "sourcePath": doc
            .publish_settings
            .as_ref()
            .map(|x| ide_command::publish_settings::paths(x, "AS3PackagePaths").join(";"))
            .unwrap_or_default(),
        "libraryPath": doc
            .publish_settings
            .as_ref()
            .map(|x| ide_command::publish_settings::library_paths(x, false).join(";"))
            .unwrap_or_default(),
        "externalLibraryPath": doc
            .publish_settings
            .as_ref()
            .map(|x| ide_command::publish_settings::library_paths(x, true).join(";"))
            .unwrap_or_default(),
        "publishProfiles": doc
            .publish_settings
            .as_ref()
            .map(ide_command::publish_settings::profiles)
            .unwrap_or_default(),
        "docClass": ps.doc_class,
        "id": id,
        "accName": d.acc_name.as_deref().unwrap_or(""),
        "description": d.description.as_deref().unwrap_or(""),
        "silent": d.silent == Some(true),
        "forceSimple": d.force_simple == Some(true),
        "autoLabel": d.auto_labeling != Some(false),
    })
}

/// The scenes' timelines.
pub(crate) fn scenes(doc: &Document) -> Vec<Value> {
    doc.scenes()
        .enumerate()
        .map(|(i, t)| at(json!({ "scene": i }), || timeline(doc, t)))
        .collect()
}

/// Symbol `name`'s timeline.
pub(crate) fn symbol_timeline(doc: &Document, name: &str) -> Option<Value> {
    let t = listed_symbols(doc)
        .filter(|s| s.item.name.as_deref().unwrap_or("") == name)
        .filter_map(|s| s.item.timeline())
        .last()?;
    Some(at(json!({ "symbol": name }), || timeline(doc, t)))
}

/// The symbols in the order the document lists them.
fn listed_symbols(doc: &Document) -> impl Iterator<Item = &ide_model::SymbolFile> {
    (doc.dom.symbols.iter())
        .flat_map(|l| l.iter())
        .filter_map(|inc| {
            doc.symbols
                .get(&format!("LIBRARY/{}", inc.href.as_deref()?))
                .map(|f| &**f)
        })
}

struct Publish {
    as_version: u32,
    profile: String,
    doc_class: String,
}

/// What `PublishSettings.xml` decides: ActionScript version and the profile's name.
fn publish(doc: &Document) -> Publish {
    let mut p = Publish {
        as_version: 3,
        profile: "Default".into(),
        doc_class: String::new(),
    };
    let Some(x) = &doc.publish_settings else {
        return p;
    };
    // The current profile's (a document can have several).
    use ide_command::publish_settings as ps;
    if let Some(n) = ps::profiles(x).get(ps::current(x)) {
        p.profile = n.clone();
    }
    p.as_version = u32::from(ps::script(x));
    p.doc_class = ps::get(x, ps::SWF, "DocumentClass")
        .map(|c| c.trim().to_owned())
        .unwrap_or_default();
    p
}

fn timeline(doc: &Document, t: &Timeline) -> Value {
    let layers: Vec<&Layer> = t.layers.iter().flat_map(|l| l.iter()).collect();
    let out: Vec<Value> = layers
        .iter()
        .enumerate()
        .map(|(i, l)| at(json!(i), || layer(doc, l, &layers)))
        .collect();
    json!({
        "name": t.name.clone().unwrap_or_default(),
        // An empty timeline still has one frame.
        "frameCount": t.frame_count().max(1),
        "layers": out,
        "guides": t.guides.clone().unwrap_or_default(),
    })
}

/// A layer's frame count as legacy 5.5 reports it: a folder with no frames of its own spans its
/// longest child (at least one frame).
fn layer_frames(l: &Layer, all: &[&Layer], depth: usize) -> u32 {
    let n = l.frame_count();
    if n > 0 || depth > 16 || l.layer_type.as_deref() != Some("folder") {
        return n;
    }
    let me = all.iter().position(|x| std::ptr::eq(*x, l));
    all.iter()
        .filter(|c| me.is_some() && c.parent_layer_index.map(|p| p as usize) == me)
        .map(|c| layer_frames(c, all, depth + 1))
        .max()
        .unwrap_or(1)
}

fn layer(doc: &Document, l: &Layer, all: &[&Layer]) -> Value {
    let parent = l.parent_layer_index.map(|p| p as usize);
    let parent_type = parent
        .and_then(|p| all.get(p))
        .and_then(|p| p.layer_type.as_deref());
    // Layers under a mask or guide report as masked or guided.
    let layer_type = match (l.layer_type.as_deref(), parent_type) {
        (Some(t), _) => t.to_owned(),
        (None, Some("mask")) => "masked".into(),
        (None, Some("guide")) => "guided".into(),
        // An IK armature's layer (legacy 5.5 said "normal": jsfl-gaps A3).
        _ if l
            .frames
            .iter()
            .flat_map(|f| f.iter())
            .any(|f| f.tween_type.as_deref() == Some("IK pose")) =>
        {
            "armature".into()
        }
        _ => "normal".into(),
    };
    let height = extra_attr(&l.extra, "heightMultiplier")
        .and_then(|v| v.parse::<f64>().ok())
        .map_or(100.0, |m| m * 100.0);
    let keyframes: Vec<Value> = l
        .frames
        .iter()
        .flat_map(|f| f.iter())
        .enumerate()
        .map(|(i, f)| at(json!(i), || frame(doc, f)))
        .collect();
    json!({
        "name": l.name.clone().unwrap_or_default(),
        "layerType": layer_type,
        "visible": l.visible.unwrap_or(true),
        "locked": l.locked.unwrap_or(false),
        "outline": l.outline.unwrap_or(false),
        "color": lower_color(l.color.as_deref(), "#000000"),
        "height": num(height),
        "frameCount": layer_frames(l, all, 0),
        "parent": parent.map_or(-1, |p| p as i64),
        "keyframes": keyframes,
    })
}

fn frame(doc: &Document, f: &Frame) -> Value {
    let name = f.name.clone().unwrap_or_default();
    let label_type = if name.is_empty() {
        "none".to_owned()
    } else {
        f.label_type.clone().unwrap_or_else(|| "name".into())
    };
    // Legacy 5.5 reports a frame's raw shape with the bounds of everything on the frame.
    let fonts = FONTS.with(|f| f.borrow().clone());
    let all = f.elements.iter().flat_map(|l| l.iter()).fold(None, |r, e| {
        bounds::union(r, bounds::element(doc, e, 0, fonts.as_deref()))
    });
    let elements: Vec<Value> = f
        .elements
        .iter()
        .flat_map(|l| l.items.iter())
        .enumerate()
        .filter_map(|(k, it)| match it {
            ide_model::Item::Typed(e) => Some((k, Ok(e))),
            ide_model::Item::Other(ide_xfl::Node::Element(x)) => Some((k, Err(x))),
            ide_model::Item::Other(_) => None,
        })
        .enumerate()
        .filter_map(|(i, (k, e))| match e {
            // A compiled clip's instance is reported from its XML (as before it was typed).
            Ok(PageElement::SymbolInstance(s)) if s.is_compiled_clip() => {
                let mut v = other_element(doc, &ide_model::XmlNode::to_xml(s), i)?;
                if let Value::Object(o) = &mut v {
                    o.insert("parameters".into(), parameters(doc, s));
                }
                Some(v)
            }
            Ok(e) => Some(at(json!(k), || element(doc, e, i, all))),
            Err(x) => other_element(doc, x, i),
        })
        .collect();
    json!({
        "startFrame": f.index.unwrap_or(0),
        "duration": f.duration(),
        "name": name,
        "labelType": label_type,
        "tweenType": f.tween_type.clone().unwrap_or_else(|| "none".into()),
        // A motion tween's ease is its first TimeMap's strength; a classic tween's is stored
        // negated as `acceleration` (40 read back as 40).
        "tweenEasing": ide_tween::xfl::motion_object(f)
            .and_then(|m| m.time_maps.first().map(|t| t.strength as i64))
            .unwrap_or(-i64::from(f.acceleration.unwrap_or(0))),
        "motionTweenScale": f.motion_tween_scale.unwrap_or(true),
        // With no rotation stored, legacy 5.5 reads "none" where scaling is off (45 of 45).
        "motionTweenRotate": f.motion_tween_rotate.clone().unwrap_or_else(|| {
            if f.motion_tween_scale == Some(false) { "none" } else { "auto" }.into()
        }),
        "motionTweenRotateTimes": f.motion_tween_rotate_times.unwrap_or(0),
        "motionTweenOrientToPath": ide_tween::xfl::motion_object(f).map_or_else(
            || f.motion_tween_orient_to_path == Some(true),
            |m| m.orient_to_path,
        ),
        "motionTweenSync": f.motion_tween_sync.unwrap_or(false),
        "motionTweenSnap": f.motion_tween_snap.unwrap_or(false),
        "shapeTweenBlend": f.shape_tween_blend.clone().unwrap_or_else(|| "distributive".into()),
        "hasCustomEase": f.has_custom_ease.unwrap_or(false),
        "useSingleEaseCurve": f.use_single_ease_curve.unwrap_or(true),
        "soundName": f.sound_name.clone().unwrap_or_default(),
        "soundSync": f.sound_sync.clone().unwrap_or_else(|| "event".into()),
        "soundLoop": f.sound_loop.unwrap_or(1),
        "soundLoopMode": f.sound_loop_mode.as_deref().unwrap_or("repeat"),
        "soundEffect": f.sound_effect.clone().unwrap_or_else(|| "none".into()),
        "actionScript": crlf(&f.script().unwrap_or_default()),
        "elements": elements,
    })
}

/// A stored matrix as legacy 5.5 holds it after opening the file (`Matrix::held`).
fn matrix_of(m: Option<&ide_model::node::Wrapped<ide_model::geom::Matrix>>) -> [f64; 6] {
    m.and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::held,
    )
}

fn tp_of(p: Option<&ide_model::node::Wrapped<ide_model::geom::Point>>) -> Option<(f64, f64)> {
    p.and_then(|w| w.get())
        .map(|p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)))
}

/// The properties every element has.
fn common(
    o: &mut Obj,
    kind: &str,
    name: &str,
    m: [f64; 6],
    b: Option<Rect>,
    tp: (f64, f64),
    depth: usize,
) {
    let [a, bb, c, d, tx, ty] = m;
    // Bounds round to the nearest twip; transformation points round down.
    let (l, t, r, btm) = b.map_or((tx, ty, tx, ty), |(l, t, r, b)| {
        (tw(l), tw(t), tw(r), tw(b))
    });
    let tp = (
        ((tp.0 * 20.0) + 1e-4).floor() / 20.0,
        ((tp.1 * 20.0) + 1e-4).floor() / 20.0,
    );
    let p = ide_tween::decompose(&ide_tween::Affine::from_array(m));
    // Angles in (−180, 180].
    let deg = |r: f64| {
        let v = r.to_degrees();
        if v <= -180.0 + 1e-9 { v + 360.0 } else { v }
    };
    let (sx, sy) = (deg(p.skew_x), deg(p.skew_y));
    let rotation = if (sx - sy).abs() < 1e-9 {
        num(sy)
    } else {
        Value::Null
    };
    o.insert("elementType".into(), json!(kind));
    o.insert("name".into(), json!(name));
    o.insert("x".into(), num(tw(tx)));
    o.insert("y".into(), num(tw(ty)));
    o.insert("width".into(), num(tw(r - l)));
    o.insert("height".into(), num(tw(btm - t)));
    o.insert("depth".into(), json!(depth));
    o.insert("left".into(), num(tw(l)));
    o.insert("top".into(), num(tw(t)));
    o.insert("rotation".into(), rotation);
    o.insert("skewX".into(), num(sx));
    o.insert("skewY".into(), num(sy));
    // Scales are 16.16 fixed point.
    let q = |v: f64| (v * 65536.0).round() / 65536.0;
    o.insert("scaleX".into(), num(q(p.scale_x)));
    o.insert("scaleY".into(), num(q(p.scale_y)));
    o.insert("transformX".into(), num(tw(tp.0)));
    o.insert("transformY".into(), num(tw(tp.1)));
    // Element locking is not modelled; legacy 5.5 reports false for unlocked elements.
    o.insert("locked".into(), json!(false));
    o.insert(
        "matrix".into(),
        json!({ "a": num(a), "b": num(bb), "c": num(c), "d": num(d), "tx": num(legacy_tx(tx)), "ty": num(legacy_tx(ty)) }),
    );
}

/// A matrix translation as JSFL's `matrix` reports it: to a thousandth, and negative values a
/// thousandth too high (−0.75 reads as −0.749: a float artefact of legacy 5.5's getter).
pub(crate) fn legacy_tx(v: f64) -> f64 {
    let m = (v * 1000.0).round();
    if m < 0.0 {
        (m + 1.0) / 1000.0
    } else {
        m / 1000.0
    }
}

/// The transformation point in the parent: the stored one through the matrix, or the
/// bounds' centre.
fn transform_point(m: [f64; 6], tp: Option<(f64, f64)>, b: Option<Rect>) -> (f64, f64) {
    match (tp, b) {
        // In twips, each product rounded, as for bounds.
        (Some((x, y)), _) => {
            let (x, y) = ((x * 20.0).round(), (y * 20.0).round());
            let r = |v: f64| (v + 0.5).floor();
            (
                (r(m[0] * x) + r(m[2] * y) + m[4] * 20.0) / 20.0,
                (r(m[1] * x) + r(m[3] * y) + m[5] * 20.0) / 20.0,
            )
        }
        (None, Some(b)) => ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0),
        (None, None) => (m[4], m[5]),
    }
}

/// `frame`: the bounds of everything on the element's frame (or group), which a raw shape
/// reports as its own.
/// A library bitmap's size in pixels: its frame (twips), else its decoded image.
fn bitmap_pixels(doc: &Document, name: &str) -> (u32, u32) {
    let item = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.name.as_deref() == Some(name));
    if let Some(m) = item
        && let (Some(r), Some(b)) = (m.frame_right, m.frame_bottom)
    {
        let l = m.frame_left.unwrap_or(0.0);
        let t = m.frame_top.unwrap_or(0.0);
        return (
            ((r - l) / 20.0).round() as u32,
            ((b - t) / 20.0).round() as u32,
        );
    }
    ide_render::bitmaps::Bitmaps::argb(doc, name).map_or((0, 0), |(w, h, _)| (w, h))
}

fn element(doc: &Document, e: &PageElement, depth: usize, frame: Option<Rect>) -> Value {
    let mut o = Obj::new();
    let fonts = FONTS.with(|f| f.borrow().clone());
    let mut b = bounds::element(doc, e, 0, fonts.as_deref());
    if let PageElement::Shape(s) = e
        && s.is_drawing_object != Some(true)
        && s.is_floating != Some(true)
        && frame.is_some()
    {
        b = frame;
    }
    match e {
        PageElement::SymbolInstance(i) => {
            let m = matrix_of(i.matrix.as_ref());
            let tp = transform_point(m, tp_of(i.transformation_point.as_ref()), b);
            common(
                &mut o,
                "instance",
                i.name.as_deref().unwrap_or(""),
                m,
                b,
                tp,
                depth,
            );
            let sym = doc
                .symbols
                .values()
                .find(|s| s.item.name.as_deref() == i.library_item_name.as_deref())
                .map(|s| &s.item);
            // An instance with no symbolType is a movie clip, whatever the item is.
            let symbol_type = i.symbol_type.clone().unwrap_or_else(|| "movie clip".into());
            o.insert("instanceType".into(), json!("symbol"));
            o.insert("symbolType".into(), json!(symbol_type));
            // Accessibility.
            o.insert("accName".into(), json!(i.acc_name.as_deref().unwrap_or("")));
            o.insert(
                "description".into(),
                json!(i.description.as_deref().unwrap_or("")),
            );
            o.insert(
                "shortcut".into(),
                json!(i.shortcut.as_deref().unwrap_or("")),
            );
            o.insert("tabIndex".into(), json!(i.tab_index.unwrap_or(0)));
            o.insert("silent".into(), json!(i.silent == Some(true)));
            o.insert("forceSimple".into(), json!(i.force_simple == Some(true)));
            // A component's parameters.
            if i.is_component() {
                o.insert("parameters".into(), parameters(doc, i));
            }
            if symbol_type == "graphic" {
                o.insert(
                    "loop".into(),
                    json!(i.loop_mode.clone().unwrap_or_else(|| "loop".into())),
                );
                o.insert("firstFrame".into(), json!(i.first_frame.unwrap_or(0)));
            }
            // 3D (a SplashCraft extension, jsfl-gaps A4/A5; legacy 5.5 left these undefined): the
            // angles and position the Transform and Properties panels show.
            if ide_command::three_d::capable(e) {
                let st = ide_command::three_d::state(i);
                o.insert("rotationX".into(), json!(num(st.angles[0])));
                o.insert("rotationY".into(), json!(num(st.angles[1])));
                o.insert("rotationZ".into(), json!(num(st.angles[2])));
                o.insert("z".into(), json!(num(st.centre[2])));
                o.insert("centerPoint3DX".into(), json!(num(st.centre[0])));
                o.insert("centerPoint3DY".into(), json!(num(st.centre[1])));
                o.insert("centerPoint3DZ".into(), json!(num(st.centre[2])));
            }
            if symbol_type == "button" {
                let menu = i.track_as_menu == Some(true);
                o.insert(
                    "buttonTracking".into(),
                    json!(if menu { "menu" } else { "button" }),
                );
            }
            color(&mut o, i.color.as_ref().and_then(|w| w.get()));
            o.insert(
                "blendMode".into(),
                json!(i.blend_mode.clone().unwrap_or_else(|| "normal".into())),
            );
            o.insert(
                "cacheAsBitmap".into(),
                json!(i.cache_as_bitmap.unwrap_or(false)),
            );
            o.insert(
                "bitmapRenderMode".into(),
                json!(if i.export_as_bitmap == Some(true) {
                    "export"
                } else if i.cache_as_bitmap == Some(true) {
                    "cache"
                } else {
                    "none"
                }),
            );
            o.insert("visible".into(), json!(i.is_visible != Some(false)));
            o.insert("locked".into(), json!(i.locked == Some(true)));
            // Graphic instances have no actionScript property.
            if symbol_type != "graphic" {
                o.insert(
                    "actionScript".into(),
                    json!(crlf(&i.script().unwrap_or_default())),
                );
            }
            o.insert(
                "__libraryItem".into(),
                json!(i.library_item_name.clone().unwrap_or_default()),
            );
            if let Some(fs) = &i.filters {
                o.insert("filters".into(), filters(fs));
            }
            let _ = sym.map(SymbolItem::timeline);
        }
        PageElement::BitmapInstance(bi) => {
            let m = matrix_of(bi.matrix.as_ref());
            let tp = transform_point(m, tp_of(bi.transformation_point.as_ref()), b);
            common(
                &mut o,
                "instance",
                bi.name.as_deref().unwrap_or(""),
                m,
                b,
                tp,
                depth,
            );
            o.insert("instanceType".into(), json!("bitmap"));
            o.insert(
                "__libraryItem".into(),
                json!(bi.library_item_name.clone().unwrap_or_default()),
            );
            // hPixels and vPixels: the bitmap's width and height in pixels (legacy 5.5's keys; read
            // only), from its item's frame, else decoded.
            let (w, h) = bitmap_pixels(doc, bi.library_item_name.as_deref().unwrap_or(""));
            o.insert("hPixels".into(), json!(w));
            o.insert("vPixels".into(), json!(h));
        }
        PageElement::Video(v) => {
            let m = matrix_of(v.matrix.as_ref());
            let tp = transform_point(m, tp_of(v.transformation_point.as_ref()), b);
            // Legacy 5.5 gives every video instance depth 0.
            common(
                &mut o,
                "instance",
                v.name.as_deref().unwrap_or(""),
                m,
                b,
                tp,
                0,
            );
            // "embedded video" for media embedded from an FLV.
            let embedded = v.library_item_name.as_deref().is_some_and(|n| {
                doc.dom
                    .media
                    .iter()
                    .flat_map(|l| l.iter())
                    .any(|m| m.name.as_deref() == Some(n) && m.is_embedded_flv())
            });
            o.insert(
                "instanceType".into(),
                json!(if embedded { "embedded video" } else { "video" }),
            );
            // A video object for ActionScript has no frames.
            o.insert("duration".into(), json!(0));
            o.insert("framerate".into(), json!(0));
            o.insert(
                "__libraryItem".into(),
                json!(v.library_item_name.clone().unwrap_or_default()),
            );
        }
        PageElement::Text(t) => {
            let m = matrix_of(t.matrix.as_ref());
            let tp = transform_point(m, None, b);
            common(
                &mut o,
                "text",
                t.name.as_deref().unwrap_or(""),
                m,
                b,
                tp,
                depth,
            );
            text(&mut o, t);
        }
        PageElement::Shape(s) => {
            let r = b;
            // Centres round down to whole twips.
            let fl = |v: f64| (v * 20.0 + 1e-4).floor() / 20.0;
            // The centre of the bounds rounded to twips, rounded down.
            let (cx, cy) = r.map_or((0.0, 0.0), |r| {
                (fl((tw(r.0) + tw(r.2)) / 2.0), fl((tw(r.1) + tw(r.3)) / 2.0))
            });
            // A drawing object's matrix is its stored one; a merge shape's is the stored scale
            // and skew with a translation to its centre.
            let stored = matrix_of(s.matrix.as_ref());
            let m = if s.is_drawing_object == Some(true) {
                stored
            } else {
                [stored[0], stored[1], stored[2], stored[3], cx, cy]
            };
            common(&mut o, "shape", "", m, r, (cx, cy), depth);
            // JSFL reports drawing objects as groups (with no members).
            let object = s.is_drawing_object.unwrap_or(false);
            o.insert("isGroup".into(), json!(object));
            o.insert("isDrawingObject".into(), json!(object));
            o.insert("isRectangleObject".into(), json!(false));
            o.insert("isOvalObject".into(), json!(false));
            geometry(&mut o);
            // Where the geometry is read from on demand (`__geometry`).
            o.insert("__shape".into(), json!(LOC.with(|l| l.borrow().clone())));
            if object {
                o.insert("members".into(), json!([]));
            }
        }
        PageElement::Group(g) => {
            let r = b;
            // A group's centre rounds down to whole twips.
            let fl = |v: f64| (v * 20.0 + 1e-4).floor() / 20.0;
            // The centre of the bounds rounded to twips, rounded down.
            let (cx, cy) = r.map_or((0.0, 0.0), |r| {
                (fl((tw(r.0) + tw(r.2)) / 2.0), fl((tw(r.1) + tw(r.3)) / 2.0))
            });
            // A group reports a translation to its centre: legacy 5.5 ignores a stored group matrix
            // when it opens a document (it reports one only in the session that transformed the
            // group).
            let m = [1.0, 0.0, 0.0, 1.0, cx, cy];
            common(&mut o, "shape", "", m, r, (cx, cy), depth);
            o.insert("isGroup".into(), json!(true));
            o.insert("isDrawingObject".into(), json!(false));
            o.insert("isRectangleObject".into(), json!(false));
            o.insert("isOvalObject".into(), json!(false));
            geometry(&mut o);
            o.insert("__shape".into(), json!(LOC.with(|l| l.borrow().clone())));
            // A group's raw shape is not among its members in legacy 5.5 (its geometry is).
            let members: Vec<Value> = g
                .members
                .iter()
                .flat_map(|l| l.items.iter())
                .enumerate()
                .filter_map(|(k, it)| match it {
                    ide_model::Item::Typed(m) => Some((k, m)),
                    ide_model::Item::Other(_) => None,
                })
                .filter(
                    |(_, m)| !matches!(m, PageElement::Shape(s) if s.is_drawing_object != Some(true)),
                )
                .enumerate()
                .map(|(i, (k, m))| at(json!(k), || element(doc, m, i, None)))
                .collect();
            o.insert("members".into(), json!(members));
            // Every item in the model's order, for selections inside the group (group-editing
            // mode): a member's place in `members`, or a raw shape.
            let mut member = 0;
            let inner: Vec<Value> = g
                .members
                .iter()
                .flat_map(|l| l.items.iter())
                .enumerate()
                .map(|(k, it)| match it {
                    ide_model::Item::Typed(PageElement::Shape(s))
                        if s.is_drawing_object != Some(true) =>
                    {
                        at(json!(k), || {
                            element(doc, &PageElement::Shape(s.clone()), 0, None)
                        })
                    }
                    ide_model::Item::Typed(_) => {
                        member += 1;
                        json!(member - 1)
                    }
                    ide_model::Item::Other(_) => Value::Null,
                })
                .collect();
            o.insert("__inner".into(), json!(inner));
        }
        // Legacy 5.5 reports a primitive as a group (no members) whose matrix has the stored scale
        // and skew and a translation to its centre (rounded down to twips), with the geometry Break
        // Apart would make (j1-batch, FacebookPhotosTV_16x9).
        PageElement::Primitive(p) => {
            let stored = matrix_of(p.matrix.as_ref());
            let tp = transform_point(stored, tp_of(p.transformation_point.as_ref()), b);
            let fl = |v: f64| (v * 20.0 + 1e-4).floor() / 20.0;
            let (cx, cy) = b.map_or((stored[4], stored[5]), |r| {
                (fl((tw(r.0) + tw(r.2)) / 2.0), fl((tw(r.1) + tw(r.3)) / 2.0))
            });
            let m = [stored[0], stored[1], stored[2], stored[3], cx, cy];
            common(&mut o, "shape", "", m, b, tp, depth);
            o.insert("isGroup".into(), json!(true));
            o.insert("isDrawingObject".into(), json!(false));
            o.insert(
                "isRectangleObject".into(),
                json!(p.kind == "DOMRectangleObject"),
            );
            o.insert("isOvalObject".into(), json!(p.kind == "DOMOvalObject"));
            // The Oval and Rectangle objects' own properties (read-only; set with
            // setOvalObjectProperty / setRectangleObjectProperty).
            let opts = ide_command::primitive::Options::of(p);
            if p.kind == "DOMOvalObject" {
                o.insert("startAngle".into(), json!(num(opts.start)));
                o.insert("endAngle".into(), json!(num(opts.end)));
                o.insert("innerRadius".into(), json!(num(opts.inner)));
                o.insert("closePath".into(), json!(opts.close));
            } else {
                o.insert("topLeftRadius".into(), json!(num(opts.radii[0])));
                o.insert("topRightRadius".into(), json!(num(opts.radii[1])));
                o.insert("bottomRightRadius".into(), json!(num(opts.radii[2])));
                o.insert("bottomLeftRadius".into(), json!(num(opts.radii[3])));
                o.insert("lockFlag".into(), json!(opts.lock));
            }
            geometry(&mut o);
            o.insert("__shape".into(), json!(LOC.with(|l| l.borrow().clone())));
            o.insert("members".into(), json!([]));
        }
    }
    space(doc, e, &mut o, b, fonts.as_deref());
    Value::Object(o)
}

/// `transformationPoint` and `objectSpaceBounds`, properties legacy 5.5 has though its manual
/// leaves them out. A shape's (raw, group, drawing object, primitive) are on the stage: its
/// transformation point, and its bounds with half its widest stroke around them. Any other
/// element's are in its own space: the point getTransformationPoint gives, and its content's bounds
/// (with half the widest stroke) whatever its matrix.
fn space(
    doc: &Document,
    e: &PageElement,
    o: &mut Obj,
    b: Option<Rect>,
    fonts: Option<&ide_render::fonts::FontDb>,
) {
    let f = |k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let shape = matches!(
        e,
        PageElement::Shape(_) | PageElement::Group(_) | PageElement::Primitive(_)
    );
    let (tx, ty) = (f("transformX"), f("transformY"));
    let tp = if shape {
        (tx, ty)
    } else {
        // Back through the matrix, to the twip (as getTransformationPoint).
        let m = &o["matrix"];
        let g = |k: &str| m.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let (a, bb, c, d) = (g("a"), g("b"), g("c"), g("d"));
        let det = a * d - bb * c;
        if det == 0.0 {
            (0.0, 0.0)
        } else {
            let (x, y) = (tx - g("tx"), ty - g("ty"));
            let r = |v: f64| (v * 20.0).round() / 20.0;
            (r((d * x - c * y) / det), r((a * y - bb * x) / det))
        }
    };
    o.insert(
        "transformationPoint".into(),
        json!({ "x": num(tp.0), "y": num(tp.1) }),
    );
    let own = if shape {
        b
    } else {
        let mut flat = e.clone();
        match &mut flat {
            PageElement::SymbolInstance(i) => i.matrix = None,
            PageElement::BitmapInstance(i) => i.matrix = None,
            PageElement::Video(v) => v.matrix = None,
            PageElement::Text(t) => t.matrix = None,
            _ => {}
        }
        bounds::element(doc, &flat, 0, fonts)
    };
    let h = ide_command::widest_stroke(doc, e, 0) / 2.0;
    let (l, t, r, bt) = own.unwrap_or((0.0, 0.0, 0.0, 0.0));
    let v = |x: f64| num(legacy_tx(tw(x)));
    o.insert(
        "objectSpaceBounds".into(),
        json!({ "left": v(l - h), "top": v(t - h), "right": v(r + h), "bottom": v(bt + h) }),
    );
}

/// A component instance's (or compiled clip's) parameters, as JSFL's `parameters`.
fn parameters(doc: &Document, i: &ide_model::element::SymbolInstance) -> Value {
    let text = ide_command::component::brought_up(doc, i).or_else(|| {
        i.extra.children.iter().find_map(|(_, n)| match n {
            ide_xfl::xml::Node::Element(e) if e.name == "parametersAsXML" => Some(e.text()),
            _ => None,
        })
    });
    let ps: Vec<Value> = ide_command::component::parse(&text.unwrap_or_default())
        .into_iter()
        .map(|p| {
            // Values as text, whatever their type; a List's value is its choices, each a parameter
            // of its own (name "", the choice), `listIndex` the chosen one.
            let list = p.kind == "List";
            let value = if list {
                json!(
                    p.choices
                        .iter()
                        .map(|c| json!({"name": "", "value": c, "valueType": "List"}))
                        .collect::<Vec<_>>()
                )
            } else {
                json!(p.value)
            };
            let index = if list {
                p.choices.iter().position(|c| *c == p.value).unwrap_or(0)
            } else {
                0
            };
            json!({
                "name": p.name,
                "value": value,
                "valueType": p.kind,
                "listIndex": index,
                "category": p.category,
                "verbose": if p.verbose { 1 } else { 0 },
            })
        })
        .collect();
    json!(ps)
}

/// Elements the model keeps as XML: compiled-clip (component) instances.
fn other_element(doc: &Document, x: &ide_xfl::xml::Element, depth: usize) -> Option<Value> {
    if x.name != "DOMCompiledClipInstance" {
        return None;
    }
    let m = x
        .child("matrix")
        .and_then(|w| w.child("Matrix"))
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |e| {
            <ide_model::geom::Matrix as ide_model::XmlNode>::from_xml(e).values()
        });
    let item_name = x.attr("libraryItemName").unwrap_or("");
    // The component's size comes from its library item's movie rectangle (twips).
    let item = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|i| i.name.as_deref() == Some(item_name));
    let rect = item.map(|i| {
        let a = |k: &str| {
            extra_attr(&i.extra, k)
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0)
                / 20.0
        };
        (
            a("movieRectLeft"),
            a("movieRectTop"),
            a("movieRectRight"),
            a("movieRectBottom"),
        )
    });
    let b = rect.map(|r| bounds::transform(m, r));
    let tp = transform_point(m, None, b);
    let mut o = Obj::new();
    common(
        &mut o,
        "instance",
        x.attr("name").unwrap_or(""),
        m,
        b,
        tp,
        depth,
    );
    o.insert("instanceType".into(), json!("compiled clip"));
    o.insert("actionScript".into(), json!(""));
    o.insert("__libraryItem".into(), json!(item_name));
    Some(Value::Object(o))
}

/// Shape geometry: empty here; a shape's comes on demand (`__geometry`, `geometry.rs`).
fn geometry(o: &mut Obj) {
    o.insert("vertices".into(), json!([]));
    o.insert("edges".into(), json!([]));
    o.insert("contours".into(), json!([]));
}

fn color(o: &mut Obj, c: Option<&ColorTransform>) {
    let t = c.cloned().unwrap_or_default();
    let mode = if t.brightness.is_some() {
        "brightness"
    } else if t.tint_multiplier.is_some() || t.tint_color.is_some() {
        "tint"
    } else if [t.red_multiplier, t.green_multiplier, t.blue_multiplier]
        .iter()
        .all(|v| v.is_none_or(|v| v == 1.0))
        && [t.red_offset, t.green_offset, t.blue_offset, t.alpha_offset]
            .iter()
            .all(|v| v.is_none_or(|v| v == 0.0))
    {
        if t.advanced {
            "advanced"
        } else if t.alpha_multiplier.is_some() {
            "alpha"
        } else {
            "none"
        }
    } else {
        "advanced"
    };
    // Legacy 5.5 reports whole percents and amounts.
    let pct = |v: Option<f64>| num((v.unwrap_or(1.0) * 100.0).round());
    let amt = |v: Option<f64>| num(v.unwrap_or(0.0).round());
    let mut terms = (
        t.red_multiplier,
        t.green_multiplier,
        t.blue_multiplier,
        t.red_offset,
        t.green_offset,
        t.blue_offset,
    );
    if let Some(b) = t.brightness {
        let k = Some(1.0 - b.abs());
        let off = Some(if b > 0.0 { b * 255.0 } else { 0.0 });
        terms = (k, k, k, off, off, off);
    } else if let Some(tm) = t.tint_multiplier {
        let col = u32::from_str_radix(
            t.tint_color
                .as_deref()
                .unwrap_or("#000000")
                .trim_start_matches('#'),
            16,
        )
        .unwrap_or(0);
        let ch = |s: u32| Some(f64::from((col >> s) & 0xFF) * tm);
        let k = Some(1.0 - tm);
        terms = (k, k, k, ch(16), ch(8), ch(0));
    }
    o.insert("colorMode".into(), json!(mode));
    o.insert("colorAlphaPercent".into(), pct(t.alpha_multiplier));
    o.insert("colorAlphaAmount".into(), amt(t.alpha_offset));
    o.insert("colorRedPercent".into(), pct(terms.0));
    o.insert("colorRedAmount".into(), amt(terms.3));
    o.insert("colorGreenPercent".into(), pct(terms.1));
    o.insert("colorGreenAmount".into(), amt(terms.4));
    o.insert("colorBluePercent".into(), pct(terms.2));
    o.insert("colorBlueAmount".into(), amt(terms.5));
    if mode == "brightness" {
        o.insert(
            "brightness".into(),
            num(t.brightness.unwrap_or(0.0) * 100.0),
        );
    }
    if mode == "tint" {
        o.insert(
            "tintColor".into(),
            json!(lower_color(t.tint_color.as_deref(), "#000000")),
        );
        o.insert(
            "tintPercent".into(),
            num(t.tint_multiplier.unwrap_or(0.0) * 100.0),
        );
    }
}

fn filters(fs: &ide_model::List<ide_model::style::Filter>) -> Value {
    let out: Vec<Value> = fs
        .iter()
        .map(|f| {
            let name = match f.kind.as_str() {
                "DropShadowFilter" => "dropShadowFilter",
                "BlurFilter" => "blurFilter",
                "GlowFilter" => "glowFilter",
                "BevelFilter" => "bevelFilter",
                "GradientGlowFilter" => "gradientGlowFilter",
                "GradientBevelFilter" => "gradientBevelFilter",
                "AdjustColorFilter" => "adjustColorFilter",
                other => other,
            };
            // Every filter reports the same properties (strength as a percent).
            json!({
                "name": name,
                "enabled": f.is_enabled.unwrap_or(true),
                "angle": num(f.angle.unwrap_or(45.0)),
                "blurX": num(f.blur_x.unwrap_or(5.0)),
                "blurY": num(f.blur_y.unwrap_or(5.0)),
                "distance": num(f.distance.unwrap_or(5.0)),
                "color": filter_color(f),
                "knockout": f.knockout.unwrap_or(false),
                "inner": f.inner.unwrap_or(false),
                "hideObject": f.hide_object.unwrap_or(false),
                "quality": match f.quality.unwrap_or(1) { 3 => "high", 2 => "medium", _ => "low" },
                "strength": num((f.strength.unwrap_or(1.0) * 100.0).round()),
            })
        })
        .collect();
    json!(out)
}

/// A filter's colour: `#rrggbb`, with alpha appended when not opaque; a blur (which has
/// none) reports white, a glow red by default, others black.
fn filter_color(f: &ide_model::style::Filter) -> String {
    let default = match f.kind.as_str() {
        "BlurFilter" => "#ffffff",
        "GlowFilter" => "#ff0000",
        _ => "#000000",
    };
    let mut c = lower_color(f.color.as_deref(), default);
    if let Some(a) = f.alpha.filter(|a| *a != 1.0) {
        c.push_str(&format!(
            "{:02x}",
            (a * 255.0).round().clamp(0.0, 255.0) as u8
        ));
    }
    c
}

fn text(o: &mut Obj, t: &Text) {
    let kind = match t.kind.as_str() {
        "DOMDynamicText" => "dynamic",
        "DOMInputText" => "input",
        _ => "static",
    };
    let line_type = t.line_type.clone().unwrap_or_else(|| "single line".into());
    o.insert("textType".into(), json!(kind));
    // Accessibility: input text all of it, dynamic text the description, accessible and tab index,
    // static text none (legacy 5.5).
    if kind != "static" {
        if kind == "input" {
            o.insert("accName".into(), json!(t.acc_name.as_deref().unwrap_or("")));
            o.insert(
                "shortcut".into(),
                json!(t.shortcut.as_deref().unwrap_or("")),
            );
        }
        o.insert(
            "description".into(),
            json!(t.description.as_deref().unwrap_or("")),
        );
        o.insert("silent".into(), json!(t.silent == Some(true)));
        o.insert("tabIndex".into(), json!(t.tab_index.unwrap_or(0)));
    }
    o.insert(
        "fontRenderingMode".into(),
        json!(
            t.font_rendering_mode
                .clone()
                .unwrap_or_else(|| "advanced".into())
        ),
    );
    o.insert(
        "embedRanges".into(),
        json!(extra_attr(&t.extra, "embedRanges").unwrap_or("")),
    );
    o.insert("lineType".into(), json!(line_type));
    o.insert("maxCharacters".into(), json!(t.max_characters.unwrap_or(0)));
    o.insert(
        "orientation".into(),
        json!(t.orientation.clone().unwrap_or_else(|| "horizontal".into())),
    );
    o.insert(
        "renderAsHTML".into(),
        json!(t.render_as_html.unwrap_or(false)),
    );
    o.insert("selectable".into(), json!(t.is_selectable.unwrap_or(true)));
    o.insert(
        "variableName".into(),
        json!(t.variable_name.clone().unwrap_or_default()),
    );
    o.insert("border".into(), json!(t.border.unwrap_or(false)));
    o.insert("scrollable".into(), json!(t.scrollable.unwrap_or(false)));
    o.insert("autoExpand".into(), json!(t.auto_expand.unwrap_or(false)));
    o.insert(
        "antiAliasSharpness".into(),
        json!(t.anti_alias_sharpness.unwrap_or(0.0)),
    );
    o.insert(
        "antiAliasThickness".into(),
        json!(t.anti_alias_thickness.unwrap_or(0.0)),
    );
    o.insert(
        "useDeviceFonts".into(),
        json!(t.font_rendering_mode.as_deref() == Some("device")),
    );
    o.insert("embeddedCharacters".into(), json!(""));
    o.insert("embedVariantGlyphs".into(), json!(false));
    // Its Strings panel ID (a SplashCraft extension, jsfl-gaps A10).
    o.insert(
        "localizationStringID".into(),
        json!(t.localization_string_id.clone().unwrap_or_default()),
    );
    let mut all = String::new();
    let runs: Vec<Value> = t
        .text_runs
        .iter()
        .flat_map(|l| l.iter())
        .map(|r| {
            let chars = r
                .characters
                .as_ref()
                .map(|c| c.text.clone())
                .unwrap_or_default();
            all.push_str(&chars);
            let a = r
                .text_attrs
                .as_ref()
                .and_then(|w| w.get())
                .cloned()
                .unwrap_or_default();
            json!({ "characters": chars, "textAttrs": attrs(&a) })
        })
        .collect();
    let _ = all;
    o.insert("textRuns".into(), json!(runs));
}

fn attrs(a: &TextAttrs) -> Value {
    let (face, bold, italic) = face_of(
        a.face.as_deref().unwrap_or("Times New Roman"),
        a.bold.unwrap_or(false),
        a.italic.unwrap_or(false),
    );
    // A colour with alpha is reported as #rrggbbaa.
    let mut fill = lower_color(a.fill_color.as_deref(), "#000000");
    if let Some(al) = a.alpha.filter(|al| *al != 1.0) {
        fill.push_str(&format!(
            "{:02x}",
            (al * 255.0).round().clamp(0.0, 255.0) as u8
        ));
    }
    json!({
        "face": face,
        "size": num(a.size.unwrap_or(12.0)),
        "bold": bold,
        "italic": italic,
        "fillColor": fill,
        "alignment": a.alignment.clone().unwrap_or_else(|| "left".into()),
        // characterSpacing: the old name, kept by legacy 5.5 beside letterSpacing.
        "characterSpacing": num(a.letter_spacing.unwrap_or(0.0)),
        "letterSpacing": num(a.letter_spacing.unwrap_or(0.0)),
        "lineSpacing": num(a.line_spacing.unwrap_or(2.0)),
        "indent": num(a.indent.unwrap_or(0.0)),
        "leftMargin": num(a.left_margin.unwrap_or(0.0)),
        "rightMargin": num(a.right_margin.unwrap_or(0.0)),
        "url": a.url.clone().unwrap_or_default(),
        "target": a.target.clone().unwrap_or_default(),
        "autoKern": a.auto_kern.unwrap_or(true),
        "characterPosition": a.character_position.clone().unwrap_or_else(|| "normal".into()),
        "rotation": a.rotation.unwrap_or(false),
        // Written `aliasText="false"` for anti-alias for readability; absent is true.
        "aliasText": a.alias_text.unwrap_or(true),
    })
}

/// The library's items: folders, symbols, media, fonts, each in the document's order.
/// Legacy 5.5's order within a group is the order it loaded the items in (roughly: the document's
/// symbol list, each symbol followed by the symbols it uses), which is not reproduced exactly yet;
/// `splashcraft-cli json-diff` matches items by name.
///
/// Without `timelines`, a symbol's `timeline` only says that it has one (`true`).
pub(crate) fn items(doc: &Document, timelines: bool) -> Vec<Value> {
    let d = &doc.dom;
    let mut out: Vec<(String, Value)> = Vec::new();
    let mut groups: Vec<usize> = Vec::new();
    for f in d.folders.iter().flat_map(|l| l.iter()) {
        let name = f.name.clone().unwrap_or_default();
        out.push((name.clone(), json!({ "name": name, "itemType": "folder" })));
        groups.push(0);
    }
    for s in listed_symbols(doc) {
        let it = &s.item;
        let name = it.name.clone().unwrap_or_default();
        let mut o = Obj::new();
        o.insert("name".into(), json!(name));
        let t = it.symbol_type().to_owned();
        o.insert("itemType".into(), json!(t));
        linkage(
            &mut o,
            it.linkage_export_for_as,
            it.linkage_export_for_rs,
            it.linkage_import_for_rs,
            it.linkage_export_in_first_frame,
            &it.linkage_url,
            [
                &it.linkage_identifier,
                &it.linkage_class_name,
                &it.linkage_base_class,
            ],
        );
        o.insert("symbolType".into(), json!(t));
        o.insert(
            "sourceFilePath".into(),
            json!(
                it.source_fla_filepath
                    .clone()
                    .unwrap_or_default()
                    .replace('\\', "/")
            ),
        );
        // Also without a source file: "" and false (legacy 5.5 reported neither then: jsfl-gaps
        // B33).
        o.insert(
            "sourceLibraryName".into(),
            json!(it.source_library_item_href.clone().unwrap_or_default()),
        );
        o.insert(
            "sourceAutoUpdate".into(),
            json!(it.source_auto_update == Some(true)),
        );
        o.insert(
            "scalingGrid".into(),
            json!(
                extra_attr(&it.extra, "scale9Grid") == Some("true") || it.scale_grid_left.is_some()
            ),
        );
        // Without guides: 0 on each side (legacy 5.5 reported -2147483.648: jsfl-gaps B18).
        let none = 0.0;
        o.insert(
            "scalingGridRect".into(),
            json!({
                "left": it.scale_grid_left.unwrap_or(none),
                "top": it.scale_grid_top.unwrap_or(none),
                "right": it.scale_grid_right.unwrap_or(none),
                "bottom": it.scale_grid_bottom.unwrap_or(none),
            }),
        );
        if let Some(tl) = it.timeline() {
            let v = if timelines {
                let key = json!({ "symbol": it.name.clone().unwrap_or_default() });
                at(key, || timeline(doc, tl))
            } else {
                Value::Bool(true)
            };
            o.insert("timeline".into(), v);
        }
        out.push((name, Value::Object(o)));
        groups.push(1);
    }
    for m in d
        .media
        .iter()
        .flat_map(|l| l.iter())
        .chain(d.fonts.iter().flat_map(|l| l.iter()))
    {
        let name = m.name.clone().unwrap_or_default();
        let mut o = Obj::new();
        o.insert("name".into(), json!(name));
        let kind = match m.kind.as_str() {
            "DOMBitmapItem" => "bitmap",
            "DOMSoundItem" => "sound",
            "DOMVideoItem" => "video",
            "DOMFontItem" => "font",
            "DOMCompiledClipItem" => "compiled clip",
            _ => "undefined",
        };
        o.insert("itemType".into(), json!(kind));
        // A video item's too (legacy 5.5 had them all undefined: jsfl-gaps B30).
        {
            linkage(
                &mut o,
                m.linkage_export_for_as,
                m.linkage_export_for_rs,
                m.linkage_import_for_rs,
                m.linkage_export_in_first_frame,
                &m.linkage_url,
                [
                    &m.linkage_identifier,
                    &m.linkage_class_name,
                    &m.linkage_base_class,
                ],
            );
        }
        // The imported file, as a URI (legacy 5.5: `bitmapItem.sourceFilePath`).
        if matches!(kind, "bitmap" | "sound")
            && let Some(p) = &m.source_external_filepath
        {
            o.insert(
                "sourceFilePath".into(),
                json!(crate::publishing::path_to_uri(&p.replace('\\', "/"))),
            );
        }
        match kind {
            "bitmap" => {
                // Photo (JPEG) is the default; lossless is written out.
                let photo = m.compression_type.as_deref() != Some("lossless");
                o.insert(
                    "compressionType".into(),
                    json!(if photo { "photo" } else { "lossless" }),
                );
                // −1: the imported JPEG's own quality is used.
                let imported = m.use_imported_jpeg_data.unwrap_or(true);
                if photo {
                    o.insert(
                        "quality".into(),
                        json!(if imported {
                            -1
                        } else {
                            i64::from(m.quality.unwrap_or(50))
                        }),
                    );
                }
                o.insert(
                    "allowSmoothing".into(),
                    json!(m.allow_smoothing.unwrap_or(false)),
                );
                if photo {
                    o.insert(
                        "useImportedJPEGQuality".into(),
                        json!(m.use_imported_jpeg_data.unwrap_or(true)),
                    );
                }
                // Reported for every bitmap, false unless set.
                o.insert(
                    "useDeblocking".into(),
                    json!(m.use_deblocking.unwrap_or(false)),
                );
                // "photo" for a JPEG imported, "lossless" for the rest (the manual; legacy 5.5
                // gives a PNG "lossless").
                let jpeg = m
                    .source_external_filepath
                    .as_deref()
                    .map(str::to_ascii_lowercase)
                    .is_some_and(|p| p.ends_with(".jpg") || p.ends_with(".jpeg"))
                    || m.bitmap_data_href
                        .as_deref()
                        .and_then(|h| doc.other.get(&format!("bin/{h}")))
                        .is_some_and(|b| b.starts_with(&[0xFF, 0xD8]));
                o.insert(
                    "originalCompressionType".into(),
                    json!(if jpeg { "photo" } else { "lossless" }),
                );
                file_date(&mut o, m);
            }
            "sound" => {
                sound_props(&mut o, m);
                file_date(&mut o, m);
            }
            // videoItem: a video object for ActionScript is "video", with no source file ("",
            // "00000000"); `sourceFileExists` and `sourceFileIsCurrent` are worked out from these
            // in the prelude.
            "video" => {
                let object = m.is_video_object();
                o.insert(
                    "videoType".into(),
                    json!(if m.is_embedded_flv() {
                        "embedded video"
                    } else {
                        "video"
                    }),
                );
                let path = m
                    .source_external_filepath
                    .as_deref()
                    .filter(|_| !object)
                    .map(|p| crate::publishing::path_to_uri(&p.replace('\\', "/")))
                    .unwrap_or_default();
                o.insert("sourceFilePath".into(), json!(path));
                let date = m
                    .source_last_modified
                    .filter(|_| !path.is_empty())
                    .map_or_else(|| "00000000".to_owned(), |t| format!("{t:08X}"));
                o.insert("fileLastModifiedDate".into(), json!(date));
            }
            "font" => {
                // Reported as the family with style flags, as text runs are.
                let (font, bold, italic) = face_of(
                    m.font.as_deref().unwrap_or(""),
                    m.bold.unwrap_or(false),
                    m.italic.unwrap_or(false),
                );
                o.insert("font".into(), json!(font));
                o.insert("size".into(), num(m.size.unwrap_or(12.0)));
                o.insert("bold".into(), json!(bold));
                o.insert("italic".into(), json!(italic));
                o.insert("bitmap".into(), json!(m.bitmap.unwrap_or(false)));
                o.insert(
                    "embedRanges".into(),
                    json!(m.embed_ranges.clone().unwrap_or_default()),
                );
                o.insert(
                    "embeddedCharacters".into(),
                    json!(m.embedded_characters.clone().unwrap_or_default()),
                );
                o.insert(
                    "embedVariantGlyphs".into(),
                    json!(m.include_font_variants == Some(true)),
                );
                o.insert(
                    "isDefineFont4Symbol".into(),
                    json!(m.is_define_font4 == Some(true)),
                );
            }
            _ => {}
        }
        groups.push(if kind == "font" { 3 } else { 2 });
        out.push((name, Value::Object(o)));
    }
    let mut keyed: Vec<(usize, usize, Value)> = out
        .into_iter()
        .zip(groups)
        .enumerate()
        .map(|(i, ((_, v), g))| (g, i, v))
        .collect();
    keyed.sort_by_key(|k| (k.0, k.1));
    keyed.into_iter().map(|(_, _, v)| v).collect()
}

/// `fileLastModifiedDate`: when the file was imported (`sourceLastImported`, the library's
/// only record of it), hexadecimal seconds since 1970 ("00000000" without one).
fn file_date(o: &mut Obj, m: &ide_model::LibItem) {
    let date = m
        .source_last_imported
        .filter(|_| m.source_external_filepath.is_some())
        .map_or_else(|| "00000000".to_owned(), |t| format!("{t:08x}"));
    o.insert("fileLastModifiedDate".into(), json!(date));
}

/// A sound item's compression properties, as legacy 5.5 reports them for each setting: only the
/// setting's own ones.
fn sound_props(o: &mut Obj, m: &ide_model::LibItem) {
    use ide_command::sound::Compression as C;
    let mp3_source = m.data_length.is_some();
    o.insert(
        "originalCompressionType".into(),
        json!(if mp3_source { "MP3" } else { "RAW" }),
    );
    let rate = |r: u32| json!(format!("{} kHz", ide_command::sound::rate_khz(r)));
    let c = C::of_item(m);
    o.insert(
        "compressionType".into(),
        json!(match c {
            C::Default | C::Disable => "Default",
            C::ImportedMp3 | C::Mp3 { .. } => "MP3",
            C::Adpcm { .. } => "ADPCM",
            C::Raw { .. } => "Raw",
            C::Speech { .. } => "Speech",
        }),
    );
    match c {
        C::ImportedMp3 => {
            o.insert("useImportedMP3Quality".into(), json!(true));
        }
        C::Mp3 {
            kbps,
            quality,
            mono,
        } => {
            if mp3_source {
                o.insert("useImportedMP3Quality".into(), json!(false));
            }
            o.insert("bitRate".into(), json!(format!("{kbps} kbps")));
            o.insert("quality".into(), json!(quality.label()));
            o.insert("convertStereoToMono".into(), json!(mono || kbps < 20));
        }
        C::Adpcm {
            bits,
            rate: r,
            mono,
        } => {
            o.insert("bits".into(), json!(format!("{bits} bit")));
            o.insert("sampleRate".into(), rate(r));
            o.insert("convertStereoToMono".into(), json!(mono));
        }
        C::Raw { rate: r, mono } => {
            o.insert("sampleRate".into(), rate(r));
            o.insert("convertStereoToMono".into(), json!(mono));
        }
        C::Speech { rate: r } => {
            o.insert("sampleRate".into(), rate(r));
            o.insert("convertStereoToMono".into(), json!(true));
        }
        C::Default | C::Disable => {}
    }
}

/// Linkage properties, the ones legacy 5.5 shows in each state (j1 to j6): not exported, the three
/// flags alone; exported, all but Import for runtime sharing; imported, none of the exporting ones.
fn linkage(
    o: &mut Obj,
    export_as: Option<bool>,
    export_rs: Option<bool>,
    import_rs: Option<bool>,
    first_frame: Option<bool>,
    url: &Option<String>,
    names: [&Option<String>; 3],
) {
    let export = export_as.unwrap_or(false);
    let rs = export_rs.unwrap_or(false);
    let import = import_rs == Some(true) && !export && !rs;
    // Runtime sharing's URL, with either sharing option on.
    if rs || import {
        o.insert("linkageURL".into(), json!(url.clone().unwrap_or_default()));
    }
    if !import {
        o.insert("linkageExportForAS".into(), json!(export));
        o.insert("linkageExportForRS".into(), json!(rs));
    }
    if !export && !rs {
        o.insert("linkageImportForRS".into(), json!(import));
    }
    if export || rs {
        let first = json!(first_frame.unwrap_or(true));
        o.insert("linkageExportInFirstFrame".into(), first);
    }
    if export || rs || import {
        let keys = ["linkageIdentifier", "linkageClassName", "linkageBaseClass"];
        for (k, v) in keys.into_iter().zip(names) {
            o.insert(k.into(), json!(v.clone().unwrap_or_default()));
        }
    }
}
