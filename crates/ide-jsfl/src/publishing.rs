//! JSFL's batch calls on files: `document.revert`, `publish`, `exportSWF`, `exportPNG`,
//! `exportPublishProfileString` and `exportPublishProfile`, and `fl.compilerErrors` (the
//! prelude builds `fl.saveAll`, `fl.closeAll`, `fl.revertDocument` and `fl.publishDocument`
//! on them).
//!
//! - `publish()` writes what File ▸ Publish writes (`ide_publish::files`), where Publish
//!   Settings put it beside the document's file; a document without a file publishes
//!   nothing and returns false.
//! - `exportSWF(uri)` writes the SWF Publish would make (its settings, the timeline classes
//!   named after the file).
//! - `exportPNG(uri, bCurrentPNGSettings, bCurrentFrame)` writes the current frame's stage
//!   as a PNG (24 bit with alpha, as Export PNG starts), or with `bCurrentFrame` false every
//!   frame of the current timeline as `name0001.png`, `name0002.png`… as Export Movie's PNG
//!   Sequence does.
//! - `fl.compilerErrors.save(uri)` writes the last publish's errors as legacy 5.5 does (UTF-8 with
//!   a BOM; each message `**Error** <where>` TAB `<text>` then CR; a blank line; then
//!   `N Error(s), M Warning(s)`).

use std::cell::RefCell;

use boa_engine::{Context, JsResult, JsString, JsValue};

use crate::{ScriptStep, State, arg_string, uri_to_path, with_state};

/// The document's XMP packet on saving it to `target` at `now` (`ide_model::xmp`).
pub(crate) fn update_xmp(d: &mut crate::OpenDoc, target: &str, now: &str) {
    use ide_model::xmp::{self, Save};
    let old = d
        .doc
        .other
        .get(xmp::PATH)
        .filter(|b| !b.is_empty())
        .map(<[u8]>::to_vec);
    let new = match old {
        None => {
            let id = xmp::fresh_guid(&format!("{now} {target}"));
            let created = d.created.clone().unwrap_or_else(|| now.to_owned());
            Some(xmp::new_packet(&created, now, &id, xmp::TOOL).into_bytes())
        }
        Some(_) if d.xmp_saved => None,
        Some(b) => {
            let kind = if d.uri.as_deref() == Some(target) {
                Save::InPlace
            } else {
                Save::AsAnother
            };
            xmp::saved(&b, kind, now, xmp::TOOL)
        }
    };
    d.xmp_saved = true;
    if let Some(new) = new {
        let x = &mut d.doc.other;
        if !x.order.iter().any(|o| o == xmp::PATH) {
            let at = x
                .order
                .iter()
                .position(|o| o == "DOMDocument.xml")
                .map_or(x.order.len(), |i| i + 1);
            x.order.insert(at, xmp::PATH.into());
        }
        x.files.insert(xmp::PATH.into(), new.into());
    }
}

/// A local path as a `file:///` URI (spaces and `%` escaped).
pub fn path_to_uri(path: &str) -> String {
    let p = path.replace('\\', "/");
    let mut out = String::from("file://");
    if !p.starts_with('/') {
        out.push('/');
    }
    for c in p.chars() {
        match c {
            '%' => out.push_str("%25"),
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            c => out.push(c),
        }
    }
    out
}

/// The last publish's messages as `fl.compilerErrors.save` writes them.
pub fn compiler_errors_text(messages: &[ide_publish::Message]) -> String {
    let mut out = String::from("\u{feff}");
    for m in messages {
        out.push_str(if m.error {
            "**Error** "
        } else {
            "**Warning** "
        });
        out.push_str(&m.location);
        out.push('\t');
        out.push_str(&m.text);
        out.push('\r');
    }
    if !messages.is_empty() {
        out.push('\r');
    }
    let errors = messages.iter().filter(|m| m.error).count();
    out.push_str(&format!(
        "{errors} Error(s), {} Warning(s)",
        messages.len() - errors
    ));
    out
}

fn index(args: &[JsValue], ctx: &mut Context) -> JsResult<usize> {
    Ok(args.first().map_or(Ok(-1.0), |v| v.to_number(ctx))? as usize)
}

/// Publishing's settings for a document saved at `fla` (a local path, if it has one).
pub(crate) fn options(s: &mut State, fla: Option<&str>) -> ide_publish::Options {
    let mut o = s.host.publish_options();
    o.fonts = o.fonts.or_else(|| s.fonts.clone());
    if let Some(dir) = fla.and_then(|f| std::path::Path::new(f).parent()) {
        o.fla_dir = Some(dir.to_path_buf());
    }
    o
}

/// `__revert(doc)`: the document as its file has it (a step the app can undo).
pub fn host_revert(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get_mut(i) else {
            return false;
        };
        let Some(uri) = d.uri.clone() else {
            return false;
        };
        let Some(doc) = s
            .host
            .read(&uri)
            .and_then(|b| crate::load_fla(&b, &d.name).ok())
            .map(|(doc, _)| doc)
        else {
            return false;
        };
        let old = std::mem::replace(&mut d.doc, doc);
        d.state = crate::edit::DocState::of(&d.doc);
        d.modified = false;
        if let Some(log) = &mut d.log {
            let whole = |doc: ide_model::Document| {
                ide_command::Command::ReplaceDocument(ide_command::WholeDocument(
                    std::sync::Arc::new(doc),
                ))
            };
            log.steps.push(ScriptStep {
                document: d.name.clone(),
                index: i,
                label: "Revert".into(),
                jsfl: None,
                command: whole(d.doc.clone()),
                inverse: whole(old),
            });
            log.pending = Some(String::new());
        }
        true
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__publish(doc)`: File ▸ Publish's files beside the document's file.
pub fn host_publish(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get(i) else {
            return false;
        };
        let Some(uri) = d.uri.clone() else {
            return false;
        };
        let doc = std::sync::Arc::new(d.doc.clone());
        let fla = uri_to_path(&uri);
        let mut opts = options(s, Some(&fla));
        let fla = std::path::PathBuf::from(&fla);
        opts.swf_name = ide_publish::Settings::of(&doc)
            .swf_path(&fla)
            .and_then(|p| p.file_stem().map(|n| n.to_string_lossy().into_owned()));
        let config = s.host.config_uri();
        let host = RefCell::new(&mut s.host);
        let read = |p: &str| {
            let base = config.as_deref()?;
            host.borrow_mut()
                .read(&format!("{base}{}", p.replace(' ', "%20")))
        };
        let colors = ide_publish::export::PngColors::Bits24Alpha;
        let Some(out) = ide_publish::files::publish_files(&doc, &fla, &opts, colors, &read) else {
            return false;
        };
        let mut ok = out.problems.is_empty();
        for (path, bytes) in &out.files {
            let target = path_to_uri(&path.to_string_lossy());
            ok &= host.borrow_mut().write(&target, bytes, false);
        }
        if let Some(p) = &out.swf {
            record_swf(s, i, p.swf.len());
            // A script's publish puts the RSL preloading warning in the Output panel, not an alert.
            if let Some(w) = &p.rsl_warning {
                s.output.push_str(w);
                s.output.push('\n');
            }
        }
        s.compiler = out.swf.map(|p| p.messages).unwrap_or_default();
        ok
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__testMovie(doc, alone)`: Control ▸ Test Movie from a script: the Output panel cleared, the SWF
/// published (and written where Publish Settings say when the document has a file), then played by
/// the host. With `alone` Test Scene: the current scene's movie, "two_Scene 2.swf" beside the
/// document.
/// Returns undefined, as in legacy 5.5.
pub fn host_test_movie(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let alone = args.get(1).is_some_and(JsValue::to_boolean);
    with_state(|s| {
        let Some(Some(d)) = s.docs.get(i) else {
            return;
        };
        let doc = std::sync::Arc::new(d.doc.clone());
        let scene = d.state.scene;
        let size = (doc.dom.width() as f32, doc.dom.height() as f32);
        let stem = d.name.strip_suffix(".fla").unwrap_or(&d.name).to_owned();
        let fla = d.uri.as_deref().map(uri_to_path);
        let swf_path = fla
            .as_deref()
            .and_then(|f| ide_publish::Settings::of(&doc).swf_path(std::path::Path::new(f)));
        let mut opts = options(s, fla.as_deref());
        // Test Movie's player fetches nothing: runtime shared libraries are linked in.
        opts.link_rsls = true;
        let name = swf_path
            .as_deref()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| format!("{stem}.swf"));
        opts.swf_name = name.strip_suffix(".swf").map(str::to_owned);
        let (doc, name, swf_path) = if alone {
            // Beside the SWF Publish makes, whatever its settings call that.
            let dir = fla
                .as_deref()
                .and_then(|f| std::path::Path::new(f).parent());
            let dir = swf_path
                .as_deref()
                .and_then(std::path::Path::parent)
                .or(dir);
            let (one, name) = ide_publish::scene_alone(&doc, scene, &stem);
            opts.swf_name = name.strip_suffix(".swf").map(str::to_owned);
            let path = dir.map(|d| d.join(&name));
            (std::sync::Arc::new(one), name, path)
        } else {
            (doc, name, swf_path)
        };
        let p = ide_publish::publish(doc, &opts);
        s.output.clear();
        s.output_cleared = true;
        if let Some(sp) = &swf_path {
            s.host
                .write(&path_to_uri(&sp.to_string_lossy()), &p.swf, false);
            let dir = sp
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_default();
            for (name, data) in &p.files {
                s.host
                    .write(&path_to_uri(&dir.join(name).to_string_lossy()), data, false);
            }
            for (path, data) in p.missing_skins(&dir) {
                s.host
                    .write(&path_to_uri(&path.to_string_lossy()), data, false);
            }
        }
        if !alone {
            record_swf(s, i, p.swf.len());
        }
        if let Some(w) = &p.rsl_warning {
            s.output.push_str(w);
            s.output.push('\n');
        }
        s.compiler = p.messages;
        s.host.test_movie(&name, &p.swf, size);
    });
    Ok(JsValue::undefined())
}

/// `__exportSWF(doc, uri)`: the SWF Publish makes, written to `uri`.
pub fn host_export_swf(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let target = arg_string(args, 1, ctx)?;
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get(i) else {
            return false;
        };
        let doc = std::sync::Arc::new(d.doc.clone());
        let fla = d.uri.as_deref().map(uri_to_path);
        let mut opts = options(s, fla.as_deref());
        let path = uri_to_path(&target);
        opts.swf_name = std::path::Path::new(&path)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned());
        let p = ide_publish::publish(doc, &opts);
        let mut ok = s.host.write(&target, &p.swf, false);
        let dir = std::path::Path::new(&path)
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        for (name, data) in &p.files {
            ok &= s
                .host
                .write(&path_to_uri(&dir.join(name).to_string_lossy()), data, false);
        }
        for (path, data) in p.missing_skins(&dir) {
            ok &= s
                .host
                .write(&path_to_uri(&path.to_string_lossy()), data, false);
        }
        record_swf(s, i, p.swf.len());
        s.compiler = p.messages;
        ok
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// SWF HISTORY: document `i`'s publish of `size` bytes, now (legacy 5.5 adds one on Publish, Test
/// Movie and Export Movie).
fn record_swf(s: &mut State, i: usize, size: usize) {
    let now = s
        .host
        .publish_options()
        .publish_time
        .and_then(|t| ide_command::swf_history::unix_of_xmp(&t));
    if let (Some(now), Some(Some(d))) = (now, s.docs.get_mut(i)) {
        ide_command::swf_history::add(&mut d.doc, size as u64, now);
    }
}

/// `__exportSymbolSWF(doc, item, uri)`: `symbolItem.exportSWF`, the symbol's timeline as a
/// movie of its own.
pub fn host_export_symbol_swf(
    _: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let item = arg_string(args, 1, ctx)?;
    let target = arg_string(args, 2, ctx)?;
    let ok = with_state(|s| {
        let (doc, fla) = match s.docs.get(i) {
            Some(Some(d)) => (d.doc.clone(), d.uri.as_deref().map(uri_to_path)),
            _ => return false,
        };
        let opts = options(s, fla.as_deref());
        let Some(p) = ide_publish::symbol_swf(&doc, &item, &opts) else {
            return false;
        };
        s.host.write(&target, &p.swf, false)
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__exportSWC(doc, item, uri)`: `symbolItem.exportSWC`, the symbol as a component SWC
/// (`ide_publish::swc_export`).
pub fn host_export_swc(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let item = arg_string(args, 1, ctx)?;
    let target = arg_string(args, 2, ctx)?;
    let ok = with_state(|s| {
        let (doc, fla) = match s.docs.get(i) {
            Some(Some(d)) => (d.doc.clone(), d.uri.as_deref().map(uri_to_path)),
            _ => return false,
        };
        let opts = options(s, fla.as_deref());
        let Ok(m) = ide_publish::swc_export::clip_movie(&doc, &item, &opts) else {
            return false;
        };
        let path = uri_to_path(&target);
        let stem = std::path::Path::new(&path)
            .file_stem()
            .map_or_else(|| "component".into(), |n| n.to_string_lossy().into_owned());
        let ms = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let swc = ide_publish::swc_export::swc_file(&m, &stem, ms);
        s.host.write(&target, &swc, false)
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__exportPNG(doc, uri, currentFrame)`: the current frame's stage, or every frame of the current
/// timeline as a numbered sequence. `__exportFLV(doc, item, uri)`: `videoItem.exportToFLV`. A video
/// object for ActionScript has no stream: legacy 5.5 writes an FLV header with neither audio nor
/// video and no tags, and so it does for video embedded from other formats; video embedded from an
/// FLV is written with its frames and audio (`ide_publish::flv`).
pub fn host_export_flv(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let item = arg_string(args, 1, ctx)?;
    let target = arg_string(args, 2, ctx)?;
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get(i) else {
            return false;
        };
        let Some(it) = d
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(item.as_str()))
        else {
            return false;
        };
        // Embedded from an FLV: its video and audio; other video the empty FLV (a VP6 video from
        // WMV gave 13 bytes too).
        let flv = ide_publish::flv::export(&d.doc, it);
        s.host.write(&target, &flv, false)
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__exportItem(doc, name, uri, quality)`: `bitmapItem.exportToFile` (a PNG, or a JPEG at
/// `quality`, default 80, by the file's extension) and `soundItem.exportToFile` (a WAV of its
/// audio; other formats false, as in legacy 5.5).
pub fn host_export_item(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let item = arg_string(args, 1, ctx)?;
    let target = arg_string(args, 2, ctx)?;
    let quality = args
        .get(3)
        .map(|v| v.to_number(ctx))
        .transpose()?
        .filter(|q| q.is_finite())
        .map_or(80, |q| q.clamp(0.0, 100.0) as u8);
    let ext = target.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get(i) else {
            return false;
        };
        let Some(it) = d
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(item.as_str()))
        else {
            return false;
        };
        let bytes = match (it.kind.as_str(), ext.as_str()) {
            ("DOMBitmapItem", "png" | "jpg" | "jpeg") => {
                let Some((w, h, px)) = ide_render::bitmaps::Bitmaps::argb(&d.doc, &item) else {
                    return false;
                };
                let img = ide_render::Image {
                    width: w,
                    height: h,
                    argb: px,
                };
                if ext == "png" {
                    ide_publish::images::png_encode(&img)
                } else {
                    ide_publish::images::jpeg_rgb(&img.rgb(), w as usize, h as usize, quality)
                }
            }
            ("DOMSoundItem", "wav") => {
                let Some(p) = ide_command::sound::samples(&d.doc, it) else {
                    return false;
                };
                wav(&p)
            }
            _ => return false,
        };
        s.host.write(&target, &bytes, false)
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// A WAV file of `p` (8-bit sounds as stored, else 16-bit).
fn wav(p: &ide_command::sound::Pcm) -> Vec<u8> {
    let data: Vec<u8> = match &p.raw8 {
        Some(b) => b.clone(),
        None => p.samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
    };
    let bits: u16 = if p.raw8.is_some() { 8 } else { 16 };
    let align = p.channels * bits / 8;
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&p.channels.to_le_bytes());
    out.extend_from_slice(&p.rate.to_le_bytes());
    out.extend_from_slice(&(p.rate * u32::from(align)).to_le_bytes());
    out.extend_from_slice(&align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

pub fn host_export_png(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let target = arg_string(args, 1, ctx)?;
    let current = args.get(2).is_none_or(JsValue::to_boolean);
    let ok = with_state(|s| {
        let Some(Some(d)) = s.docs.get(i) else {
            return false;
        };
        let doc = std::sync::Arc::new(d.doc.clone());
        let tl = d.state.timeline.clone();
        let stage = [0.0, 0.0, doc.dom.width(), doc.dom.height()];
        let fonts = s.fonts.clone();
        // The document's PNG colours (Publish Settings ▸ PNG ▸ Bit depth); legacy 5.5 used its
        // Export PNG dialog's instead (jsfl-gaps B19).
        let colors = png_colors(&doc);
        // The document's PNG publish size when it isn't the stage's: the whole stage scaled to it
        // (the colours stay Export PNG's, as on the Mac).
        let size = ide_publish::images::ImageSettings::of(&doc).png.size;
        let png = |frame: u32| {
            let mut area = ide_publish::export::Area::of(tl.clone(), frame, stage);
            if let Some((w, h)) = size {
                (area.width, area.height) = (w, h);
            }
            ide_publish::export::png(&doc, fonts.as_ref(), &area, &colors.into())
        };
        if current {
            return s.host.write(&target, &png(d.state.frame), false);
        }
        let frames = doc.timeline(&tl).map_or(1, |t| t.frame_count().max(1));
        let mut ok = true;
        for f in 0..frames {
            let name = ide_publish::export::sequence_name(&target, f);
            ok &= s.host.write(&name, &png(f), false);
        }
        ok
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// A publish profile as `exportPublishProfileString` gives it.
pub fn profile_string(x: &ide_xfl::xml::XmlDoc, name: Option<&str>) -> Option<String> {
    ide_command::publish_settings::profile_string(x, name)
}

/// `__profile(doc, name)`: `exportPublishProfileString` (the current profile without a
/// name); `undefined` when there is no such profile.
pub fn host_profile(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let i = index(args, ctx)?;
    let name = arg_string(args, 1, ctx)?;
    let name = (!name.is_empty() && name != "undefined").then_some(name);
    let text = with_state(|s| {
        let d = s.docs.get(i)?.as_ref()?;
        profile_string(d.doc.publish_settings.as_ref()?, name.as_deref())
    })
    .flatten();
    Ok(match text {
        Some(t) => JsValue::from(JsString::from(t.as_str())),
        None => JsValue::undefined(),
    })
}

/// `__compilerErrors()`: the last publish's messages as `fl.compilerErrors.save` writes them.
pub fn host_compiler_errors(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let text = with_state(|s| compiler_errors_text(&s.compiler)).unwrap_or_default();
    Ok(JsValue::from(JsString::from(text.as_str())))
}

/// `__clearCompilerErrors()`.
pub fn host_clear_compiler_errors(
    _: &JsValue,
    _: &[JsValue],
    _: &mut Context,
) -> JsResult<JsValue> {
    with_state(|s| s.compiler.clear());
    Ok(JsValue::undefined())
}

/// The document's PNG colours: Publish Settings ▸ PNG ▸ Bit depth (24-bit with alpha when
/// it has none).
fn png_colors(doc: &ide_model::Document) -> ide_publish::export::PngColors {
    use ide_publish::export::PngColors;
    doc.publish_settings
        .as_ref()
        .and_then(|x| {
            ide_command::publish_settings::get(x, ide_command::publish_settings::PNG, "BitDepth")
        })
        .map_or(PngColors::Bits24Alpha, |v| match v.trim() {
            "8-bit" => PngColors::Bits8,
            "24-bit" => PngColors::Bits24,
            _ => PngColors::Bits24Alpha,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_round_trip() {
        let p = "/tmp/a b/c%d#.fla";
        assert_eq!(uri_to_path(&path_to_uri(p)), p);
    }
}
