//! Drawing new things, and the fill and stroke they and the selection have.

use super::*;

/// Runs `call` if it is one of these (`None`: it isn't).
pub(super) fn op(
    doc: &mut Document,
    st: &mut DocState,
    call: &Call,
    env: &mut Env,
) -> Result<Option<Value>, String> {
    let op = call.op;
    let a = &call.args;
    let tl = call.timeline.clone();
    let cur = call.layer;
    let object_drawing = call.object_drawing;
    let fonts = env.fonts;
    match op {
        // Drawing.
        "setCustomFill" => {
            let v = a.get(0).cloned().unwrap_or(Value::Null);
            // setFillColor's: the toolbar's fill is kept when something it fills is selected.
            let kept = (v["selectionOnly"] == true
                && (st.part.is_some()
                    || st.selection.iter().any(|p| {
                        ide_command::restyle::can_restyle(doc, p)
                            || ide_command::is_merge_shape(doc, p)
                            || is_floating(doc, p)
                            || matches!(ide_command::element(doc, p), Some(PageElement::Text(_)))
                    })))
            .then(|| env.toolbar.fill.clone());
            env.toolbar.fill = if v["style"].as_str() == Some("bitmap") {
                // A library bitmap (bitmapPath): the toolbar keeps its fill when there is none.
                match v["bitmapPath"]
                    .as_str()
                    .and_then(|n| ide_command::bitmap_paint(doc, n))
                {
                    Some(mut b) => {
                        if let Some(c) = v["bitmapIsClipped"].as_bool() {
                            b.clipped = c;
                        }
                        Some(Paint {
                            pattern: Some(Pattern::Bitmap(b)),
                            ..Paint::solid("#000000")
                        })
                    }
                    None => env.toolbar.fill.clone(),
                }
            } else {
                paint_of(&v)
            };
            // fill.matrix: kept with the toolbar's fill, and, after the fill itself, onto the
            // selection's gradient and bitmap fills (the manual; legacy 5.5 fits them whatever it
            // is), unless it only came along with the toolbar's fill (`matrixKept`).
            let matrix = matrix_of(&v);
            if let Some(m) = matrix {
                env.toolbar.fill_matrix = m;
            }
            // Also onto the selected primitives and drawing objects (gradients fitted to them).
            // Raw shapes too, which no fill empties, and text, which takes solid colours only.
            {
                use ide_command::restyle::Change;
                let change = env.toolbar.fill.clone().map_or(Change::Clear, Change::Set);
                restyle_raw(doc, st, &change, &|_| Change::Keep)?;
            }
            if let Some(p) = env.toolbar.fill.clone() {
                use ide_command::restyle::Change;
                for path in st.selection.clone() {
                    if ide_command::is_merge_shape(doc, &path) {
                        continue;
                    }
                    if let Some(PageElement::Text(t)) = ide_command::element(doc, &path) {
                        if p.pattern.is_some() {
                            continue;
                        }
                        let t = text::set_attrs(t, 0, text::chars(t).len(), &|x| {
                            x.fill_color = Some(p.color.to_uppercase());
                            x.alpha = (p.alpha < 1.0).then_some(p.alpha);
                        });
                        let element = Box::new(PageElement::Text(t));
                        apply(doc, &Command::Replace { path, element })?;
                        continue;
                    }
                    if let Some(c) = ide_command::restyle::restyle(
                        doc,
                        &path,
                        &Change::Set(p.clone()),
                        &Change::Keep,
                    )
                    .map_err(err)?
                    {
                        apply(doc, &c)?;
                    }
                }
            }
            if let Some(m) = matrix.filter(|_| v["matrixKept"] != true) {
                for path in st.selection.clone() {
                    if let Some(c) =
                        ide_command::restyle::set_fill_matrix(doc, &path, m).map_err(err)?
                    {
                        apply(doc, &c)?;
                    }
                }
            }
            // fill.focalPoint (−255…255) onto the selected shapes' radial gradients.
            if let Some(fp) = a
                .get(0)
                .and_then(|v| v.get("focalPoint"))
                .and_then(Value::as_f64)
            {
                ext::set_focal(doc, &st.selection.clone(), fp)?;
            }
            if let Some(fill) = kept {
                env.toolbar.fill = fill;
            }
        }
        // The selection's stroke only, the toolbar's kept: setStroke (colour, size, style),
        // setStrokeColor, setStrokeSize, setStrokeStyle.
        // With no primitive or drawing object selected, the toolbar's (as SplashCraft did before;
        // legacy 5.5's behaviour there is unprobed).
        "setStroke" | "setStrokeColor" | "setStrokeSize" | "setStrokeStyle" => {
            use ide_command::restyle::Change;
            let (color, size, style) = match op {
                "setStroke" => (a.get(0), a.get(1), a.get(2)),
                "setStrokeColor" => (a.get(0), None, None),
                "setStrokeSize" => (None, a.get(0), None),
                _ => (None, None, a.get(0)),
            };
            let change = |pen: &mut Pen| {
                if let Some(c) = color.filter(|c| !c.is_null()) {
                    let (rgb, alpha) = color_of(c);
                    pen.paint = Paint {
                        color: rgb,
                        alpha,
                        pattern: None,
                    };
                }
                if let Some(w) = size.and_then(|v| v.as_f64()) {
                    pen.weight = w.clamp(0.1, 200.0);
                }
                if let Some(name) = style.and_then(|v| v.as_str()) {
                    pen.style = ide_geom::xfl::PenStyle::from_jsfl(name, |_| None);
                }
            };
            let targets: Vec<ElementPath> = st
                .selection
                .iter()
                .filter(|p| ide_command::restyle::can_restyle(doc, p))
                .cloned()
                .collect();
            let raw = st.part.is_some()
                || st
                    .selection
                    .iter()
                    .any(|p| ide_command::is_merge_shape(doc, p) || is_floating(doc, p));
            if targets.is_empty() && !raw {
                let mut pen = env.toolbar.stroke.clone().unwrap_or(Pen {
                    paint: Paint::solid("#000000"),
                    weight: 1.0,
                    caps: None,
                    joints: None,
                    style: None,
                    more: Default::default(),
                });
                change(&mut pen);
                env.toolbar.stroke = Some(pen);
            }
            // A raw shape selected: its strokes' settings changed (setStroke made a rectangle's
            // black stroke green and 10 px); a null colour takes them away.
            let none = op == "setStrokeColor" && a.0.first().is_some_and(Value::is_null);
            restyle_raw(doc, st, &Change::Keep, &|own| match own {
                _ if none => Change::Clear,
                Some(mut pen) => {
                    change(&mut pen);
                    Change::Set(pen)
                }
                None => Change::Keep,
            })?;
            for path in targets {
                let Some((_, Some(mut pen))) = ide_command::restyle::paints_of(doc, &path) else {
                    continue;
                };
                change(&mut pen);
                if let Some(c) =
                    ide_command::restyle::restyle(doc, &path, &Change::Keep, &Change::Set(pen))
                        .map_err(err)?
                {
                    apply(doc, &c)?;
                }
            }
        }
        "setCustomStroke" => {
            let v = a.get(0).cloned().unwrap_or(Value::Null);
            env.toolbar.stroke = if v["style"].as_str() == Some("noStroke") {
                None
            } else {
                let old = env.toolbar.stroke.clone();
                // A shapeFill changed from the stroke's colour gives the colour.
                let old_color = old.as_ref().map(|o| paint_color(&o.paint));
                let shape = &v["shapeFill"];
                // A gradient, unless it is the one there was and the colour is another.
                let gradient = matches!(
                    shape["style"].as_str(),
                    Some("linearGradient" | "radialGradient")
                )
                .then(|| paint_of(shape))
                .flatten()
                .filter(|p| {
                    let recoloured =
                        !v["color"].is_null() && Some(&v["color"]) != old_color.as_ref();
                    !(recoloured && old.as_ref().is_some_and(|o| o.paint == *p))
                });
                let shape_color = match shape["style"].as_str() {
                    Some("solid") => Some(shape["color"].clone()),
                    _ => None,
                }
                .filter(|c| !c.is_null() && Some(c) != old_color.as_ref());
                let paint = match (shape_color.as_ref().unwrap_or(&v["color"]), &old) {
                    _ if gradient.is_some() => gradient.unwrap_or_else(|| Paint::solid("#000000")),
                    (Value::Null, Some(o)) => o.paint.clone(),
                    (c, _) => {
                        let (rgb, alpha) = color_of(c);
                        Paint {
                            color: rgb,
                            alpha,
                            pattern: None,
                        }
                    }
                };
                Some(Pen {
                    paint,
                    weight: v["thickness"]
                        .as_f64()
                        .or(old.as_ref().map(|o| o.weight))
                        .unwrap_or(1.0),
                    // Round unless given (a stroke set without them is round again in legacy
                    // 5.5); round isn't written.
                    caps: match v["capType"].as_str() {
                        Some(c @ ("none" | "square")) => Some(c.to_owned()),
                        _ => None,
                    },
                    joints: match v["joinType"].as_str() {
                        Some(j @ ("bevel" | "miter")) => Some(j.to_owned()),
                        _ => None,
                    },
                    // The style and its settings, Sharp corners as breakAtCorners.
                    style: ide_geom::xfl::PenStyle::from_jsfl(
                        v["style"].as_str().unwrap_or("solid"),
                        |k| match &v[k] {
                            Value::String(s) => Some(s.clone()),
                            Value::Number(n) => Some(n.to_string()),
                            _ => None,
                        },
                    )
                    .map(|mut st| {
                        st.sharp_corners = v["breakAtCorners"].as_bool().unwrap_or(false);
                        st
                    }),
                    // scaleType, strokeHinting, miterLimit.
                    more: ide_geom::xfl::PenMore {
                        scale: match v["scaleType"].as_str() {
                            Some(m @ ("none" | "horizontal" | "vertical")) => Some(m.to_owned()),
                            _ => None,
                        },
                        hinting: v["strokeHinting"].as_bool().unwrap_or(false),
                        miter: v["miterLimit"].as_f64().filter(|m| (m - 3.0).abs() > 1e-9),
                        // Other styles keep it in `style`.
                        sharp: v["style"].as_str().unwrap_or("solid") == "solid"
                            && v["breakAtCorners"].as_bool().unwrap_or(false),
                        // A hairline reads back as a solid 0.05 px stroke (legacy 5.5).
                        hairline: v["style"].as_str().unwrap_or("solid") == "solid"
                            && v["thickness"].as_f64().is_some_and(|t| t <= 0.05 + 1e-9),
                    },
                })
            };
            // Also onto the selected primitives and drawing objects.
            if let Some(pen) = env.toolbar.stroke.clone() {
                use ide_command::restyle::Change;
                for path in st.selection.clone() {
                    // A raw shape selected: all of it.
                    if ide_command::is_merge_shape(doc, &path) {
                        let frame = path.frame();
                        if let Some(part) = ide_command::restyle::whole_part(doc, &frame)
                            && let Some(c) = ide_command::restyle::restyle_part(
                                doc,
                                &frame,
                                &part,
                                &Change::Keep,
                                &Change::Set(pen.clone()),
                            )
                            .map_err(err)?
                        {
                            apply(doc, &c)?;
                        }
                        continue;
                    }
                    if let Some(c) = ide_command::restyle::restyle(
                        doc,
                        &path,
                        &Change::Keep,
                        &Change::Set(pen.clone()),
                    )
                    .map_err(err)?
                    {
                        apply(doc, &c)?;
                    }
                }
            }
        }
        // "selection" (the default): the first selected shape's, primitive's or drawing object's
        // own fill or stroke, else the toolbar's (c.jsfl).
        "getCustomFill" | "getCustomStroke" => {
            let own = (a.str(0).as_deref() != Some("toolbar"))
                .then(|| {
                    st.selection
                        .iter()
                        .find_map(|p| ide_command::restyle::own_paints(doc, p))
                })
                .flatten();
            let (fill, stroke) = match own {
                Some(o) => o,
                None => (env.toolbar.fill.clone(), env.toolbar.stroke.clone()),
            };
            if op == "getCustomFill" {
                let mut f = fill_json(fill.as_ref());
                // Its matrix: the toolbar's as a script set it, a selected shape's own.
                if fill.is_some() {
                    let m = if a.str(0).as_deref() == Some("toolbar") {
                        env.toolbar.fill_matrix
                    } else {
                        st.selection
                            .iter()
                            .find_map(|p| ide_command::restyle::fill_matrix(doc, p))
                            .unwrap_or(env.toolbar.fill_matrix)
                    };
                    f["matrix"] = matrix_json(m);
                    f = fill_order(f);
                }
                if f["style"] == "radialGradient" || f["style"] == "linearGradient" {
                    let fp = (a.str(0).as_deref() != Some("toolbar"))
                        .then(|| ext::focal_of(doc, &st.selection))
                        .flatten()
                        .unwrap_or(0.0);
                    f["focalPoint"] = json!((fp * 255.0).round());
                }
                return Ok(Some(f));
            }
            return Ok(Some(match &stroke {
                None => json!({ "style": "noStroke", "color": "#000000", "thickness": 1 }),
                Some(p) => {
                    // The colour is a gradient's first stop.
                    let mut f = json!({ "color": paint_color(&p.paint) });
                    f["thickness"] = json!(p.weight);
                    f["style"] = json!("solid");
                    f["capType"] = json!(p.caps.as_deref().unwrap_or("round"));
                    f["joinType"] = json!(p.joints.as_deref().unwrap_or("round"));
                    f["scaleType"] = json!(p.more.scale.as_deref().unwrap_or("normal"));
                    f["strokeHinting"] = json!(p.more.hinting);
                    f["miterLimit"] = json!(p.more.miter.unwrap_or(3.0));
                    f["breakAtCorners"] = json!(p.more.sharp);
                    if let Some(st) = &p.style {
                        crate::geometry::style_json(&mut f, st);
                    }
                    // The stroke's fill.
                    let mut sf = fill_json(Some(&p.paint));
                    sf["matrix"] = matrix_json(IDENTITY);
                    f["shapeFill"] = fill_order(sf);
                    f
                }
            }));
        }
        "addNewRectangle" | "addNewOval" | "addNewLine" => {
            let tw = |v: &Value, k: &str| (v[k].as_f64().unwrap_or(0.0) * 20.0).round() as i64;
            let r = a.get(0).cloned().unwrap_or(Value::Null);
            let (no_fill, no_stroke) = match op {
                "addNewRectangle" => (a.bool_or(2, false), a.bool_or(3, false)),
                "addNewOval" => (a.bool_or(1, false), a.bool_or(2, false)),
                _ => (true, false),
            };
            let fill = env.toolbar.fill.clone().filter(|_| !no_fill);
            let stroke = env.toolbar.stroke.clone().filter(|_| !no_stroke);
            let (f, s) = (u32::from(fill.is_some()), u32::from(stroke.is_some()));
            let (l, t, rt, b) = (
                tw(&r, "left"),
                tw(&r, "top"),
                tw(&r, "right"),
                tw(&r, "bottom"),
            );
            // addNewRectangle's corner roundness: the outline a rectangle primitive with that
            // radius has (as the Rectangle tool draws it).
            let round = if op == "addNewRectangle" {
                a.get(1).and_then(Value::as_f64).unwrap_or(0.0)
            } else {
                0.0
            };
            let map = match op {
                "addNewRectangle" if round != 0.0 && rt > l && b > t => {
                    let px = |v: i64| v as f64 / 20.0;
                    let o = ide_command::primitive::Options {
                        radii: [round; 4],
                        ..Default::default()
                    };
                    let p = ide_command::primitive::new(
                        false,
                        (px(l), px(t), px(rt), px(b)),
                        None,
                        None,
                        &o,
                    );
                    ide_geom::primitive::map(&p, f, s)
                }
                "addNewRectangle" => ide_geom::ops::rect(l, t, rt, b, f, s),
                "addNewOval" => ide_geom::ops::oval(l, t, rt, b, f, s),
                _ => {
                    let e = a.get(1).cloned().unwrap_or(Value::Null);
                    ide_geom::ops::line(tw(&r, "x"), tw(&r, "y"), tw(&e, "x"), tw(&e, "y"), s)
                }
            };
            if map.edges.is_empty() {
                return Ok(Some(Value::Null));
            }
            let frame = drawing_at(st, doc, &tl, cur)?;
            let c = ide_command::draw_scripted(
                doc,
                &frame,
                &map,
                fill.as_ref(),
                stroke.as_ref(),
                object_drawing,
            )
            .map_err(err)?;
            apply(doc, &c)?;
            // Drawn into the group being edited: nothing is selected after (the selected shape was
            // merged into).
            if st.group.is_some() {
                st.selection.clear();
                st.part = None;
            }
        }
        // A new text field from the Text tool's settings, sized to its text (legacy 5.5 makes it
        // grow with its text whatever the rectangle's width: tx_fixed), its box at the rectangle's
        // top left; right-aligned text ends at the rectangle's right edge (tx_fixed) and centred
        // text is centred in it. The field is selected.
        "addNewText" => {
            let r = a.get(0).cloned().unwrap_or(Value::Null);
            let side = |k: &str| r[k].as_f64().unwrap_or(0.0);
            let (l, t, rt) = (side("left"), side("top"), side("right"));
            let string = a.str(1).unwrap_or_default();
            let (field, attrs) = env.toolbar.text.clone().unwrap_or_else(|| {
                let color = env
                    .toolbar
                    .fill
                    .as_ref()
                    .filter(|p| p.pattern.is_none())
                    .map_or("#000000".to_owned(), |p| p.color.clone());
                (
                    text::Field::default(),
                    TextAttrs {
                        face: Some("Times New Roman".into()),
                        size: Some(12.0),
                        fill_color: Some(color),
                        ..Default::default()
                    },
                )
            });
            let frame = drawing_at(st, doc, &tl, cur)?;
            let (c, i) = text::new_text(
                doc,
                &frame,
                text::Place {
                    at: (l, t),
                    width: None,
                },
                &field,
                &attrs,
                &string,
                &|t| measure(t, fonts),
            )
            .map_err(err)?;
            apply(doc, &c)?;
            let path = ElementPath {
                timeline: tl.clone(),
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: frame.group.iter().copied().chain([i]).collect(),
            };
            if let Some(PageElement::Text(tx)) = ide_command::element(doc, &path).cloned() {
                let box_l = tx.left.unwrap_or(0.0);
                let w = tx.width.unwrap_or(0.0);
                let m = tx
                    .matrix
                    .as_ref()
                    .and_then(|w| w.get())
                    .map_or([1.0, 0.0, 0.0, 1.0, l + 2.0, t + 2.0], |m| m.values());
                let to = match attrs.alignment.as_deref() {
                    Some("right") => Some(rt - 2.0 - (box_l + w)),
                    Some("center") => Some((l + rt) / 2.0 - (box_l + w / 2.0)),
                    _ => None,
                };
                if let Some(x) = to {
                    let dx = (x * 20.0).round() / 20.0 - m[4];
                    if dx != 0.0 {
                        apply(
                            doc,
                            &Command::Translate {
                                path: path.clone(),
                                dx,
                                dy: 0.0,
                            },
                        )?;
                    }
                }
            }
            st.part = None;
            st.selection = vec![path];
        }
        "addNewPrimitiveRectangle" | "addNewPrimitiveOval" => {
            let oval = op == "addNewPrimitiveOval";
            let r = a.get(0).cloned().unwrap_or(Value::Null);
            let n = |k: &str| r[k].as_f64().unwrap_or(0.0);
            // (rect, roundness, bSuppressFill, bSuppressStroke) or (rect, bSuppressFill,
            // bSuppressStroke): the oval with the Oval Primitive tool's angles and inner radius,
            // the rectangle with `roundness` as its corner radius (legacy 5.5 kept no roundness:
            // jsfl-gaps B41).
            let k = usize::from(!oval);
            let fill = env
                .toolbar
                .fill
                .clone()
                .filter(|_| !a.bool_or(1 + k, false));
            let stroke = env
                .toolbar
                .stroke
                .clone()
                .filter(|_| !a.bool_or(2 + k, false));
            let opts = if oval {
                ide_command::primitive::Options {
                    radii: [0.0; 4],
                    ..env.toolbar.tools.primitive
                }
            } else {
                let r = a.get(1).and_then(Value::as_f64).unwrap_or(0.0);
                ide_command::primitive::Options {
                    radii: [r; 4],
                    lock: true,
                    ..Default::default()
                }
            };
            let p = ide_command::primitive::new(
                oval,
                (n("left"), n("top"), n("right"), n("bottom")),
                fill.as_ref(),
                stroke.as_ref(),
                &opts,
            );
            let frame = drawing_at(st, doc, &tl, cur)?;
            let c = ide_command::primitive::add(doc, &frame, p).map_err(err)?;
            apply(doc, &c)?;
            // Unlike the tool, JSFL leaves it unselected (prim_two: a later fill doesn't
            // recolour it).
            st.part = None;
            st.selection.clear();
        }
        "setRectangleObjectProperty" | "setOvalObjectProperty" => {
            let prop = a.str(0).unwrap_or_default();
            let v = a.get(1).cloned().unwrap_or(Value::Null);
            let num = v.as_f64().unwrap_or(0.0);
            let on = v.as_bool().unwrap_or(num != 0.0);
            for p in st.selection.clone() {
                let Some(PageElement::Primitive(prim)) = ide_command::element(doc, &p) else {
                    continue;
                };
                let mut o = ide_command::primitive::Options::of(prim);
                match prop.as_str() {
                    "topLeftRadius" => o.radii[0] = num,
                    "topRightRadius" => o.radii[1] = num,
                    "bottomRightRadius" => o.radii[2] = num,
                    "bottomLeftRadius" => o.radii[3] = num,
                    "lockFlag" => o.lock = on,
                    "startAngle" => o.start = num,
                    "endAngle" => o.end = num,
                    "innerRadius" => o.inner = num,
                    "closePath" => o.close = on,
                    other => return Err(format!("{op}: unsupported property {other}")),
                }
                if let Some(c) = ide_command::primitive::set_options(doc, &p, &o).map_err(err)? {
                    apply(doc, &c)?;
                }
            }
        }
        "makePath" => {
            // fl.drawingLayer's path: [[x0, y0, x1, y1] lines or [x0, y0, cx, cy, x1, y1]
            // curves], then makeShape(bSuppressFill, bSuppressStroke).
            // Points are cut to whole twips.
            let pt = |x: f64, y: f64| {
                let t = |v: f64| {
                    let v = v * 20.0;
                    (v + 1e-6_f64.copysign(v)).trunc() * ide_geom::seg::PER_TWIP as f64
                };
                ide_geom::Pt::new(t(x) as i64, t(y) as i64)
            };
            // Where contours close, the fill, even-odd.
            let stroke = env.toolbar.stroke.clone().filter(|_| !a.bool_or(2, false));
            let fill = env.toolbar.fill.clone().filter(|_| !a.bool_or(1, false));
            let segs = a
                .get(0)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut map = ide_geom::Map::default();
            for s in &segs {
                let v: Vec<f64> = s
                    .as_array()
                    .map(|l| l.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default();
                let seg = match v[..] {
                    [x0, y0, x1, y1] => ide_geom::Seg::line(pt(x0, y0), pt(x1, y1)),
                    [x0, y0, cx, cy, x1, y1] => {
                        ide_geom::Seg::quad(pt(x0, y0), pt(cx, cy), pt(x1, y1))
                    }
                    _ => continue,
                };
                if seg.from == seg.to && seg.ctrl.is_none() {
                    continue;
                }
                map.edges.push(ide_geom::Edge {
                    seg,
                    fill0: 0,
                    fill1: 0,
                    stroke: u32::from(stroke.is_some()),
                });
            }
            let mut closed: Vec<ide_geom::Seg> = Vec::new();
            if fill.is_some() {
                let mut from = 0;
                for i in 0..map.edges.len() {
                    let end = map.edges[i].seg.to;
                    if map.edges.get(i + 1).is_some_and(|n| n.seg.from == end)
                        && end != map.edges[from].seg.from
                    {
                        continue;
                    }
                    if end == map.edges[from].seg.from {
                        closed.extend(map.edges[from..=i].iter().map(|e| e.seg));
                    }
                    from = i + 1;
                }
            }
            if !closed.is_empty() {
                map = ide_geom::ops::fill_arrangement(
                    &map.edges,
                    |p| ide_geom::map::odd(closed.iter().copied(), p),
                    1,
                );
            }
            if map.edges.is_empty() || (stroke.is_none() && closed.is_empty()) {
                return Ok(Some(Value::Null));
            }
            let frame = drawing_at(st, doc, &tl, cur)?;
            let c = ide_command::draw_scripted(
                doc,
                &frame,
                &map,
                fill.as_ref(),
                stroke.as_ref(),
                object_drawing,
            )
            .map_err(err)?;
            apply(doc, &c)?;
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}
