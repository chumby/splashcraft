//! The Library: its items, their properties and bits, importing.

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
    match op {
        // soundItem properties: `[item name, property, value]`.
        // A bitmap's Bitmap Properties (bitmapItem.allowSmoothing, compressionType, quality,
        // useImportedJPEGQuality): photo is the default and isn't written, nor the imported JPEG
        // quality. fontItem properties, as legacy 5.5 saves them: the family and style become one
        // face (`Times-BoldItalic`). Turning bold or italic off again goes back to the plain face
        // (legacy 5.5 left the face as it was: jsfl-gaps B9).
        "setFontItem" => {
            let name = a.str(0).unwrap_or_default();
            let prop = a.str(1).unwrap_or_default();
            let v = a.get(2).cloned().unwrap_or(Value::Null);
            let b = v.as_bool().unwrap_or(v.as_str() == Some("true"));
            let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let fonts = env.fonts;
            let mut bad = None;
            let c = ide_command::fonts::set_item(doc, &name, |it| {
                let some = |s: String| (!s.is_empty()).then_some(s);
                let (family, bold, italic) = font_style(fonts, it);
                let restyle = |it: &mut ide_model::LibItem, fam: &str, bold: bool, italic: bool| {
                    match fonts.and_then(|db| db.find(fam, bold, italic)) {
                        Some(face) => {
                            // The face alone: legacy 5.5 writes no bold or italic with it.
                            it.font = Some(face.postscript.clone());
                            it.bold = None;
                            it.italic = None;
                        }
                        None => {
                            it.font = Some(fam.to_owned());
                            it.bold = bold.then_some(true);
                            it.italic = italic.then_some(true);
                        }
                    }
                };
                match prop.as_str() {
                    "font" => restyle(it, &s, bold, italic),
                    "bold" => restyle(it, &family, b, italic),
                    "italic" => restyle(it, &family, bold, b),
                    "size" => {
                        let n = v.as_f64().unwrap_or(12.0).max(0.0).round();
                        it.size = (n != 12.0).then_some(n);
                    }
                    "bitmap" => it.bitmap = b.then_some(true),
                    "embeddedCharacters" => it.embedded_characters = some(s),
                    "embedRanges" => it.embed_ranges = some(s),
                    "embedVariantGlyphs" => it.include_font_variants = b.then_some(true),
                    "isDefineFont4Symbol" => it.is_define_font4 = b.then_some(true),
                    p => bad = Some(format!("fontItem.{p} can't be set")),
                }
            })
            .map_err(err)?;
            if let Some(e) = bad {
                return Err(e);
            }
            apply(doc, &c)?;
            return Ok(Some(Value::Null));
        }
        // library.updateItem: a bitmap or sound read again from its source file; false for other
        // items, a missing item or an unreadable file.
        "updateItem" => {
            let name = match a.str(0) {
                Some(n) => n,
                None => match st.library_selection.first() {
                    Some(n) => n.clone(),
                    None => return Ok(Some(json!(false))),
                },
            };
            let Some(it) = doc
                .dom
                .media
                .iter()
                .flat_map(|l| l.iter())
                .find(|m| m.name.as_deref() == Some(name.as_str()))
                .cloned()
            else {
                return Ok(Some(json!(false)));
            };
            let Some(src) = it.source_external_filepath.clone() else {
                return Ok(Some(json!(false)));
            };
            let src = match env.doc_uri.map(crate::uri_to_path) {
                Some(fla) => {
                    let dir = fla.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
                    ide_command::source_path::resolve(&src.replace('\\', "/"), &dir)
                }
                None => src.replace('\\', "/"),
            };
            let Some(bytes) = (env.read)(&crate::publishing::path_to_uri(&src)) else {
                return Ok(Some(json!(false)));
            };
            let c = match it.kind.as_str() {
                "DOMBitmapItem" => ide_command::replace_bitmap(doc, &name, &bytes, now())
                    .map_err(|e| e.to_string()),
                "DOMSoundItem" => ide_command::sound::replace(doc, &name, &src, &bytes, now())
                    .map_err(|e| e.to_string()),
                _ => return Ok(Some(json!(false))),
            };
            return match c {
                Ok(c) => {
                    apply(doc, &c)?;
                    Ok(Some(json!(true)))
                }
                Err(_) => Ok(Some(json!(false))),
            };
        }
        // bitmapInstance.getBits: the library bitmap's pixels as `bits` code units (two bytes each,
        // low first: B G R A per pixel, premultiplied); numbers here, as JSON strings can't hold
        // every code unit.
        "getBits" => {
            let path = path_of(a.get(0), &tl)?;
            let Some(PageElement::BitmapInstance(b)) = ide_command::element(doc, &path) else {
                return Err("getBits: not a bitmap".into());
            };
            let name = b.library_item_name.clone().unwrap_or_default();
            let (w, h, px) = ide_render::bitmaps::Bitmaps::argb(doc, &name)
                .ok_or_else(|| format!("getBits: {name} doesn't decode"))?;
            let codes: Vec<u16> = px
                .iter()
                .flat_map(|&p| {
                    let [a, r, g, b] = p.to_be_bytes();
                    [u16::from_le_bytes([b, g]), u16::from_le_bytes([r, a])]
                })
                .collect();
            return Ok(Some(json!({ "width": w, "height": h, "codes": codes })));
        }
        // bitmapInstance.setBits: [path, width, height, bytes] (B G R A per pixel, 4 bytes each
        // whatever the depth, as legacy 5.5 reads them).
        "setBits" => {
            let path = path_of(a.get(0), &tl)?;
            let Some(PageElement::BitmapInstance(b)) = ide_command::element(doc, &path) else {
                return Err("setBits: not a bitmap".into());
            };
            let name = b.library_item_name.clone().unwrap_or_default();
            let dim = |i: usize| {
                a.get(i)
                    .and_then(Value::as_f64)
                    .filter(|&v| (1.0..=2880.0).contains(&v))
                    .map(|v| v as u16)
                    .ok_or("setBits: width and height from 1 to 2880")
            };
            let (w, h) = (dim(1)?, dim(2)?);
            let bytes: Vec<u8> = a
                .get(3)
                .and_then(Value::as_array)
                .map(|v| v.iter().map(|b| b.as_u64().unwrap_or(0) as u8).collect())
                .unwrap_or_default();
            // `depth` 24: B G R, 3 bytes a pixel, opaque (legacy 5.5 read 4 bytes a pixel whatever
            // the depth: jsfl-gaps B28); else B G R A premultiplied.
            let step = if a.u32_or(4, 32) == 24 { 3 } else { 4 };
            let argb: Vec<u8> = bytes
                .chunks(step)
                .flat_map(|p| {
                    let g = |i: usize| p.get(i).copied().unwrap_or(0);
                    [if step == 3 { 255 } else { g(3) }, g(2), g(1), g(0)]
                })
                .collect();
            let c = ide_command::set_bitmap_pixels(doc, &name, w, h, &argb, now()).map_err(err)?;
            apply(doc, &c)?;
            return Ok(Some(Value::Null));
        }
        "setBitmapItem" => {
            let name = a.str(0).unwrap_or_default();
            let prop = a.str(1).unwrap_or_default();
            let v = a.get(2).cloned().unwrap_or(Value::Null);
            let b = v.as_bool().unwrap_or(v.as_str() == Some("true"));
            let mut media = doc.dom.media.clone().ok_or("no library items")?;
            let it = media
                .iter_mut()
                .find(|m| m.kind == "DOMBitmapItem" && m.name.as_deref() == Some(name.as_str()))
                .ok_or_else(|| format!("no bitmap {name}"))?;
            match prop.as_str() {
                "allowSmoothing" => it.allow_smoothing = b.then_some(true),
                "compressionType" => {
                    it.compression_type = match v.as_str() {
                        Some("lossless") => Some("lossless".into()),
                        Some("photo") => None,
                        _ => return Err("compressionType: \"photo\" or \"lossless\"".into()),
                    }
                }
                "useImportedJPEGQuality" => it.use_imported_jpeg_data = (!b).then_some(false),
                // Written only when on.
                "useDeblocking" => it.use_deblocking = b.then_some(true),
                "quality" => {
                    // Its own quality instead of the imported JPEG's, which -1 stands for.
                    let q = v.as_f64().unwrap_or(50.0);
                    it.use_imported_jpeg_data = (q >= 0.0).then_some(false);
                    if q >= 0.0 {
                        it.quality = Some(q.min(100.0).round() as u32);
                    }
                }
                p => return Err(format!("bitmapItem.{p} can't be set")),
            }
            apply(
                doc,
                &Command::SetLibrary {
                    media: Some(media),
                    files: Vec::new(),
                },
            )?;
        }
        "setSoundItem" => {
            use ide_command::sound::{self as snd, Compression as C, MP3_KBPS, Mp3Quality};
            let name = a.str(0).unwrap_or_default();
            let prop = a.str(1).unwrap_or_default();
            let v = a.get(2).cloned().unwrap_or(Value::Null);
            let text = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let it = doc
                .dom
                .media
                .iter()
                .flat_map(List::iter)
                .find(|m| m.kind == "DOMSoundItem" && m.name.as_deref() == Some(name.as_str()))
                .cloned()
                .ok_or_else(|| format!("no sound {name}"))?;
            let mp3_source = it.data_length.is_some();
            let number = || {
                text.split_whitespace()
                    .next()
                    .and_then(|n| n.parse::<f64>().ok())
            };
            let rate = || match number().map(|n| n as u32) {
                Some(5) => Some(5512),
                Some(11) => Some(11025),
                Some(22) => Some(22050),
                Some(44) => Some(44100),
                _ => None,
            };
            let mut c = C::of_item(&it);
            match prop.as_str() {
                "compressionType" => {
                    let k = match text.to_ascii_lowercase().as_str() {
                        "adpcm" => "ADPCM",
                        "mp3" => "MP3",
                        "raw" => "Raw",
                        "speech" => "Speech",
                        _ => "Default",
                    };
                    if !(k == "MP3" && matches!(c, C::Mp3 { .. } | C::ImportedMp3)) && k != c.kind()
                    {
                        c = if k == "MP3" && mp3_source {
                            C::ImportedMp3
                        } else if k == "MP3" {
                            // A script's MP3 starts at 64 kbps; the dialog's at 16 (snd.log).
                            C::Mp3 {
                                kbps: 64,
                                quality: Mp3Quality::Fast,
                                mono: true,
                            }
                        } else {
                            C::of_kind(k)
                        };
                    }
                }
                "useImportedMP3Quality" => {
                    if v.as_bool() == Some(true) && mp3_source {
                        c = C::ImportedMp3;
                    } else if c == C::ImportedMp3 {
                        c = C::of_kind("MP3");
                    }
                }
                "bitRate" => {
                    if let (C::Mp3 { kbps, .. }, Some(n)) = (&mut c, number())
                        && MP3_KBPS.contains(&(n as u32))
                    {
                        *kbps = n as u32;
                    }
                }
                "quality" => {
                    if let C::Mp3 { quality, .. } = &mut c
                        && let Some(q) = Mp3Quality::ALL
                            .into_iter()
                            .find(|q| q.label().eq_ignore_ascii_case(&text))
                    {
                        *quality = q;
                    }
                }
                "bits" => {
                    if let (C::Adpcm { bits, .. }, Some(n)) = (&mut c, number()) {
                        *bits = (n as u8).clamp(2, 5);
                    }
                }
                "sampleRate" => {
                    if let Some(r) = rate() {
                        match &mut c {
                            C::Adpcm { rate, .. } | C::Raw { rate, .. } | C::Speech { rate } => {
                                *rate = r
                            }
                            _ => {}
                        }
                    }
                }
                "convertStereoToMono" => {
                    let on = v.as_bool().unwrap_or(false);
                    match &mut c {
                        C::Adpcm { mono, .. } | C::Raw { mono, .. } | C::Mp3 { mono, .. } => {
                            *mono = on
                        }
                        _ => {}
                    }
                }
                p => return Err(format!("soundItem.{p} can't be set")),
            }
            if let Some(cmd) = snd::set_properties(doc, &name, c, None, None) {
                apply(doc, &cmd)?;
            }
        }
        // document.importFile(uri, importToLibrary): a sound (always into the library), a SWF or
        // FLV, or a picture (PNG, JPEG, GIF, BMP, TIFF: onto the current keyframe unless into the
        // library). Legacy 5.5's skips a TIFF silently; SplashCraft imports it. Also an SVG, which
        // legacy 5.5 doesn't.
        "importFile" => {
            let uri = a.str(0).unwrap_or_default();
            let to_library = a.get(1).and_then(Value::as_bool).unwrap_or(false);
            let bytes = (env.read)(&uri).ok_or_else(|| format!("Could not read {uri}"))?;
            let path = crate::uri_to_path(&uri);
            // A SWF: as File ▸ Import does (which used this call).
            if path.to_ascii_lowercase().ends_with(".swf") {
                let frame = if to_library {
                    None
                } else {
                    Some(
                        keyframe_at(doc, &tl, cur, st.frame)
                            .ok_or("importFile: no keyframe here")?,
                    )
                };
                let file = path.rsplit('/').next().unwrap_or(&path);
                let r = ide_command::swf_import::import_swf(
                    doc,
                    file,
                    &bytes,
                    now(),
                    frame.as_ref(),
                    None,
                );
                // Protected from import: nothing imported, the reason in the Output panel, and
                // true. With a password legacy 5.5 asks for it; a script can't answer, so this is
                // legacy 5.5's Cancel.
                let (c, _) = match r {
                    Err(
                        ide_command::ImportError::Protected
                        | ide_command::ImportError::PasswordRequired,
                    ) => {
                        env.output
                            .push_str(&format!("{}\n", ide_command::ImportError::Protected));
                        return Ok(Some(json!(true)));
                    }
                    r => r.map_err(|e| e.to_string())?,
                };
                apply(doc, &c)?;
                st.selection.clear();
                return Ok(Some(json!(true)));
            }
            // An SVG: as File ▸ Import does, the group selected, or a graphic symbol.
            let lower = path.to_ascii_lowercase();
            if lower.ends_with(".svg") || lower.ends_with(".svgz") {
                let frame = if to_library {
                    None
                } else {
                    Some(
                        keyframe_at(doc, &tl, cur, st.frame)
                            .ok_or("importFile: no keyframe here")?,
                    )
                };
                let fonts = env.fonts.map(|f| std::sync::Arc::new(f.clone()));
                let file = path.rsplit('/').next().unwrap_or(&path);
                let (c, name, notes) =
                    ide_svg::import(doc, &path, &bytes, now(), frame.as_ref(), fonts)
                        .map_err(|e| format!("{file}: {e}"))?;
                apply(doc, &c)?;
                for n in notes {
                    env.output
                        .push_str(&format!("{file}: left out in importing it: {n}\n"));
                }
                if let Some(f) = frame {
                    let n = ide_command::frame_ref_pub(doc, &f)
                        .and_then(|fr| fr.elements.as_ref())
                        .map_or(0, |l| l.items.len());
                    st.selection = vec![ElementPath {
                        timeline: f.timeline.clone(),
                        layer: f.layer,
                        keyframe: f.keyframe,
                        element: vec![n.saturating_sub(1)],
                    }];
                } else {
                    st.library_selection = vec![name];
                }
                return Ok(Some(json!(true)));
            }
            // An FLV: embedded in the timeline with the Video Import wizard's defaults (legacy 5.5
            // opens the wizard), the instance selected.
            if path.to_ascii_lowercase().ends_with(".flv") {
                let frame =
                    keyframe_at(doc, &tl, cur, st.frame).ok_or("importFile: no keyframe here")?;
                let embed = ide_command::video_import::Embed {
                    place: !to_library,
                    expand: !to_library,
                    audio: true,
                    symbol: None,
                };
                let (c, name) = ide_command::video_import::import_flv(
                    doc,
                    &path,
                    &bytes,
                    now(),
                    &frame,
                    embed,
                    None,
                )
                .map_err(|e| e.to_string())?;
                apply(doc, &c)?;
                if !to_library {
                    let n = ide_command::frame_ref_pub(doc, &frame)
                        .and_then(|fr| fr.elements.as_ref())
                        .map_or(0, |l| l.items.len());
                    st.selection = vec![ElementPath {
                        timeline: frame.timeline.clone(),
                        layer: frame.layer,
                        keyframe: frame.keyframe,
                        element: vec![n.saturating_sub(1)],
                    }];
                }
                st.library_selection = vec![name];
                return Ok(Some(json!(true)));
            }
            let (c, name) = if ide_command::sound::is_sound_file(&path) {
                match ide_command::sound::import_sound(doc, &path, &bytes, now()) {
                    Ok(r) => r,
                    // Legacy 5.5 returns false and says so in the Output panel (a GSM WAV).
                    Err(_) => {
                        env.output.push_str(
                            "One or more files were not imported because there were problems \
                             reading them.\n",
                        );
                        return Ok(Some(json!(false)));
                    }
                }
            } else {
                let frame = (!to_library)
                    .then(|| keyframe_at(doc, &tl, cur, st.frame))
                    .flatten();
                let r = ide_command::import_bitmap(doc, &path, &bytes, now(), frame.as_ref())
                    .map_err(|e| e.to_string())?;
                apply(doc, &r.0)?;
                // On the stage, the new instance is selected.
                if let Some(f) = frame {
                    let n = ide_command::frame_ref_pub(doc, &f)
                        .and_then(|fr| fr.elements.as_ref())
                        .map_or(0, |l| l.items.len());
                    st.selection = vec![ElementPath {
                        timeline: f.timeline.clone(),
                        layer: f.layer,
                        keyframe: f.keyframe,
                        element: vec![n.saturating_sub(1)],
                    }];
                }
                st.library_selection = vec![r.1];
                return Ok(Some(json!(true)));
            };
            apply(doc, &c)?;
            st.library_selection = vec![name];
            return Ok(Some(json!(true)));
        }
        // fl.componentsPanel.addItemToDocument: component `name` of the component document
        // at `uri` centred on (x, y) in the current layer's keyframe, selected.
        "addComponent" => {
            let uri = a.str(0).unwrap_or_default();
            let name = a.str(1).unwrap_or_default();
            let at = (
                a.get(2).and_then(Value::as_f64).unwrap_or(0.0),
                a.get(3).and_then(Value::as_f64).unwrap_or(0.0),
            );
            let bytes = (env.read)(&uri).ok_or_else(|| format!("Could not read {uri}"))?;
            let (src, _) = crate::load_fla(&bytes, &uri)?;
            let f = keyframe_at(doc, &tl, cur, st.frame).ok_or("no frame there")?;
            let scene = doc
                .timeline(&tl)
                .and_then(|t| t.name.clone())
                .unwrap_or_default();
            let (c, i) = ide_command::library::add_component(doc, &src, &name, &f, &scene, at)
                .map_err(err)?;
            apply(doc, &c)?;
            st.selection = vec![ElementPath {
                timeline: tl.clone(),
                layer: f.layer,
                keyframe: f.keyframe,
                element: vec![i],
            }];
        }
        // Library.
        "selectItem" => {
            let name = a.str(0).unwrap_or_default();
            if !lib_exists(doc, &name) {
                return Ok(Some(json!(false)));
            }
            let (replace, select) = (a.bool_or(1, true), a.bool_or(2, true));
            if replace {
                st.library_selection.clear();
            }
            st.library_selection.retain(|n| *n != name);
            if select {
                st.library_selection.push(name);
            }
            return Ok(Some(json!(true)));
        }
        "selectNoneItems" => st.library_selection.clear(),
        "addNewItem" if a.str(0).as_deref() == Some("font") => {
            make_folders(doc, a.str(1).as_deref())?;
            let name = a.str(1).filter(|n| !n.is_empty());
            let (c, made) =
                ide_command::fonts::new_item(doc, name.as_deref(), now()).map_err(err)?;
            apply(doc, &c)?;
            st.library_selection = vec![made];
            return Ok(Some(json!(true)));
        }
        "addNewItem" if a.str(0).as_deref() == Some("video") => {
            make_folders(doc, a.str(1).as_deref())?;
            let name = a.str(1).filter(|n| !n.is_empty());
            let (c, made) = lib::new_video(doc, name.as_deref(), now()).map_err(err)?;
            apply(doc, &c)?;
            st.library_selection = vec![made];
            return Ok(Some(json!(true)));
        }
        // A folder of the name already: nothing is added.
        "addNewItem" if a.str(0).as_deref() == Some("folder") => {
            make_folders(doc, a.str(1).as_deref())?;
            let name = a.str(1).filter(|n| !n.is_empty());
            let there = (doc.dom.folders.iter().flat_map(List::iter))
                .any(|f| f.name.is_some() && f.name == name);
            if !there {
                let (c, made) = lib::new_folder(doc, name.as_deref(), now()).map_err(err)?;
                apply(doc, &c)?;
                st.library_selection = vec![made];
            }
            return Ok(Some(json!(true)));
        }
        "addNewItem" => {
            let kind = SymbolKind::of(&a.str(0).unwrap_or_default());
            let name = a.str(1).filter(|n| !n.is_empty());
            make_folders(doc, name.as_deref())?;
            let (c, made) = lib::new_symbol(doc, name.as_deref(), kind, now()).map_err(err)?;
            apply(doc, &c)?;
            st.library_selection = vec![made];
            return Ok(Some(json!(true)));
        }
        // `symbolItem.convertToCompiledClip()`: the symbol's movie as a compiled clip item, its
        // instances made instances of it.
        "convertToCompiledClip" => {
            let name = a.str(0).ok_or("convertToCompiledClip: no item")?;
            let opts = env.publish.clone().unwrap_or_default();
            let ms = now() * 1000;
            let made = ide_publish::swc_export::compiled_clip(doc, &name, &opts, ms)?;
            let (c, _) =
                ide_command::compiled_clip::convert(doc, &name, &made, ms / 1000).map_err(err)?;
            apply(doc, &c)?;
            // The converted instances moved (legacy 5.5 deselects them).
            st.selection.clear();
            return Ok(Some(Value::Null));
        }
        "duplicateItem" => {
            let name = a
                .str(0)
                .or_else(|| st.library_selection.first().cloned())
                .ok_or("duplicateItem: no item")?;
            let (c, made) = lib::duplicate(doc, &name, now()).map_err(err)?;
            apply(doc, &c)?;
            st.library_selection = vec![made];
            return Ok(Some(json!(true)));
        }
        "renameItem" => {
            let leaf = ide_command::symbol::clean_name(&a.str(0).unwrap_or_default());
            // A second argument names the item (`item.name = …`).
            let name = match a.str(1) {
                Some(n) => n,
                None => st
                    .library_selection
                    .first()
                    .cloned()
                    .ok_or("renameItem: no item selected")?,
            };
            let c = lib::rename(doc, &name, &leaf, now()).map_err(err)?;
            apply(doc, &c)?;
            let folder = name.rsplit_once('/').map(|(f, _)| f);
            let to = folder.map_or(leaf.clone(), |f| format!("{f}/{leaf}"));
            follow_items(st, &[(name, to.clone())]);
            st.library_selection = vec![to];
            return Ok(Some(json!(true)));
        }
        "deleteItem" => {
            let names = match a.str(0) {
                Some(n) => vec![n],
                None => std::mem::take(&mut st.library_selection),
            };
            if !names.is_empty() {
                let c = lib::delete_items(doc, &names).map_err(err)?;
                let kept = (st.selection.iter())
                    .filter_map(|p| lib::path_after_delete(doc, p, &names))
                    .collect();
                apply(doc, &c)?;
                st.selection = kept;
                st.library_selection
                    .retain(|x| !(names.iter()).any(|n| x == n || x.starts_with(&format!("{n}/"))));
                // The symbol being edited is gone: back to the scene.
                if doc.timeline(&st.timeline).is_none() {
                    leave_symbol(doc, st);
                }
            }
            return Ok(Some(json!(true)));
        }
        "newFolder" => {
            let name = a.str(0).filter(|n| !n.is_empty());
            make_folders(doc, name.as_deref())?;
            let (c, made) = lib::new_folder(doc, name.as_deref(), now()).map_err(err)?;
            apply(doc, &c)?;
            st.library_selection = vec![made];
            return Ok(Some(json!(true)));
        }
        "moveToFolder" => {
            let folder = a.str(0).unwrap_or_default();
            let names = match a.str(1).filter(|n| !n.is_empty()) {
                Some(n) => vec![n],
                None => st.library_selection.clone(),
            };
            // bReplace: an item of the name there is replaced, else the moved one renamed.
            let replace = a.get(2).and_then(Value::as_bool).unwrap_or(false);
            let (c, moved) = lib::move_items(doc, &folder, &names, replace).map_err(err)?;
            apply(doc, &c)?;
            follow_items(st, &moved);
            for n in &mut st.library_selection {
                if let Some((_, to)) = moved.iter().find(|(from, _)| from == n) {
                    n.clone_from(to);
                }
            }
            return Ok(Some(json!(true)));
        }
        "setItemProperty" => {
            let prop = a.str(0).unwrap_or_default();
            let v = a.get(1).cloned().unwrap_or(Value::Null);
            // A third argument names the item (`item.linkageClassName = …`).
            let names = match a.str(2) {
                Some(n) => vec![n],
                None => st.library_selection.clone(),
            };
            let text = || v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            // The properties of bitmaps, sounds and fonts, and every item's name, as the item's own
            // (`item.quality = …`). Of several selected, those with the property are set; legacy
            // 5.5 stops the script when one lacks it (jsfl-gaps C15).
            const KINDS: [&str; 4] = ["", "DOMBitmapItem", "DOMSoundItem", "DOMFontItem"];
            if KINDS.iter().any(|k| item_call(k, &prop, &v).is_some()) {
                for n in names {
                    let kind = doc
                        .dom
                        .media
                        .iter()
                        .chain(&doc.dom.fonts)
                        .flat_map(List::iter)
                        .find(|m| m.name.as_deref() == Some(n.as_str()))
                        .map_or(String::new(), |m| m.kind.clone());
                    let is_folder = doc
                        .dom
                        .folders
                        .iter()
                        .flat_map(List::iter)
                        .any(|f| f.name.as_deref() == Some(n.as_str()));
                    let Some((call, true)) = item_call(&kind, &prop, &v) else {
                        continue;
                    };
                    if is_folder {
                        continue;
                    }
                    let args = if call == "renameItem" {
                        json!([v, n])
                    } else {
                        json!([n, prop, v])
                    };
                    edit_op(doc, st, &json!({ "op": call, "args": args }), env)?;
                }
                return Ok(Some(Value::Null));
            }
            for n in names {
                let c = match prop.as_str() {
                    p if p.starts_with("linkage") => {
                        let mut kept = st.kept_linkage.remove(&n);
                        let c = lib::set_script_linkage(doc, &n, p, &text(), &mut kept, now());
                        st.kept_linkage.extend(kept.map(|k| (n.clone(), k)));
                        c
                    }
                    // The symbol's source.
                    "sourceFilePath" => {
                        let t = text();
                        let p = if t.starts_with("file:") {
                            crate::uri_to_path(&t)
                        } else {
                            t
                        };
                        lib::set_source(doc, &n, &lib::SourceField::Path(p), now())
                    }
                    "sourceAutoUpdate" => lib::set_source(
                        doc,
                        &n,
                        &lib::SourceField::AutoUpdate(v.as_bool().unwrap_or(text() == "true")),
                        now(),
                    ),
                    "sourceLibraryName" => {
                        let field = source_symbol(doc, &n, &text(), env)?;
                        lib::set_source(doc, &n, &field, now())
                    }
                    "symbolType" => lib::set_properties(
                        doc,
                        &n,
                        Some(SymbolKind::of(v.as_str().unwrap_or(""))),
                        None,
                        now(),
                    ),
                    // 9-slice guides: on (guides a quarter in, as legacy 5.5 places them), off, or
                    // where they go.
                    "scalingGrid" if v.as_bool() == Some(false) => {
                        lib::set_scale_grid(doc, &n, None, now())
                    }
                    "scalingGrid" => {
                        if lib::scale_grid(doc, &n).is_some() {
                            continue;
                        }
                        let mut r = ide_render::Renderer::new(std::sync::Arc::new(doc.clone()));
                        let b = r
                            .timeline_bounds(&TimelineRef::Symbol(n.clone()), 0, true)
                            .unwrap_or([0.0; 4]);
                        lib::set_scale_grid(doc, &n, Some(lib::default_scale_grid(b)), now())
                    }
                    "scalingGridRect" => {
                        let f = |k: &str| {
                            v[k].as_f64()
                                .ok_or("scalingGridRect: left, top, right, bottom")
                        };
                        let g = [f("left")?, f("top")?, f("right")?, f("bottom")?];
                        lib::set_scale_grid(doc, &n, Some(g), now())
                    }
                    p => return Err(format!("setItemProperty: unsupported property {p}")),
                }
                .map_err(err)?;
                apply(doc, &c)?;
            }
        }
        "addItemToDocument" => {
            let pos = a.get(0).cloned().unwrap_or(Value::Null);
            let at = (
                pos["x"].as_f64().unwrap_or(0.0),
                pos["y"].as_f64().unwrap_or(0.0),
            );
            let name = a
                .str(1)
                .or_else(|| st.library_selection.first().cloned())
                .ok_or("addItemToDocument: no item")?;
            // Nothing is placed there, without a word.
            if !editable_layer(doc, &tl, cur) {
                return Ok(Some(json!(true)));
            }
            let keyframe = layer_list(doc, &tl)
                .get(cur)
                .and_then(|l| {
                    l.frames.iter().flat_map(List::iter).position(|f| {
                        let i = f.index.unwrap_or(0);
                        i <= st.frame && st.frame < i + f.duration()
                    })
                })
                .ok_or("addItemToDocument: no frame here")?;
            let f = FramePath {
                timeline: tl.clone(),
                layer: cur,
                keyframe,
                group: Vec::new(),
            };
            let (c, i) = lib::add_to_stage(doc, &f, &name, at).map_err(err)?;
            apply(doc, &c)?;
            st.selection = vec![ElementPath {
                timeline: tl.clone(),
                layer: cur,
                keyframe,
                element: vec![i],
            }];
            return Ok(Some(json!(true)));
        }
        "convertToSymbol" => {
            let kind = SymbolKind::of(&a.str(0).unwrap_or_default());
            let name = a
                .str(1)
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| ide_command::symbol::next_name(doc));
            let reg = ide_command::symbol::Registration::parse(
                &a.str(2).unwrap_or_else(|| "top left".into()),
            )
            .ok_or("convertToSymbol: bad registration point")?;
            undo_armatures(doc, st)?;
            let sel = ide_command::symbol::Selection {
                elements: by_frame(&st.selection),
                parts: st.part.clone().into_iter().collect(),
            };
            if sel.elements.is_empty() && sel.parts.is_empty() {
                return Err("convertToSymbol: nothing selected".into());
            }
            let lowest = sel
                .elements
                .iter()
                .map(|(f, _)| f.layer)
                .chain(sel.parts.iter().map(|(f, _)| f.layer))
                .max();
            let (c, at) =
                ide_command::symbol::convert(doc, &sel, &name, kind, reg, now()).map_err(err)?;
            apply(doc, &c)?;
            st.part = None;
            // The lowest layer of the selection becomes current (sym_layers, sym2_layers).
            if let Some(low) = lowest
                && low != st.layer
            {
                make_current(doc, st, low)?;
            }
            st.selection = vec![at];
            let made = name.trim().to_owned();
            st.library_selection = vec![made.clone()];
            // The prelude gives the script that item.
            return Ok(Some(json!(made)));
        }
        "swapElement" => {
            swap_item(doc, &st.selection, &a.str(0).unwrap_or_default())?;
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}

/// The folders of the library path `name` that aren't there yet.
fn make_folders(doc: &mut Document, name: Option<&str>) -> Result<(), String> {
    let name = ide_command::symbol::clean_name(name.unwrap_or_default());
    for (i, _) in name.match_indices('/') {
        if !name[..i].is_empty() && !lib::is_folder(doc, &name[..i]) {
            let (c, _) = lib::new_folder(doc, Some(&name[..i]), now()).map_err(err)?;
            apply(doc, &c)?;
        }
    }
    Ok(())
}

/// Swap Symbol, Bitmap or Video: the instances at `paths` show library item `name`.
pub(super) fn swap_item(
    doc: &mut Document,
    paths: &[ElementPath],
    name: &str,
) -> Result<(), String> {
    match ide_command::symbol::swap(doc, paths, name) {
        Ok(c) => apply(doc, &c),
        // For the one they show already: nothing to do, as in legacy 5.5.
        Err(_)
            if !paths.is_empty()
                && paths.iter().all(|p| {
                    let item = match ide_command::element(doc, p) {
                        Some(PageElement::SymbolInstance(s)) => &s.library_item_name,
                        Some(PageElement::BitmapInstance(b)) => &b.library_item_name,
                        Some(PageElement::Video(v)) => &v.library_item_name,
                        _ => return false,
                    };
                    item.as_deref() == Some(name)
                }) =>
        {
            Ok(())
        }
        Err(e) => Err(err(e)),
    }
}
