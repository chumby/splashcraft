//! A binary FLA as XFL package files (`DOMDocument.xml`, `LIBRARY/*.xml`, `bin/*.dat`), so
//! the rest of the app (model, renderer, publisher) reads it like any XFL document.
//!
//! What can't be converted is left out and listed in [`Converted::notes`]: streams the
//! walker can't read (shown as an empty layer), unknown library classes, instances whose
//! symbol isn't found.

use std::collections::HashMap;
use std::fmt::Write as _;

use ide_xfl::XflFiles;
use ide_xfl::edges::{self, Cmd, Coord, Point};

use crate::contents::{self, Folder, ItemId, MediaClass};
use crate::pic::{self, Edge, Fill, Frame, Instance, InstanceClass, Layer, Line, Node, Shape};

/// The converted package and what was left out.
#[derive(Debug)]
pub struct Converted {
    pub files: XflFiles,
    pub notes: Vec<String>,
}

/// Converts a binary FLA (`bytes`, an OLE2 compound file) named `name`.
pub fn convert(bytes: &[u8], name: &str) -> Result<Converted, String> {
    let c = crate::read_streams(bytes).map_err(|e| e.to_string())?;
    let stream = |n: &str| c.streams.iter().find(|s| s.path == n).map(|s| &s.data[..]);
    let contents_bytes = stream("Contents").ok_or("no Contents stream")?;
    let contents =
        contents::read(contents_bytes).map_err(|e| format!("the library can't be read: {e}"))?;
    let inventory = crate::inventory(bytes).ok();
    // The version that saved the file goes into creatorInfo, where publishing reads it
    // (`ide_publish`: FLA v8 and FLA v9 documents compile with legacy 8's layout rules).
    let creator = match inventory.as_ref().and_then(|i| i.authoring.as_deref()) {
        Some(a) => format!("SplashCraft (from a {a} binary FLA)"),
        None => "SplashCraft (from a binary FLA)".to_owned(),
    };
    // Each symbol's timeline, read once; instances that would make a symbol contain itself
    // (a misread library number) are left out.
    let roots: HashMap<u32, crate::archive::Result<Node>> = contents
        .symbols
        .iter()
        .filter_map(|s| Some((s.id, pic::read_stream(stream(&s.stream)?))))
        .collect();
    let mut cv = Converter {
        symbols: HashMap::new(),
        media: HashMap::new(),
        components: contents
            .symbols
            .iter()
            .filter(|s| is_component(s))
            .map(|s| s.id)
            .collect(),
        notes: Vec::new(),
        cyclic: cyclic_uses(&roots),
        current: None,
        embeds: Vec::new(),
    };
    // Library names are paths: an item's folders, then its name.
    let folders = folder_paths(&contents.folders);
    let in_folder = |parent: ItemId| {
        folders
            .get(&parent)
            .map(|p| format!("{p}/"))
            .unwrap_or_default()
    };
    let mut used = std::collections::HashSet::new();
    for s in &contents.symbols {
        let full = format!("{}{}", in_folder(s.parent), s.name);
        let mut n = full.clone();
        if s.name.is_empty() || !used.insert(n.clone()) {
            n = format!("{full} ({})", s.stream);
            used.insert(n.clone());
        }
        cv.symbols.insert(s.id, n);
    }
    let media_names: Vec<String> = contents
        .media
        .iter()
        .map(|m| format!("{}{}", in_folder(m.parent), m.name))
        .collect();
    for (m, n) in contents.media.iter().zip(&media_names) {
        cv.media.insert(m.number, n.clone());
    }
    // Legacy 5.5 lists folders, media and symbols by path, ignoring case.
    let by_path = |a: &String, b: &String| a.to_lowercase().cmp(&b.to_lowercase());
    let mut media: Vec<(&contents::Media, &String)> =
        contents.media.iter().zip(&media_names).collect();
    media.sort_by(|a, b| by_path(a.1, b.1));
    let mut symbols: Vec<&contents::Page> = contents.symbols.iter().collect();
    symbols.sort_by(|a, b| by_path(&cv.symbols[&a.id], &cv.symbols[&b.id]));
    let item_id = |id: ItemId| {
        if id == ItemId::NONE {
            String::new()
        } else {
            format!(r#" itemID="{id}""#)
        }
    };

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    // Scenes.
    let mut dom = String::new();
    let bg = contents.background;
    let _ = write!(
        dom,
        r##"<DOMDocument xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns="http://ns.adobe.com/xfl/2008/" width="{}" height="{}" frameRate="{}" backgroundColor="#{:02X}{:02X}{:02X}" currentTimeline="1" xflVersion="2.1" creatorInfo="{}">"##,
        contents.width(),
        contents.height(),
        contents.frame_rate,
        bg[0],
        bg[1],
        bg[2],
        esc(&creator)
    );
    // Library: folders, media, symbols.
    if !contents.folders.is_empty() {
        let mut fs: Vec<(&Folder, &String)> = contents
            .folders
            .iter()
            .filter_map(|f| Some((f, folders.get(&f.id)?)))
            .collect();
        fs.sort_by(|a, b| by_path(a.1, b.1));
        dom.push_str("<folders>");
        for (f, path) in fs {
            let _ = write!(
                dom,
                r#"<DOMFolderItem name="{}"{}{}/>"#,
                esc(path),
                item_id(f.id),
                if f.expanded {
                    r#" isExpanded="true""#
                } else {
                    ""
                }
            );
        }
        dom.push_str("</folders>");
    }
    let fonts_at = dom.len();
    dom.push_str("<media>");
    for &(m, mname) in &media {
        let dat = format!("{}.dat", m.stream);
        if let MediaClass::CompiledClip(_) = m.class {
            // Its SWF is in the item; no media stream.
        } else if let Some(data) = stream(&m.stream) {
            files.push((format!("bin/{dat}"), data.to_vec()));
        } else {
            cv.notes
                .push(format!("The media item \"{mname}\" has no data."));
        }
        let id = item_id(m.item_id);
        let link = m
            .linkage
            .as_deref()
            .map(|l| {
                format!(
                    r#" linkageExportForAS="true"{}linkageIdentifier="{}"{}"#,
                    if contents::in_first_frame(m.linkage_flags) {
                        " "
                    } else {
                        r#" linkageExportInFirstFrame="false" "#
                    },
                    esc(l),
                    m.linkage_class
                        .as_deref()
                        .map(|c| format!(r#" linkageClassName="{}""#, esc(c)))
                        .unwrap_or_default()
                )
            })
            .unwrap_or_default();
        match &m.class {
            MediaClass::Sound(f) => {
                let rate = ["5kHz", "11kHz", "22kHz", "44kHz"][usize::from((f.format >> 2) & 3)];
                let bits = if f.format & 2 != 0 { "16bit" } else { "8bit" };
                let ch = if f.format & 1 != 0 { "Stereo" } else { "Mono" };
                let _ = write!(
                    dom,
                    r#"<DOMSoundItem name="{n}"{id}{link} href="{n}" soundDataHRef="{dat}" format="{rate} {bits} {ch}" sampleCount="{}""#,
                    f.samples,
                    n = esc(mname),
                    dat = esc(&dat)
                );
                if let Some((ef, eb)) = f.export {
                    let _ = write!(dom, r#" exportFormat="{ef}" exportBits="{eb}""#);
                }
                if f.mp3_bytes > 0 {
                    let _ = write!(dom, r#" dataLength="{}""#, f.mp3_bytes);
                    if f.native {
                        dom.push_str(r#" exportNative="true""#);
                    }
                    let _ = write!(dom, r#" cachedSampleCount="{}""#, f.cached_samples);
                }
                dom.push_str("/>");
            }
            MediaClass::Bitmap {
                smoothing,
                quality,
                compression,
                jpeg,
            } => {
                let _ = write!(
                    dom,
                    r#"<DOMBitmapItem name="{n}"{id}{link}{} quality="{quality}" href="{n}" bitmapDataHRef="{dat}"{}/>"#,
                    bitmap_compression(*compression, *jpeg),
                    if *smoothing {
                        r#" allowSmoothing="true""#
                    } else {
                        ""
                    },
                    n = esc(mname),
                    dat = esc(&dat)
                );
            }
            MediaClass::CompiledClip(c) => {
                let swf = format!("{}.swf", m.stream);
                files.push((format!("bin/{swf}"), c.swf.clone()));
                let _ = write!(
                    dom,
                    r#"<DOMCompiledClipItem name="{n}"{id}{link} actionscriptClass="{}" swfScmHRef="{}" rootSymbolLinkageID="{}" movieRectRight="{}" movieRectBottom="{}" playerVersion="{}" actionscriptVersion="{}"><parametersAsXML><![CDATA[{}]]></parametersAsXML>"#,
                    esc(&c.class),
                    esc(&swf),
                    esc(&c.root),
                    c.rect[0] - c.rect[1],
                    c.rect[2] - c.rect[3],
                    c.player_version,
                    c.as_version,
                    cdata(&parameters_xml(&c.parameters)),
                    n = esc(mname),
                );
                if !c.catalog.is_empty() {
                    let _ = write!(
                        dom,
                        "<classProperties><![CDATA[{}]]></classProperties>",
                        cdata(&c.catalog)
                    );
                }
                dom.push_str("</DOMCompiledClipItem>");
            }
            MediaClass::Video { .. } => {
                // As legacy 5.5 saves the stream's settings: a video object for ActionScript (codec
                // 0) has only `channels="0"`; embedded video its type, rate, size and length,
                // `channels` when it isn't 1. Embedded video keeps its import path (legacy 5.5
                // writes it, and JSFL's "embedded video" goes by it).
                let v = stream(&m.stream).and_then(ide_xfl::video::decode);
                let path = if v.as_ref().is_some_and(|v| v.codec != 0) && !m.path.is_empty() {
                    format!(r#" sourceExternalFilepath="{}""#, esc(&m.path))
                } else {
                    String::new()
                };
                let _ = write!(
                    dom,
                    r#"<DOMVideoItem name="{n}"{id}{link}{path} videoDataHRef="{dat}""#,
                    n = esc(mname),
                    dat = esc(&dat),
                );
                match &v {
                    Some(v) if v.codec != 0 => {
                        if let Some(t) = ide_xfl::video::media_type(v.codec) {
                            let _ = write!(dom, r#" videoType="{t}""#);
                        }
                        for (k, x) in [
                            ("fps", v.fps),
                            ("rate", v.rate),
                            ("bits", f64::from(v.bits)),
                            ("width", f64::from(v.width)),
                            ("height", f64::from(v.height)),
                            ("length", v.length),
                        ] {
                            if x != 0.0 {
                                let _ = write!(dom, r#" {k}="{}""#, num(x));
                            }
                        }
                        if v.channels != 1 {
                            let _ = write!(dom, r#" channels="{}""#, v.channels);
                        }
                    }
                    _ => dom.push_str(r#" channels="0""#),
                }
                if v.as_ref().is_none_or(|v| v.special) {
                    dom.push_str(r#" isSpecial="true""#);
                }
                dom.push_str("/>");
            }
        }
    }
    dom.push_str("</media><symbols>");
    for s in symbols {
        let name = cv.symbols[&s.id].clone();
        let file = format!("{}.xml", file_name(&name));
        let _ = write!(dom, r#"<Include href="{}"/>"#, esc(&file));
        let kind = match s.kind {
            0 => r#" symbolType="graphic""#,
            1 => r#" symbolType="button""#,
            _ => "",
        };
        let link = s
            .linkage
            .as_deref()
            .map(|l| {
                format!(
                    r#" linkageExportForAS="true"{}linkageIdentifier="{}"{}"#,
                    if contents::in_first_frame(s.linkage_flags) {
                        " "
                    } else {
                        r#" linkageExportInFirstFrame="false" "#
                    },
                    esc(l),
                    s.linkage_class
                        .as_deref()
                        .map(|c| format!(r#" linkageClassName="{}""#, esc(c)))
                        .unwrap_or_default()
                )
            })
            .unwrap_or_default();
        let component = is_component(s);
        let root_name = if component {
            "DOMComponentItem"
        } else {
            "DOMSymbolItem"
        };
        let mut x = format!(
            r#"<{root_name} xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns="http://ns.adobe.com/xfl/2008/" name="{}"{}{kind}{link}"#,
            esc(&name),
            item_id(s.item_id)
        );
        // 9-slice guides, in pixels and legacy 5.5's attribute order.
        if let Some([l, t, r, b]) = s.scale_grid() {
            let px = |v: i32| num(f64::from(v) / 20.0);
            let _ = write!(
                x,
                r#" scaleGridLeft="{}" scaleGridRight="{}" scaleGridTop="{}" scaleGridBottom="{}""#,
                px(l),
                px(r),
                px(t),
                px(b)
            );
        }
        // Kept on any symbol (legacy 5.5's save of corpus Kaplan/sat_math's `scroller`).
        if s.last_unique_id != 0 {
            let _ = write!(x, r#" lastUniqueIdentifier="{}""#, s.last_unique_id);
        }
        if component {
            // As legacy 5.5 writes them (its saves of the Buttons and Video common libraries).
            if !s.display_as_component {
                x.push_str(r#" displayAsComponent="false""#);
            }
            x.push_str(r#" customIconID="0""#);
            for (e, attr, suffix) in [
                (&s.live_preview, "livePreview", "preview"),
                (&s.custom_ui, "customUI", "ui"),
            ] {
                if let Some(e) = e {
                    let swf = format!("{} {suffix}.swf", s.stream);
                    files.push((format!("bin/{swf}"), e.swf.clone()));
                    let _ = write!(
                        x,
                        r#" {attr}ScmHRef="{}" {attr}ScmSourceFilename="{}""#,
                        esc(&swf),
                        esc(&e.file)
                    );
                }
                if attr == "livePreview" {
                    x.push_str(r#" persistLivePreview11="true""#);
                }
            }
            let _ = write!(
                x,
                r#" editFrameIndex="{}" requiredMinimumPlayerVersion="{}" requiredMinimumASVersion="{}""#,
                s.edit_frame, s.required.0, s.required.1
            );
            if s.parameters_locked {
                x.push_str(r#" parametersAreLocked="true""#);
            }
        }
        x.push_str("><timeline>");
        cv.current = Some(s.id);
        let root = roots.get(&s.id);
        x.push_str(&cv.timeline(&name, root));
        x.push_str("</timeline>");
        if !s.parameters.is_empty() {
            let _ = write!(
                x,
                "<parametersAsXML><![CDATA[{}]]></parametersAsXML>",
                cdata(&parameters_xml(&s.parameters))
            );
        }
        let _ = write!(x, "</{root_name}>");
        files.push((format!("LIBRARY/{file}"), x.into_bytes()));
    }
    dom.push_str("</symbols><timelines>");
    cv.current = None;
    for sc in &contents.scenes {
        let root = stream(&sc.stream).map(pic::read_stream);
        dom.push_str(&cv.timeline(&sc.name, root.as_ref()));
    }
    dom.push_str("</timelines></DOMDocument>");
    // The font items made of the fields' embedded outlines, the newest first.
    if !cv.embeds.is_empty() {
        let mut fonts = String::from("<fonts>");
        for (i, (face, ranges, chars, size)) in cv.embeds.iter().enumerate().rev() {
            let n = i + 1;
            let _ = write!(
                fonts,
                r#"<DOMFontItem name="Font {n}" itemID="00000000-{n:08x}" font="{}""#,
                esc(face)
            );
            if *size != 240 {
                let _ = write!(fonts, r#" size="{}""#, num(f64::from(*size) / 20.0));
            }
            let _ = write!(fonts, r#" id="{n}""#);
            if !chars.is_empty() {
                let _ = write!(fonts, r#" embeddedCharacters="{}""#, esc(chars));
            }
            if !ranges.is_empty() {
                let list: Vec<String> = ranges.iter().map(u8::to_string).collect();
                let _ = write!(fonts, r#" embedRanges="{}""#, list.join("|"));
            }
            let _ = write!(fonts, r#" bitmapSize="{size}"/>"#);
        }
        fonts.push_str("</fonts>");
        dom.insert_str(fonts_at, &fonts);
    }

    let stem = name.strip_suffix(".fla").unwrap_or(name);
    let mut props = inventory.map(|i| i.properties).unwrap_or_default();
    // Without settings (or without these two): SWF Player 8, ActionScript 2.
    props.push(("Vector::Version".into(), "8".into()));
    props.push(("Vector::ActionScriptVersion".into(), "2".into()));
    let publish = crate::publish::settings(&props, stem);
    files.push(("DOMDocument.xml".into(), dom.into_bytes()));
    files.push(("PublishSettings.xml".into(), publish));
    files.push(("mimetype".into(), b"application/vnd.adobe.xfl".to_vec()));
    files.push((format!("{stem}.xfl"), b"PROXY-CS5".to_vec()));
    Ok(Converted {
        files: XflFiles::from_files(files),
        notes: cv.notes,
    })
}

struct Converter {
    /// Symbol number → library name.
    symbols: HashMap<u32, String>,
    /// Media number → library name.
    media: HashMap<u16, String>,
    /// The symbols that are components.
    components: std::collections::HashSet<u32>,
    notes: Vec<String>,
    /// (symbol, symbol it places) pairs that close a cycle.
    cyclic: std::collections::HashSet<(u32, u32)>,
    /// The symbol being converted (`None`: a scene).
    current: Option<u32>,
    /// Embedded outlines of dynamic and input text, by face in the order met: the ranges and
    /// characters, and the first field's size (twips). Legacy 5.5 makes a font item of each (its
    /// save of corpus reversi_2p).
    embeds: Vec<(String, Vec<u8>, String, u16)>,
}

/// The library numbers a timeline's instances name, nested groups included.
fn uses(n: &Node, out: &mut Vec<u32>) {
    let children = match n {
        Node::Page(p) => &p.obj.children,
        Node::Layer(l) => &l.obj.children,
        Node::Frame(f) => &f.shape.obj.children,
        Node::Shape(s) => &s.obj.children,
        Node::Instance(i) => {
            out.extend(i.library);
            return;
        }
        _ => return,
    };
    for c in children {
        uses(c, out);
    }
}

/// The uses that close a cycle (back edges of a depth-first walk).
fn cyclic_uses(
    roots: &HashMap<u32, crate::archive::Result<Node>>,
) -> std::collections::HashSet<(u32, u32)> {
    let graph: HashMap<u32, Vec<u32>> = roots
        .iter()
        .map(|(&id, r)| {
            let mut v = Vec::new();
            if let Ok(n) = r {
                uses(n, &mut v);
            }
            v.sort_unstable();
            v.dedup();
            (id, v)
        })
        .collect();
    // 1 on the walk's path, 2 done.
    let mut state: HashMap<u32, u8> = HashMap::new();
    let mut back = std::collections::HashSet::new();
    let mut ids: Vec<u32> = graph.keys().copied().collect();
    ids.sort_unstable();
    for start in ids {
        if state.contains_key(&start) {
            continue;
        }
        // Iterative: (node, next child index).
        let mut stack = vec![(start, 0usize)];
        state.insert(start, 1);
        while let Some(&mut (n, ref mut k)) = stack.last_mut() {
            let next = graph[&n].get(*k).copied();
            *k += 1;
            match next {
                None => {
                    state.insert(n, 2);
                    stack.pop();
                }
                Some(m) if !graph.contains_key(&m) => {}
                Some(m) => match state.get(&m) {
                    Some(1) => {
                        back.insert((n, m));
                    }
                    Some(_) => {}
                    None => {
                        state.insert(m, 1);
                        stack.push((m, 0));
                    }
                },
            }
        }
    }
    back
}

impl Converter {
    /// A `<DOMTimeline>` from a scene or symbol stream.
    fn timeline(&mut self, name: &str, root: Option<&crate::archive::Result<Node>>) -> String {
        // A symbol's timeline has its name without the folders.
        let leaf = match self.current {
            Some(_) => name.rsplit('/').next().unwrap_or(name),
            None => name,
        };
        let mut x = format!(r#"<DOMTimeline name="{}"><layers>"#, esc(leaf));
        match root {
            Some(Ok(Node::Page(p))) => {
                // Stored bottom first; XFL lists them top first, and a child names its
                // parent (mask, guide or folder) by that position.
                let layers: Vec<&Layer> = pic::page_layers(p).into_iter().rev().collect();
                let position = |index: u32| layers.iter().position(|l| l.index == index);
                for l in &layers {
                    let parent = l
                        .parent_index()
                        .and_then(position)
                        .filter(|&i| matches!(layers[i].layer_type(), "mask" | "guide" | "folder"));
                    x.push_str(&self.layer(l, parent));
                }
            }
            Some(Ok(_)) => self.notes.push(format!("\"{name}\": not a timeline.")),
            Some(Err(e)) => {
                self.notes
                    .push(format!("\"{name}\" can't be read yet ({e}): left empty."));
                x.push_str(r#"<DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>"#);
            }
            // One empty layer, as legacy 5.5 has such symbols.
            None => {
                self.notes
                    .push(format!("\"{name}\": its stream is missing."));
                x.push_str(r#"<DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>"#);
            }
        }
        x.push_str("</layers></DOMTimeline>");
        x
    }

    fn layer(&mut self, l: &Layer, parent: Option<usize>) -> String {
        let c = l.color;
        let mut x = format!(
            r##"<DOMLayer name="{}" color="#{:02X}{:02X}{:02X}""##,
            esc(&l.name),
            c & 0xFF,
            (c >> 8) & 0xFF,
            (c >> 16) & 0xFF
        );
        if l.locked {
            x.push_str(r#" locked="true""#);
        }
        if l.hidden {
            x.push_str(r#" visible="false""#);
        }
        if l.current {
            x.push_str(r#" current="true""#);
        }
        if let Some(i) = parent {
            let _ = write!(x, r#" parentLayerIndex="{i}""#);
        }
        let kind = l.layer_type();
        if kind != "normal" {
            let _ = write!(x, r#" layerType="{kind}""#);
        }
        if kind == "folder" {
            // A folder has no frames (legacy 5 writes it so even if the binary has one).
            x.push_str("><frames/></DOMLayer>");
            return x;
        }
        x.push_str("><frames>");
        let mut index = 0u32;
        let several = l.frames().nth(1).is_some();
        for f in l.frames() {
            // A layer's first frame can last 0 frames; legacy 5.5 leaves it out (corpus
            // sports_loaders).
            if f.duration == 0 && several {
                continue;
            }
            x.push_str(&self.frame(f, index));
            index += u32::from(f.duration.max(1));
        }
        x.push_str("</frames></DOMLayer>");
        x
    }

    fn frame(&mut self, f: &Frame, index: u32) -> String {
        let mut x = format!(r#"<DOMFrame index="{index}""#);
        if f.duration > 1 {
            let _ = write!(x, r#" duration="{}""#, f.duration);
        }
        // The label's type: a comment has bit 0 of the u32 after the rotation, an anchor the u32
        // after the sound effect set (docs/binary-fla.md).
        if let Some(l) = f.strings.first().filter(|l| !l.is_empty()) {
            if f.word22 & 1 != 0 {
                let _ = write!(
                    x,
                    r#" name="{}" labelType="anchor" bookmark="true""#,
                    esc(l)
                );
            } else if f.word11 & 1 != 0 {
                let _ = write!(x, r#" name="{}" labelType="comment""#, esc(l));
            } else {
                let _ = write!(x, r#" name="{}" labelType="name""#, esc(l));
            }
        }
        // The key mode's low bits are the tween; 0x100 orient to path, 0x200 scale, 0x800
        // sync, 0x1000 snap
        // (docs/binary-fla.md "Tweens").
        let tween = f.key_mode & 3;
        let custom = f.custom_ease.as_ref().filter(|_| tween == 1);
        match tween {
            1 => x.push_str(r#" tweenType="motion""#),
            2 => x.push_str(r#" tweenType="shape""#),
            _ => {}
        }
        // A custom ease (as legacy 5.5 saves one: ide_command::custom_ease).
        if custom.is_some_and(|c| !c.0) {
            x.push_str(r#" useSingleEaseCurve="false""#);
        }
        if tween == 1 {
            let dir = match f.rotate.0 {
                1 => "clockwise",
                2 => "counter-clockwise",
                _ => "",
            };
            if !dir.is_empty() {
                let _ = write!(x, r#" motionTweenRotate="{dir}""#);
                if f.rotate.1 > 0 {
                    let _ = write!(x, r#" motionTweenRotateTimes="{}""#, f.rotate.1);
                }
            }
        }
        if tween == 1 && f.key_mode & 0x100 != 0 {
            x.push_str(r#" motionTweenOrientToPath="true""#);
        }
        if f.key_mode & 0x200 == 0 {
            x.push_str(r#" motionTweenScale="false""#);
        }
        if tween == 1 {
            if f.key_mode & 0x800 != 0 {
                x.push_str(r#" motionTweenSync="true""#);
            }
            if f.key_mode & 0x1000 != 0 {
                x.push_str(r#" motionTweenSnap="true""#);
            }
            if custom.is_some() {
                x.push_str(r#" hasCustomEase="true""#);
            }
        }
        if tween == 2 && f.blend == 1 {
            x.push_str(r#" shapeTweenBlend="angular""#);
        }
        let key_mode = u32::from(f.key_mode) | if tween != 0 { 0x4000 } else { 0x2000 };
        let _ = write!(x, r#" keyMode="{key_mode}""#);
        if f.acceleration != 0 {
            let _ = write!(x, r#" acceleration="{}""#, f.acceleration);
        }
        if f.sound != 0 {
            match self.media.get(&f.sound) {
                Some(n) => {
                    let effect = [
                        "",
                        "left channel",
                        "right channel",
                        "fade left to right",
                        "fade right to left",
                        "fade in",
                        "fade out",
                        "custom",
                    ]
                    .get(f.sound_effect as usize);
                    if let Some(e) = effect.filter(|e| !e.is_empty()) {
                        let _ = write!(x, r#" soundEffect="{e}""#);
                    }
                    let _ = write!(x, r#" soundName="{}""#, esc(n));
                    let sync = ["", "start", "stop", "stream"].get(usize::from(f.sync));
                    if let Some(s) = sync.filter(|s| !s.is_empty()) {
                        let _ = write!(x, r#" soundSync="{s}""#);
                    }
                    if f.loops == 32767 {
                        x.push_str(r#" soundLoopMode="loop" soundLoop="32767""#);
                    } else if f.loops > 1 {
                        let _ = write!(x, r#" soundLoop="{}""#, f.loops);
                    }
                }
                None => self
                    .notes
                    .push(format!("A frame's sound {} isn't in the library.", f.sound)),
            }
        }
        x.push('>');
        if let Some(s) = f
            .timeline
            .as_ref()
            .and_then(|t| t.script.as_deref())
            .filter(|s| !s.trim().is_empty())
        {
            let _ = write!(
                x,
                "<Actionscript><script><![CDATA[{}]]></script></Actionscript>",
                cdata(s)
            );
        }
        if let Some((single, curves)) = custom {
            x.push_str("<tweens>");
            let targets = ["all", "position", "rotation", "scale", "color", "filters"];
            for (target, pts) in targets.iter().zip(curves) {
                if (*target == "all") != *single || pts.len() < 3 {
                    continue;
                }
                let _ = write!(x, r#"<CustomEase target="{target}">"#);
                // Each anchor's in, anchor, out: without the first's in and the last's out.
                for &(px, py) in &pts[1..pts.len() - 1] {
                    x.push_str("<Point");
                    if px != 0.0 {
                        let _ = write!(x, r#" x="{}""#, num(px));
                    }
                    if py != 0.0 {
                        let _ = write!(x, r#" y="{}""#, num(py));
                    }
                    x.push_str("/>");
                }
                x.push_str("</CustomEase>");
            }
            x.push_str("</tweens>");
        }
        if f.sound != 0 && !f.envelope.is_empty() {
            x.push_str("<SoundEnvelope>");
            for (m, l0, l1) in &f.envelope {
                let _ = write!(
                    x,
                    r#"<SoundEnvelopePoint mark44="{m}" level0="{l0}" level1="{l1}"/>"#
                );
            }
            x.push_str("</SoundEnvelope>");
        }
        if let Some(m) = &f.morph {
            x.push_str(&morph_shape(m, f.blend == 1));
        }
        if !f.hints.is_empty() {
            // The frame's own list; the morph's stays empty (corpus moonphase).
            x.push_str("<morphHintsList>");
            for h in &f.hints {
                let pt = |(x, y): (i32, i32)| {
                    format!(
                        "{}, {}",
                        edges::morph_number(i64::from(x)),
                        edges::morph_number(i64::from(y))
                    )
                };
                let _ = write!(
                    x,
                    r#"<MorphHint startPoint="{}" endPoint="{}" key="{}"/>"#,
                    pt(h.start),
                    pt(h.end),
                    h.key
                );
            }
            x.push_str("</morphHintsList>");
        }
        x.push_str("<elements>");
        x.push_str(&self.shape(&f.shape, ""));
        for c in &f.shape.obj.children {
            x.push_str(&self.element(c));
        }
        x.push_str("</elements></DOMFrame>");
        x
    }

    /// Notes a field's embedded outlines (flag 0x100) for its face's font item: the
    /// character sets 0x200 uppercase (range 1), 0x400 lowercase (2), 0x800 numerals (3),
    /// 0x1000 punctuation (4), and with 0x2000 its own characters; with neither, Basic
    /// Latin (5). Newer files also name the ranges, which can be others (Latin I, 17).
    fn note_embed(&mut self, t: &pic::Text) {
        let f = t.flags;
        if f & 1 == 0 || f & 0x100 == 0 {
            return;
        }
        let Some(run) = t.chunks.first().map(|c| &c.0).or(t.master.as_ref()) else {
            return;
        };
        let mut ranges: Vec<u8> = [(0x200, 1), (0x400, 2), (0x800, 3), (0x1000, 4)]
            .iter()
            .filter(|(b, _)| f & b != 0)
            .map(|&(_, r)| r)
            .collect();
        for r in t.ranges.split('|').filter_map(|r| r.trim().parse().ok()) {
            if !ranges.contains(&r) {
                ranges.push(r);
            }
        }
        let chars = if f & 0x2000 != 0 {
            t.embedded.clone()
        } else {
            String::new()
        };
        if ranges.is_empty() && chars.is_empty() {
            ranges.push(5);
        }
        match self.embeds.iter_mut().find(|e| e.0 == run.font) {
            Some(e) => {
                for r in ranges {
                    if !e.1.contains(&r) {
                        e.1.push(r);
                    }
                }
                for c in chars.chars() {
                    if !e.2.contains(c) {
                        e.2.push(c);
                    }
                }
            }
            None => self
                .embeds
                .push((run.font.clone(), ranges, chars, run.size)),
        }
    }

    fn element(&mut self, n: &Node) -> String {
        match n {
            // A shape object (legacy 5.5's saves of Buttons, Video, bounce, moonphase): with
            // `CPicObj` extra byte 1 and no children a drawing object; with flag 0x01 and no
            // children a plain shape (part of the frame's shape); otherwise a group, whose matrix
            // legacy 5.5 writes on the group and on its shape.
            Node::Shape(s) if matches!(s.primitive, Some(pic::Primitive::Rect { .. })) => {
                self.rectangle(s)
            }
            Node::Shape(s) if matches!(s.primitive, Some(pic::Primitive::Oval { .. })) => {
                self.oval(s)
            }
            Node::Shape(s) => {
                if s.obj.children.is_empty() && s.obj.extra1 == Some(1) {
                    self.shape(s, r#" isDrawingObject="true""#)
                } else if s.obj.children.is_empty() && s.obj.flags & 1 != 0 {
                    // Legacy 5.5 marks it floating (109 of 109 in Buttons).
                    self.shape(s, r#" isFloating="true""#)
                } else {
                    let mut x = String::from("<DOMGroup>");
                    x.push_str(&matrix(&s.matrix));
                    x.push_str("<members>");
                    x.push_str(&self.shape(s, ""));
                    for c in &s.obj.children {
                        x.push_str(&self.element(c));
                    }
                    x.push_str("</members></DOMGroup>");
                    x
                }
            }
            Node::Instance(i) => self.instance(i),
            Node::Text(t) => {
                self.note_embed(t);
                text(t)
            }
            Node::CompiledClip(c) => match self.media.get(&c.media) {
                Some(n) => {
                    let mut x = format!(r#"<DOMCompiledClipInstance libraryItemName="{}""#, esc(n));
                    if !c.name.is_empty() {
                        let _ = write!(x, r#" name="{}""#, esc(&c.name));
                    }
                    x.push('>');
                    x.push_str(&matrix(&c.matrix));
                    if !c.data_binding.is_empty() {
                        let _ = write!(
                            x,
                            "<dataBindingXML><![CDATA[{}]]></dataBindingXML>",
                            cdata(&c.data_binding)
                        );
                    }
                    let _ = write!(
                        x,
                        "<parametersAsXML><![CDATA[{}]]></parametersAsXML></DOMCompiledClipInstance>",
                        cdata(&parameters_xml(&c.parameters))
                    );
                    x
                }
                None => {
                    self.notes.push(format!(
                        "A compiled clip instance's item {} isn't in the library.",
                        c.media
                    ));
                    String::new()
                }
            },
            Node::Video(v) => match self.media.get(&v.media) {
                Some(n) => {
                    let [l, r, t, b] = v.bounds;
                    let mut x = format!(r#"<DOMVideoInstance libraryItemName="{}""#, esc(n));
                    if !v.name.is_empty() {
                        let _ = write!(x, r#" name="{}""#, esc(&v.name));
                    }
                    let _ = write!(
                        x,
                        r#" frameRight="{}" frameBottom="{}">{}</DOMVideoInstance>"#,
                        r - l,
                        b - t,
                        matrix(&v.matrix)
                    );
                    x
                }
                None => {
                    self.notes.push(format!(
                        "A video instance's item {} isn't in the library.",
                        v.media
                    ));
                    String::new()
                }
            },
            Node::Bitmap(b) => match self.media.get(&b.media) {
                Some(n) if !b.filters.is_empty() => {
                    self.notes
                        .push(format!("A bitmap of \"{n}\" has filters: left out."));
                    format!(
                        r#"<DOMBitmapInstance libraryItemName="{}">{}</DOMBitmapInstance>"#,
                        esc(n),
                        matrix(&b.matrix)
                    )
                }
                Some(n) => format!(
                    r#"<DOMBitmapInstance libraryItemName="{}">{}</DOMBitmapInstance>"#,
                    esc(n),
                    matrix(&b.matrix)
                ),
                None => {
                    self.notes.push(format!(
                        "A bitmap instance's item {} isn't in the library.",
                        b.media
                    ));
                    String::new()
                }
            },
            _ => String::new(),
        }
    }

    /// A shape's fills, strokes and edges (`None` when it draws nothing).
    /// A rectangle primitive (`CPicRect`) as legacy 5.5's `DOMRectangleObject`: its box is the
    /// outline's bounds in its own space (points and controls; the corners' controls are on the
    /// box), drawn through its matrix (corpus SWFs: twitterSearch_configure exact, orb_configure,
    /// CoverArtLoader); radii in pixels, one fill and one stroke as the outline uses them.
    fn rectangle(&mut self, s: &Shape) -> String {
        let Some(pic::Primitive::Rect { lock, radii }) = &s.primitive else {
            return String::new();
        };
        let d = &s.data;
        // Edge coordinates are in 1/256 twip (XFL's `Coord`); the box in pixels.
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let points = d.edges.iter().flat_map(|e| {
            let c = if e.is_straight() { e.from } else { e.control };
            [e.from, c, e.to]
        });
        for (x, y) in points {
            let (x, y) = (f64::from(x) / 256.0 / 20.0, f64::from(y) / 256.0 / 20.0);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        if x0 > x1 {
            return String::new();
        }
        // Legacy 5.5 keeps positions to the twip.
        let px = |v: f64| num((v * 20.0).round() / 20.0);
        let mut x = format!(
            r#"<DOMRectangleObject objectWidth="{}" objectHeight="{}" x="{}" y="{}""#,
            px(x1 - x0),
            px(y1 - y0),
            px(x0),
            px(y0)
        );
        if *lock {
            x.push_str(r#" lockFlag="true""#);
        }
        for (name, r) in ["topLeft", "topRight", "bottomLeft", "bottomRight"]
            .iter()
            .zip(radii)
        {
            if *r != 0 {
                let _ = write!(x, r#" {name}Radius="{}""#, num(f64::from(*r) / 20.0));
            }
        }
        x.push('>');
        x.push_str(&matrix(&s.matrix));
        x.push_str(&transformation_point(&s.obj, &s.matrix));
        x.push_str(&self.primitive_paint(d));
        x.push_str("</DOMRectangleObject>");
        x
    }

    /// An oval primitive as legacy 5.5 converts it: its box from the record, `closePath="false"`
    /// for an open one, `startAngle` and `innerRadius` when not 0, `endAngle` always; matrix, fill
    /// and stroke as a rectangle's.
    fn oval(&mut self, s: &Shape) -> String {
        let Some(pic::Primitive::Oval {
            close_path,
            bounds: [l, r, t, b],
            start,
            end,
            inner,
        }) = s.primitive
        else {
            return String::new();
        };
        let px = |v: i32| num(f64::from(v) / 20.0);
        let mut x = format!(
            r#"<DOMOvalObject objectWidth="{}" objectHeight="{}" x="{}" y="{}""#,
            px(r - l),
            px(b - t),
            px(l),
            px(t)
        );
        if !close_path {
            x.push_str(r#" closePath="false""#);
        }
        if start != 0.0 {
            let _ = write!(x, r#" startAngle="{}""#, num(f64::from(start)));
        }
        if inner != 0.0 {
            let _ = write!(x, r#" innerRadius="{}""#, num(f64::from(inner)));
        }
        let _ = write!(x, r#" endAngle="{}">"#, num(f64::from(end)));
        x.push_str(&matrix(&s.matrix));
        x.push_str(&transformation_point(&s.obj, &s.matrix));
        x.push_str(&self.primitive_paint(&s.data));
        x.push_str("</DOMOvalObject>");
        x
    }

    /// A primitive's `<fill>` and `<stroke>`, as its outline uses them.
    fn primitive_paint(&mut self, d: &pic::ShapeData) -> String {
        let uses = |f: &dyn Fn(&(u16, u16, u16)) -> u16| {
            d.edges
                .iter()
                .filter_map(|e| e.style)
                .map(|st| f(&st))
                .find(|&i| i != 0)
        };
        let fill = uses(&|st| st.1.max(st.2));
        let line = uses(&|st| st.0);
        let mut x = String::new();
        if let Some(f) = fill.and_then(|i| d.fills.get(usize::from(i) - 1)) {
            let _ = write!(x, "<fill>{}</fill>", self.fill(f));
        }
        if let Some(l) = line.and_then(|i| d.lines.get(usize::from(i) - 1)) {
            let _ = write!(x, "<stroke>{}</stroke>", self.stroke(l));
        }
        x
    }

    /// A shape; `attr` is its kind's attribute (drawing object, floating) or empty.
    fn shape(&mut self, s: &Shape, attr: &str) -> String {
        let d = &s.data;
        if d.edges.is_empty() {
            return String::new();
        }
        let mut x = format!("<DOMShape{attr}>");
        if s.matrix != [0x1_0000, 0, 0, 0x1_0000, 0, 0] {
            x.push_str(&matrix(&s.matrix));
        }
        if !d.fills.is_empty() {
            x.push_str("<fills>");
            for (i, f) in d.fills.iter().enumerate() {
                let _ = write!(
                    x,
                    r#"<FillStyle index="{}">{}</FillStyle>"#,
                    i + 1,
                    self.fill(f)
                );
            }
            x.push_str("</fills>");
        }
        if !d.lines.is_empty() {
            x.push_str("<strokes>");
            for (i, l) in d.lines.iter().enumerate() {
                let _ = write!(
                    x,
                    r#"<StrokeStyle index="{}">{}</StrokeStyle>"#,
                    i + 1,
                    self.stroke(l)
                );
            }
            x.push_str("</strokes>");
        }
        x.push_str("<edges>");
        x.push_str(&edges_xml(&d.edges));
        x.push_str("</edges></DOMShape>");
        x
    }

    fn fill(&mut self, f: &Fill) -> String {
        match f {
            Fill::Solid(c) => solid(*c),
            Fill::Gradient {
                kind,
                matrix: m,
                stops,
                extra,
            } => {
                let tag = if kind & 3 != 0 {
                    "RadialGradient"
                } else {
                    "LinearGradient"
                };
                // An all-zero matrix: none (the gradient's default square), as JSFL draws them.
                let mx = if m.iter().all(|&v| v == 0) {
                    String::new()
                } else {
                    matrix(m)
                };
                // Byte 4 of the 8 after the stop count: 1 for linear RGB (the one sample).
                let interp = if extra.get(4) == Some(&1) {
                    r#" interpolationMethod="linearRGB""#
                } else {
                    ""
                };
                let mut x = format!("<{tag}{interp}>{mx}");
                for (pos, c) in stops {
                    // Black, the default, left out as legacy 5.5 does.
                    let color = if c & 0xFF_FFFF == 0 {
                        String::new()
                    } else {
                        format!(
                            r##" color="#{:02X}{:02X}{:02X}""##,
                            c & 0xFF,
                            (c >> 8) & 0xFF,
                            (c >> 16) & 0xFF
                        )
                    };
                    let _ = write!(
                        x,
                        r#"<GradientEntry{color}{} ratio="{}"/>"#,
                        alpha_attr(*c),
                        num(f64::from(*pos) / 255.0)
                    );
                }
                let _ = write!(x, "</{tag}>");
                x
            }
            Fill::Bitmap { id, matrix: m, .. } => match self.media.get(id) {
                Some(n) => format!(
                    r#"<BitmapFill bitmapPath="{}">{}</BitmapFill>"#,
                    esc(n),
                    matrix(m)
                ),
                None => {
                    self.notes
                        .push(format!("A bitmap fill's item {id} isn't in the library."));
                    solid(0xFF00_0000)
                }
            },
            Fill::Other { .. } => solid(0xFF00_0000),
        }
    }

    fn stroke(&mut self, l: &Line) -> String {
        let weight = f64::from(l.flags) / 20.0;
        let fill = match &l.fill {
            Some(f @ (Fill::Gradient { .. } | Fill::Bitmap { .. })) => self.fill(f),
            _ => solid(l.color),
        };
        // Caps and joins (the two bytes were equal in every sample, so which is which is assumed):
        // 0 none / miter, 1 round, 2 square / bevel.
        // Then the miter limit (default 3).
        let mut attrs = String::new();
        if let Some(c) = l.caps {
            match c[2] {
                0 => attrs.push_str(r#" caps="none""#),
                2 => attrs.push_str(r#" caps="square""#),
                _ => {}
            }
            match c[3] {
                0 => attrs.push_str(r#" joints="miter""#),
                2 => attrs.push_str(r#" joints="bevel""#),
                _ => {}
            }
            if c[5] != 3 && c[3] == 0 {
                let _ = write!(attrs, r#" miterLimit="{}""#, c[5]);
            }
        }
        let weight = num(weight.max(0.05));
        match line_style(l.inline.1) {
            LineStyle::Solid => {}
            LineStyle::Dotted(space) => {
                return format!(
                    r#"<DottedStroke scaleMode="normal" weight="{weight}" dotSpace="{}"><fill>{fill}</fill></DottedStroke>"#,
                    num(space)
                );
            }
            LineStyle::Other(n) => self.notes.push(format!(
                "A line of a style that can't be read yet ({n}) is made solid."
            )),
        }
        format!(
            r#"<SolidStroke scaleMode="normal"{attrs} weight="{weight}"><fill>{fill}</fill></SolidStroke>"#
        )
    }

    fn instance(&mut self, i: &Instance) -> String {
        let Some(name) = i.library.and_then(|n| self.symbols.get(&n)).cloned() else {
            self.notes.push(format!(
                "A symbol instance's symbol ({:?}) isn't in the library.",
                i.library
            ));
            return String::new();
        };
        if let (Some(c), Some(l)) = (self.current, i.library)
            && self.cyclic.contains(&(c, l))
        {
            self.notes.push(format!(
                "An instance of \"{name}\" would make a symbol contain itself: left out."
            ));
            return String::new();
        }
        // A component's instance is legacy 5.5's DOMComponentInstance (with its parameters); an
        // instance of another symbol drops the parameters it carries (legacy 5.5's save of the
        // Video common library).
        let component = i.library.is_some_and(|n| self.components.contains(&n));
        let tag = if component {
            "DOMComponentInstance"
        } else {
            "DOMSymbolInstance"
        };
        let mut x = format!(r#"<{tag} libraryItemName="{}""#, esc(&name));
        if !i.name.is_empty() {
            let _ = write!(x, r#" name="{}""#, esc(&i.name));
        }
        match i.class {
            InstanceClass::Graphic => {
                x.push_str(r#" symbolType="graphic""#);
                let lp = ["loop", "play once", "single frame"].get(usize::from(i.field_cc));
                let _ = write!(x, r#" loop="{}""#, lp.unwrap_or(&"loop"));
                if i.field_b0 > 0 {
                    let _ = write!(x, r#" firstFrame="{}""#, i.field_b0);
                }
            }
            InstanceClass::Button => x.push_str(r#" symbolType="button""#),
            InstanceClass::MovieClip => {}
        }
        const BLEND: [&str; 15] = [
            "normal",
            "normal",
            "layer",
            "multiply",
            "screen",
            "lighten",
            "darken",
            "difference",
            "add",
            "subtract",
            "invert",
            "alpha",
            "erase",
            "overlay",
            "hardlight",
        ];
        if let Some(b) = BLEND.get(i.blend as usize).filter(|b| **b != "normal") {
            let _ = write!(x, r#" blendMode="{b}""#);
        }
        if i.obj.extra2 == Some(1) {
            x.push_str(r#" cacheAsBitmap="true""#);
        }
        x.push('>');
        x.push_str(&matrix(&i.matrix));
        x.push_str(&transformation_point(&i.obj, &i.matrix));
        x.push_str(&color_effect(i));
        x.push_str(&filters(&i.filters));
        if let Some(s) = i
            .timeline
            .as_ref()
            .and_then(|t| t.script.as_deref())
            .filter(|s| !s.trim().is_empty())
        {
            let _ = write!(
                x,
                "<Actionscript><script><![CDATA[{}]]></script></Actionscript>",
                cdata(s)
            );
        }
        if component && !i.parameters.is_empty() {
            let _ = write!(
                x,
                "<parametersAsXML><![CDATA[{}]]></parametersAsXML>",
                cdata(&parameters_xml(&i.parameters))
            );
        }
        let _ = write!(x, "</{tag}>");
        x
    }
}

fn text(t: &pic::Text) -> String {
    let [l, r, top, b] = t.bounds;
    // The field flags (docs/binary-fla.md "Text"): 0x01 dynamic or input, 0x02 read-only
    // (dynamic), 0x08 word wrap, 0x10 multiline, 0x40 border (dynamic; device fonts in
    // static text), 0x80 not selectable (dynamic), 0x1F00 embedded outlines, 0x4000
    // anti-alias for readability (dynamic).
    let f = t.flags;
    let editable = f & 1 != 0;
    let kind = if !editable {
        "DOMStaticText"
    } else if f & 2 != 0 {
        "DOMDynamicText"
    } else {
        "DOMInputText"
    };
    let first = t.chunks.first().map(|c| &c.0).or(t.master.as_ref());
    // Legacy 5.5 keeps Bitmap text only when the text isn't bold or italic (its save of the Buttons
    // common library: bold bitmap Verdana comes out anti-aliased for readability).
    let bitmap = first.is_some_and(|r| r.mode[1] & 0x80 != 0 && !r.bold && !r.italic);
    let mode = match first {
        _ if bitmap => "bitmap",
        Some(r) if r.mode[1] & 0x80 != 0 => "advanced",
        // Run schema >= 11 says it outright.
        Some(r) if r.readability == Some(true) => "advanced",
        Some(r) if r.readability == Some(false) => "standard",
        Some(r) if r.mode[0] != 0 => "standard",
        // Text schema 9 and before (FLA v7 era): standard whatever the flags (legacy 5.5's save of
        // corpus ControlPanel2.7: 264 of 265 such fields).
        _ if t.schema <= 9 => "standard",
        _ if !editable => {
            if f & 0x40 != 0 {
                "device"
            } else {
                "advanced"
            }
        }
        _ if f & 0x4000 != 0 => "advanced",
        _ => "standard",
    };
    let mut x = format!("<{kind}");
    if !t.instance.is_empty() && kind != "DOMStaticText" {
        let _ = write!(x, r#" name="{}""#, esc(&t.instance));
    }
    if mode != "advanced" {
        let _ = write!(x, r#" fontRenderingMode="{mode}""#);
    }
    if l != 0 {
        let _ = write!(x, r#" left="{}""#, num(f64::from(l) / 20.0));
    }
    let _ = write!(
        x,
        r#" width="{}" height="{}""#,
        num(f64::from(r - l) / 20.0),
        num(f64::from(b - top) / 20.0)
    );
    if t.auto_expand {
        x.push_str(r#" autoExpand="true""#);
    }
    // Embedded outlines: any of 0x1F00, or 0x20 in text schema 9 and before (ControlPanel2.7).
    if f & 0x1F00 != 0 || (t.schema <= 9 && f & 0x20 != 0) {
        x.push_str(r#" includeOutlines="true""#);
    }
    // Static text: every one in legacy 5.5's saves is unselectable, with 0x80 or without (the bit
    // that makes it selectable isn't known).
    let selectable = match kind {
        "DOMStaticText" => false,
        "DOMDynamicText" => f & 0x80 == 0,
        _ => true,
    };
    if !selectable {
        x.push_str(r#" isSelectable="false""#);
    }
    // Static text keeps a variable name in the binary; legacy 5.5 drops it.
    if editable && !t.variable.is_empty() {
        let _ = write!(x, r#" variableName="{}""#, esc(&t.variable));
    }
    if editable && f & 0x10 != 0 {
        x.push_str(if f & 0x08 != 0 {
            r#" lineType="multiline""#
        } else {
            r#" lineType="multiline no wrap""#
        });
    }
    // HTML (0x8000) and the border (0x40) on dynamic and input text (legacy 5.5's save of
    // reversi_2p: its chat history and input).
    let html = editable && f & 0x8000 != 0;
    if html {
        x.push_str(r#" renderAsHTML="true""#);
    }
    if editable && f & 0x40 != 0 {
        x.push_str(r#" border="true""#);
    }
    if t.accessible {
        x.push_str(r#" hasAccessibleData="true""#);
    }
    x.push('>');
    let mut m = t.matrix;
    m[5] += top;
    x.push_str(&matrix(&m));
    x.push_str("<textRuns>");
    // A field without text keeps its style as one empty run (legacy 5.5's save of corpus
    // reversi_2p: the fonts of fields a script fills).
    let empty: Vec<(pic::Run, String)> = match (&t.master, t.chunks.is_empty()) {
        (Some(m), true) => vec![(m.clone(), String::new())],
        _ => Vec::new(),
    };
    for (run, s) in t.chunks.iter().chain(&empty) {
        let c = run.color;
        let _ = write!(
            x,
            "<DOMTextRun><characters>{}</characters><textAttrs><DOMTextAttrs",
            esc(s)
        );
        if let Some(a) = ["right", "center", "justify"].get(usize::from(run.align).wrapping_sub(1))
        {
            let _ = write!(x, r#" alignment="{a}""#);
        }
        if !bitmap {
            x.push_str(r#" aliasText="false""#);
        }
        if !run.auto_kern {
            x.push_str(r#" autoKern="false""#);
        }
        if run.bold {
            x.push_str(r#" bold="true""#);
        }
        if run.italic {
            x.push_str(r#" italic="true""#);
        }
        // Text schema 9 and before: always (ControlPanel2.7).
        if run.screen_spacing || t.schema <= 9 {
            x.push_str(r#" useScreenSpacing="true""#);
        }
        let alpha = (c >> 24) & 0xFF;
        if alpha != 0xFF {
            let _ = write!(x, r#" alpha="{}""#, num(f64::from(alpha) / 255.0));
        }
        // The first u16 after the line spacing: the indent in twips (ControlPanel2.7's
        // wifiASCIIEntry: 80 is 4 px).
        if run.more[0] != 0 {
            let _ = write!(
                x,
                r#" indent="{}""#,
                num(f64::from(run.more[0] as i16) / 20.0)
            );
        }
        // The fourth u16 after the line spacing: letter spacing in twips (legacy 5.5's save of
        // BigOven teaserWidget2: 30 is 1.5 px).
        if run.more[3] != 0 {
            let _ = write!(
                x,
                r#" letterSpacing="{}""#,
                num(f64::from(run.more[3] as i16) / 20.0)
            );
        }
        if run.line_spacing != 40 {
            let _ = write!(
                x,
                r#" lineSpacing="{}""#,
                // Signed: -4 px is 0xFFB0 (reversi_2p's status_txt).
                num(f64::from(run.line_spacing as i16) / 20.0)
            );
        }
        if run.size != 240 {
            let _ = write!(x, r#" size="{}""#, num(f64::from(run.size) / 20.0));
        }
        // Legacy 5.5 writes the bitmap size on every dynamic and input text and on Bitmap text.
        // (Not on HTML text.)
        if (editable && !html) || bitmap {
            let _ = write!(x, r#" bitmapSize="{}""#, run.size);
        }
        let _ = write!(x, r#" face="{}""#, esc(&run.font));
        if c & 0xFF_FFFF != 0 {
            let _ = write!(
                x,
                r##" fillColor="#{:02X}{:02X}{:02X}""##,
                c & 0xFF,
                (c >> 8) & 0xFF,
                (c >> 16) & 0xFF
            );
        }
        x.push_str("/></textAttrs></DOMTextRun>");
    }
    let _ = write!(x, "</textRuns>{}</{kind}>", filters(&t.filters));
    x
}

/// Edges grouped into `<Edge>` elements by their styles, as XFL edge strings.
fn edges_xml(es: &[Edge]) -> String {
    let p = |(x, y): (i32, i32)| Point::new(Coord(x), Coord(y));
    let mut out = String::new();
    let mut styles = (0u16, 0u16, 0u16);
    let mut cmds: Vec<Cmd> = Vec::new();
    let flush = |cmds: &mut Vec<Cmd>, styles: (u16, u16, u16), out: &mut String| {
        if cmds.is_empty() {
            return;
        }
        let (line, f0, f1) = styles;
        out.push_str("<Edge");
        if f0 != 0 {
            let _ = write!(out, r#" fillStyle0="{f0}""#);
        }
        if f1 != 0 {
            let _ = write!(out, r#" fillStyle1="{f1}""#);
        }
        if line != 0 {
            let _ = write!(out, r#" strokeStyle="{line}""#);
        }
        // Wrapped as legacy 5.5 saves it: after a wrapped string in the file, each starts on a new
        // line (`ide_xfl::xml::wrap_edges`).
        let lead = out
            .rfind(r#" edges=""#)
            .is_some_and(|i| out[i..].split('/').next().is_some_and(|v| v.contains('\n')));
        let (text, _) = ide_xfl::xml::wrap_edges(&edges::write(cmds), "\n", lead);
        let _ = write!(out, r#" edges="{text}"/>"#);
        cmds.clear();
    };
    for e in es {
        if let Some(s) = e.style
            && s != styles
        {
            flush(&mut cmds, styles, &mut out);
            styles = s;
        }
        // Legacy 5.5 starts every edge with a move.
        cmds.push(Cmd::Move(p(e.from)));
        cmds.push(if e.is_straight() {
            Cmd::Line(p(e.to))
        } else {
            Cmd::Curve(p(e.control), p(e.to))
        });
    }
    flush(&mut cmds, styles, &mut out);
    out
}

/// An object's transformation point as legacy 5.5 writes it: the `CPicObj` point is in the parent's
/// space (twips); XFL's is in the object's own, through the inverse matrix (legacy 5.5's saves of
/// moonphase, bounce, Buttons, Video).
fn transformation_point(o: &pic::Obj, m: &pic::Matrix) -> String {
    match o.point {
        Some((px, py)) if px != i32::MIN && py != i32::MIN => {
            let [a, b, c, d] = [m[0], m[1], m[2], m[3]].map(|v| f64::from(v) / 65536.0);
            let det = a * d - b * c;
            if det == 0.0 {
                return String::new();
            }
            let (dx, dy) = (f64::from(px - m[4]), f64::from(py - m[5]));
            // Twips, rounded as legacy 5.5 keeps them (0.05 px).
            let x = ((d * dx - c * dy) / det).round();
            let y = ((a * dy - b * dx) / det).round();
            let mut a = String::new();
            if x != 0.0 {
                let _ = write!(a, r#" x="{}""#, num(x / 20.0));
            }
            if y != 0.0 {
                let _ = write!(a, r#" y="{}""#, num(y / 20.0));
            }
            format!("<transformationPoint><Point{a}/></transformationPoint>")
        }
        _ => String::new(),
    }
}

/// An instance's colour effect as legacy 5.5 writes it, by its mode (1 brightness, 2 tint, 3
/// advanced, 4 alpha; its saves of Buttons, Video, bounce, moonphase: 157 effects): alpha as the
/// multiplier, tint and brightness as the percent (brightness negative when it darkens: offsets 0),
/// defaults left out.
fn color_effect(i: &Instance) -> String {
    let [(am, ao), (rm, ro), (gm, go), (bm, bo)] = i.color;
    if i.color == [(256, 0); 4] && i.color_mode != 2 {
        return String::new();
    }
    let mult = |m: u16| num(f64::from(m) / 256.0);
    let pct = num(f64::from(i.color_percent) / 100.0);
    let attrs = match i.color_mode {
        4 => format!(r#" alphaMultiplier="{}""#, mult(am)),
        2 => {
            let t = i.tint;
            let mut a = format!(r#" tintMultiplier="{pct}""#);
            if t & 0xFF_FFFF != 0 {
                let _ = write!(
                    a,
                    r##" tintColor="#{:02X}{:02X}{:02X}""##,
                    t & 0xFF,
                    (t >> 8) & 0xFF,
                    (t >> 16) & 0xFF
                );
            }
            a
        }
        1 => {
            let sign = if ro > 0 || go > 0 || bo > 0 { "" } else { "-" };
            if i.color_percent == 0 {
                String::new()
            } else {
                format!(r#" brightness="{sign}{pct}""#)
            }
        }
        _ => {
            let mut a = String::new();
            for (name, m) in [("alpha", am), ("red", rm), ("blue", bm), ("green", gm)] {
                if m != 256 {
                    let _ = write!(a, r#" {name}Multiplier="{}""#, mult(m));
                }
            }
            for (name, o) in [("alpha", ao), ("red", ro), ("blue", bo), ("green", go)] {
                if o != 0 {
                    let _ = write!(a, r#" {name}Offset="{o}""#);
                }
            }
            a
        }
    };
    if attrs.is_empty() {
        String::new()
    } else {
        format!("<color><Color{attrs}/></color>")
    }
}

/// A matrix as legacy 5.5 writes it: attributes at their defaults (a = d = 1, b = c = tx = ty = 0)
/// left out, and no element at all for the identity.
fn matrix(m: &[i32; 6]) -> String {
    let mut x = String::new();
    for (i, name) in ["a", "b", "c", "d", "tx", "ty"].iter().enumerate() {
        let default = if i == 0 || i == 3 { 0x10000 } else { 0 };
        if m[i] != default {
            let v = if i < 4 {
                f64::from(m[i]) / 65536.0
            } else {
                f64::from(m[i]) / 20.0
            };
            let _ = write!(x, r#" {name}="{}""#, num(v));
        }
    }
    if x.is_empty() {
        x
    } else {
        format!("<matrix><Matrix{x}/></matrix>")
    }
}

/// A solid fill as legacy 5.5 writes it (black, its default colour, left out).
fn solid(c: u32) -> String {
    let color = if c & 0xFF_FFFF == 0 {
        String::new()
    } else {
        format!(
            r##" color="#{:02X}{:02X}{:02X}""##,
            c & 0xFF,
            (c >> 8) & 0xFF,
            (c >> 16) & 0xFF
        )
    };
    format!("<SolidColor{color}{}/>", alpha_attr(c))
}

fn alpha_attr(c: u32) -> String {
    let a = c >> 24;
    if a == 0xFF {
        String::new()
    } else {
        format!(r#" alpha="{}""#, num(f64::from(a) / 255.0))
    }
}

/// A filter list as legacy 5.5 saves it (rules in ide-command's `filters`: defaults left out,
/// attributes in alphabetical order, strength a fraction, angles in degrees from single-precision
/// radians, values to 15 significant digits).
fn filters(fs: &[pic::Filter]) -> String {
    if fs.is_empty() {
        return String::new();
    }
    let f15 = num;
    let mut x = String::from("<filters>");
    for f in fs {
        let mut a: Vec<(&str, String)> = Vec::new();
        let el = match *f {
            pic::Filter::Shadow {
                kind,
                color: [cr, cg, cb, ca],
                distance,
                blur_x,
                blur_y,
                angle,
                inner,
                knockout,
                quality,
                strength,
                hide_object,
                ..
            } => {
                let (el, def) = match kind {
                    0 => ("DropShadowFilter", [0, 0, 0]),
                    1 => ("BlurFilter", [0, 0, 0]),
                    _ => ("GlowFilter", [255, 0, 0]),
                };
                let shadow = kind == 0;
                let colored = kind != 1;
                if colored && ca != 255 {
                    a.push(("alpha", f15(f64::from(ca) / 255.0)));
                }
                let deg = f15(f64::from(angle) * 180.0 / f64::from(std::f32::consts::PI));
                if shadow && deg != "45" {
                    a.push(("angle", deg));
                }
                for (n, v) in [("blurX", blur_x), ("blurY", blur_y)] {
                    if v != 5.0 {
                        a.push((n, f15(f64::from(v))));
                    }
                }
                if colored && [cr, cg, cb] != def {
                    a.push(("color", format!("#{cr:02X}{cg:02X}{cb:02X}")));
                }
                if shadow && distance != 5.0 {
                    a.push(("distance", f15(f64::from(distance))));
                }
                if shadow && hide_object {
                    a.push(("hideObject", "true".into()));
                }
                if colored && inner {
                    a.push(("inner", "true".into()));
                }
                if colored && knockout {
                    a.push(("knockout", "true".into()));
                }
                if quality != 1 {
                    a.push(("quality", quality.to_string()));
                }
                if colored && strength != 100 {
                    a.push(("strength", f15(f64::from(strength) / 100.0)));
                }
                el
            }
            pic::Filter::Adjust {
                brightness,
                contrast,
                saturation,
                hue,
                ..
            } => {
                for (n, v) in [
                    ("brightness", brightness),
                    ("contrast", contrast),
                    ("saturation", saturation),
                    ("hue", hue),
                ] {
                    if v != 0.0 {
                        a.push((n, f15(f64::from(v))));
                    }
                }
                "AdjustColorFilter"
            }
        };
        let _ = write!(x, "<{el}");
        for (n, v) in a {
            let _ = write!(x, r#" {n}="{v}""#);
        }
        x.push_str("/>");
    }
    x.push_str("</filters>");
    x
}

/// A component's parameters as legacy 5.5's `parametersAsXML` (`<property>` and `<Inspectable>` per
/// parameter, three-space indents, as in the corpus's legacy 5.5 files).
fn parameters_xml(ps: &[contents::Parameter]) -> String {
    let mut x = String::new();
    for p in ps {
        let kind = match p.kind {
            1 => "Default",
            2 => "Array",
            4 => "List",
            5 => "String",
            6 => "Number",
            7 => "Boolean",
            9 => "Color",
            _ => "Default",
        };
        let (default, enumeration) = if p.kind == 4 {
            let d = p
                .values
                .get(usize::from(p.selected))
                .cloned()
                .unwrap_or_default();
            (d, Some(p.values.join(",")))
        } else {
            (p.values.first().cloned().unwrap_or_default(), None)
        };
        // The property's id is its variable; FLA v8's components leave the variable empty, and
        // legacy 5.5 writes the name (the Buttons and Video common libraries).
        let variable = if p.variable.is_empty() {
            &p.name
        } else {
            &p.variable
        };
        let _ = write!(
            x,
            "   <property id=\"{}\">\n      <Inspectable name=\"{}\" variable=\"{}\" category=\"{}\" verbose=\"{}\" defaultValue=\"{}\"",
            esc(variable),
            esc(&p.name),
            esc(variable),
            esc(&p.category),
            u8::from(p.verbose),
            esc(&default)
        );
        if let Some(e) = enumeration {
            let _ = write!(x, " enumeration=\"{}\"", esc(&e));
        }
        let _ = write!(x, " type=\"{kind}\"/>\n   </property>\n");
    }
    x
}

/// A number as legacy 5.5 writes it: C's `%.15g` (15 significant digits, an exponent of at least
/// two digits below 1e-4: `-1.52587890625e-05`, `0.352941176470588`).
fn num(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let e = format!("{v:.14e}");
    let (mantissa, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..15).contains(&exp) {
        let decimals = usize::try_from(14 - exp).unwrap_or(0);
        trim(&format!("{v:.decimals$}"))
    } else {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(mantissa), exp.abs())
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\r' => o.push_str("&#xD;"),
            '\n' => o.push_str("&#xA;"),
            '\t' => o.push_str("&#x9;"),
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o
}

fn cdata(s: &str) -> String {
    s.replace("]]>", "]]]]><![CDATA[>")
}

/// A library item's path as a package file name under `LIBRARY/` (its folders as directories, as
/// legacy 5.5 writes them).
fn file_name(n: &str) -> String {
    n.split('/')
        .map(|seg| {
            let seg: String = seg
                .chars()
                .map(|c| {
                    if matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            if seg.is_empty() || seg == "." || seg == ".." {
                "_".to_string()
            } else {
                seg
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// A symbol legacy 5.5 writes as a `DOMComponentItem`: marked so (FLA v9, v10), or with parameters,
/// a live preview or a custom UI (older components).
fn is_component(s: &contents::Page) -> bool {
    s.component || !s.parameters.is_empty() || s.live_preview.is_some() || s.custom_ui.is_some()
}

/// Each folder's path (`moon widget/MoonParts`). A folder whose parent isn't a folder read,
/// or that is its own ancestor, is placed at the root.
fn folder_paths(folders: &[Folder]) -> HashMap<ItemId, String> {
    let by_id: HashMap<ItemId, &Folder> = folders.iter().map(|f| (f.id, f)).collect();
    let mut out = HashMap::new();
    for f in folders {
        let mut names = vec![f.name.as_str()];
        let mut seen = std::collections::HashSet::from([f.id]);
        let mut at = f.parent;
        while let Some(p) = by_id.get(&at) {
            if !seen.insert(p.id) {
                names.truncate(1);
                break;
            }
            names.push(&p.name);
            at = p.parent;
        }
        names.reverse();
        out.insert(f.id, names.join("/"));
    }
    out
}

/// A shape tween's `<MorphShape>` as legacy 5.5 writes it.
fn morph_shape(m: &pic::Morph, angular: bool) -> String {
    let num = |v: i32| edges::morph_number(i64::from(v));
    let pt = |(x, y): (i32, i32)| format!("{}, {}", num(x), num(y));
    let opt = |x: &mut String, name: &str, p: (i32, i32)| {
        if p != (0, 0) {
            let _ = write!(x, r#" {name}="{}""#, pt(p));
        }
    };
    let mut x = String::from("<MorphShape");
    if angular {
        x.push_str(r#" mappingType="angular vertex""#);
    }
    x.push_str("><morphSegments>");
    for s in &m.segments {
        x.push_str("<MorphSegment");
        opt(&mut x, "startPointA", s.start_a);
        opt(&mut x, "startPointB", s.start_b);
        let names = ["strokeIndex1", "strokeIndex2", "fillIndex1", "fillIndex2"];
        for (n, v) in names.iter().zip(s.styles) {
            if v >= 0 {
                let _ = write!(x, r#" {n}="{v}""#);
            }
        }
        x.push('>');
        for c in &s.curves {
            x.push_str("<MorphCurves");
            opt(&mut x, "controlPointA", c.control_a);
            opt(&mut x, "anchorPointA", c.anchor_a);
            opt(&mut x, "controlPointB", c.control_b);
            opt(&mut x, "anchorPointB", c.anchor_b);
            if c.line {
                x.push_str(r#" isLine="true""#);
            }
            x.push_str("/>");
        }
        x.push_str("</MorphSegment>");
    }
    x.push_str("</morphSegments><morphHintsList/></MorphShape>");
    x
}

#[derive(Debug, PartialEq)]
enum LineStyle {
    Solid,
    /// The space between the dots, in pixels.
    Dotted(f64),
    /// Dashed, ragged, stippled or hatched: no sample yet.
    Other(u16),
}

/// A line's style word: the style in the low three bits, then for dotted lines the space
/// between the dots in twips. (Bit 15 is set in solid lines too.)
fn line_style(word: u16) -> LineStyle {
    match word & 7 {
        0 => LineStyle::Solid,
        2 => LineStyle::Dotted(f64::from((word & 0x7FFF) >> 3) / 20.0),
        n => LineStyle::Other(n),
    }
}

/// A bitmap item's compression attributes as legacy 5.5 saves them, from the binary file's setting
/// (0 the document's, 1 lossless, 2 its own quality) and its imported JPEG's length.
fn bitmap_compression(compression: u8, jpeg: u32) -> String {
    let mut x = String::new();
    if compression != 0 {
        x.push_str(r#" useImportedJPEGData="false""#);
    }
    if compression == 1 {
        x.push_str(r#" compressionType="lossless""#);
    }
    x.push_str(if jpeg == 0 {
        r#" originalCompressionType="lossless""#
    } else {
        r#" isJPEG="true""#
    });
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chumby control panel's dotted lines, 3 px apart, and its and the probes' solid ones.
    #[test]
    fn line_styles() {
        assert_eq!(line_style(482), LineStyle::Dotted(3.0));
        assert_eq!(line_style(0), LineStyle::Solid);
        assert_eq!(line_style(0x8000), LineStyle::Solid);
        assert_eq!(line_style(1), LineStyle::Other(1));
    }

    /// The combinations in the chumby control panel's document, as legacy 5.5 saved them.
    #[test]
    fn bitmap_compressions() {
        for (c, jpeg, want) in [
            (0, 0, r#" originalCompressionType="lossless""#),
            (0, 249_984, r#" isJPEG="true""#),
            (
                1,
                0,
                r#" useImportedJPEGData="false" compressionType="lossless" originalCompressionType="lossless""#,
            ),
            (2, 189_021, r#" useImportedJPEGData="false" isJPEG="true""#),
        ] {
            assert_eq!(bitmap_compression(c, jpeg), want);
        }
    }
    use pic::Filter;

    fn shadow(kind: u8, color: [u8; 4], floats: [f32; 4], flags: [u32; 5]) -> Filter {
        let [distance, blur_x, blur_y, angle] = floats;
        Filter::Shadow {
            kind,
            head: [4, 1, 1, 0, 0, 0],
            color,
            distance,
            blur_x,
            blur_y,
            angle,
            inner: flags[0] != 0,
            knockout: flags[1] != 0,
            quality: flags[2],
            strength: flags[3],
            hide_object: flags[4] != 0,
        }
    }

    /// The rectangle of `pic`'s `morph_record` test as legacy 5.5 saves it (NHLPlayerUpdates.fla's
    /// loading_mc, first two curves).
    /// Legacy 5.5's saves of the Buttons (FLA v8: no variable) and Video (FLA v9) common libraries:
    /// the id is the variable, an empty variable is the name.
    #[test]
    fn component_parameters() {
        let p = |name: &str, variable: &str, kind: u8, value: &str| contents::Parameter {
            name: name.into(),
            variable: variable.into(),
            category: String::new(),
            verbose: false,
            kind,
            values: vec![value.into()],
            selected: 0,
        };
        assert_eq!(
            parameters_xml(&[p("rgb", "", 9, "#999999")]),
            "   <property id=\"rgb\">\n      <Inspectable name=\"rgb\" variable=\"rgb\" category=\"\" verbose=\"0\" defaultValue=\"#999999\" type=\"Color\"/>\n   </property>\n"
        );
        assert_eq!(
            parameters_xml(&[p("visible", "_visible", 7, "true")]),
            "   <property id=\"_visible\">\n      <Inspectable name=\"visible\" variable=\"_visible\" category=\"\" verbose=\"0\" defaultValue=\"true\" type=\"Boolean\"/>\n   </property>\n"
        );
    }

    /// Buttons.fla's "Enter" label (FLA v8: Bitmap text, Verdana 10, centred) as legacy 5.5 saves
    /// it, but its re-measured width.
    #[test]
    fn bitmap_static_text() {
        let run = pic::Run {
            schema: 12,
            size: 200,
            font: "Verdana".into(),
            color: 0xFFF6_F2E7,
            mode: [3, 0x80],
            bold: false,
            italic: false,
            screen_spacing: false,
            auto_kern: true,
            align: 2,
            line_spacing: 40,
            more: [0; 4],
            readability: None,
            postscript: None,
            raw: Vec::new(),
        };
        let t = pic::Text {
            obj: pic::Obj::default(),
            schema: 13,
            matrix: [0x10000, 0, 0, 0x10000, -275, -130],
            bounds: [8, 532, 0, 243],
            flags: 0x40,
            variable: String::new(),
            accessible: false,
            embedded: String::new(),
            ranges: String::new(),
            master: None,
            chunks: vec![(run, "Enter".into())],
            instance: String::new(),
            filters: Vec::new(),
            head: Vec::new(),
            auto_expand: true,
        };
        assert_eq!(
            text(&t),
            r##"<DOMStaticText fontRenderingMode="bitmap" left="0.4" width="26.2" height="12.15" autoExpand="true" isSelectable="false"><matrix><Matrix tx="-13.75" ty="-6.5"/></matrix><textRuns><DOMTextRun><characters>Enter</characters><textAttrs><DOMTextAttrs alignment="center" size="10" bitmapSize="200" face="Verdana" fillColor="#E7F2F6"/></textAttrs></DOMTextRun></textRuns></DOMStaticText>"##
        );
    }

    /// Legacy 5.5's numbers (its saves of the Video common library and bounce.fla).
    #[test]
    fn numbers_as_legacy_writes_them() {
        assert_eq!(num(-1.0 / 65536.0), "-1.52587890625e-05");
        assert_eq!(num(720.0 / 65536.0), "0.010986328125");
        assert_eq!(num(90.0 / 255.0), "0.352941176470588");
        assert_eq!(num(243.0 / 20.0), "12.15");
        assert_eq!(num(-275.0 / 20.0), "-13.75");
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(100.0), "100");
    }

    /// twitter_updates.fla's rectangle primitive: a 50 × 50 px outline at (-99.9, 145) px,
    /// moved back to the origin by its matrix, 5 px corners.
    #[test]
    fn rectangle_primitive() {
        let corners = [(-1998, 2900), (-998, 2900), (-998, 3900), (-1998, 3900)];
        let edges = (0..4)
            .map(|i| {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                pic::Edge {
                    flags: 0,
                    tail: 0,
                    style: (i == 0).then_some((0, 1, 0)),
                    from: (a.0 * 256, a.1 * 256),
                    control: (0, 0),
                    to: (b.0 * 256, b.1 * 256),
                }
            })
            .collect();
        let s = Shape {
            obj: pic::Obj::default(),
            schema: 6,
            matrix: [0x10000, 0, 0, 0x10000, 1998, -2900],
            data: pic::ShapeData {
                schema: 5,
                fills: vec![Fill::Solid(0xFF00_00FF)],
                lines: Vec::new(),
                edges,
                cubics: Vec::new(),
            },
            primitive: Some(pic::Primitive::Rect {
                lock: true,
                radii: [100; 4],
            }),
        };
        let mut cv = Converter {
            symbols: HashMap::new(),
            media: HashMap::new(),
            components: Default::default(),
            notes: Vec::new(),
            cyclic: Default::default(),
            current: None,
            embeds: Vec::new(),
        };
        assert_eq!(
            cv.rectangle(&s),
            r##"<DOMRectangleObject objectWidth="50" objectHeight="50" x="-99.9" y="145" lockFlag="true" topLeftRadius="5" topRightRadius="5" bottomLeftRadius="5" bottomRightRadius="5"><matrix><Matrix tx="99.9" ty="-145"/></matrix><fill><SolidColor color="#FF0000"/></fill></DOMRectangleObject>"##
        );
    }

    /// The corpus oval (teaserWidget2) with its tail bytes patched, as legacy 5.5 saved each.
    #[test]
    fn oval_primitive_as_legacy() {
        let oval = |close_path, start, end, inner| Shape {
            obj: pic::Obj::default(),
            schema: 6,
            matrix: [0x10000, 0, 0, 0x10000, -179, -179],
            data: pic::ShapeData {
                schema: 5,
                fills: vec![Fill::Solid(0xFF00_FF00)],
                lines: Vec::new(),
                edges: vec![pic::Edge {
                    flags: 0,
                    tail: 0,
                    style: Some((0, 1, 0)),
                    from: (0, 0),
                    control: (0, 0),
                    to: (256, 0),
                }],
                cubics: Vec::new(),
            },
            primitive: Some(pic::Primitive::Oval {
                close_path,
                bounds: [420, 1630, 2160, 3370],
                start,
                end,
                inner,
            }),
        };
        let mut cv = Converter {
            symbols: HashMap::new(),
            media: HashMap::new(),
            components: Default::default(),
            notes: Vec::new(),
            cyclic: Default::default(),
            current: None,
            embeds: Vec::new(),
        };
        let tail = r##"><matrix><Matrix tx="-8.95" ty="-8.95"/></matrix><fill><SolidColor color="#00FF00"/></fill></DOMOvalObject>"##;
        let head = r#"<DOMOvalObject objectWidth="60.5" objectHeight="60.5" x="21" y="108""#;
        for (s, attrs) in [
            (
                oval(true, 57.0, 0.0, 0.0),
                r#" startAngle="57" endAngle="0""#,
            ),
            (
                oval(true, 10.0, 20.0, 30.0),
                r#" startAngle="10" innerRadius="30" endAngle="20""#,
            ),
            (
                oval(false, 10.0, 20.0, 30.0),
                r#" closePath="false" startAngle="10" innerRadius="30" endAngle="20""#,
            ),
            (oval(true, 0.0, 0.0, 0.0), r#" endAngle="0""#),
            (oval(true, 0.0, 90.0, 0.0), r#" endAngle="90""#),
            (
                oval(true, 0.0, 0.0, 40.5),
                r#" innerRadius="40.5" endAngle="0""#,
            ),
        ] {
            assert_eq!(cv.oval(&s), format!("{head}{attrs}{tail}"));
        }
        assert!(cv.notes.is_empty());
    }

    #[test]
    fn folder_paths_and_file_names() {
        let f = |name: &str, parent: u32, id: u32| Folder {
            name: name.into(),
            parent: ItemId(parent, 0),
            id: ItemId(id, 0),
            expanded: false,
        };
        // Children before parents (as files have them), a cycle, a lost parent.
        let p = folder_paths(&[
            f("MoonParts", 1, 2),
            f("moon widget", 0, 1),
            f("a", 4, 3),
            f("b", 3, 4),
            f("c", 9, 5),
        ]);
        assert_eq!(p[&ItemId(2, 0)], "moon widget/MoonParts");
        assert_eq!(p[&ItemId(1, 0)], "moon widget");
        assert_eq!(p[&ItemId(3, 0)], "a");
        assert_eq!(p[&ItemId(5, 0)], "c");
        assert_eq!(
            file_name("moon widget/MoonParts/Moon: a|b"),
            "moon widget/MoonParts/Moon_ a_b"
        );
        assert_eq!(file_name("../x"), "_/x");
    }

    #[test]
    fn morph_shape_as_legacy_writes_it() {
        let curve = |c: (i32, i32), a: (i32, i32)| pic::MorphCurve {
            control_a: c,
            anchor_a: a,
            control_b: c,
            anchor_b: a,
            line: true,
        };
        let m = pic::Morph {
            segments: vec![pic::MorphSegment {
                styles: [0, 0, 0, 1],
                start_a: (0, 0),
                start_b: (0, 0),
                curves: vec![
                    curve((3200, 0), (6400, 0)),
                    curve((6400, 2400), (6400, 4800)),
                ],
            }],
        };
        assert_eq!(
            morph_shape(&m, false),
            concat!(
                r#"<MorphShape><morphSegments><MorphSegment strokeIndex1="0" strokeIndex2="0" fillIndex1="0" fillIndex2="1">"#,
                r#"<MorphCurves controlPointA="12.5, 0" anchorPointA="25, 0" controlPointB="12.5, 0" anchorPointB="25, 0" isLine="true"/>"#,
                r##"<MorphCurves controlPointA="25, #9.6" anchorPointA="25, 18.75" controlPointB="25, #9.6" anchorPointB="25, 18.75" isLine="true"/>"##,
                "</MorphSegment></morphSegments><morphHintsList/></MorphShape>"
            )
        );
    }

    /// Corpus filters whose values the published SWFs confirm (docs/binary-fla.md).
    #[test]
    fn corpus_filters() {
        let q = std::f32::consts::FRAC_PI_4;
        // psaViewer.fla: inner, medium, 35%, distance and blur 2.
        assert_eq!(
            filters(&[shadow(
                0,
                [0, 0, 0, 255],
                [2.0, 2.0, 2.0, q],
                [1, 0, 2, 35, 0]
            )]),
            r##"<filters><DropShadowFilter blurX="2" blurY="2" distance="2" inner="true" quality="2" strength="0.35"/></filters>"##
        );
        // craigslist widget.fla: white at 75%, 90°, no blur, distance 1.
        assert_eq!(
            filters(&[shadow(
                0,
                [255, 255, 255, 191],
                [1.0, 0.0, 0.0, std::f32::consts::FRAC_PI_2],
                [0, 0, 1, 100, 0]
            )]),
            r##"<filters><DropShadowFilter alpha="0.749019607843137" angle="90" blurX="0" blurY="0" color="#FFFFFF" distance="1"/></filters>"##
        );
        // orb_configure.fla blur 9.8 (single precision), and tile3.fla's adjust + glow.
        assert_eq!(
            filters(&[shadow(1, [255; 4], [5.0, 9.8, 9.8, q], [0, 0, 1, 100, 0])]),
            r##"<filters><BlurFilter blurX="9.80000019073486" blurY="9.80000019073486"/></filters>"##
        );
        assert_eq!(
            filters(&[
                Filter::Adjust {
                    head: [1, 1, 1, 0, 0, 0],
                    brightness: 76.0,
                    contrast: -8.0,
                    saturation: -3.0,
                    hue: 0.0,
                },
                shadow(2, [126, 96, 75, 255], [5.0, 7.0, 7.0, q], [1, 0, 3, 100, 0]),
            ]),
            r##"<filters><AdjustColorFilter brightness="76" contrast="-8" saturation="-3"/><GlowFilter blurX="7" blurY="7" color="#7E604B" inner="true" quality="3"/></filters>"##
        );
        // A default glow is red: nothing written.
        assert_eq!(
            filters(&[shadow(
                2,
                [255, 0, 0, 255],
                [5.0, 5.0, 5.0, q],
                [0, 0, 1, 100, 0]
            )]),
            "<filters><GlowFilter/></filters>"
        );
    }
}
