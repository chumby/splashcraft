//! SplashCraft's JSFL for SWF code and parts (no legacy counterpart): `fl.disassembleSWF`,
//! `fl.assemble`, `fl.decompileSWF`, `fl.getSWFContents`, `fl.exportSWFContents` and
//! `fl.convertWASM` (File ▸ Import ▸ Import WebAssembly), the
//! Scripts panel's Compile to Assembly, Test Assembly / Save SWF and Decompile, and the SWF
//! Contents panel's list and Export, for scripts. Files go through the host (`file:///` URIs).
//! The work runs outside the script's state, since `.include` and debug sources read through it.

use boa_engine::object::builtins::JsArray;
use boa_engine::{Context, JsResult, JsString, JsValue};
use serde_json::{Value, json};

use crate::publishing::path_to_uri;
use crate::{arg_string, js_error, uri_to_path, with_state};

fn options(args: &[JsValue], i: usize, ctx: &mut Context) -> JsResult<Value> {
    let s = arg_string(args, i, ctx)?;
    if s.is_empty() || s == "undefined" || s == "null" {
        return Ok(json!({}));
    }
    serde_json::from_str(&s).map_err(|e| js_error(format!("options: {e}")))
}

fn read(uri: &str) -> Option<Vec<u8>> {
    with_state(|s| s.host.read(uri)).flatten()
}

fn read_or_throw(uri: &str) -> JsResult<Vec<u8>> {
    read(uri).ok_or_else(|| js_error(format!("{uri}: can't read it")))
}

/// The folder part of a URI (without its last `/`).
fn folder_of(uri: &str) -> String {
    uri.rsplit_once('/')
        .map_or_else(String::new, |(d, _)| d.to_string())
}

/// `name` (a URI, an absolute path, or a path relative to `folder`) as a URI.
fn resolve(folder: &str, name: &str) -> String {
    if name.contains("://") {
        name.to_string()
    } else if std::path::Path::new(name).is_absolute() {
        path_to_uri(name)
    } else {
        let base = uri_to_path(folder);
        path_to_uri(&std::path::Path::new(&base).join(name).to_string_lossy())
    }
}

fn file_name(uri: &str) -> String {
    let p = uri_to_path(uri);
    std::path::Path::new(&p)
        .file_name()
        .map_or(p.clone(), |n| n.to_string_lossy().into_owned())
}

fn is_swf(b: &[u8]) -> bool {
    matches!(b.get(..3), Some(b"FWS" | b"CWS" | b"ZWS"))
}

/// A movie's scripts as assembly: its kind and text.
fn disassemble(
    uri: &str,
    bytes: &[u8],
    pool: bool,
    strip_debug: bool,
) -> Result<(ide_asm::Kind, String), String> {
    let swd = read(&format!(
        "{}.swd",
        uri.strip_suffix(".swf")
            .or(uri.strip_suffix(".SWF"))
            .unwrap_or(uri)
    ))
    .filter(|_| uri.to_ascii_lowercase().ends_with(".swf"));
    let dir = folder_of(uri);
    let sources = move |name: &str| -> Option<String> {
        let p = ide_asm::swf::debug_file_path(name);
        read(&resolve(&dir, &p)).map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let name = file_name(uri);
    let movie = is_swf(bytes).then(|| uri_to_path(uri));
    let opts = ide_asm::swf::Options {
        swd: swd.as_deref(),
        sources: Some(&sources),
        abc: ide_asm::avm2::Options { pool, strip_debug },
        name: Some(&name),
        movie: movie.as_deref(),
    };
    ide_asm::disassemble(bytes, &opts).map(|d| (d.kind, d.text))
}

/// `__disassembleSWF(uri, options)`: a SWF's, SWC's or ABC file's scripts as assembly.
pub fn host_disassemble(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let o = options(args, 1, ctx)?;
    let bytes = read_or_throw(&uri)?;
    let flag = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
    let (_, text) = disassemble(&uri, &bytes, flag("pool"), flag("stripDebug"))
        .map_err(|e| js_error(format!("{uri}: {e}")))?;
    Ok(JsValue::from(JsString::from(text.as_str())))
}

/// `__assemble(text, options, doc)`: a listing assembled into a movie: into `baseURI` (a
/// SWF), else the movie its `.movie` line names (a SWF, or document `doc` published), else a
/// new one. Written to `saveURI` (true), else returned as an array of bytes. `.include`
/// reads beside `includeURI` (a file or a folder ending in `/`), else beside `saveURI`.
pub fn host_assemble(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = arg_string(args, 0, ctx)?;
    let o = options(args, 1, ctx)?;
    let doc = args.get(2).map_or(Ok(-1.0), |v| v.to_number(ctx))?;
    let s = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_string);
    let kind = match s("kind").as_deref() {
        Some("avm2") => ide_asm::Kind::Avm2,
        Some("avm1") => ide_asm::Kind::Avm1,
        Some(k) => return Err(js_error(format!("kind: \"{k}\" (avm1 or avm2)"))),
        None if text.lines().any(|l| l.trim_start().starts_with(".abc")) => ide_asm::Kind::Avm2,
        None => ide_asm::Kind::Avm1,
    };
    let save = s("saveURI");
    let folder = match s("includeURI").or_else(|| save.clone()) {
        Some(u) if u.ends_with('/') => u.trim_end_matches('/').to_string(),
        Some(u) => folder_of(&u),
        None => String::new(),
    };
    let base: Option<Vec<u8>> = match (s("baseURI"), ide_asm::movie_of(&text)) {
        (Some(b), _) => {
            let bytes = read_or_throw(&b)?;
            if !is_swf(&bytes) {
                return Err(js_error(format!(
                    "{b}: not a SWF (to assemble into a document, open it and use a \
                     `.movie document` listing)"
                )));
            }
            Some(bytes)
        }
        (None, Some(ide_asm::Movie::Swf(p))) => {
            let at = resolve("", &p);
            let near = std::path::Path::new(&p)
                .file_name()
                .map(|n| resolve(&folder, &n.to_string_lossy()));
            Some(
                read(&at)
                    .or_else(|| near.and_then(|n| read(&n)))
                    .ok_or_else(|| js_error(format!("the listing's movie {p} isn't there")))?,
            )
        }
        (None, Some(ide_asm::Movie::Document { file })) => {
            let script = match &file {
                Some(f) => Some(
                    String::from_utf8_lossy(&read_or_throw(&resolve(&folder, f))?).into_owned(),
                ),
                None => None,
            };
            let made = with_state(|st| {
                let Some(Some(d)) = (doc >= 0.0).then(|| st.docs.get(doc as usize)).flatten()
                else {
                    return Err("this listing goes into a document: open one".to_string());
                };
                let d = std::sync::Arc::new(d.doc.clone());
                let fla = st.docs[doc as usize]
                    .as_ref()
                    .and_then(|x| x.uri.as_deref().map(uri_to_path));
                let opts = crate::publishing::options(st, fla.as_deref());
                let f = file.as_deref().zip(script.as_deref());
                ide_publish::assembly::movie_for(Some(d), &opts, f).map_err(|errs| {
                    (errs.iter())
                        .map(|m| format!("{} {}", m.location, m.text))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
            })
            .ok_or_else(|| js_error("no script state"))?;
            Some(made.map_err(js_error)?)
        }
        (None, None) => None,
    };
    let inc = folder.clone();
    let swf = ide_asm::macros::with_includes(
        move |name| {
            read(&resolve(&inc, name))
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .ok_or_else(|| format!("{name}: can't read it"))
        },
        || ide_asm::assemble(kind, &text, base.as_deref()),
    )
    .map_err(|e| js_error(e.to_string()))?;
    match save {
        Some(u) => Ok(JsValue::from(
            with_state(|st| st.host.write(&u, &swf, false)).unwrap_or(false),
        )),
        None => Ok(JsArray::from_iter(swf.iter().map(|b| JsValue::from(*b)), ctx).into()),
    }
}

/// `__decompileSWF(uri)`: ActionScript source from a SWF's bytecode (a SWC's, an ABC file's)
/// or an `.avm1` or `.avm2` listing: ActionScript 1.0 from ActionScript 1.0/2.0 code,
/// ActionScript 3.0 from ABC code (each script's file under a `// ---- PATH` line).
pub fn host_decompile(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let bytes = read_or_throw(&uri)?;
    let lower = uri.to_ascii_lowercase();
    let listing = if is_swf(&bytes) || lower.ends_with(".swc") || lower.ends_with(".abc") {
        disassemble(&uri, &bytes, false, false)
            .map_err(|e| js_error(format!("{uri}: {e}")))?
            .1
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let folder = folder_of(&uri);
    let text = ide_asm::macros::with_includes(
        move |name| {
            read(&resolve(&folder, name))
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .ok_or_else(|| format!("{name}: can't read it"))
        },
        || ide_asm::source::decompile_any(&listing),
    )
    .map_err(|e| js_error(format!("{uri}: {e}")))?;
    Ok(JsValue::from(JsString::from(text.as_str())))
}

/// `__convertWASM(uri, swcURI, class, folder)`: a WebAssembly module as an ActionScript 3.0 class
/// in a SWC; empty texts for the SWC beside it and a class named for it. With a document's
/// `folder`, the SWC goes there by default, named for the class. What was made, as JSON.
pub fn host_convert_wasm(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let mut to = arg_string(args, 1, ctx)?;
    let mut class = arg_string(args, 2, ctx)?;
    let folder = arg_string(args, 3, ctx)?;
    let bytes = read_or_throw(&uri)?;
    let path = uri_to_path(&uri);
    if class.is_empty() {
        let stem = std::path::Path::new(&path).file_stem();
        class = ide_wasm::class_name(&stem.unwrap_or_default().to_string_lossy());
    }
    if to.is_empty() && !folder.is_empty() {
        to = format!(
            "{folder}/{}.swc",
            class.rsplit('.').next().unwrap_or(&class)
        );
    } else if to.is_empty() {
        let stem = uri.rsplit_once('.').map_or(uri.as_str(), |(s, _)| s);
        to = format!("{stem}.swc");
    }
    let c = ide_wasm::convert(&bytes, &class).map_err(|e| js_error(format!("{uri}: {e}")))?;
    let from = ide_command::source_path::relative(&path, &uri_to_path(&folder_of(&to)));
    let swc = c.swc_from(&bytes, &class, &from);
    if !with_state(|s| s.host.write(&to, &swc, false)).unwrap_or(false) {
        return Err(js_error(format!("{to}: can't write it")));
    }
    let file = uri_to_path(&to);
    let entry = if folder.is_empty() {
        file.clone()
    } else {
        ide_command::source_path::relative(&file, &uri_to_path(&folder))
    };
    let made = json!({
        "className": class,
        "swcURI": to,
        "libraryPath": entry,
        "functions": c.api,
        "imports": c.imports,
        "wasi": c.wasi,
        "example": ide_wasm::example(&class, &c),
    });
    Ok(JsValue::from(JsString::from(made.to_string().as_str())))
}

/// `__swfContents(uri)`: the movie and its parts, as JSON.
pub fn host_swf_contents(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use ide_command::swf_extract::Contents;
    let uri = arg_string(args, 0, ctx)?;
    let bytes = read_or_throw(&uri)?;
    let c = Contents::read(&bytes).map_err(|e| js_error(format!("{uri}: {e}")))?;
    let scripts = disassemble(&uri, &bytes, false, false)
        .ok()
        .filter(|(_, t)| has_code(t))
        .map(|(k, _)| k.extension());
    let items: Vec<Value> = (c.items.iter())
        .map(|it| {
            json!({
                "kind": it.kind.word(),
                "folder": it.kind.folder(),
                "id": it.id,
                "name": it.name,
                "title": it.title(),
                "info": it.info,
            })
        })
        .collect();
    let v = json!({
        "version": c.version,
        "width": c.width,
        "height": c.height,
        "frameRate": c.frame_rate,
        "frameCount": c.frames,
        "actionScript": if c.as3 { 3 } else { 2 },
        "backgroundColor": c.background.map(|b| format!("#{:02X}{:02X}{:02X}", b[0], b[1], b[2])),
        "scripts": scripts,
        "items": items,
    });
    Ok(JsValue::from(JsString::from(v.to_string().as_str())))
}

/// Whether a listing has any code (not only comments and blank lines).
fn has_code(text: &str) -> bool {
    text.lines()
        .any(|l| !l.trim().is_empty() && !l.trim_start().starts_with(';'))
}

/// `__exportSWFContents(uri, folderURI, options)`: the movie's parts written as files into
/// the folder, as the SWF Contents panel's Export does; `{written, leftOut}` as JSON.
/// Options: `only` (kinds: `images`, `sounds`, …, `scripts`, `frames`, or the parts' `kind`
/// words), `frames` (`"all"`, `"1,5-9"` or an array of numbers; none by default), `scale`,
/// `transparent`, `scripts` (false: leave them out).
pub fn host_export_contents(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use ide_command::swf_extract::{Contents, Kind};
    let uri = arg_string(args, 0, ctx)?;
    let folder = arg_string(args, 1, ctx)?;
    let folder = folder.trim_end_matches('/').to_string();
    if folder.is_empty() {
        return Err(js_error("exportSWFContents: no folder"));
    }
    let o = options(args, 2, ctx)?;
    let bytes = read_or_throw(&uri)?;
    let c = Contents::read(&bytes).map_err(|e| js_error(format!("{uri}: {e}")))?;
    let only: Option<Vec<String>> = o.get("only").map(|v| match v {
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        Value::String(s) => s.split(',').map(|x| x.trim().to_string()).collect(),
        _ => Vec::new(),
    });
    if let Some(only) = &only {
        for w in only {
            let known = matches!(w.as_str(), "scripts" | "frames")
                || Kind::ALL.iter().any(|k| k.folder() == w || k.word() == w);
            if !known {
                return Err(js_error(format!(
                    "only: \"{w}\" (images, sounds, shapes, morphs, sprites, buttons, fonts, \
                     texts, videos, binary, scripts or frames)"
                )));
            }
        }
    }
    let wants = |k: &str| only.as_ref().is_none_or(|o| o.iter().any(|w| w == k));
    let wants_kind = |k: Kind| {
        only.as_ref()
            .is_none_or(|o| o.iter().any(|w| w == k.folder() || w == k.word()))
    };
    let frames: Vec<u16> = match o.get("frames") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => Vec::new(),
        Some(Value::Bool(true)) => {
            ide_command::swf_extract::frame_list("all", c.frames).map_err(js_error)?
        }
        Some(Value::String(s)) => {
            ide_command::swf_extract::frame_list(s, c.frames).map_err(js_error)?
        }
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_u64)
            .filter(|&n| n >= 1 && n <= u64::from(c.frames.max(1)))
            .map(|n| n as u16)
            .collect(),
        Some(Value::Number(n)) => n
            .as_u64()
            .filter(|&n| n >= 1 && n <= u64::from(c.frames.max(1)))
            .map(|n| vec![n as u16])
            .unwrap_or_default(),
        Some(v) => return Err(js_error(format!("frames: {v}"))),
    };
    let scale = o.get("scale").and_then(Value::as_f64).unwrap_or(1.0);
    if !(scale > 0.0 && scale <= 20.0) {
        return Err(js_error("scale: from 0 to 20"));
    }
    let transparent = o
        .get("transparent")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let scripts = o.get("scripts").and_then(Value::as_bool).unwrap_or(true) && wants("scripts");

    let which: Vec<usize> = (0..c.items.len())
        .filter(|&i| wants_kind(c.items[i].kind))
        .collect();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut left_out = c
        .export(&which, &mut |p, d| {
            files.push((p.to_string(), d));
            Ok(())
        })
        .map_err(js_error)?;
    let stem = {
        let n = file_name(&uri);
        n.rsplit_once('.').map_or(n.clone(), |(s, _)| s.to_string())
    };
    if scripts
        && let Ok((kind, text)) = disassemble(&uri, &bytes, false, false)
        && has_code(&text)
    {
        files.push((
            format!("scripts/{stem}.{}", kind.extension()),
            text.into_bytes(),
        ));
    }
    if !frames.is_empty() && wants("frames") {
        let drawn = with_state(|s| {
            s.host
                .swf_frames(&bytes, (c.width, c.height), scale, transparent, &frames)
        })
        .ok_or_else(|| js_error("no script state"))?;
        match drawn {
            Ok(v) => {
                let digits = c.frames.max(1).to_string().len();
                for (n, png) in v {
                    files.push((format!("frames/frame_{n:0digits$}.png"), png));
                }
            }
            Err(e) => left_out.push(format!("Frames: {e}")),
        }
    }
    // Written through the host, each folder made first.
    let mut written = Vec::new();
    let ok = with_state(|s| {
        let mut made = std::collections::HashSet::new();
        if !s.host.exists(&folder) {
            s.host.create_folder(&folder);
        }
        for (rel, data) in &files {
            if let Some((dir, _)) = rel.rsplit_once('/')
                && made.insert(dir.to_string())
            {
                let d = format!("{folder}/{dir}");
                if !s.host.exists(&d) {
                    s.host.create_folder(&d);
                }
            }
            if s.host.write(&format!("{folder}/{rel}"), data, false) {
                written.push(rel.clone());
            } else {
                left_out.push(format!("{rel}: can't write it"));
            }
        }
    });
    ok.ok_or_else(|| js_error("no script state"))?;
    let v = json!({ "written": written, "leftOut": left_out });
    Ok(JsValue::from(JsString::from(v.to_string().as_str())))
}
