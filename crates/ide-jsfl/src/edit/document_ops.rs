//! The document: scenes, metadata, its settings, what is being edited.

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
    match op {
        // Scenes.
        "addNewScene" | "duplicateScene" | "deleteScene" | "renameScene" | "reorderScene" => {
            use ide_command::scene;
            let c = st.scene;
            let e = match op {
                "addNewScene" => Ok(scene::add(
                    doc,
                    c,
                    a.str(0).as_deref(),
                    env.toolbar.app.named_anchor,
                )),
                "duplicateScene" => scene::duplicate(doc, c),
                "deleteScene" => scene::delete(doc, c),
                "renameScene" => scene::rename(doc, c, c, &a.str(0).unwrap_or_default()),
                _ => scene::reorder(doc, c, a.usize_or(0, 0), a.usize_or(1, usize::MAX)),
            };
            let e = match e {
                Ok(e) => e,
                // Legacy 5.5 answers false for the last scene and an empty name.
                Err(_) if matches!(op, "deleteScene" | "renameScene") => {
                    return Ok(Some(json!(false)));
                }
                Err(_) => return Err(format!("{op}: Argument number 2 is invalid.")),
            };
            apply(doc, &e.command)?;
            if op != "renameScene" {
                go_to_scene(doc, st, e.current);
            }
            return Ok(Some(json!(true)));
        }
        // document.getMetadata(): the XMP packet ("" without one); setMetadata(xml): the
        // packet replaced (File ▸ File Info…'s effect; not an undoable step), true when it
        // is an XMP packet.
        "getMetadata" => {
            let p = doc
                .other
                .get(ide_model::xmp::PATH)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            return Ok(Some(json!(p)));
        }
        "setMetadata" => {
            let p = a.str(0).unwrap_or_default();
            if !p.contains("<x:xmpmeta") || !p.contains("</x:xmpmeta>") {
                return Ok(Some(json!(false)));
            }
            ide_command::unstepped::set_xmp(doc, Some(p.into_bytes()));
            return Ok(Some(json!(true)));
        }
        // Publish Settings: Player and ActionScript version, the profiles (one undoable step each,
        // PublishSettings.xml replaced). document.getPlayerVersion: setPlayerVersion's value,
        // "FlashPlayer10.2" or the SWF version ("8") for SWF Player 5 to 9.
        "getPlayerVersion" => {
            use ide_command::publish_settings as ps;
            let x = doc
                .publish_settings
                .clone()
                .unwrap_or_else(|| ps::new_document(&doc_stem(doc)));
            let ext = ps::get(&x, ps::SWF, "ExternalPlayer").unwrap_or_default();
            return Ok(Some(json!(if ext.is_empty() {
                ps::get(&x, ps::SWF, "Version").unwrap_or_default()
            } else {
                ext
            })));
        }
        "setPlayerVersion"
        | "setAsVersion"
        | "addNewPublishProfile"
        | "duplicatePublishProfile"
        | "deletePublishProfile"
        | "renamePublishProfile"
        | "importPublishProfileString"
        | "setCurrentPublishProfile"
        | "setPublishProp" => {
            return publish_settings_op(doc, op, a).map(Some);
        }
        // Editing a symbol: library.editItem (a name, else the selected item),
        // document.enterEditMode (the selected instance's symbol), exitEditMode (back to the
        // scene). enterEditMode on a selected group or drawing object: group-editing mode, its
        // members selected (a drawing object opened, "Enter Edit Mode").
        "enterEditMode"
            if st.selection.first().is_some_and(|p| {
                matches!(ide_command::element(doc, p), Some(PageElement::Group(_)))
                    || matches!(
                        ide_command::element(doc, p),
                        Some(PageElement::Shape(s)) if s.is_drawing_object == Some(true)
                    )
            }) =>
        {
            let p = st.selection[0].clone();
            let drawing = !matches!(ide_command::element(doc, &p), Some(PageElement::Group(_)));
            if drawing {
                let index = p.element.last().copied().unwrap_or(0);
                let c = ide_command::drawing_edit::open(doc, &p.frame(), index).map_err(err)?;
                apply(doc, &c)?;
            }
            let frame = FramePath {
                timeline: p.timeline.clone(),
                layer: p.layer,
                keyframe: p.keyframe,
                group: p.element.clone(),
            };
            let n = ide_command::frame_elements(doc, &frame).map_or(0, |e| e.items.len());
            st.selection = (0..n)
                .map(|i| ElementPath {
                    timeline: p.timeline.clone(),
                    layer: p.layer,
                    keyframe: p.keyframe,
                    element: p.element.iter().copied().chain([i]).collect(),
                })
                .collect();
            st.part = None;
            st.layer = p.layer;
            st.group = Some(GroupMode { frame, drawing });
            return Ok(Some(Value::Null));
        }
        "exitEditMode" if st.group.is_some() => {
            leave_group(doc, st)?;
        }
        "editItem" | "enterEditMode" => {
            leave_group(doc, st)?;
            let name = if op == "editItem" {
                a.str(0)
                    .filter(|n| !n.is_empty())
                    .or_else(|| st.library_selection.first().cloned())
            } else {
                st.selection
                    .first()
                    .and_then(|p| match ide_command::element(doc, p) {
                        Some(PageElement::SymbolInstance(i)) => i.library_item_name.clone(),
                        _ => None,
                    })
            };
            let Some(name) = name else {
                return Ok(Some(json!(false)));
            };
            let t = TimelineRef::Symbol(name);
            if doc.timeline(&t).is_none() {
                return Ok(Some(json!(false)));
            }
            st.layer = current_layer(doc, &t);
            st.timeline = t;
            st.frame = 0;
            st.selection.clear();
            st.frame_selection.clear();
            st.part = None;
            return Ok(Some(json!(true)));
        }
        "exitEditMode" => {
            if matches!(st.timeline, TimelineRef::Symbol(_)) {
                leave_symbol(doc, st);
            }
        }
        "editScene" => {
            let i = a.usize_or(0, 0);
            if i >= doc.scenes().count() {
                return Err("editScene: Argument number 1 is invalid.".into());
            }
            doc.dom.current_timeline = Some(i as u32 + 1);
            go_to_scene(doc, st, i);
        }
        "addDataToDocument"
        | "getDataFromDocument"
        | "removeDataFromDocument"
        | "documentHasData" => {
            use ide_command::persistent as pd;
            let name = a.str(0).unwrap_or_default();
            match op {
                "addDataToDocument" => {
                    let v = docm::data_value(a.str(1).as_deref(), a.get(2))?;
                    apply(doc, &pd::set(doc, &name, &v))?;
                }
                "getDataFromDocument" => return Ok(Some(docm::found(false, pd::get(doc, &name)))),
                "documentHasData" => return Ok(Some(docm::found(true, pd::get(doc, &name)))),
                _ => {
                    if let Some(c) = pd::remove(doc, &name) {
                        apply(doc, &c)?;
                    }
                }
            }
        }
        "setDocumentProp"
            if matches!(
                a.str(0).as_deref(),
                Some("viewAngle3D" | "vanishingPoint3D")
            ) =>
        {
            let v = a.get(1).cloned().unwrap_or(Value::Null);
            let c = if a.str(0).as_deref() == Some("viewAngle3D") {
                let n = v
                    .as_f64()
                    .ok_or("document.viewAngle3D: a number of degrees")?;
                ide_command::three_d::set_perspective(doc, Some(n), None)
            } else {
                let x = v.get("x").and_then(Value::as_f64);
                let y = v.get("y").and_then(Value::as_f64);
                let (Some(x), Some(y)) = (x, y) else {
                    return Err("document.vanishingPoint3D: a point {x, y}".into());
                };
                ide_command::three_d::set_perspective(doc, None, Some((x, y)))
            };
            if let Some(c) = c {
                apply(doc, &c)?;
            }
        }
        "setDocumentProp" => {
            let name = a.str(0).unwrap_or_default();
            // document.width, height, frameRate, backgroundColor (Modify ▸ Document).
            if matches!(
                name.as_str(),
                "width"
                    | "height"
                    | "frameRate"
                    | "backgroundColor"
                    | "rulerUnits"
                    | "autoSave"
                    | "autoSaveMinutes"
            ) {
                let d = &doc.dom;
                let mut s = ide_command::DocumentSettings::of(d);
                let v = a.get(1).cloned().unwrap_or(Value::Null);
                let n = || {
                    v.as_f64()
                        .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
                        .ok_or_else(|| format!("document.{name}: not a number"))
                };
                match name.as_str() {
                    // A unit as Modify ▸ Document lists it ("pixels", "inches", …).
                    "rulerUnits" => {
                        let u = v.as_str().unwrap_or_default();
                        s.ruler_units = ide_model::document::RULER_UNITS
                            .iter()
                            .position(|(l, _)| l.eq_ignore_ascii_case(u))
                            .ok_or_else(|| {
                                format!(
                                    "document.rulerUnits: one of {}",
                                    ide_model::document::RULER_UNITS
                                        .iter()
                                        .map(|(l, _)| l.to_ascii_lowercase())
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                )
                            })?;
                    }
                    "autoSave" => s.auto_save = v.as_bool().unwrap_or(false),
                    "autoSaveMinutes" => s.auto_save_minutes = n()?.max(1.0) as u32,
                    // As legacy 5.5: 2880 is the most, and what is under 1 or not a whole number
                    // changes nothing.
                    "width" | "height" => {
                        let n = n()?;
                        if n < 1.0 || n.fract() != 0.0 {
                            return Ok(Some(Value::Null));
                        }
                        let side = if name == "width" {
                            &mut s.width
                        } else {
                            &mut s.height
                        };
                        *side = n.min(2880.0);
                    }
                    // To hundredths, as legacy 5.5 keeps it; it takes any number, here the limits
                    // of Modify ▸ Document.
                    "frameRate" => {
                        s.frame_rate = (n()? * 100.0).round() / 100.0;
                        if !(0.01..=120.0).contains(&s.frame_rate) {
                            return Err("document.frameRate: between 0.01 and 120".into());
                        }
                    }
                    _ => v
                        .as_str()
                        .unwrap_or("#FFFFFF")
                        .clone_into(&mut s.background_color),
                }
                apply(doc, &ide_command::Command::SetDocument(s))?;
                return Ok(Some(Value::Null));
            }
            let f = access_field(&name, a.get(1).unwrap_or(&Value::Null))
                .ok_or_else(|| format!("document.{name} can't be set"))?;
            if let Some(c) = ide_command::accessibility::set_document(doc, &f) {
                apply(doc, &c)?;
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}
