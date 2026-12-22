//! `splashcraft-cli extract-scripts`: as2c test cases from FLA/SWF pairs.
//!
//! The case format is defined by as2c in `~/as2c/docs/test-cases.md` (format 1). M0 covers
//! XFL-format documents (ZIP FLA and XFL folders); binary FLAs need the binary track (B1–B4)
//! before their scripts can be placed on frames.
//!
//! Matching library symbols to SWF sprites uses, in order: linkage exports, instance names
//! that are unique on both sides, and a per-timeline script signature. Symbols that stay
//! unmatched get `sprite_id: null`, and their frames list units only.

use crate::corpus::{self, Doc};
use crate::info;
use ide_xfl::{Element, XflFiles};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

pub fn run(roots: &[PathBuf], out: &Path, with_swf: bool) -> Result<(), String> {
    let docs = corpus::find_docs(roots);
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut stats = Stats::default();
    let mut index = Vec::new();
    for doc in &docs {
        let Some(swf) = corpus::sibling_swf(doc) else {
            continue;
        };
        let xfl = match doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| XflFiles::from_zip(&b).ok()),
        };
        let Some(xfl) = xfl else { continue };
        let Some(fp) = info::publish_swf_properties(&xfl) else {
            continue;
        };
        let as_version: u8 = fp
            .child("ActionScriptVersion")
            .and_then(|e| e.text().trim().parse().ok())
            .unwrap_or(0);
        if !(1..=2).contains(&as_version) {
            continue;
        }
        let name = case_name(doc.path(), roots);
        let dir = out.join(&name);
        match build_case(doc, &xfl, &fp, &swf, roots, &dir, with_swf) {
            Ok(s) => {
                stats.add(&s);
                index.push(json!({"case": name, "fla": doc.path().display().to_string(), "units": s.units,
                    "frame_units_placed": s.placed_units, "blocks": s.blocks, "blocks_paired": s.paired_blocks,
                    "symbols_with_scripts": s.script_symbols, "symbols_matched": s.matched_symbols,
                    "notes": s.notes}));
            }
            Err(e) => {
                stats.failed += 1;
                index.push(
                    json!({"case": name, "fla": doc.path().display().to_string(), "error": e}),
                );
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    let idx = serde_json::to_string_pretty(&index).unwrap();
    std::fs::write(out.join("index.json"), idx).map_err(|e| e.to_string())?;
    println!(
        "cases: {} written, {} failed\nunits: {} ({} frame units placed on a SWF frame)\n\
         SWF action blocks: {} ({} paired with a unit or class)\n\
         symbols with scripts: {} ({} matched to a sprite)",
        stats.cases,
        stats.failed,
        stats.units,
        stats.placed_units,
        stats.blocks,
        stats.paired_blocks,
        stats.script_symbols,
        stats.matched_symbols
    );
    println!("index: {}", out.join("index.json").display());
    Ok(())
}

#[derive(Default)]
struct Stats {
    cases: usize,
    failed: usize,
    units: usize,
    placed_units: usize,
    blocks: usize,
    paired_blocks: usize,
    script_symbols: usize,
    matched_symbols: usize,
}

impl Stats {
    fn add(&mut self, s: &CaseStats) {
        self.cases += 1;
        self.units += s.units;
        self.placed_units += s.placed_units;
        self.blocks += s.blocks;
        self.paired_blocks += s.paired_blocks;
        self.script_symbols += s.script_symbols;
        self.matched_symbols += s.matched_symbols;
    }
}

#[derive(Default)]
struct CaseStats {
    units: usize,
    placed_units: usize,
    blocks: usize,
    paired_blocks: usize,
    script_symbols: usize,
    matched_symbols: usize,
    legacy_classes: usize,
    notes: Vec<String>,
}

fn case_name(p: &Path, roots: &[PathBuf]) -> String {
    let rel = roots
        .iter()
        .find_map(|r| p.strip_prefix(r.parent().unwrap_or(r)).ok())
        .unwrap_or(p);
    let s = rel
        .with_extension("")
        .to_string_lossy()
        .replace(['/', '\\'], "__");
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// FLA side

#[derive(Debug)]
struct Timeline {
    /// `scene:<name>` or `symbol:<library path>`.
    key: String,
    /// Library path for symbols.
    symbol: Option<String>,
    symbol_type: String,
    linkage: Option<String>,
    frame_count: u32,
    layers: Vec<Layer>,
}

#[derive(Debug)]
struct Layer {
    name: String,
    guide: bool,
    frames: Vec<KeyFrame>,
}

#[derive(Debug)]
struct KeyFrame {
    index: u32,
    script: Option<String>,
    label: Option<String>,
    instances: Vec<Instance>,
}

#[derive(Debug)]
struct Instance {
    library: String,
    name: String,
    script: Option<String>,
}

fn script_of(e: &Element) -> Option<String> {
    let a = e.child("Actionscript")?;
    Some(a.child("script").map(Element::text).unwrap_or_default())
}

fn read_timeline(t: &Element, key: String) -> Timeline {
    let mut layers = Vec::new();
    let mut frame_count = 0;
    for l in t
        .child("layers")
        .into_iter()
        .flat_map(|l| l.children_named("DOMLayer"))
    {
        let kind = l.attr("layerType").unwrap_or("normal");
        if kind == "folder" {
            continue;
        }
        let mut frames = Vec::new();
        for f in l
            .child("frames")
            .into_iter()
            .flat_map(|f| f.children_named("DOMFrame"))
        {
            let index: u32 = f.attr("index").and_then(|v| v.parse().ok()).unwrap_or(0);
            let duration: u32 = f.attr("duration").and_then(|v| v.parse().ok()).unwrap_or(1);
            frame_count = frame_count.max(index + duration);
            let label = f
                .attr("name")
                .filter(|_| matches!(f.attr("labelType"), None | Some("name")))
                .map(str::to_owned);
            let mut instances = Vec::new();
            if let Some(els) = f.child("elements") {
                collect_instances(els, &mut instances);
            }
            frames.push(KeyFrame {
                index,
                script: script_of(f),
                label,
                instances,
            });
        }
        layers.push(Layer {
            name: l.attr("name").unwrap_or("").to_owned(),
            guide: kind == "guide",
            frames,
        });
    }
    Timeline {
        key,
        symbol: None,
        symbol_type: String::new(),
        linkage: None,
        frame_count,
        layers,
    }
}

fn collect_instances(els: &Element, out: &mut Vec<Instance>) {
    for e in els.elements() {
        match e.name.as_str() {
            "DOMSymbolInstance" => out.push(Instance {
                library: e.attr("libraryItemName").unwrap_or("").to_owned(),
                name: e.attr("name").unwrap_or("").to_owned(),
                script: script_of(e),
            }),
            "DOMGroup" => {
                if let Some(m) = e.child("members") {
                    collect_instances(m, out);
                }
            }
            _ => {}
        }
    }
}

struct Fla {
    scenes: Vec<Timeline>,
    symbols: Vec<Timeline>,
}

fn read_fla(x: &XflFiles) -> Result<Fla, String> {
    let doc = x.document().map_err(|e| e.to_string())?;
    let scenes = doc
        .child("timelines")
        .into_iter()
        .flat_map(|t| t.children_named("DOMTimeline"))
        .map(|t| read_timeline(t, format!("scene:{}", t.attr("name").unwrap_or(""))))
        .collect();
    let mut symbols = Vec::new();
    for p in x.library_paths().map(str::to_owned).collect::<Vec<_>>() {
        let Ok(s) = x.xml(&p) else { continue };
        if s.name != "DOMSymbolItem" {
            continue;
        }
        let name = s.attr("name").unwrap_or("").to_owned();
        let Some(t) = s.path(&["timeline", "DOMTimeline"]) else {
            continue;
        };
        let mut tl = read_timeline(t, format!("symbol:{name}"));
        tl.symbol = Some(name);
        tl.symbol_type = s.attr("symbolType").unwrap_or("movie clip").to_owned();
        tl.linkage = s
            .attr("linkageIdentifier")
            .filter(|_| s.attr("linkageExportForAS") == Some("true"))
            .map(str::to_owned);
        symbols.push(tl);
    }
    Ok(Fla { scenes, symbols })
}

// ---------------------------------------------------------------------------------------
// SWF side

#[derive(Debug, Default)]
struct SwfFrame {
    do_actions: Vec<Vec<u8>>,
    places: Vec<Place>,
}

#[derive(Debug)]
struct Place {
    depth: u16,
    character: Option<u16>,
    name: Option<String>,
    clip_actions: Vec<(u32, Option<u8>, Vec<u8>)>,
}

#[derive(Debug, Default)]
struct SwfInfo {
    version: u8,
    /// Sprite id (0 = root) → frames.
    timelines: BTreeMap<u16, Vec<SwfFrame>>,
    /// DefineButton2 id → (condition, actions).
    buttons: HashMap<u16, Vec<(u16, Vec<u8>)>>,
    exports: HashMap<u16, String>,
    /// DoInitAction tags in SWF order.
    init_actions: Vec<(u16, Vec<u8>)>,
}

fn read_swf(bytes: &[u8]) -> Result<SwfInfo, String> {
    let buf = swf::decompress_swf(bytes).map_err(|e| format!("SWF: {e}"))?;
    let parsed = swf::parse_swf(&buf).map_err(|e| format!("SWF: {e}"))?;
    let mut info = SwfInfo {
        version: parsed.header.version(),
        ..Default::default()
    };
    collect_tags(&parsed.tags, 0, &mut info);
    Ok(info)
}

fn collect_tags(tags: &[swf::Tag<'_>], id: u16, info: &mut SwfInfo) {
    let mut frames = vec![SwfFrame::default()];
    for tag in tags {
        let cur = frames.last_mut().unwrap();
        match tag {
            swf::Tag::ShowFrame => frames.push(SwfFrame::default()),
            swf::Tag::DoAction(a) => cur.do_actions.push(a.to_vec()),
            swf::Tag::DoInitAction { id, action_data } => {
                info.init_actions.push((*id, action_data.to_vec()))
            }
            swf::Tag::PlaceObject(p) => {
                let character = match p.action {
                    swf::PlaceObjectAction::Place(c) | swf::PlaceObjectAction::Replace(c) => {
                        Some(c)
                    }
                    _ => None,
                };
                cur.places.push(Place {
                    depth: p.depth,
                    character,
                    name: p.name.map(|n| n.to_string_lossy(swf::UTF_8)),
                    clip_actions: p
                        .clip_actions
                        .iter()
                        .flat_map(|c| &c.records)
                        .map(|c| (c.events.bits(), c.key_code, c.action_data.to_vec()))
                        .collect(),
                });
            }
            swf::Tag::DefineButton2(b) => {
                info.buttons.insert(
                    b.id,
                    b.actions
                        .iter()
                        .map(|a| (a.conditions.bits(), a.action_data.to_vec()))
                        .collect(),
                );
            }
            swf::Tag::DefineSprite(s) => collect_tags(&s.tags, s.id, info),
            swf::Tag::ExportAssets(list) => {
                for a in list {
                    info.exports
                        .insert(a.id, a.name.to_string_lossy(swf::UTF_8));
                }
            }
            _ => {}
        }
    }
    // The tag list ends with ShowFrame, which leaves an empty trailing frame.
    if frames.len() > 1
        && frames
            .last()
            .is_some_and(|f| f.do_actions.is_empty() && f.places.is_empty())
    {
        frames.pop();
    }
    info.timelines.insert(id, frames);
}

// ---------------------------------------------------------------------------------------
// Matching symbols to sprites

/// Frame count, and (0-based frame, DoAction count) for each frame with code.
type Signature = (u32, Vec<(u32, usize)>);

/// Per-frame count of script layers that will produce a DoAction (non-empty, not guide).
fn fla_signature(t: &Timeline) -> Signature {
    let mut m: BTreeMap<u32, usize> = BTreeMap::new();
    for l in t.layers.iter().filter(|l| !l.guide) {
        for f in &l.frames {
            if f.script
                .as_deref()
                .is_some_and(|s| !strip_initclip(s).trim().is_empty())
            {
                *m.entry(f.index).or_default() += 1;
            }
        }
    }
    (t.frame_count, m.into_iter().collect())
}

fn swf_signature(frames: &[SwfFrame]) -> Signature {
    let v = frames
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.do_actions.is_empty())
        .map(|(i, f)| (i as u32, f.do_actions.len()))
        .collect();
    (frames.len() as u32, v)
}

/// Removes `#initclip … #endinitclip` blocks (they become DoInitAction, not DoAction).
fn strip_initclip(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in s.split_inclusive(['\r', '\n']) {
        let t = line.trim_start();
        if t.starts_with("#initclip") {
            inside = true;
        } else if t.starts_with("#endinitclip") {
            inside = false;
        } else if !inside {
            out.push_str(line);
        }
    }
    out
}

fn has_scripts(t: &Timeline) -> bool {
    t.layers
        .iter()
        .flat_map(|l| &l.frames)
        .any(|f| f.script.is_some() || f.instances.iter().any(|i| i.script.is_some()))
}

fn match_symbols(fla: &Fla, swf: &SwfInfo, notes: &mut Vec<String>) -> HashMap<String, u16> {
    let mut map: HashMap<String, u16> = HashMap::new();
    let sprite_ids: BTreeSet<u16> = swf.timelines.keys().copied().filter(|&i| i != 0).collect();
    // 1. Linkage exports.
    let by_export: HashMap<&str, u16> = swf
        .exports
        .iter()
        .map(|(id, n)| (n.as_str(), *id))
        .collect();
    for s in &fla.symbols {
        if let (Some(sym), Some(l)) = (&s.symbol, &s.linkage)
            && let Some(&id) = by_export.get(l.as_str())
            && sprite_ids.contains(&id)
        {
            map.insert(sym.clone(), id);
        }
    }
    // 2. Instance names unique on both sides.
    let mut fla_names: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for t in fla.scenes.iter().chain(&fla.symbols) {
        for f in t.layers.iter().flat_map(|l| &l.frames) {
            for i in f.instances.iter().filter(|i| !i.name.is_empty()) {
                fla_names.entry(&i.name).or_default().insert(&i.library);
            }
        }
    }
    let mut swf_names: HashMap<&str, BTreeSet<u16>> = HashMap::new();
    for frames in swf.timelines.values() {
        for p in frames.iter().flat_map(|f| &f.places) {
            if let (Some(n), Some(c)) = (&p.name, p.character) {
                swf_names.entry(n).or_default().insert(c);
            }
        }
    }
    for (n, libs) in &fla_names {
        if let (1, Some(ids)) = (libs.len(), swf_names.get(n))
            && ids.len() == 1
        {
            let (lib, id) = (*libs.first().unwrap(), *ids.first().unwrap());
            if sprite_ids.contains(&id) && !map.values().any(|&v| v == id) {
                map.entry(lib.to_owned()).or_insert(id);
            }
        }
    }
    // 3. Script signature, for symbols with frame scripts that are still unmatched.
    let taken: BTreeSet<u16> = map.values().copied().collect();
    let mut by_sig: HashMap<Signature, Vec<u16>> = HashMap::new();
    for &id in sprite_ids.difference(&taken) {
        by_sig
            .entry(swf_signature(&swf.timelines[&id]))
            .or_default()
            .push(id);
    }
    let mut fla_sigs: HashMap<Signature, Vec<&str>> = HashMap::new();
    for s in fla.symbols.iter().filter(|s| s.symbol_type != "graphic") {
        let sym = s.symbol.as_deref().unwrap();
        if map.contains_key(sym) {
            continue;
        }
        let sig = fla_signature(s);
        if !sig.1.is_empty() {
            fla_sigs.entry(sig).or_default().push(sym);
        }
    }
    for (sig, syms) in fla_sigs {
        match by_sig.get(&sig) {
            Some(ids) if ids.len() == 1 && syms.len() == 1 => {
                map.insert(syms[0].to_owned(), ids[0]);
            }
            Some(ids) => notes.push(format!(
                "ambiguous script signature: symbols {syms:?} vs sprites {ids:?}"
            )),
            None => {}
        }
    }
    map
}

// ---------------------------------------------------------------------------------------
// Case writing

struct Writer<'a> {
    dir: &'a Path,
    units: Vec<Value>,
    frames: Vec<Value>,
    next_unit: usize,
}

impl Writer<'_> {
    fn write(&self, rel: &str, bytes: &[u8]) -> Result<(), String> {
        let p = self.dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn unit(
        &mut self,
        kind: &str,
        source: &str,
        name: String,
        origin: Value,
    ) -> Result<String, String> {
        self.next_unit += 1;
        let id = format!("u{}", self.next_unit);
        let src = format!("units/{}.as", self.next_unit);
        self.write(&format!("files/{src}"), source.as_bytes())?;
        self.units.push(json!({"id": id, "kind": kind, "source": src, "name": name, "include_dir": "", "origin": origin}));
        Ok(id)
    }
}

fn location(t: &Timeline, layer: &str, frame: u32) -> String {
    match &t.symbol {
        Some(s) => format!("Symbol={s}, layer={layer}, frame={frame}"),
        None => format!(
            "Scene={}, layer={layer}, frame={frame}",
            t.key.trim_start_matches("scene:")
        ),
    }
}

fn build_case(
    doc: &Doc,
    x: &XflFiles,
    fp: &Element,
    swf_path: &Path,
    roots: &[PathBuf],
    dir: &Path,
    with_swf: bool,
) -> Result<CaseStats, String> {
    let swf_bytes = std::fs::read(swf_path).map_err(|e| e.to_string())?;
    let swf = read_swf(&swf_bytes)?;
    let fla = read_fla(x)?;
    let mut st = CaseStats::default();
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut w = Writer {
        dir,
        units: Vec::new(),
        frames: Vec::new(),
        next_unit: 0,
    };

    let sym_map = match_symbols(&fla, &swf, &mut st.notes);
    let symbol_types: HashMap<&str, &str> = fla
        .symbols
        .iter()
        .map(|s| (s.symbol.as_deref().unwrap(), s.symbol_type.as_str()))
        .collect();

    // Scenes concatenate on the root timeline.
    let mut timelines: Vec<(&Timeline, Option<u16>, u32)> = Vec::new();
    let mut offset = 0;
    for s in &fla.scenes {
        timelines.push((s, Some(0), offset));
        offset += s.frame_count;
    }
    let root_frames = swf.timelines.get(&0).map_or(0, Vec::len) as u32;
    if offset != root_frames {
        st.notes.push(format!(
            "scene frames {offset} != SWF root frames {root_frames}"
        ));
    }
    for s in &fla.symbols {
        let sym = s.symbol.as_deref().unwrap();
        if has_scripts(s) {
            st.script_symbols += 1;
            st.matched_symbols += usize::from(sym_map.contains_key(sym));
        }
        timelines.push((s, sym_map.get(sym).copied(), 0));
    }

    let mut used_init: BTreeSet<usize> = BTreeSet::new();
    for (t, sprite, offset) in &timelines {
        let swf_frames = sprite.and_then(|id| swf.timelines.get(&id));
        let tag = match sprite {
            Some(0) => "root".to_owned(),
            Some(id) => format!("sprite{id}"),
            None => String::new(),
        };
        // Units per keyframe, layers top first.
        let mut per_frame: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        let mut instances_per_frame: BTreeMap<u32, Vec<(String, &Instance)>> = BTreeMap::new();
        let mut initclip_frames: BTreeSet<u32> = BTreeSet::new();
        for (li, l) in t.layers.iter().enumerate() {
            for f in &l.frames {
                let frame = f.index + 1;
                if let Some(src) = &f.script {
                    let origin = json!({"timeline": t.key, "layer": l.name, "layer_index": li, "frame": frame, "instance": null});
                    let id = w.unit("frame", src, location(t, &l.name, frame), origin)?;
                    if !l.guide {
                        per_frame.entry(frame).or_default().push(id);
                        if src.contains("#initclip") {
                            initclip_frames.insert(frame);
                        }
                    }
                }
                for (pos, inst) in f.instances.iter().enumerate() {
                    let Some(src) = &inst.script else { continue };
                    let kind = if symbol_types.get(inst.library.as_str()) == Some(&"button") {
                        "button"
                    } else {
                        "clip"
                    };
                    let instance = if inst.name.is_empty() {
                        json!(pos)
                    } else {
                        json!(inst.name)
                    };
                    let origin = json!({"timeline": t.key, "layer": l.name, "layer_index": li, "frame": frame, "instance": instance});
                    let id = w.unit(kind, src, location(t, &l.name, frame), origin)?;
                    if !l.guide {
                        // Depth order: bottom layer first, then element order.
                        instances_per_frame
                            .entry(frame)
                            .or_default()
                            .push((id, inst));
                    }
                }
            }
        }
        // Reverse layer order of instances (layers are listed top first).
        for v in instances_per_frame.values_mut() {
            v.reverse();
        }
        let mut frames: BTreeSet<u32> = per_frame
            .keys()
            .chain(instances_per_frame.keys())
            .copied()
            .collect();
        if let Some(sf) = swf_frames {
            // A symbol's sprite has all its frames; a scene owns its slice of the root.
            let count = if t.symbol.is_some() {
                sf.len() as u32
            } else {
                t.frame_count
            };
            for local in 1..=count {
                let Some(f) = sf.get((offset + local - 1) as usize) else {
                    break;
                };
                if !f.do_actions.is_empty() || f.places.iter().any(|p| !p.clip_actions.is_empty()) {
                    frames.insert(local);
                }
            }
        }
        for frame in frames {
            let units = per_frame.get(&frame).cloned().unwrap_or_default();
            let mut entry =
                json!({"timeline": t.key, "sprite_id": sprite, "frame": frame, "units": units});
            let swf_frame = swf_frames.and_then(|sf| sf.get((offset + frame - 1) as usize));
            let global = offset + frame;
            if let Some(sf) = swf_frame {
                let mut das = Vec::new();
                for (k, bytes) in sf.do_actions.iter().enumerate() {
                    let rel = format!("expected/{tag}_f{global}_doaction{k}.bin");
                    w.write(&rel, bytes)?;
                    das.push(rel);
                }
                st.blocks += das.len();
                if das.len() == units.len() {
                    st.paired_blocks += das.len();
                    st.placed_units += units.len();
                } else if !units.is_empty() || !das.is_empty() {
                    st.notes.push(format!(
                        "{} frame {frame}: {} script layers, {} DoActions",
                        t.key,
                        units.len(),
                        das.len()
                    ));
                }
                entry["do_action"] = json!(das);
                // Handlers: pair scripted instances with PlaceObjects that carry clip actions,
                // or with placed buttons that carry actions, in depth order.
                let insts = instances_per_frame
                    .get(&frame)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let mut places: Vec<&Place> = sf
                    .places
                    .iter()
                    .filter(|p| {
                        !p.clip_actions.is_empty()
                            || p.character
                                .and_then(|c| swf.buttons.get(&c))
                                .is_some_and(|a| !a.is_empty())
                    })
                    .collect();
                places.sort_by_key(|p| p.depth);
                let mut handlers = Vec::new();
                let pair_by_order = insts.len() == places.len();
                for (k, (uid, inst)) in insts.iter().enumerate() {
                    let place = if pair_by_order {
                        Some(places[k])
                    } else if !inst.name.is_empty() {
                        places
                            .iter()
                            .copied()
                            .find(|p| p.name.as_deref() == Some(&inst.name))
                    } else {
                        None
                    };
                    let Some(p) = place else {
                        st.notes
                            .push(format!("{} frame {frame}: no SWF handler for {uid}", t.key));
                        continue;
                    };
                    if !p.clip_actions.is_empty() {
                        let recs: Vec<Value> = p
                            .clip_actions
                            .iter()
                            .enumerate()
                            .map(|(r, (ev, key, bytes))| {
                                let rel = format!("expected/{tag}_f{global}_d{}_r{r}.bin", p.depth);
                                w.write(&rel, bytes)
                                    .map(|()| json!({"events": ev, "key": key, "actions": rel}))
                            })
                            .collect::<Result<_, _>>()?;
                        st.blocks += recs.len();
                        st.paired_blocks += recs.len();
                        handlers.push(json!({"unit": uid, "tag": "PlaceObject2", "depth": p.depth, "records": recs}));
                    } else if let Some(c) = p.character {
                        let recs: Vec<Value> = swf.buttons[&c]
                            .iter()
                            .enumerate()
                            .map(|(r, (cond, bytes))| {
                                let rel = format!("expected/button{c}_r{r}.bin");
                                w.write(&rel, bytes)
                                    .map(|()| json!({"condition": cond, "actions": rel}))
                            })
                            .collect::<Result<_, _>>()?;
                        st.blocks += recs.len();
                        st.paired_blocks += recs.len();
                        handlers.push(json!({"unit": uid, "tag": "DefineButton2", "button_id": c, "records": recs}));
                    }
                }
                if !handlers.is_empty() {
                    entry["handlers"] = json!(handlers);
                }
            }
            if initclip_frames.contains(&frame)
                && let Some(id) = sprite.filter(|&s| s != 0)
            {
                let mut ias = Vec::new();
                for (k, (sid, bytes)) in swf.init_actions.iter().enumerate() {
                    if *sid == id && used_init.insert(k) {
                        let rel = format!("expected/sprite{id}_initaction{}.bin", ias.len());
                        w.write(&rel, bytes)?;
                        ias.push(rel);
                    }
                }
                st.blocks += ias.len();
                st.paired_blocks += ias.len();
                entry["init_action"] = json!(ias);
            }
            w.frames.push(entry);
        }
    }

    // Class paths: document-level entries, then the FLA folder and legacy 5.5's own classes.
    let fla_dir = match doc {
        Doc::File(p) => p.parent().unwrap().to_owned(),
        Doc::Folder(p) => p.parent().unwrap().to_owned(),
    };
    let mut class_paths: Vec<String> = fp
        .child("PackagePaths")
        .map(|e| e.text())
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let s = s.replace('\\', "/");
            if s == "." || s == "./" {
                String::new()
            } else if s.ends_with('/') {
                s
            } else {
                format!("{s}/")
            }
        })
        .collect();
    // Folders outside the FLA's own (`../as2/`) are copied under `_up/` (one per `..`),
    // and the class path names them there, so the case stays self-contained.
    let mut up_used = false;
    for cp in &mut class_paths {
        if cp.is_empty() {
            continue;
        }
        match case_rel(cp) {
            Some(c) => {
                up_used |= c.starts_with("_up/");
                *cp = format!("{c}/");
            }
            None => st.notes.push(format!(
                "class path {cp} is absolute; its classes are not copied"
            )),
        }
    }
    if up_used {
        st.notes.push(
            "class path folders outside the FLA folder are stored under _up/ (one _up per ..)"
                .into(),
        );
    }
    if !class_paths.iter().any(String::is_empty) {
        class_paths.push(String::new());
    }
    class_paths.push("$(AppConfig)/Classes".into());

    // Classes: __Packages.* exports with DoInitAction.
    let mut blocks = Vec::new();
    let mut files = Vec::new();
    for (k, (sid, bytes)) in swf.init_actions.iter().enumerate() {
        let Some(export) = swf
            .exports
            .get(sid)
            .filter(|n| n.starts_with("__Packages."))
        else {
            continue;
        };
        let class = export.trim_start_matches("__Packages.");
        let rel = format!("expected/pkg_{class}.bin");
        w.write(&rel, bytes)?;
        used_init.insert(k);
        st.blocks += 1;
        blocks.push(json!({"export": export, "sprite_id": sid, "actions": rel}));
        let file_rel = format!("{}.as", class.replace('.', "/"));
        let mut found = false;
        for cp in class_paths
            .iter()
            .filter(|c| !c.starts_with('$') && !c.contains(':'))
        {
            let case_path = format!("{cp}{file_rel}");
            let disk = fla_dir.join(case_path.replace("_up/", "../"));
            if let Ok(b) = std::fs::read(&disk) {
                w.write(&format!("files/{case_path}"), &b)?;
                files.push(case_path);
                found = true;
                break;
            }
        }
        if found {
            st.paired_blocks += 1;
        } else if class.starts_with("mx.") {
            st.legacy_classes += 1;
        } else {
            st.notes.push(format!("class {class}: source not found"));
        }
    }
    if st.legacy_classes > 0 {
        st.notes.push(format!(
            "{} mx.* class blocks come from the legacy Classes folder (not copied)",
            st.legacy_classes
        ));
    }
    let unused_init = swf.init_actions.len() - used_init.len();
    if unused_init > 0 {
        st.notes.push(format!(
            "{unused_init} DoInitAction blocks not paired with a unit or class"
        ));
        st.blocks += unused_init;
    }

    // #include files.
    for u in &w.units {
        let src_rel = u["source"].as_str().unwrap();
        let text = std::fs::read_to_string(dir.join("files").join(src_rel)).unwrap_or_default();
        for line in text.split(['\r', '\n']) {
            let t = line.trim_start();
            let Some(rest) = t.strip_prefix("#include") else {
                continue;
            };
            let name = rest
                .trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .replace('\\', "/");
            match safe_rel(&name) {
                Some(clean) => match std::fs::read(fla_dir.join(&clean)) {
                    Ok(b) => w.write(&format!("files/{clean}"), &b)?,
                    Err(_) => st.notes.push(format!("#include {name}: not found")),
                },
                None => st.notes.push(format!(
                    "#include {name}: outside the FLA folder; not copied"
                )),
            }
        }
    }

    // Scenes table.
    let scenes: Vec<Value> = fla
        .scenes
        .iter()
        .map(|s| {
            let mut labels = BTreeMap::new();
            for f in s.layers.iter().flat_map(|l| &l.frames) {
                if let Some(l) = &f.label {
                    labels.entry(l.clone()).or_insert(f.index + 1);
                }
            }
            json!({"name": s.key.trim_start_matches("scene:"), "frames": s.frame_count, "labels": labels})
        })
        .collect();

    let num = |n: &str| {
        fp.child(n)
            .and_then(|e| e.text().trim().parse::<i64>().ok())
    };
    let version_text = fp
        .child("Version")
        .map(|e| e.text().trim().to_owned())
        .unwrap_or_default();
    let (swf_version, player) = match version_text.parse::<u8>() {
        Ok(v) => (v, format!("FlashPlayer{v}")),
        Err(_) => (swf.version, version_text.clone()),
    };
    if swf_version != swf.version {
        st.notes.push(format!(
            "publish settings say SWF {swf_version}, the SWF is version {}",
            swf.version
        ));
    }
    let authoring = x
        .document()
        .ok()
        .and_then(|d| info::xfl_authoring(&d))
        .map(|(a, _)| a);
    let rel_of = |p: &Path| {
        roots
            .iter()
            .find_map(|r| p.strip_prefix(r.parent().unwrap_or(r)).ok())
            .unwrap_or(p)
            .display()
            .to_string()
    };
    let case = json!({
        "format": 1,
        "fla": rel_of(doc.path()),
        "swf": rel_of(swf_path),
        "authoring": authoring,
        "publish": {
            "swf_version": swf_version,
            "player": player,
            "as_version": num("ActionScriptVersion"),
            "omit_trace": num("OmitTraceActions").map(|v| v != 0),
            "export_frame": num("PackageExportFrame"),
        },
        "class_paths": class_paths,
        "scenes": scenes,
        "units": w.units,
        "frames": w.frames,
        "classes": {"files": files, "blocks": blocks},
        "extracted_by": format!("splashcraft-cli {}", env!("CARGO_PKG_VERSION")),
        "notes": st.notes,
    });
    w.write(
        "case.json",
        serde_json::to_string_pretty(&case).unwrap().as_bytes(),
    )?;
    if with_swf {
        w.write("published.swf", &swf_bytes)?;
    }
    st.units = w.units.len();
    Ok(st)
}

/// A relative path as stored in a case: normalized, with each leading `..` as `_up`.
/// `None` for absolute paths.
fn case_rel(p: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut ups = 0;
    for c in Path::new(p).components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.pop().is_none() {
                    ups += 1;
                }
            }
            _ => return None,
        }
    }
    let mut out = vec!["_up".to_owned(); ups];
    out.extend(parts);
    (!out.is_empty()).then(|| out.join("/"))
}

/// A relative path that stays inside its base folder, normalized; `None` if it escapes.
fn safe_rel(p: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for c in Path::new(p).components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}
