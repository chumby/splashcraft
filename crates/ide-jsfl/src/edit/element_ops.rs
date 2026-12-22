//! Properties of elements: text, instances, components, filters.

use super::*;

/// Runs `call` if it is one of these (`None`: it isn't).
pub(super) fn op(
    doc: &mut Document,
    st: &mut DocState,
    call: &Call,
    env: &mut Env,
) -> Result<Option<Value>, String> {
    let op = call.op;
    let raw = call.raw;
    let a = &call.args;
    let tl = call.timeline.clone();
    let fonts = env.fonts;
    match op {
        "setComponentParam" => {
            let path = path_of(a.get(0), &tl)?;
            let name = a.str(1).unwrap_or_default();
            let v = a.get(2).cloned().unwrap_or(Value::Null);
            let v = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            // The same value again: nothing to do.
            match ide_command::component::set(doc, std::slice::from_ref(&path), &name, &v) {
                Ok(c) => apply(doc, &c)?,
                Err(ide_command::Error::Unsupported)
                    if ide_command::component::params(doc, &path).is_some() => {}
                Err(e) => return Err(err(e)),
            }
        }
        // parameter.listIndex / insertItem / removeItem: [path, name, choices, value].
        "setComponentList" => {
            let path = path_of(a.get(0), &tl)?;
            let name = a.str(1).unwrap_or_default();
            let choices: Vec<String> = a
                .get(2)
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let value = a.str(3).unwrap_or_default();
            match ide_command::component::set_list(
                doc,
                std::slice::from_ref(&path),
                &name,
                &choices,
                &value,
            ) {
                Ok(c) => apply(doc, &c)?,
                Err(ide_command::Error::Unsupported)
                    if ide_command::component::params(doc, &path).is_some() => {}
                Err(e) => return Err(err(e)),
            }
        }
        // Text elements: `[path, ...]`.
        "setTextAttr" | "setTextString" => {
            let path = path_of(a.get(0), &tl)?;
            let Some(PageElement::Text(t)) = ide_command::element(doc, &path).cloned() else {
                return Err(format!("{op}: not a text element"));
            };
            let n = text::chars(&t).len();
            let mut t = if op == "setTextAttr" && a.str(1).as_deref() == Some("aliasText") {
                text::set_alias(&t, truthy(a.get(2)))
            } else if op == "setTextAttr" {
                // (attrName, attrValue [, startIndex [, endIndex]]): all characters by
                // default.
                let name = a.str(1).unwrap_or_default();
                let v = a.get(2).cloned().unwrap_or(Value::Null);
                let mut probe = TextAttrs::default();
                text_attr(&mut probe, &name, &v)?;
                let from = a.usize_or(3, 0).min(n);
                let to = a.usize_or(4, if a.get(3).is_some() { from + 1 } else { n });
                text::set_attrs(
                    &t,
                    from,
                    to.min(n),
                    &|x| match (name.as_str(), v.as_bool()) {
                        ("bold", Some(b)) => set_style(fonts, x, Some(b), None),
                        ("italic", Some(i)) => set_style(fonts, x, None, Some(i)),
                        _ => {
                            let _ = text_attr(x, &name, &v);
                        }
                    },
                )
            } else {
                // (text [, startIndex [, endIndex]]): replaces all by default.
                let s = a.str(1).unwrap_or_default().replace('\n', "\r");
                let from = a.usize_or(2, 0).min(n);
                let to = a.usize_or(3, if a.get(2).is_some() { from } else { n });
                text::replace(&t, from, to.min(n), &s)
            };
            let m = measure(&t, fonts);
            text::fit(&mut t, m);
            apply(
                doc,
                &Command::Replace {
                    path,
                    element: Box::new(PageElement::Text(t)),
                },
            )?;
        }
        "setInstanceAlpha" | "setInstanceBrightness" | "setInstanceTint" => {
            use ide_command::color_effect::Effect;
            // Whole percents within the range; `values` has refused what isn't a number.
            let n = |i: usize, least: f64| {
                let v = a.get(i).and_then(Value::as_f64).unwrap_or(0.0);
                v.round().clamp(least, 100.0)
            };
            let e = match op {
                "setInstanceAlpha" => Effect::Alpha(n(0, 0.0)),
                "setInstanceBrightness" => Effect::Brightness(n(0, -100.0)),
                _ => Effect::Tint(a.str(0).unwrap_or("#000000".into()), n(1, 0.0)),
            };
            for p in st.selection.clone() {
                if let Some((fp, off)) = ide_command::motion::span_of(doc, &p, st.frame) {
                    let c = ide_command::motion::key_color(doc, &fp, off, &e).map_err(err)?;
                    apply(doc, &c)?;
                    playhead_to(doc, st)?;
                } else {
                    let c = ide_command::color_effect::set(doc, &[p], &e).map_err(err)?;
                    apply(doc, &c)?;
                }
            }
        }
        "setElementProp" | "setElementProperty" | "setElementTextAttr" => {
            // setElementProp: [path, name, value] (an element's property set from JSFL);
            // setElementProperty(name, value) and setElementTextAttr(name, value [, start,
            // end]): on the selected elements.
            let (paths, rest): (Vec<ElementPath>, &[Value]) = if op == "setElementProp" {
                (vec![path_of(a.get(0), &tl)?], raw.get(1..).unwrap_or(&[]))
            } else {
                (st.selection.clone(), raw)
            };
            // A text field's Strings panel ID (jsfl-gaps A10): the text stays as it is.
            if op != "setElementTextAttr"
                && rest.first().and_then(Value::as_str) == Some("localizationStringID")
            {
                let id = rest.get(1).and_then(Value::as_str).unwrap_or_default();
                for p in &paths {
                    let Some(PageElement::Text(t)) = ide_command::element(doc, p).cloned() else {
                        continue;
                    };
                    if t.kind == "DOMStaticText" && !id.is_empty() {
                        return Err("Static text cannot have an ID associated with it.".into());
                    }
                    let mut t = t;
                    t.localization_string_id = (!id.is_empty()).then(|| id.to_owned());
                    apply(
                        doc,
                        &Command::Replace {
                            path: p.clone(),
                            element: Box::new(PageElement::Text(t)),
                        },
                    )?;
                }
                return Ok(Some(Value::Null));
            }
            // `element.libraryItem = item`: Swap Symbol.
            if op != "setElementTextAttr"
                && rest.first().and_then(Value::as_str) == Some("libraryItem")
            {
                let name = (rest.get(1).and_then(Value::as_str))
                    .ok_or("element.libraryItem: a library item")?;
                library_ops::swap_item(doc, &paths, name)?;
                return Ok(Some(Value::Null));
            }
            // 3D (SplashCraft extensions, jsfl-gaps A4/A5): angles turn the clip about its
            // centre, z moves it, the centre point moves alone (the clip stays).
            if op != "setElementTextAttr"
                && let Some(name) = rest.first().and_then(Value::as_str)
                && let Some(c) = three_d_prop(doc, &paths, st.frame, name, rest.get(1))?
            {
                apply(doc, &c)?;
                return Ok(Some(Value::Null));
            }
            // element.width / height: a scale about the transformation point, along the
            // stage's axes (Properties ▸ W and H; scenarios pi_width, pi_height).
            if op != "setElementTextAttr"
                && let Some(name @ ("width" | "height")) = rest.first().and_then(Value::as_str)
            {
                let want = rest
                    .get(1)
                    .and_then(Value::as_f64)
                    .ok_or("width: not a number")?;
                for p in &paths {
                    // A primitive as the Properties panel sizes it: a rectangle resized, an oval
                    // scaled by its size without the stroke, its left and top kept (legacy 5.5's
                    // JSFL scaled by the size with the stroke, about the transformation point:
                    // jsfl-gaps B16).
                    if let Some(PageElement::Primitive(_)) = ide_command::element(doc, p) {
                        if let Some(c) =
                            ide_command::primitive::set_size(doc, p, name == "width", want)
                                .map_err(err)?
                        {
                            apply(doc, &c)?;
                        }
                        continue;
                    }
                    // The factor in 16.16 fixed point, as legacy 5.5 takes it (pi_height). In a
                    // motion tween, of its size at the playhead, keyed there.
                    let tween = ide_command::motion::tween_of(doc, p, st.frame);
                    let at = tween.map(|(fp, off)| frame_start(doc, &fp) + off);
                    let shown = at.and_then(|at| ide_command::motion::posed(doc, p, at));
                    let Some(e) = shown.as_ref().or_else(|| ide_command::element(doc, p)) else {
                        continue;
                    };
                    let Some(k) =
                        ide_command::align::resize_factor_of(doc, e, name == "width", want)
                    else {
                        continue;
                    };
                    let (sx, sy) = if name == "width" { (k, 1.0) } else { (1.0, k) };
                    let op = ide_command::transform::Op::Scale(sx, sy);
                    if let Some(at) = at
                        && let Some(c) = ide_command::motion::transform_in_span(doc, p, at, op)
                    {
                        let c = c.map_err(err)?;
                        apply(doc, &c)?;
                        playhead_to(doc, st)?;
                        continue;
                    }
                    if let Some(c) =
                        ide_command::transform::scale_about_point(doc, p, sx, sy).map_err(err)?
                    {
                        apply(doc, &c)?;
                    }
                }
                return Ok(Some(Value::Null));
            }
            // element.matrix = {a, b, c, d, tx, ty} on an instance, a video or a text field:
            // the matrix replaced (translation to the twip).
            if op != "setElementTextAttr" && rest.first().and_then(Value::as_str) == Some("matrix")
            {
                let v = rest.get(1).cloned().unwrap_or(Value::Null);
                let n = |k: &str, d: f64| v[k].as_f64().unwrap_or(d);
                let tw = |x: f64| (x * 20.0).round() / 20.0;
                let m = [
                    n("a", 1.0),
                    n("b", 0.0),
                    n("c", 0.0),
                    n("d", 1.0),
                    tw(n("tx", 0.0)),
                    tw(n("ty", 0.0)),
                ];
                for p in &paths {
                    // In a motion tween: keyed at the playhead (legacy 5.5 puts it on the first
                    // frame's instance whatever the frame, its keys as they were: jsfl-gaps B59).
                    let flat = matches!(ide_command::element(doc, p),
                        Some(PageElement::SymbolInstance(i)) if i.matrix_3d.is_none())
                        || matches!(ide_command::element(doc, p), Some(PageElement::Text(_)));
                    if flat
                        && let Some(c) = ide_command::motion::matrix_in_span(doc, p, st.frame, m)
                    {
                        let c = c.map_err(err)?;
                        apply(doc, &c)?;
                        playhead_to(doc, st)?;
                        continue;
                    }
                    // A 3D clip's transformation point stays where it is on the stage.
                    if let Some(PageElement::SymbolInstance(i)) = ide_command::element(doc, p)
                        && i.matrix_3d.is_some()
                        && let Some(at) = ide_command::transform::transformation_point(doc, p)
                    {
                        let mut i = i.clone();
                        ide_command::set_matrix(&mut i.matrix, m);
                        ide_command::three_d::keep_point(&mut i, at);
                        let c = Command::Replace {
                            path: p.clone(),
                            element: Box::new(PageElement::SymbolInstance(i)),
                        };
                        apply(doc, &c)?;
                        continue;
                    }
                    if matches!(
                        ide_command::element(doc, p),
                        Some(
                            PageElement::SymbolInstance(_)
                                | PageElement::BitmapInstance(_)
                                | PageElement::Video(_)
                                | PageElement::Text(_)
                        )
                    ) {
                        apply(
                            doc,
                            &ide_command::Command::SetMatrix {
                                path: p.clone(),
                                matrix: m,
                            },
                        )?;
                    }
                }
                return Ok(Some(Value::Null));
            }
            // element.x / y on an instance: its registration point, the matrix's translation (e2.x
            // = 250 after scaling, tx 250), to the twip.
            if op != "setElementTextAttr"
                && let Some(name @ ("x" | "y")) = rest.first().and_then(Value::as_str)
            {
                let want = rest
                    .get(1)
                    .and_then(Value::as_f64)
                    .ok_or("x: not a number")?;
                let want = (want * 20.0).round() / 20.0;
                for p in &paths {
                    // A primitive's x and y are its transformation point (x = 300 moves the centre
                    // there).
                    if let Some(PageElement::Primitive(_)) = ide_command::element(doc, p) {
                        let Some(tp) = ide_command::transform::transformation_point(doc, p) else {
                            continue;
                        };
                        let (dx, dy) = if name == "x" {
                            (want - tp.0, 0.0)
                        } else {
                            (0.0, want - tp.1)
                        };
                        apply(
                            doc,
                            &ide_command::Command::Translate {
                                path: p.clone(),
                                dx,
                                dy,
                            },
                        )?;
                        continue;
                    }
                    let Some(
                        e @ (PageElement::SymbolInstance(_)
                        | PageElement::BitmapInstance(_)
                        | PageElement::Video(_)),
                    ) = ide_command::element(doc, p)
                    else {
                        continue;
                    };
                    let Some(mut m) = ide_command::element_matrix(e) else {
                        continue;
                    };
                    // In a motion tween: moved from where it is at the playhead.
                    if let Some((fp, off)) = ide_command::motion::tween_of(doc, p, st.frame)
                        && let Some(now) = ide_command::motion::matrix_at(doc, &fp, off)
                    {
                        let (dx, dy) = if name == "x" {
                            (want - now[4], 0.0)
                        } else {
                            (0.0, want - now[5])
                        };
                        let at = frame_start(doc, &fp) + off;
                        if let Some(c) = ide_command::motion::move_in_span(doc, p, at, dx, dy) {
                            let c = c.map_err(err)?;
                            apply(doc, &c)?;
                            playhead_to(doc, st)?;
                        }
                        continue;
                    }
                    m[if name == "x" { 4 } else { 5 }] = want;
                    apply(
                        doc,
                        &ide_command::Command::SetMatrix {
                            path: p.clone(),
                            matrix: m,
                        },
                    )?;
                }
                return Ok(Some(Value::Null));
            }
            // Color Effect: element.colorMode and the color… properties.
            if op != "setElementTextAttr"
                && let Some(name) = rest.first().and_then(Value::as_str)
                && (name == "colorMode" || name.starts_with("color"))
                && name != "color"
            {
                use ide_command::color_effect::Effect;
                let v = rest.get(1).cloned().unwrap_or(Value::Null);
                // Whole numbers; out of range, nothing changes.
                let n = v.as_f64().unwrap_or(0.0).round();
                let most = if name.ends_with("Amount") {
                    255.0
                } else {
                    100.0
                };
                if name != "colorMode" && n.abs() > most {
                    return Ok(Some(Value::Null));
                }
                for p in &paths {
                    // In a motion tween: its effect at the playhead, the new one keyed there
                    // (legacy 5.5 leaves the percentages as they were: jsfl-gaps B60).
                    let tween = ide_command::motion::tween_of(doc, p, st.frame);
                    let posed = tween.as_ref().and_then(|(fp, off)| {
                        let at = frame_start(doc, fp) + off;
                        ide_command::motion::posed_doc(doc, &p.timeline, at)
                    });
                    let shown = posed.as_ref().unwrap_or(doc);
                    let Some(PageElement::SymbolInstance(i)) = ide_command::element(shown, p)
                    else {
                        continue;
                    };
                    let cur = Effect::of(i.color.as_ref().and_then(|w| w.get()));
                    let (percent, offset) = cur.terms();
                    let e = match name {
                        "colorMode" => match v.as_str().unwrap_or("none") {
                            "brightness" => Effect::Brightness(0.0),
                            "tint" => Effect::Tint("#000000".into(), 0.0),
                            // Alpha mode starts at 100% (the instance as it was; legacy 5.5 started
                            // at 0%: jsfl-gaps B10), or keeps the alpha it has. (A hair under 100%:
                            // saved as alphaMultiplier 1, so the mode stays Alpha; exactly 100%
                            // would save no effect at all.)
                            "alpha" => match cur {
                                Effect::Alpha(a) => Effect::Alpha(a),
                                _ if tween.is_some() => Effect::Alpha(100.0),
                                _ => Effect::Alpha(100.0 - 1e-6),
                            },
                            "advanced" => Effect::Advanced { percent, offset },
                            _ => Effect::None,
                        },
                        // Alpha alone on an instance with no effect or an alpha one stays Alpha
                        // (legacy 5.5 read "advanced" until reopened: B10); below 0, which Alpha
                        // doesn't have, it is Advanced.
                        "colorAlphaPercent"
                            if n >= 0.0 && matches!(cur, Effect::None | Effect::Alpha(_)) =>
                        {
                            Effect::Alpha(n)
                        }
                        _ => {
                            let mut percent = percent;
                            let mut offset = offset;
                            let ch = |s: &str| match s {
                                "Red" => 0,
                                "Green" => 1,
                                "Blue" => 2,
                                _ => 3,
                            };
                            let rest = &name["color".len()..];
                            if let Some(c) = rest.strip_suffix("Percent") {
                                percent[ch(c)] = n;
                            } else if let Some(c) = rest.strip_suffix("Amount") {
                                offset[ch(c)] = n;
                            }
                            Effect::Advanced { percent, offset }
                        }
                    };
                    if let Some((fp, off)) = tween {
                        let c = ide_command::motion::key_color(doc, &fp, off, &e)
                            .map_err(|_| TWEEN_COLOR.to_owned())?;
                        apply(doc, &c)?;
                        playhead_to(doc, st)?;
                        continue;
                    }
                    let c = ide_command::color_effect::set(doc, std::slice::from_ref(p), &e)
                        .map_err(err)?;
                    apply(doc, &c)?;
                }
                return Ok(Some(Value::Null));
            }
            if op != "setElementTextAttr"
                && let Some(f) = rest
                    .first()
                    .and_then(Value::as_str)
                    .and_then(|n| access_field(n, rest.get(1).unwrap_or(&Value::Null)))
            {
                let c = ide_command::accessibility::set_elements(doc, &paths, &f).map_err(err)?;
                apply(doc, &c)?;
                return Ok(Some(Value::Null));
            }
            use ide_command::transform::Prop;
            let prop = match rest.first().and_then(Value::as_str) {
                Some("rotation") => Some(Prop::Rotation),
                Some("scaleX") => Some(Prop::ScaleX),
                Some("scaleY") => Some(Prop::ScaleY),
                Some("skewX") => Some(Prop::SkewX),
                Some("skewY") => Some(Prop::SkewY),
                _ => None,
            };
            if op != "setElementTextAttr"
                && let Some(prop) = prop
            {
                let v = rest.get(1).and_then(Value::as_f64).ok_or("not a number")?;
                // In motion tweens: keyed at the playhead.
                let f = [(prop, v)];
                if let Some(c) =
                    ide_command::motion::set_props_in_spans(doc, &paths, st.frame, &f, None, true)
                {
                    let c = c.map_err(err)?;
                    apply(doc, &c)?;
                    playhead_to(doc, st)?;
                    return Ok(Some(Value::Null));
                }
                if let Some(c) =
                    ide_command::transform::set(doc, &paths, &[(prop, v)]).map_err(err)?
                {
                    apply(doc, &c)?;
                }
                return Ok(Some(Value::Null));
            }
            let mut changed = false;
            for path in paths {
                if op == "setElementTextAttr" {
                    if !matches!(ide_command::element(doc, &path), Some(PageElement::Text(_))) {
                        continue;
                    }
                    let mut args = vec![json!([
                        path.layer,
                        path.keyframe,
                        path.element[0],
                        null,
                        path.element[1..]
                    ])];
                    args.extend(rest.iter().cloned());
                    edit_op(doc, st, &json!({ "op": "setTextAttr", "args": args }), env)?;
                    changed = true;
                    continue;
                }
                element_property(doc, &path, rest, fonts)?;
            }
            // Whether there was text to change.
            if op == "setElementTextAttr" {
                return Ok(Some(json!(changed)));
            }
        }
        "addFilter"
        | "removeFilter"
        | "removeAllFilters"
        | "changeFilterOrder"
        | "disableFilter"
        | "enableFilter"
        | "disableAllFilters"
        | "enableAllFilters"
        | "disableOtherFilters"
        | "setFilterProperty"
        | "setFilters" => {
            use ide_command::filters::{self as F, Op};
            let i = |k: usize| a.usize_or(k, 0);
            let f_op = match op {
                "addFilter" => {
                    let name = a.str(0).unwrap_or_default();
                    Op::Add(
                        F::element_of(&name)
                            .ok_or_else(|| format!("addFilter: unknown filter {name}"))?
                            .to_owned(),
                    )
                }
                "removeFilter" => Op::Remove(i(0)),
                "removeAllFilters" => Op::RemoveAll,
                "changeFilterOrder" => Op::Order(i(0), i(1)),
                "disableFilter" => Op::Enable(i(0), false),
                "enableFilter" => Op::Enable(i(0), true),
                "disableAllFilters" => Op::EnableAll(false),
                "enableAllFilters" => Op::EnableAll(true),
                "disableOtherFilters" => Op::DisableOthers(i(0)),
                "setFilterProperty" => Op::Property(
                    i(1),
                    a.str(0).unwrap_or_default(),
                    filter_value(raw.get(2).unwrap_or(&Value::Null)),
                ),
                _ => Op::Set(filters_from_json(raw.first().unwrap_or(&Value::Null))?),
            };
            let in_tween = st
                .selection
                .iter()
                .any(|p| ide_command::motion::span_of(doc, p, st.frame).is_some());
            for p in &st.selection {
                // A filter given back as `getFilters` has it, its strength rounded, stays as it
                // is.
                let own = match &f_op {
                    Op::Set(fs) => {
                        let now = ide_command::tween_filters::filters_at(doc, p, st.frame);
                        // (In a motion tween: the instance's own, its keys as they were.)
                        let own = ide_command::element(doc, p).map_or_else(Vec::new, F::get);
                        Op::Set(
                            (fs.iter().enumerate())
                                .map(|(i, f)| match (now.get(i), own.get(i)) {
                                    (Some(n), Some(o)) if filter_json(n) == filter_json(f) => {
                                        o.clone()
                                    }
                                    _ => f.clone(),
                                })
                                .collect(),
                        )
                    }
                    o => o.clone(),
                };
                let one = std::slice::from_ref(p);
                let c = ide_command::tween_filters::apply(doc, one, st.frame, &own).map_err(err)?;
                apply(doc, &c)?;
            }
            if in_tween {
                playhead_to(doc, st)?;
            }
        }
        "getFilters" => {
            let fs = st
                .selection
                .iter()
                .find(|p| {
                    ide_command::element(doc, p).is_some_and(ide_command::filters::takes_filters)
                })
                .map(|p| ide_command::tween_filters::filters_at(doc, p, st.frame))
                .unwrap_or_default();
            return Ok(Some(Value::Array(fs.iter().map(filter_json).collect())));
        }
        "setBlendMode" => {
            let mode = a.str(0).unwrap_or_default();
            let c = ide_command::filters::set_blend_mode(doc, &st.selection, &mode).map_err(err)?;
            apply(doc, &c)?;
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}

/// What a script is told that sets an advanced colour effect where a motion tween has another
/// one keyed.
const TWEEN_COLOR: &str = "The motion tween has another color effect keyed: set colorMode first.";

/// The first frame of the span at `fp`.
fn frame_start(doc: &Document, fp: &FramePath) -> u32 {
    ide_command::frame_ref_pub(doc, fp)
        .and_then(|f| f.index)
        .unwrap_or(0)
}
