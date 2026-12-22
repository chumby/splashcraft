//! The `document` methods that came last (gap analysis §8 step 8): selection geometry, persistent
//! data on elements and items, 3D, the text rectangle and the mobile settings. Each does what
//! legacy 5.5 does, except where its JSFL broke: no "currently
//! unavailable" aborts, byte arrays read back.

use ide_command::persistent::{self as pd, Value as V};
use ide_command::{Command, ElementPath, FramePath};
use ide_model::{Document, PageElement, TimelineRef};
use serde_json::{Value, json};

use super::{Args, DocState, Env, apply, err, keyframe_at, layer_list, lift, path_of};

/// The file legacy 5.5 keeps `document.setMobileSettings`' XML in.
const MOBILE_SETTINGS: &str = "MobileSettings.xml";

/// The op `op` with arguments `a`; `Err("… is not supported yet")` for names it doesn't know.
pub(super) fn op(
    doc: &mut Document,
    st: &mut DocState,
    op: &str,
    a: &Args,
    tl: &TimelineRef,
    env: &mut Env,
) -> Result<Value, String> {
    let fonts = env.fonts;
    match op {
        // The selection's bounds (legacy 5.5 returns 0 for no selection).
        "getSelectionRect" => {
            return Ok(match selection_rect(doc, st, fonts) {
                Some(r) => json!({"left": r.0, "top": r.1, "right": r.2, "bottom": r.3}),
                None => json!(0),
            });
        }
        // A marquee: what it encloses (or touches, contact-sensitive), and of raw shapes the part
        // inside it, lifted into a floating shape as legacy 5.5 lifts it.
        "setSelectionRect" => {
            let r = rect_of(a.get(0)).ok_or("setSelectionRect: a rectangle")?;
            let replace = a.bool_or(1, true);
            let contact = a.bool_or(2, false);
            if replace {
                super::drop_floating(doc, st)?;
                st.selection.clear();
                st.part = None;
            }
            let mut got = Vec::new();
            let mut part = None;
            for (li, l) in layer_list(doc, tl).iter().enumerate() {
                if l.locked == Some(true) || l.visible == Some(false) {
                    continue;
                }
                let Some(f) = keyframe_at(doc, tl, li, st.frame) else {
                    continue;
                };
                let list = ide_command::frame_elements(doc, &f)
                    .map(|l| l.items)
                    .unwrap_or_default();
                for (i, it) in list.iter().enumerate() {
                    let ide_model::Item::Typed(e) = it else {
                        continue;
                    };
                    let path = ElementPath {
                        timeline: tl.clone(),
                        layer: li,
                        keyframe: f.keyframe,
                        element: vec![i],
                    };
                    if e.is_locked() {
                        continue;
                    }
                    if ide_command::is_merge_shape(doc, &path) {
                        if part.is_none()
                            && let Some(p) = shape_part(doc, &f, r)
                        {
                            part = Some((f.clone(), p));
                        }
                        continue;
                    }
                    let Some(b) = crate::bounds::element(doc, e, 0, fonts) else {
                        continue;
                    };
                    let inside = if contact {
                        b.0 <= r.2 && b.2 >= r.0 && b.1 <= r.3 && b.3 >= r.1
                    } else {
                        b.0 >= r.0 && b.2 <= r.2 && b.1 >= r.1 && b.3 <= r.3
                    };
                    if inside {
                        got.push(path);
                    }
                }
            }
            if let Some(p) = part {
                let keep = std::mem::take(&mut st.selection);
                st.part = Some(p);
                lift(doc, st)?;
                let mut sel = keep;
                sel.append(&mut st.selection);
                st.selection = sel;
            }
            for p in got {
                if !st.selection.contains(&p) {
                    st.selection.push(p);
                }
            }
        }
        // Moves and resizes the selection to the rectangle.
        "setSelectionBounds" => {
            let to = rect_of(a.get(0)).ok_or("setSelectionBounds: a rectangle")?;
            lift(doc, st)?;
            let Some(r) = selection_rect(doc, st, fonts) else {
                return Ok(Value::Null);
            };
            let (w, h) = (r.2 - r.0, r.3 - r.1);
            let sx = if w > 0.0 { (to.2 - to.0) / w } else { 1.0 };
            let sy = if h > 0.0 { (to.3 - to.1) / h } else { 1.0 };
            let by = [sx, 0.0, 0.0, sy, to.0 - sx * r.0, to.1 - sy * r.1];
            if by != [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] {
                let cmds = st
                    .selection
                    .iter()
                    .map(|p| Command::Transform {
                        path: p.clone(),
                        by,
                    })
                    .collect();
                apply(doc, &Command::Batch(cmds))?;
            }
        }
        // A general transformation about the selection's transformation point.
        "transformSelection" => {
            let n = |i: usize, d: f64| a.get(i).and_then(Value::as_f64).unwrap_or(d);
            let m = [n(0, 1.0), n(1, 0.0), n(2, 0.0), n(3, 1.0)];
            lift(doc, st)?;
            if st.selection.is_empty() {
                return Ok(Value::Null);
            }
            let op = ide_command::transform::Op::Matrix(m);
            if let Some(c) =
                ide_command::transform::apply_script(doc, &st.selection, op).map_err(err)?
            {
                apply(doc, &c)?;
            }
        }
        // Modify ▸ Arrange ▸ Unlock All (legacy 5.5 aborts the script when nothing is locked; here
        // nothing happens).
        "unlockAllElements" => match (st.group.as_ref()).map_or_else(
            || ide_command::unlock_all(doc, tl, st.frame),
            |g| ide_command::unlock_members(doc, &g.frame),
        ) {
            Ok((c, _)) => apply(doc, &c)?,
            Err(ide_command::Error::NoElement) => {}
            Err(e) => return Err(err(e)),
        },
        // Persistent data: on the selection, on one element, on a library item.
        "addDataToSelection" | "removeDataFromSelection" => {
            let name = a.str(0).unwrap_or_default();
            let v = (op == "addDataToSelection")
                .then(|| data_value(a.str(1).as_deref(), a.get(2)))
                .transpose()?;
            if let Some(c) =
                pd::set_on_elements(doc, &st.selection, &name, v.as_ref()).map_err(err)?
            {
                apply(doc, &c)?;
            }
        }
        "setElementData" | "removeElementData" => {
            let path = path_of(a.get(0), tl)?;
            let name = a.str(1).unwrap_or_default();
            let v = (op == "setElementData")
                .then(|| data_value(a.str(2).as_deref(), a.get(3)))
                .transpose()?;
            let paths = [path];
            if let Some(c) = pd::set_on_elements(doc, &paths, &name, v.as_ref()).map_err(err)? {
                apply(doc, &c)?;
            }
        }
        "getElementData" | "hasElementData" => {
            let path = path_of(a.get(0), tl)?;
            let name = a.str(1).unwrap_or_default();
            let v = ide_command::element(doc, &path)
                .and_then(pd::element_extra)
                .and_then(|x| pd::get_in(x, &name));
            return Ok(found(op == "hasElementData", v));
        }
        "setItemData" | "removeItemData" => {
            let item = a.str(0).unwrap_or_default();
            let name = a.str(1).unwrap_or_default();
            let v = (op == "setItemData")
                .then(|| data_value(a.str(2).as_deref(), a.get(3)))
                .transpose()?;
            if let Some(c) = pd::set_on_item(doc, &item, &name, v.as_ref()).map_err(err)? {
                apply(doc, &c)?;
            }
        }
        "getItemData" | "hasItemData" => {
            let item = a.str(0).unwrap_or_default();
            let name = a.str(1).unwrap_or_default();
            let v = pd::item_extra(doc, &item).and_then(|x| pd::get_in(x, &name));
            return Ok(found(op == "hasItemData", v));
        }
        // The 3D Rotation and 3D Translation tools on the selected movie clips (angles add; a local
        // move goes along the clip's own axes).
        "rotate3DSelection" | "translate3DSelection" | "translate3DCenter" => {
            let p = a.get(0).cloned().unwrap_or(Value::Null);
            let v = |k: &str| p[k].as_f64().unwrap_or(0.0);
            let d = [v("x"), v("y"), v("z")];
            let global = a.bool_or(1, true);
            let clips: Vec<ElementPath> = st
                .selection
                .iter()
                .filter(|p| ide_command::element(doc, p).is_some_and(ide_command::three_d::capable))
                .cloned()
                .collect();
            for path in clips {
                let one = std::slice::from_ref(&path);
                let Some(PageElement::SymbolInstance(i)) =
                    ide_command::element(doc, &path).cloned()
                else {
                    continue;
                };
                let c = match op {
                    "rotate3DSelection" => {
                        ide_command::three_d::turn_by_script(doc, one, st.frame, d, !global)
                    }
                    "translate3DSelection" => {
                        let by = if global {
                            d
                        } else {
                            let r = ide_command::three_d::state(&i).matrix.r;
                            [0, 1, 2].map(|j| d[0] * r[0][j] + d[1] * r[1][j] + d[2] * r[2][j])
                        };
                        ide_command::three_d::move_by(doc, one, st.frame, by)
                    }
                    // The centre, in the clip's own coordinates before its 3D matrix.
                    _ => {
                        let m = ide_command::element_matrix(&PageElement::SymbolInstance(i))
                            .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                        let x = m[0] * d[0] + m[2] * d[1] + m[4];
                        let y = m[1] * d[0] + m[3] * d[1] + m[5];
                        ide_command::three_d::set_centre(
                            doc,
                            one,
                            st.frame,
                            [Some(x), Some(y), Some(d[2])],
                        )
                    }
                };
                apply(doc, &c.map_err(err)?)?;
            }
        }
        // The selected text field flows in the rectangle: its box at the rectangle's left and top,
        // fixed to its width less the 2 px gutter (a 200 px rectangle makes a field 202 px wide
        // with its gutters).
        "setTextRectangle" => {
            let r = rect_of(a.get(0)).ok_or("setTextRectangle: a rectangle")?;
            let Some(path) = st
                .selection
                .iter()
                .find(|p| matches!(ide_command::element(doc, p), Some(PageElement::Text(_))))
                .cloned()
            else {
                return Ok(json!(false));
            };
            let Some(PageElement::Text(mut t)) = ide_command::element(doc, &path).cloned() else {
                return Ok(json!(false));
            };
            let tw = |v: f64| (v * 20.0).round() / 20.0;
            t.auto_expand = None;
            t.width = Some(tw((r.2 - r.0 - 2.0).max(0.0)));
            if !matches!(
                ide_command::text::Kind::of(&t.kind),
                ide_command::text::Kind::Static
            ) {
                t.height = Some(tw((r.3 - r.1 - 4.0).max(0.0)));
            }
            let mut m = t
                .matrix
                .as_ref()
                .and_then(|w| w.get())
                .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
            let left = t.left.unwrap_or(0.0);
            m[4] = tw(r.0 + 2.0 - left);
            m[5] = tw(r.1 + 2.0);
            ide_command::set_matrix(&mut t.matrix, m);
            let measured = super::measure(&t, fonts);
            ide_command::text::fit(&mut t, measured);
            apply(
                doc,
                &Command::Replace {
                    path,
                    element: Box::new(PageElement::Text(t)),
                },
            )?;
            return Ok(json!(true));
        }
        // Mobile settings: XML kept in MobileSettings.xml (true when it parses).
        "getMobileSettings" => {
            let s = doc
                .other
                .files
                .get(MOBILE_SETTINGS)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            return Ok(json!(s));
        }
        "setMobileSettings" => {
            let s = a.str(0).unwrap_or_default();
            if ide_xfl::xml::parse(s.as_bytes()).is_err() {
                return Ok(json!(false));
            }
            let c = Command::SetLibrary {
                media: doc.dom.media.clone(),
                files: vec![(MOBILE_SETTINGS.into(), Some(s.into_bytes().into()))],
            };
            apply(doc, &c)?;
            return Ok(json!(true));
        }
        // timeline.setGuidelines: the guides of `<guidelines>` XML (getGuidelines' form); false for
        // anything else (legacy 5.5 returns 0 either way: the manual's Boolean).
        "setGuidelines" => {
            let x = a.str(0).unwrap_or_default();
            if ide_xfl::xml::parse(x.as_bytes()).is_err() || !x.contains("<guidelines") {
                return Ok(json!(false));
            }
            let t = ide_model::Timeline {
                guides: Some(x),
                ..Default::default()
            };
            let c = Command::SetGuides {
                timeline: tl.clone(),
                guides: t.guide_lines(),
            };
            apply(doc, &c)?;
            return Ok(json!(true));
        }
        // timeline.copyMotionAsAS3 (missing in legacy 5.5): the selected motion tween's code, as
        // Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0 makes it (the script puts it on the
        // clipboard); null without a motion tween there.
        "motionAsAS3" => {
            let (layer, frame) = st
                .frame_selection
                .first()
                .map_or((st.layer, st.frame), |&(l, f, _)| (l, f));
            return Ok(
                match ide_command::motion::span_at(doc, tl, layer, frame)
                    .and_then(|(fp, _)| ide_command::motion_as3::code(doc, &fp).ok())
                {
                    Some(code) => json!(code),
                    None => Value::Null,
                },
            );
        }
        // library.expandFolder(bExpand, bRecurse, namePath): opens or closes the folder named (else
        // the selected one) and with bRecurse the folders in it; false when it is no folder (legacy
        // 5.5 aborts for a name that isn't there: the manual's false).
        "expandLibraryFolder" => {
            let expand = a.bool_or(0, false);
            let recurse = a.bool_or(1, false);
            let Some(path) = a.str(2).or_else(|| st.library_selection.first().cloned()) else {
                return Ok(json!(false));
            };
            let found = doc
                .dom
                .folders
                .iter()
                .flat_map(|l| l.iter())
                .any(|f| f.name.as_deref() == Some(path.as_str()));
            if !found {
                return Ok(json!(false));
            }
            let mut new = doc.clone();
            let inside = format!("{path}/");
            for f in new.dom.folders.iter_mut().flat_map(|l| l.iter_mut()) {
                let n = f.name.as_deref().unwrap_or("");
                if n == path || recurse && n.starts_with(&inside) {
                    f.is_expanded = expand.then_some(true);
                }
            }
            let c = ide_command::library::diff(doc, &new);
            apply(doc, &c)?;
            return Ok(json!(true));
        }
        // library.importEmbeddedSWF: a compiled clip from the SWF's bytes (selected, as an
        // import leaves it).
        "importEmbeddedSWF" => {
            let linkage = a.str(0).unwrap_or_default();
            let bytes: Vec<u8> = a
                .get(1)
                .and_then(Value::as_array)
                .map(|v| v.iter().map(|b| b.as_u64().unwrap_or(0) as u8).collect())
                .unwrap_or_default();
            let lib = a.str(2).unwrap_or_else(|| linkage.clone());
            let (c, name) =
                ide_command::compiled_clip::embed(doc, &linkage, &bytes, &lib, super::now())
                    .map_err(|e| format!("importEmbeddedSWF: {e}"))?;
            apply(doc, &c)?;
            st.library_selection = vec![name];
        }
        o => return Err(format!("{o} is not supported yet")),
    }
    Ok(Value::Null)
}

/// `{left, top, right, bottom}` as `(left, top, right, bottom)`, sides in order.
fn rect_of(v: Option<&Value>) -> Option<(f64, f64, f64, f64)> {
    let v = v?;
    let n = |k: &str| v[k].as_f64();
    let (l, t, r, b) = (n("left")?, n("top")?, n("right")?, n("bottom")?);
    Some((l.min(r), t.min(b), l.max(r), t.max(b)))
}

/// The union of the selected elements' bounds (a selected raw shape part: its shape's).
fn selection_rect(
    doc: &Document,
    st: &DocState,
    fonts: Option<&ide_render::fonts::FontDb>,
) -> Option<crate::bounds::Rect> {
    let mut r = None;
    for p in &st.selection {
        if let Some(e) = ide_command::element(doc, p) {
            r = crate::bounds::union(r, crate::bounds::element(doc, e, 0, fonts));
        }
    }
    if let Some((f, _)) = &st.part
        && let Some(i) = super::merge_index(doc, f)
    {
        let p = ElementPath {
            timeline: f.timeline.clone(),
            layer: f.layer,
            keyframe: f.keyframe,
            element: vec![i],
        };
        if let Some(e) = ide_command::element(doc, &p) {
            r = crate::bounds::union(r, crate::bounds::element(doc, e, 0, fonts));
        }
    }
    r
}

/// The part of keyframe `f`'s raw shape inside rectangle `r` (pixels).
fn shape_part(
    doc: &Document,
    f: &FramePath,
    r: (f64, f64, f64, f64),
) -> Option<ide_geom::select::Part> {
    let map = ide_command::merge_map(doc, f)?;
    let pts: Vec<(f64, f64)> = [(r.0, r.1), (r.2, r.1), (r.2, r.3), (r.0, r.3), (r.0, r.1)]
        .iter()
        .map(|p| (p.0 * 20.0, p.1 * 20.0))
        .collect();
    let region = ide_geom::ops::lasso_region(&pts, 1);
    ide_geom::select::Part::within(&map, region)
}

/// A persistent value from JSFL's type name and data.
pub(super) fn data_value(kind: Option<&str>, v: Option<&Value>) -> Result<V, String> {
    let v = v.cloned().unwrap_or(Value::Null);
    let num = |x: &Value| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))
            .unwrap_or(0.0)
    };
    let list = || -> Vec<Value> {
        match &v {
            Value::Array(a) => a.clone(),
            Value::String(s) => s.split(',').map(|x| Value::String(x.to_owned())).collect(),
            Value::Null => Vec::new(),
            x => vec![x.clone()],
        }
    };
    Ok(match kind.unwrap_or("string") {
        "integer" => V::Integer(num(&v) as i64),
        "double" => V::Double(num(&v)),
        "integerArray" => V::Integers(list().iter().map(|x| num(x) as i64).collect()),
        "doubleArray" => V::Doubles(list().iter().map(num).collect()),
        "byteArray" => V::Bytes(list().iter().map(|x| (num(x) as i64 & 255) as u8).collect()),
        "string" => V::Text(v.as_str().map_or_else(|| v.to_string(), str::to_owned)),
        k => return Err(format!("unknown data type \"{k}\"")),
    })
}

/// A stored value as JSFL reads it (0 when there is none, as legacy 5.5), or whether there is one.
pub(super) fn found(has: bool, v: Option<V>) -> Value {
    if has {
        return json!(v.is_some());
    }
    match v {
        None => json!(0),
        Some(V::Integer(n)) => json!(n),
        Some(V::Double(d)) => json!(d),
        Some(V::Text(t)) => json!(t),
        Some(V::Integers(v)) => json!(v),
        Some(V::Doubles(v)) => json!(v),
        Some(V::Bytes(v)) => json!(v),
    }
}
