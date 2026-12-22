//! SplashCraft's JSFL extensions: calls for what legacy 5.5's JSFL could not reach. Each runs
//! the same `ide_command` command the app's menu
//! or panel does.

use ide_command::FramePath;
use ide_command::motion_span::{self as span, Kind};
use ide_model::{Document, TimelineRef};
use serde_json::{Value, json};

use super::{Args, DocState, Env, apply, err, keyframe_at, path_of};

/// The op `op` with arguments `a` on the current layer `cur` of timeline `tl`.
pub(super) fn op(
    doc: &mut Document,
    st: &mut DocState,
    op: &str,
    a: &Args,
    cur: usize,
    tl: &TimelineRef,
    env: &mut Env,
) -> Result<Value, String> {
    // The current layer's keyframe at a frame argument (default the current frame), and
    // the frame's offset in it.
    let span_at = |doc: &Document, i: usize| -> Result<(FramePath, u32), String> {
        let f = a.u32_or(i, st.frame);
        let fp = keyframe_at(doc, tl, cur, f).ok_or("no frame there")?;
        let start = start_of(doc, &fp);
        Ok((fp, f - start))
    };
    match op {
        // Modify ▸ Timeline ▸ Split Motion, at a frame of a motion span.
        "splitMotion" => {
            let f = a.u32_or(0, st.frame);
            let c = span::split(doc, tl, cur, f).map_err(err)?;
            apply(doc, &c)?;
        }
        // Join Motions: the spans touching `start..end`.
        "joinMotion" => {
            let (f, t) = a.range(0, st.frame);
            let c = span::join(doc, tl, cur, f, t.max(f + 1) - 1).map_err(err)?;
            apply(doc, &c)?;
        }
        // An armature span's Convert to Frame by Frame Animation (A2).
        "convertToFrameByFrame"
            if keyframe_at(doc, tl, cur, a.u32_or(0, st.frame))
                .and_then(|fp| frame(doc, &fp))
                .is_some_and(|f| ide_command::ik::tree(f).is_some()) =>
        {
            let (fp, _) = span_at(doc, 0)?;
            let c = ide_command::ik::to_frame_by_frame(doc, &fp, &seed()).map_err(err)?;
            apply(doc, &c)?;
        }
        "reverseKeyframes" | "reverseMotionPath" | "convertToFrameByFrame" => {
            let (fp, _) = span_at(doc, 0)?;
            let c = match op {
                "reverseKeyframes" => span::reverse_keyframes(doc, &fp),
                "reverseMotionPath" => span::reverse_path(doc, &fp),
                _ => span::to_frame_by_frame(doc, &fp),
            }
            .map_err(err)?;
            apply(doc, &c)?;
        }
        // Insert Keyframe ▸ Position, Scale…, Clear Keyframe ▸ … (a group, or "all").
        "insertPropertyKeyframe" | "clearPropertyKeyframe" => {
            let kinds = kinds_of(a.get(0))?;
            let (fp, off) = span_at(doc, 1)?;
            for k in kinds {
                let c = if op == "insertPropertyKeyframe" {
                    span::insert_key(doc, &fp, off, k)
                } else {
                    span::clear_key(doc, &fp, off, k)
                };
                match c {
                    Ok(c) => apply(doc, &c)?,
                    Err(ide_command::Error::Unsupported) => {}
                    Err(e) => return Err(err(e)),
                }
            }
        }
        // View Keyframes: the groups whose property keyframes the span shows.
        "getViewKeyframes" => {
            let (fp, _) = span_at(doc, 0)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            let bits = span::visible(f);
            return Ok(Value::Array(
                Kind::ALL
                    .into_iter()
                    .filter(|k| bits & k.bits() == k.bits())
                    .map(|k| json!(k.label().to_ascii_lowercase()))
                    .collect(),
            ));
        }
        "setViewKeyframes" => {
            let kinds = kinds_of(a.get(0))?;
            let (fp, _) = span_at(doc, 1)?;
            let bits = kinds.iter().fold(0, |b, k| b | k.bits());
            let c = span::set_visible(doc, &fp, bits).map_err(err)?;
            apply(doc, &c)?;
        }
        // Copy Properties / Paste Properties (Paste Properties Special: the groups given).
        "copyMotionProperties" => {
            let (fp, off) = span_at(doc, 0)?;
            st.motion_props = span::copy_properties(doc, &fp, off);
            return Ok(json!(st.motion_props.is_some()));
        }
        "pasteMotionProperties" => {
            let props = st
                .motion_props
                .clone()
                .ok_or("pasteMotionProperties: nothing copied")?;
            let (fp, off) = span_at(doc, 0)?;
            let kinds = match a.get(1) {
                Some(v) => kinds_of(Some(v))?,
                None => Kind::ALL.to_vec(),
            };
            let c = span::paste_properties(doc, &fp, off, &props, &kinds).map_err(err)?;
            apply(doc, &c)?;
        }
        // Modify ▸ Timeline ▸ Synchronize Symbols over the frames given (default the
        // current one), on the current layer.
        "synchronizeSymbols" => {
            let (f, t) = a.range(0, st.frame);
            let c = ide_command::frames::apply(
                doc,
                tl,
                &[cur],
                &ide_command::frames::Op::SyncSymbols(f, t),
                super::now(),
            )
            .map_err(err)?;
            apply(doc, &c)?;
        }
        // Shape hints of the shape tween shown at a frame (its first frame or end keyframe):
        // `{name, start: {x, y}, end: {x, y}}` in pixels.
        "getShapeHints" => {
            let at = hint_at(doc, tl, cur, a.u32_or(0, st.frame))?;
            let hs = ide_command::shape_hints::hints(doc, tl, at);
            return Ok(Value::Array(
                hs.iter()
                    .map(|h| {
                        json!({
                            "name": hint_name(h.key),
                            "start": {"x": px(h.start.0), "y": px(h.start.1)},
                            "end": {"x": px(h.end.0), "y": px(h.end.1)},
                        })
                    })
                    .collect(),
            ));
        }
        // Add Shape Hint: the next letter, in the middle of both shapes; its name.
        "addShapeHint" => {
            let at = hint_at(doc, tl, cur, a.u32_or(0, st.frame))?;
            let before = ide_command::shape_hints::hints(doc, tl, at);
            let c = ide_command::shape_hints::add(doc, tl, at).map_err(err)?;
            apply(doc, &c)?;
            let after = ide_command::shape_hints::hints(doc, tl, at);
            let new = after
                .iter()
                .find(|h| !before.iter().any(|b| b.key == h.key))
                .map(|h| hint_name(h.key));
            return Ok(json!(new));
        }
        // A hint's points (pixels; either may be left out).
        "setShapeHint" => {
            let key = hint_key(a.get(0))?;
            let at = hint_at(doc, tl, cur, a.u32_or(3, st.frame))?;
            for (i, end) in [(1, false), (2, true)] {
                if let Some(p) = a.get(i).and_then(point) {
                    let c = ide_command::shape_hints::move_hint(doc, tl, at, key, end, p)
                        .map_err(err)?;
                    apply(doc, &c)?;
                }
            }
        }
        "removeShapeHint" => {
            let key = hint_key(a.get(0))?;
            let at = hint_at(doc, tl, cur, a.u32_or(1, st.frame))?;
            let c = ide_command::shape_hints::remove(doc, tl, at, key).map_err(err)?;
            apply(doc, &c)?;
        }
        "removeAllShapeHints" => {
            let at = hint_at(doc, tl, cur, a.u32_or(0, st.frame))?;
            let c = ide_command::shape_hints::remove_all(doc, tl, at).map_err(err)?;
            apply(doc, &c)?;
        }
        // The Strings panel (A10).
        "getStringsSettings" => {
            use ide_command::strings::{Replace, Settings};
            let set = Settings::of(doc);
            return Ok(json!({
                "languages": set.languages,
                "defaultLanguage": set.default,
                "stageLanguage": set.stage,
                "replace": match set.replace {
                    Replace::Auto => "auto",
                    Replace::Stage => "stage",
                    Replace::Custom => "custom",
                },
                "url": set.url,
            }));
        }
        "setStringsSettings" => {
            use ide_command::strings::{Replace, Settings};
            let v = a.get(0).ok_or("setStringsSettings: an object")?;
            let mut set = Settings::of(doc);
            if let Some(ls) = v.get("languages").and_then(Value::as_array) {
                // A language by its code ("de") or as listed ("de (German)").
                set.languages = ls
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|l| {
                        ide_command::strings::LANGUAGES
                            .iter()
                            .find(|x| ide_command::strings::code(x) == l || **x == l)
                            .map_or_else(|| l.to_owned(), |x| (*x).to_owned())
                    })
                    .collect();
            }
            if let Some(d) = v.get("defaultLanguage").and_then(Value::as_str) {
                set.default = set
                    .languages
                    .iter()
                    .find(|l| ide_command::strings::code(l) == d || l.as_str() == d)
                    .cloned();
            }
            if let Some(r) = v.get("replace").and_then(Value::as_str) {
                set.replace = match r {
                    "auto" => Replace::Auto,
                    "stage" => Replace::Stage,
                    "custom" => Replace::Custom,
                    _ => return Err("replace: \"auto\", \"stage\" or \"custom\"".into()),
                };
            }
            if let Some(u) = v.get("url").and_then(Value::as_str) {
                set.url = u.to_owned();
            }
            apply(doc, &ide_command::strings::set_settings(&set))?;
        }
        // The string table: [{id, strings: {lang: text}}].
        "getStrings" => {
            let t = table(doc, st, env);
            return Ok(Value::Array(
                t.rows
                    .iter()
                    .map(|(id, m)| json!({ "id": id, "strings": m }))
                    .collect(),
            ));
        }
        "setString" => {
            let id = a.str(0).ok_or("setString: an ID")?;
            let lang = a.str(1).ok_or("setString: a language code")?;
            let text = a.str(2).unwrap_or_default();
            table(doc, st, env).set(&id, &lang, &text);
        }
        "removeString" => {
            let id = a.str(0).ok_or("removeString: an ID")?;
            table(doc, st, env).rows.retain(|r| r.0 != id);
        }
        // Stage language: each field with an ID shows that language's string.
        "setStageLanguage" => {
            let lang = a.str(0).ok_or("setStageLanguage: a language code")?;
            let set = ide_command::strings::Settings::of(doc);
            if !set.codes().contains(&lang) {
                return Err(format!("{lang} isn't an active language"));
            }
            let t = table(doc, st, env).clone();
            let c = ide_command::strings::set_stage_language(doc, &t, &lang);
            apply(doc, &c)?;
        }
        // The Deco tool and Spray Brush (A11): their settings (shared by all documents, as
        // the tools'), and a stroke or click painted with them.
        "getDecoSettings" => {
            return serde_json::to_value(&env.toolbar.deco).map_err(err);
        }
        "setDecoSettings" => {
            env.toolbar.deco = merged(&env.toolbar.deco, a.get(0))?;
        }
        "decoPaint" | "sprayPaint" => {
            if let Some(v) = a.get(1) {
                env.toolbar.deco = merged(&env.toolbar.deco, Some(v))?;
            }
            let pts: Vec<(f64, f64)> = match a.get(0) {
                Some(Value::Array(xs)) => xs
                    .iter()
                    .filter_map(|p| Some((p.get("x")?.as_f64()?, p.get("y")?.as_f64()?)))
                    .collect(),
                Some(p) if p.is_object() => p
                    .get("x")
                    .and_then(Value::as_f64)
                    .zip(p.get("y").and_then(Value::as_f64))
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            };
            if pts.is_empty() {
                return Err(format!("{op}: a point {{x, y}} or an array of them"));
            }
            let frame = keyframe_at(doc, tl, cur, st.frame).ok_or("no frame there")?;
            let painted = ide_command::deco_tool::paint(
                doc,
                &frame,
                &mut env.toolbar.deco,
                op == "sprayPaint",
                &pts,
            )
            .map_err(err)?;
            let Some(p) = painted else {
                return Ok(json!(false));
            };
            if let Some(c) =
                ide_command::deco_tool::place(doc, &frame, st.frame, p.made, super::now())
                    .map_err(err)?
            {
                apply(doc, &c)?;
            }
            st.selection.clear();
            return Ok(json!(true));
        }
        // IK (A2): the Bone tool between two instances (their registration points unless
        // points are given), or in a shape.
        "addBone" => {
            let head = path_of(a.get(0), tl)?;
            let tail = path_of(a.get(1), tl)?;
            let at = |p: &ide_command::ElementPath, i: usize| -> Result<(f64, f64), String> {
                if let Some(v) = a.get(i) {
                    return point_px(v).ok_or_else(|| "a point {x, y}".to_owned());
                }
                match ide_command::element(doc, p) {
                    Some(ide_model::PageElement::SymbolInstance(si)) => {
                        let m = si.matrix.as_ref().and_then(|w| w.get());
                        Ok(m.map_or((0.0, 0.0), |m| {
                            let v = m.values();
                            (v[4], v[5])
                        }))
                    }
                    _ => Err("addBone: the head and tail must be symbol instances".into()),
                }
            };
            let (from, to) = (at(&head, 2)?, at(&tail, 3)?);
            let offset = st
                .frame
                .saturating_sub(start_of(doc, &super::frame_of(&head)));
            let c = ide_command::ik::bone_at(doc, (&head, from), (&tail, to), &seed(), offset)
                .map_err(err)?;
            apply(doc, &c)?;
            st.selection.clear();
        }
        "addShapeBone" => {
            let shape = path_of(a.get(0), tl)?;
            let from = a
                .get(1)
                .and_then(point_px)
                .ok_or("addShapeBone: a point {x, y}")?;
            let to = a
                .get(2)
                .and_then(point_px)
                .ok_or("addShapeBone: a point {x, y}")?;
            let node = a.str(3);
            let offset = st
                .frame
                .saturating_sub(start_of(doc, &super::frame_of(&shape)));
            let c = ide_command::ik_shape::shape_bone_at(
                doc,
                &shape,
                offset,
                from,
                to,
                node.as_deref(),
                super::now(),
            )
            .map_err(err)?;
            apply(doc, &c)?;
            st.selection.clear();
        }
        // The armature at a frame of the current layer: its settings there, poses, bones.
        "getArmature" => {
            let (fp, off) = span_at(doc, 0)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            ide_command::ik::tree(f).ok_or("no armature there")?;
            let start = f.index.unwrap_or(0);
            let pose = ide_command::ik::pose_at(f, off);
            let s = ide_command::ik::armature_settings(f, pose).ok_or("no armature there")?;
            let joints = ide_command::ik::joints(f, off);
            let bones: Vec<Value> = joints
                .iter()
                .filter(|j| j.parent.is_some())
                .map(|j| {
                    let b = ide_command::ik::bone_settings(f, &j.node);
                    json!({
                        "node": j.node,
                        "name": b.as_ref().map(|b| b.name.clone()),
                        "parent": j.parent.map(|p| joints[p].node.clone()),
                        "x": j.at.0, "y": j.at.1,
                        "settings": b.as_ref().map(bone_json),
                    })
                })
                .collect();
            return Ok(json!({
                "name": s.name,
                "type": if s.runtime { "runtime" } else { "authortime" },
                "style": s.style,
                "springs": s.springs,
                "ease": s.ease,
                "easeType": s.ease_type,
                "shape": ide_command::ik::is_shape(f),
                "poses": ide_command::ik::poses(f).iter().map(|p| p + start).collect::<Vec<_>>(),
                "bones": bones,
            }));
        }
        "setArmatureProperties" => {
            let (fp, off) = span_at(doc, 1)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            let pose = ide_command::ik::pose_at(f, off);
            let mut s = ide_command::ik::armature_settings(f, pose).ok_or("no armature there")?;
            let v = a.get(0).ok_or("setArmatureProperties: an object")?;
            if let Some(n) = v.get("name").and_then(Value::as_str) {
                s.name = n.to_owned();
            }
            if let Some(t) = v.get("type").and_then(Value::as_str) {
                s.runtime = match t {
                    "runtime" => true,
                    "authortime" => false,
                    _ => return Err("type: \"authortime\" or \"runtime\"".into()),
                };
            }
            if let Some(t) = v.get("style").and_then(Value::as_str) {
                if !matches!(t, "wire" | "solid" | "line" | "none") {
                    return Err("style: wire, solid, line or none".into());
                }
                s.style = t.to_owned();
            }
            if let Some(b) = v.get("springs").and_then(Value::as_bool) {
                s.springs = b;
            }
            if let Some(e) = v.get("ease").and_then(Value::as_f64) {
                s.ease = e.clamp(-100.0, 100.0);
            }
            if let Some(t) = v.get("easeType") {
                s.ease_type = t.as_str().filter(|t| *t != "none").map(str::to_owned);
            }
            let c = ide_command::ik::set_armature_settings(doc, &fp, pose, &s).map_err(err)?;
            apply(doc, &c)?;
        }
        "setBoneProperties" => {
            let node = a
                .str(0)
                .ok_or("setBoneProperties: the bone (its node name)")?;
            let (fp, _) = span_at(doc, 2)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            let mut b = ide_command::ik::bone_settings(f, &node)
                .ok_or_else(|| format!("no bone {node:?}"))?;
            set_bone(&mut b, a.get(1).ok_or("setBoneProperties: an object")?);
            let c = ide_command::ik::set_bone_settings(doc, &fp, &node, &b).map_err(err)?;
            apply(doc, &c)?;
        }
        "insertPose" | "clearPose" | "removeArmature" => {
            let (fp, off) = span_at(doc, 0)?;
            let c = match op {
                "insertPose" => ide_command::ik::insert_pose(doc, &fp, off),
                "clearPose" => ide_command::ik::clear_pose(doc, &fp, off),
                _ => ide_command::ik::remove_armature(doc, &fp),
            }
            .map_err(err)?;
            apply(doc, &c)?;
        }
        "copyPose" | "cutPose" => {
            let (fp, off) = span_at(doc, 0)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            st.pose_clip = Some(ide_command::ik::copy_pose(f, off).ok_or("no pose at that frame")?);
            if op == "cutPose" {
                let c = ide_command::ik::clear_pose(doc, &fp, off).map_err(err)?;
                apply(doc, &c)?;
            }
        }
        "pastePose" => {
            let clip = st.pose_clip.clone().ok_or("pastePose: no pose copied")?;
            let (fp, off) = span_at(doc, 0)?;
            let c = ide_command::ik::paste_pose(doc, &fp, off, &clip).map_err(err)?;
            apply(doc, &c)?;
        }
        // A pose drag: bone `node`'s tail pulled to a point (the Selection tool on a joint).
        "poseBone" => {
            let node = a.str(0).ok_or("poseBone: the bone (its node name)")?;
            let target = a
                .get(1)
                .and_then(point_px)
                .ok_or("poseBone: a point {x, y}")?;
            let (fp, off) = span_at(doc, 2)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            // The joint in its instance's own pixels (where the pointer takes hold of it).
            let j = ide_command::ik::joints(f, 0)
                .into_iter()
                .find(|j| j.node == node)
                .ok_or_else(|| format!("no bone {node:?}"))?;
            let m = f
                .elements
                .as_ref()
                .and_then(|l| l.items.get(j.element))
                .and_then(|e| match e {
                    ide_model::Item::Typed(ide_model::PageElement::SymbolInstance(i)) => {
                        i.matrix.as_ref().and_then(|w| w.get()).map(|m| m.values())
                    }
                    _ => None,
                })
                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            let det = m[0] * m[3] - m[1] * m[2];
            let (x, y) = (j.at.0 - m[4], j.at.1 - m[5]);
            let grab = if det.abs() < 1e-12 {
                (0.0, 0.0)
            } else {
                ((m[3] * x - m[2] * y) / det, (m[0] * y - m[1] * x) / det)
            };
            let c = ide_command::ik::drag_pose(doc, &fp, off, &node, grab, target).map_err(err)?;
            apply(doc, &c)?;
        }
        // A shape armature's outline points and the bones (node names) each follows.
        "getShapeBindings" => {
            let (fp, off) = span_at(doc, 0)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            if !ide_command::ik::is_shape(f) {
                return Err("no shape armature there".into());
            }
            let names = bone_names(f);
            let pts = ide_command::ik_shape::anchors_at(f, off);
            let bones = ide_command::ik_shape::anchor_bones(f);
            return Ok(Value::Array(
                pts.iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let bs: Vec<String> = bones
                            .get(i)
                            .map(|v| {
                                v.iter()
                                    .filter_map(|b| names.get(b.wrapping_sub(1)).cloned())
                                    .collect()
                            })
                            .unwrap_or_default();
                        json!({ "x": p.0, "y": p.1, "bones": bs })
                    })
                    .collect(),
            ));
        }
        // The Bind tool: points (indices) and a bone: "add" (Shift-click), "toggle"
        // (Ctrl-click), "only" (a drag from the points to the bone).
        "bindShape" => {
            use ide_command::ik_shape::BindEdit;
            let mode = a.str(0).unwrap_or_default();
            let anchors: Vec<usize> = a
                .get(1)
                .and_then(Value::as_array)
                .ok_or("bindShape: an array of point indices")?
                .iter()
                .filter_map(|v| v.as_u64().map(|n| n as usize))
                .collect();
            let node = a.str(2).ok_or("bindShape: the bone (its node name)")?;
            let (fp, _) = span_at(doc, 3)?;
            let f = frame(doc, &fp).ok_or("no frame there")?;
            let bone = bone_names(f)
                .iter()
                .position(|n| *n == node)
                .map(|i| i + 1)
                .ok_or_else(|| format!("no bone {node:?}"))?;
            let edit = match mode.as_str() {
                "add" => BindEdit::Add { anchors, bone },
                "toggle" => BindEdit::Toggle { anchors, bone },
                "only" => BindEdit::PointTo { anchors, bone },
                _ => return Err("bindShape: \"add\", \"toggle\" or \"only\"".into()),
            };
            if let Some(c) = ide_command::ik_shape::bind(doc, &fp, edit).map_err(err)? {
                apply(doc, &c)?;
            }
        }
        // Edit ▸ Find and Replace (A17): the options as the MCP tool's `find_replace` takes
        // them; the rows found (or replaced, with `replace`).
        "findAndReplace" => return find_and_replace(doc, a.get(0), env),
        // View ▸ Grid, Guides and Snapping, Edit Guides…, Edit Snapping… (A19).
        "getViewSettings" => {
            let v = ide_command::ViewSettings::of(doc);
            return Ok(json!({
                "gridVisible": v.grid_visible,
                "gridSnap": v.grid_snap,
                "gridSpacing": {"x": v.grid_spacing.0, "y": v.grid_spacing.1},
                "gridColor": v.grid_color,
                "snapToObjects": v.objects_snap,
                "snapToPixels": v.pixel_snap,
                "rulers": v.rulers,
                "guidesVisible": v.guides_visible,
                "guidesSnap": v.guides_snap,
                "guidesLocked": v.guides_locked,
                "guidesColor": v.guides_color,
                "guidesAccuracy": v.guides_accuracy,
                "snapAlign": v.snap_align,
                "snapAlignCenter": {"x": v.snap_align_center.0, "y": v.snap_align_center.1},
                "snapAlignBorder": v.snap_align_border,
                "snapAlignSpacing": {"x": v.snap_align_spacing.0, "y": v.snap_align_spacing.1},
            }));
        }
        "setViewSettings" => {
            let o = a.get(0).ok_or("setViewSettings: an object")?;
            let mut v = ide_command::ViewSettings::of(doc);
            let b = |k: &str, d: bool| o.get(k).and_then(Value::as_bool).unwrap_or(d);
            let n = |k: &str, d: f64| o.get(k).and_then(Value::as_f64).unwrap_or(d);
            let s = |k: &str, d: &str| o.get(k).and_then(Value::as_str).unwrap_or(d).to_owned();
            let xy = |k: &str, d: (f64, f64)| {
                o.get(k).map_or(d, |p| {
                    (
                        p.get("x").and_then(Value::as_f64).unwrap_or(d.0),
                        p.get("y").and_then(Value::as_f64).unwrap_or(d.1),
                    )
                })
            };
            v.grid_visible = b("gridVisible", v.grid_visible);
            v.grid_snap = b("gridSnap", v.grid_snap);
            v.grid_spacing = xy("gridSpacing", v.grid_spacing);
            v.grid_color = s("gridColor", &v.grid_color);
            v.objects_snap = b("snapToObjects", v.objects_snap);
            v.pixel_snap = b("snapToPixels", v.pixel_snap);
            v.rulers = b("rulers", v.rulers);
            v.guides_visible = b("guidesVisible", v.guides_visible);
            v.guides_snap = b("guidesSnap", v.guides_snap);
            v.guides_locked = b("guidesLocked", v.guides_locked);
            v.guides_color = s("guidesColor", &v.guides_color);
            let acc = s("guidesAccuracy", &v.guides_accuracy);
            if !["Must be close", "Normal", "Can be distant"].contains(&acc.as_str()) {
                return Err(
                    "guidesAccuracy: \"Must be close\", \"Normal\" or \"Can be distant\"".into(),
                );
            }
            v.guides_accuracy = acc;
            v.snap_align = b("snapAlign", v.snap_align);
            if let Some(c) = o.get("snapAlignCenter") {
                v.snap_align_center = (
                    c.get("x")
                        .and_then(Value::as_bool)
                        .unwrap_or(v.snap_align_center.0),
                    c.get("y")
                        .and_then(Value::as_bool)
                        .unwrap_or(v.snap_align_center.1),
                );
            }
            v.snap_align_border = n("snapAlignBorder", v.snap_align_border);
            v.snap_align_spacing = xy("snapAlignSpacing", v.snap_align_spacing);
            if v != ide_command::ViewSettings::of(doc) {
                apply(doc, &ide_command::Command::SetView(v))?;
            }
        }
        // The Library's Cut, Copy and Paste between documents (A18).
        "copyLibraryItems" | "cutLibraryItems" => {
            let names: Vec<String> = match a.get(0).and_then(Value::as_array) {
                Some(v) => v
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                None => st.library_selection.clone(),
            };
            if names.is_empty() {
                return Ok(json!(false));
            }
            *env.library_clip = Some((Box::new(doc.clone()), names.clone()));
            if op == "cutLibraryItems" {
                for n in &names {
                    let c = ide_command::library::delete(doc, n).map_err(err)?;
                    apply(doc, &c)?;
                }
            }
            return Ok(json!(true));
        }
        "pasteLibraryItems" => {
            let Some((src, names)) = env.library_clip.clone() else {
                return Ok(json!(false));
            };
            match ide_command::library::import(doc, &src, &names) {
                Ok((c, _)) => apply(doc, &c)?,
                // Everything is here already.
                Err(ide_command::Error::NoSymbol) => {}
                Err(e) => return Err(err(e)),
            }
            return Ok(json!(true));
        }
        o => return super::docm::op(doc, st, o, a, tl, env),
    }
    Ok(Value::Null)
}

fn frame<'a>(doc: &'a Document, fp: &FramePath) -> Option<&'a ide_model::Frame> {
    ide_command::frame_ref_pub(doc, fp)
}

fn start_of(doc: &Document, fp: &FramePath) -> u32 {
    frame(doc, fp).map_or(0, |f| f.index.unwrap_or(0))
}

/// Motion property groups by name ("position", "scale", "skew", "rotation", "color",
/// "filter"), one or an array; "all" for every one.
fn kinds_of(v: Option<&Value>) -> Result<Vec<Kind>, String> {
    let names: Vec<String> = match v {
        None => vec!["all".into()],
        Some(Value::Array(xs)) => xs
            .iter()
            .map(|x| x.as_str().unwrap_or_default().to_owned())
            .collect(),
        Some(Value::String(s)) => vec![s.clone()],
        Some(_) => return Err("a property group name or an array of them".into()),
    };
    let mut out = Vec::new();
    for n in names {
        let n = n.to_ascii_lowercase();
        if n == "all" {
            return Ok(Kind::ALL.to_vec());
        }
        let k = Kind::ALL
            .into_iter()
            .find(|k| {
                let l = k.label().to_ascii_lowercase();
                l == n || format!("{l}s") == n
            })
            .ok_or_else(|| {
                format!("unknown property group {n:?}: position, scale, skew, rotation, color, filter or all")
            })?;
        out.push(k);
    }
    Ok(out)
}

fn hint_at(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
) -> Result<ide_command::shape_hints::At, String> {
    ide_command::shape_hints::at(doc, tl, layer, frame)
        .ok_or_else(|| "no shape tween starts or ends at that frame".to_owned())
}

fn hint_name(key: u32) -> String {
    char::from_u32(u32::from(b'a') + key).map_or_else(String::new, |c| c.to_string())
}

/// A hint by its letter ("a") or number (0).
fn hint_key(v: Option<&Value>) -> Result<u32, String> {
    match v {
        Some(Value::Number(n)) => n.as_u64().map(|k| k as u32).ok_or("hint: a letter".into()),
        Some(Value::String(s)) if s.len() == 1 && s.as_bytes()[0].is_ascii_lowercase() => {
            Ok(u32::from(s.as_bytes()[0] - b'a'))
        }
        _ => Err("hint: its letter, a to z".into()),
    }
}

fn px(twips: i64) -> f64 {
    twips as f64 / 20.0
}

/// `{x, y}` in pixels as twips.
fn point(v: &Value) -> Option<(i64, i64)> {
    let x = v.get("x")?.as_f64()?;
    let y = v.get("y")?.as_f64()?;
    Some(((x * 20.0).round() as i64, (y * 20.0).round() as i64))
}

/// The document's string table, read from its XLIFF files (`<lang>/<stem>_<lang>.xml`
/// beside it) the first time.
fn table<'a>(
    doc: &Document,
    st: &'a mut DocState,
    env: &mut Env,
) -> &'a mut ide_command::strings::Table {
    st.strings.get_or_insert_with(|| {
        let mut t = ide_command::strings::Table::default();
        let Some(uri) = env.doc_uri else { return t };
        for code in ide_command::strings::Settings::of(doc).codes() {
            let Some(b) = (env.read)(&strings_uri(uri, &code)) else {
                continue;
            };
            if let Some((_, rows)) = ide_command::strings::parse_xliff(&b) {
                for (id, text) in rows {
                    t.set(&id, &code, &text);
                }
            }
        }
        t
    })
}

/// Where a document's strings in `code` are: `<folder>/<code>/<stem>_<code>.xml`.
pub(crate) fn strings_uri(doc_uri: &str, code: &str) -> String {
    let (dir, file) = doc_uri.rsplit_once('/').unwrap_or(("", doc_uri));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    format!("{dir}/{code}/{stem}_{code}.xml")
}

/// The fill styles of the shape at `path` that are radial gradients.
fn radial_fills(doc: &Document, path: &ide_command::ElementPath) -> Vec<u32> {
    let Some(ide_model::PageElement::Shape(sh)) = ide_command::element(doc, path) else {
        return Vec::new();
    };
    sh.fills
        .iter()
        .flat_map(|l| l.iter())
        .filter(|f| {
            matches!(&f.fill, Some(ide_model::style::Fill::Gradient(g)) if g.kind == "RadialGradient")
        })
        .filter_map(|f| f.index)
        .collect()
}

/// The first selected shape's radial gradient focal point (−1…1).
pub(super) fn focal_of(doc: &Document, sel: &[ide_command::ElementPath]) -> Option<f64> {
    sel.iter().find_map(|p| {
        let i = *radial_fills(doc, p).first()?;
        Some(ide_command::fill_frame(doc, p, i)?.focal)
    })
}

/// `fill.focalPoint` (−255…255, as the Gradient Transform tool's focal handle sets it) on
/// every radial gradient fill of the selected shapes (jsfl-gaps A16).
pub(super) fn set_focal(
    doc: &mut Document,
    sel: &[ide_command::ElementPath],
    fp: f64,
) -> Result<(), String> {
    let focal = fp.trunc().clamp(-255.0, 255.0) / 255.0;
    for p in sel {
        for i in radial_fills(doc, p) {
            let Some(mut f) = ide_command::fill_frame(doc, p, i) else {
                continue;
            };
            f.focal = focal;
            let c = ide_command::set_fill_frame(doc, p, i, f).map_err(err)?;
            apply(doc, &c)?;
        }
    }
    Ok(())
}

/// `set` with the members of the object `v` put over it (objects merged, the rest
/// replaced), as a script gives settings.
fn merged<T: serde::Serialize + serde::de::DeserializeOwned>(
    set: &T,
    v: Option<&Value>,
) -> Result<T, String> {
    fn merge(a: &mut Value, b: &Value) {
        match (a, b) {
            (Value::Object(a), Value::Object(b)) => {
                for (k, v) in b {
                    merge(a.entry(k.clone()).or_insert(Value::Null), v);
                }
            }
            (a, b) => *a = b.clone(),
        }
    }
    let mut cur = serde_json::to_value(set).map_err(err)?;
    if let Some(v) = v {
        merge(&mut cur, v);
    }
    serde_json::from_value(cur).map_err(|e| format!("settings: {e}"))
}

/// A seed for new `referenceID`s.
fn seed() -> String {
    format!("jsfl {}", super::now())
}

/// `{x, y}` in pixels.
fn point_px(v: &Value) -> Option<(f64, f64)> {
    Some((v.get("x")?.as_f64()?, v.get("y")?.as_f64()?))
}

/// The bones of armature frame `f` by number (bone `b` is `[b - 1]`): their tail nodes'
/// names, in the tree's order.
fn bone_names(f: &ide_model::Frame) -> Vec<String> {
    ide_command::ik::joints(f, 0)
        .into_iter()
        .filter(|j| j.parent.is_some())
        .map(|j| j.node)
        .collect()
}

fn axis_json(x: &ide_command::ik::Axis) -> Value {
    // Saved in single precision: shown to 4 decimals, as the Properties panel shows them.
    let r = |v: f64| (v * 1e4).round() / 1e4;
    json!({ "enabled": x.enabled, "constrained": x.constrained, "min": r(x.min), "max": r(x.max) })
}

fn bone_json(b: &ide_command::ik::BoneSettings) -> Value {
    json!({
        "name": b.name,
        "speed": b.speed,
        "pinned": b.pin,
        "rotation": axis_json(&b.rotation),
        "x": axis_json(&b.x),
        "y": axis_json(&b.y),
        "springStrength": b.strength,
        "springDamping": b.damping,
    })
}

fn set_axis(x: &mut ide_command::ik::Axis, v: &Value) {
    let b = |k: &str, d: bool| v.get(k).and_then(Value::as_bool).unwrap_or(d);
    let n = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
    x.enabled = b("enabled", x.enabled);
    x.constrained = b("constrained", x.constrained);
    x.min = n("min", x.min);
    x.max = n("max", x.max);
}

fn set_bone(b: &mut ide_command::ik::BoneSettings, v: &Value) {
    if let Some(n) = v.get("name").and_then(Value::as_str) {
        b.name = n.to_owned();
    }
    let n = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
    b.speed = n("speed", b.speed).clamp(0.0, 1.0);
    b.strength = n("springStrength", b.strength);
    b.damping = n("springDamping", b.damping);
    b.pin = v.get("pinned").and_then(Value::as_bool).unwrap_or(b.pin);
    for (k, x) in [
        ("rotation", &mut b.rotation),
        ("x", &mut b.x),
        ("y", &mut b.y),
    ] {
        if let Some(o) = v.get(k) {
            set_axis(x, o);
        }
    }
}

/// The instances of keyframe `fp` without their 3D centre (`centerPoint3DX/Y/Z`).
pub(super) fn drop_3d_centre(doc: &mut Document, fp: &FramePath) -> Result<(), String> {
    let Some(f) = frame(doc, fp) else {
        return Ok(());
    };
    let n = f.elements.as_ref().map_or(0, |l| l.items.len());
    for i in 0..n {
        let p = ide_command::ElementPath {
            timeline: fp.timeline.clone(),
            layer: fp.layer,
            keyframe: fp.keyframe,
            element: vec![i],
        };
        let Some(ide_model::PageElement::SymbolInstance(si)) = ide_command::element(doc, &p) else {
            continue;
        };
        if si.center_point_3d_x.is_none()
            && si.center_point_3d_y.is_none()
            && si.center_point_3d_z.is_none()
        {
            continue;
        }
        let mut si = si.clone();
        (
            si.center_point_3d_x,
            si.center_point_3d_y,
            si.center_point_3d_z,
        ) = (None, None, None);
        apply(
            doc,
            &ide_command::Command::Replace {
                path: p,
                element: Box::new(ide_model::PageElement::SymbolInstance(si)),
            },
        )?;
    }
    Ok(())
}

/// `document.findAndReplace(options)`: `{for: "text" | "font" | "color" | "symbol" | "sound" |
/// "video" | "bitmap", find, wholeWord, matchCase, regex, family, style, sizeMin, sizeMax,
/// scene, replace}`; the rows `{location, matched, kind}` found or replaced.
fn find_and_replace(doc: &mut Document, o: Option<&Value>, env: &mut Env) -> Result<Value, String> {
    use ide_command::find::{self, FontStyle, ItemKind, Query, Replacement, Scope};
    let empty = json!({});
    let o = o.unwrap_or(&empty);
    let st = |k: &str| o.get(k).and_then(Value::as_str);
    let flag = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
    let style = |v: Option<&str>| {
        v.and_then(|v| {
            FontStyle::ALL
                .into_iter()
                .find(|s| s.label().eq_ignore_ascii_case(v))
        })
    };
    let what = st("for").unwrap_or("text");
    let find_s = st("find").unwrap_or_default().to_owned();
    let query = match what {
        "text" => Query::Text(find::TextQuery {
            find: find_s,
            whole_word: flag("wholeWord"),
            match_case: flag("matchCase"),
            regex: flag("regex"),
            ..Default::default()
        }),
        "font" => Query::Font(find::FontQuery {
            family: st("family").map(str::to_owned),
            style: style(st("style")),
            size: o
                .get("sizeMin")
                .and_then(Value::as_f64)
                .map(|lo| (lo, o.get("sizeMax").and_then(Value::as_f64).unwrap_or(lo))),
        }),
        "color" => Query::Color(find::ColorQuery {
            color: find_s,
            text: true,
            fills: true,
            strokes: true,
        }),
        k => Query::Item(
            match k {
                "symbol" => ItemKind::Symbol,
                "sound" => ItemKind::Sound,
                "video" => ItemKind::Video,
                "bitmap" => ItemKind::Bitmap,
                _ => return Err(format!("findAndReplace: unknown kind {k:?}")),
            },
            find_s,
        ),
    };
    let scope = o
        .get("scene")
        .and_then(Value::as_u64)
        .map_or(Scope::Document, |i| Scope::Scene(i as usize));
    let rows_json = |rows: &[find::Found]| {
        Value::Array(
            rows.iter()
                .map(|r| json!({ "location": r.location, "matched": r.matched, "kind": r.kind }))
                .collect(),
        )
    };
    let Some(rep) = o.get("replace") else {
        let rows = find::find(doc, scope, &query, env.fonts).map_err(err)?;
        return Ok(rows_json(&rows));
    };
    let with = match (&query, rep) {
        (Query::Font(_), Value::Object(r)) => Replacement::Font(find::FontChange {
            family: r.get("family").and_then(Value::as_str).map(str::to_owned),
            style: style(r.get("style").and_then(Value::as_str)),
            size: r.get("size").and_then(Value::as_f64),
        }),
        (Query::Text(_), Value::String(v)) => Replacement::Text(v.clone()),
        (Query::Color(_), Value::String(v)) => Replacement::Color(v.clone()),
        (Query::Item(..), Value::String(v)) => Replacement::Item(v.clone()),
        _ => return Err("findAndReplace: replace is a string (an object for a font)".into()),
    };
    let (cmd, rows) =
        find::replace_all(doc, scope, &query, &with, env.fonts, super::now()).map_err(err)?;
    if !rows.is_empty() {
        apply(doc, &cmd)?;
    }
    Ok(rows_json(&rows))
}
