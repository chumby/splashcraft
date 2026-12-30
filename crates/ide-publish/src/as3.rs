//! ActionScript 3.0: the document's timelines and classes compiled by `as3c` (PLAN §11a), the way
//! legacy 5.5 publishes them (`as3c-m6-timelines`, `as3c-m6-probes2`):
//!
//! - A timeline with frame scripts becomes a class: the main timeline
//!   `<swf name>_fla.MainTimeline` (or the document class), a symbol its linkage class, else
//!   `<swf name>_fla.<Symbol>_<n>`, `n` counting the movie clip symbols in the order they are
//!   met (an outer clip before the ones inside it, scripts or not: `a7_nested`'s `Inner_2`).
//!   A linkage class without a `.as` is generated too, scripts or not.
//! - A frame's scripts go top layer first, a mask layer's after the layers it masks, guide
//!   layers left out; frames count on across scenes.
//! - The output is one DoABC (lazy initialisation, no name) and a SymbolClass: the symbols'
//!   classes, last met first, then the root (character 0). Both end the export frame (Publish
//!   Settings ▸ "Export classes in frame", 1), just before its ShowFrame.
//! - No scripts and no classes: neither tag. An error: the movie is published without them,
//!   and the errors read `Scene 1, Layer 'Layer 1', Frame 1, Line 1` and `1152: …`.

use crate::{Message, Source};
use crate::{Publisher, TimelineRef, timeline_in};
use ide_model::timeline::Layer;
use ide_model::{PageElement, Timeline};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What an AS3 compile adds to the SWF: the DoABC and SymbolClass tags (header included),
/// each run to be written at the end of a main timeline frame (1-based), the latest first.
pub(crate) struct As3Output {
    pub frames: Vec<(u32, Vec<u8>)>,
}

/// The layers of a timeline in the order their frame scripts are compiled: top first, a mask
/// layer after the layers it masks, no guide or folder layers.
fn script_order(layers: &[Layer]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut done = vec![false; layers.len()];
    for (i, l) in layers.iter().enumerate() {
        if done[i] {
            continue;
        }
        match l.layer_type.as_deref() {
            Some("guide" | "folder") => {}
            Some("mask") => {
                for (j, m) in layers.iter().enumerate() {
                    if m.parent_layer_index == Some(i as u32)
                        && !matches!(m.layer_type.as_deref(), Some("guide" | "folder"))
                        && !done[j]
                    {
                        out.push(j);
                        done[j] = true;
                    }
                }
                out.push(i);
            }
            _ => out.push(i),
        }
        done[i] = true;
    }
    out
}

/// A dotted name made safe as an identifier part (spaces and the like become `_`).
fn ident(s: &str) -> String {
    let mut o: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if o.starts_with(|c: char| c.is_ascii_digit()) {
        o.insert(0, '_');
    }
    o
}

/// A base class's import line and the name to extend it by.
fn import_of(class: &str) -> (String, &str) {
    match class.rsplit_once('.') {
        Some((_, short)) => (format!("import {class};\n"), short),
        None => (String::new(), class),
    }
}

impl Publisher<'_> {
    /// The RSL files named by relative URLs go next to the movie: from legacy 5.5's rsls folder, or
    /// the SWC's.
    fn copy_rsl_files(
        &mut self,
        used: &[&crate::rsl::RslLibrary],
        config: Option<&PathBuf>,
        fs: &Arc<dyn as3c::SourceProvider>,
    ) {
        for l in used {
            for (url, _) in &l.urls {
                if url.contains("://") || self.files.iter().any(|(n, _)| n == url) {
                    continue;
                }
                let swc_dir = Path::new(&l.swc).parent().map(Path::to_path_buf);
                let found = [config.map(|c| c.join("rsls")), swc_dir]
                    .into_iter()
                    .flatten()
                    .find_map(|d| fs.read(&d.join(url).to_string_lossy()));
                match found {
                    Some(data) => self.files.push((url.clone(), data)),
                    None => self.note(
                        false,
                        "",
                        format!("The RSL {url} was not found: copy it next to the movie."),
                    ),
                }
            }
        }
    }

    /// The AS3 compile (after every definition is made, so the symbols' characters are known).
    /// `defined`: the main timeline frame (1-based) each character was defined in.
    pub(crate) fn compile_as3(
        &mut self,
        defined: &std::collections::HashMap<u16, u32>,
    ) -> Option<As3Output> {
        let doc = self.doc.clone();
        let swf_name = self
            .opts
            .swf_name
            .clone()
            .unwrap_or_else(|| "Untitled".into());
        let pkg = format!("{}_fla", ident(&swf_name));
        let fla_dir = self
            .opts
            .fla_dir
            .as_ref()
            .map(|d| d.to_string_lossy().trim_end_matches('/').to_owned())
            .unwrap_or_default();
        let config: Option<PathBuf> = self.opts.as3_config.clone();
        let app_config = config
            .as_ref()
            .and_then(|c| c.parent().map(Path::to_path_buf));
        // Without legacy 5.5's configuration folder, `$(AppConfig)` is SplashCraft's built-in one.
        let builtin_app_config = format!("{BUILTIN}/AppConfig");
        let expand = |p: &str| -> String {
            let p = match &app_config {
                Some(a) => p.replace("$(AppConfig)", &a.to_string_lossy()),
                None => p.replace("$(AppConfig)", &builtin_app_config),
            };
            if p == "." {
                fla_dir.clone()
            } else if Path::new(&p).is_absolute() || fla_dir.is_empty() {
                p
            } else {
                format!("{fla_dir}/{p}")
            }
        };
        let s = self.settings.clone();
        let global = self.opts.as3_global.clone();
        // The document's source path, then the global one (legacy 5.5's order).
        let mut source_paths: Vec<String> = s
            .as3
            .source_paths
            .iter()
            .chain(global.source_paths.iter())
            .map(|p| expand(p))
            .collect();
        // Compile to Assembly's class file: its package's folder first, its text as edited.
        let asm_class = (self.opts.assembly.as_ref())
            .and_then(|a| a.file.clone())
            .and_then(|f| f.class.clone().map(|c| (f, c)));
        let mut edited = as3c::MemoryFs::new();
        if let Some((f, (_, root))) = &asm_class {
            source_paths.insert(0, root.clone());
            edited.insert(&f.path, f.text.clone().into_bytes());
        }
        let fs: Arc<dyn as3c::SourceProvider> = Arc::new(as3c::Layered::new(vec![
            Arc::new(edited),
            Arc::new(as3c::DiskFs),
        ]));
        // Classes the published compiled clips' SWCs define (the document's `swcCache`): an AS3 UI
        // component's linkage class (`fl.controls.List`) comes from its ComponentShim's SWC, not a
        // generated class.
        let swc_classes: std::collections::HashSet<String> = doc
            .dom
            .extra
            .children
            .iter()
            .filter_map(|(_, n)| match n {
                ide_xfl::xml::Node::Element(c) if c.name == "swcCache" => Some(c),
                _ => None,
            })
            .flat_map(|c| c.children_named("Swc"))
            .filter(|s| {
                s.attr("href")
                    .is_some_and(|h| self.as3_swcs.iter().any(|(x, _)| x == h))
            })
            .flat_map(|s| s.children_named("classDefinitions"))
            .flat_map(|c| c.children_named("ClassDefinition"))
            .filter_map(|c| c.attr("value").map(str::to_owned))
            .collect();
        let has_source = |qname: &str| {
            let rel = format!("{}.as", qname.replace('.', "/"));
            swc_classes.contains(qname)
                || source_paths
                    .iter()
                    .any(|d| fs.read(&format!("{d}/{rel}")).is_some())
        };

        // The scripts of a timeline, in compile order, as FrameScripts (`offset`: the frames
        // before it, for scenes); `place` names the timeline in error locations.
        // A unit's id ends with its place's number in `places`, after a NUL: layers may share
        // a name.
        let places: std::cell::RefCell<Vec<Source>> = Default::default();
        let frame_scripts = |t: &TimelineRef, tl: &Timeline, offset: u32, place: &str| {
            let layers: Vec<Layer> = tl.layers.iter().flat_map(|l| l.iter()).cloned().collect();
            let mut out: Vec<(u32, usize, as3c::FrameScript)> = Vec::new();
            for (pos, &li) in script_order(&layers).iter().enumerate() {
                let l = &layers[li];
                let lname = l.name.clone().unwrap_or_default();
                for f in l.frames.iter().flat_map(|x| x.iter()) {
                    let Some(src) = f.script().filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let frame = f.index.unwrap_or(0);
                    let mut places = places.borrow_mut();
                    places.push(Source::Frame {
                        timeline: t.clone(),
                        layer: li,
                        frame,
                    });
                    out.push((
                        frame,
                        pos,
                        as3c::FrameScript {
                            frame_index: offset + frame,
                            unit_id: format!(
                                "{place}, Layer '{lname}', Frame {}\0{}",
                                frame + 1,
                                places.len() - 1
                            ),
                            source: src,
                        },
                    ));
                }
            }
            out.sort_by_key(|(f, p, _)| (*f, *p));
            out.into_iter().map(|(_, _, s)| s).collect::<Vec<_>>()
        };

        // ActionScript 3.0 compiled clips (components from SWCs): their items' classes.
        let as3_clips: std::collections::HashMap<String, String> = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .filter(|m| m.kind == "DOMCompiledClipItem")
            .filter_map(|m| {
                let attr = |k: &str| {
                    m.extra
                        .attrs
                        .iter()
                        .find(|(a, _)| a == k)
                        .map(|(_, v)| v.clone())
                };
                (attr("actionscriptVersion").as_deref() == Some("3"))
                    .then(|| Some((m.name.clone()?, attr("actionscriptClass")?)))
                    .flatten()
            })
            .collect();
        let clip_names: std::collections::HashSet<String> = as3_clips.keys().cloned().collect();

        // The symbols' classes.
        let order = self.symbol_order.clone();
        let mut classes: Vec<(String, String)> = Vec::new(); // (symbol, class)
        let mut timeline_classes: Vec<as3c::TimelineClass> = Vec::new();
        let mut roots: Vec<String> = Vec::new();
        let mut expected_bases: Vec<(String, String)> = Vec::new();
        // The order legacy 5.5 adds their plugs: the symbols' timeline classes, their linkage
        // classes' files, then the main timeline's.
        let mut plug_order: Vec<String> = Vec::new();
        let mut class_of: std::collections::HashMap<String, String> = Default::default();
        // Classes generated for symbols without a linkage class (`Box_1`): stage instances of them
        // are declared as plain movie clips.
        let mut generated: std::collections::HashSet<String> = Default::default();
        // Strings replaced at runtime.
        let strings_rt = crate::strings_runtime(&doc, self.opts);
        // The bitmaps' classes: those exported for ActionScript by their linkage class, those
        // runtime shape armatures fill with otherwise `<package>._<n><name>`. (item, class, its
        // source provided).
        let mut bitmap_classes = crate::ik_runtime::BitmapClasses::new();
        // With the base class given in its Linkage and its size in pixels.
        /// Item name, class, whether the class has a source, its own base class and size.
        type BitmapUnit = (String, String, bool, Option<(String, u32, u32)>);
        let mut bitmap_units: Vec<BitmapUnit> = Vec::new();
        let bitmap_items: Vec<_> = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .filter(|m| m.kind == "DOMBitmapItem")
            .collect();
        for m in &bitmap_items {
            if let (Some(name), Some(class)) = (
                m.name.clone(),
                m.linkage_class_name.clone().filter(|c| !c.is_empty()),
            ) && m.linkage_export_for_as == Some(true)
            {
                // Not in the first frame, and nothing uses it: no class.
                if m.linkage_export_in_first_frame == Some(false)
                    && !self.ids.contains_key(&crate::Key::Bitmap(name.clone()))
                {
                    continue;
                }
                let base = m
                    .linkage_base_class
                    .clone()
                    .filter(|b| !b.is_empty())
                    .unwrap_or_else(|| "flash.display.BitmapData".into());
                // frameRight and frameBottom are twips.
                let px = |v: Option<f64>| (v.unwrap_or(0.0) / 20.0).round() as u32;
                let own = (
                    base,
                    px(m.frame_right) - px(m.frame_left).min(px(m.frame_right)),
                    px(m.frame_bottom) - px(m.frame_top).min(px(m.frame_bottom)),
                );
                expected_bases.push((class.clone(), "flash.display.BitmapData".to_owned()));
                bitmap_units.push((name.clone(), class.clone(), has_source(&class), Some(own)));
                bitmap_classes.insert(name, class);
            }
        }
        let fills: Vec<String> = doc
            .scenes()
            .chain(doc.symbols.values().filter_map(|f| f.item.timeline()))
            .flat_map(|t| t.layers.iter().flat_map(|l| l.iter()))
            .flat_map(crate::ik_runtime::bitmap_fills)
            .collect();
        for p in fills {
            if bitmap_classes.contains_key(&p)
                || !bitmap_items
                    .iter()
                    .any(|m| m.name.as_deref() == Some(p.as_str()))
            {
                continue;
            }
            let class = crate::ik_runtime::bitmap_class(&pkg, bitmap_units.len(), &p);
            bitmap_units.push((p.clone(), class.clone(), false, None));
            bitmap_classes.insert(p, class);
        }
        let lookup = |n: &str| timeline_in(&doc, &self.symbols, &TimelineRef::Symbol(n.to_owned()));
        for (n, name) in order.iter().enumerate() {
            let Some(item) = self
                .symbols
                .get(name)
                .and_then(|k| doc.symbols.get(k))
                .map(|s| s.item.clone())
            else {
                continue;
            };
            let tl = TimelineRef::Symbol(name.clone());
            let timeline = timeline_in(&doc, &self.symbols, &tl);
            // A button's frames have no scripts: legacy 5.5 doesn't even compile what they hold.
            let scripts = timeline
                .filter(|_| item.symbol_type() != "button")
                .map(|t| frame_scripts(&tl, t, 0, &format!("Symbol '{name}'")))
                .unwrap_or_default();
            // Runtime armatures on a movie clip: set up by its class, as are those in graphics on
            // it.
            let ik = timeline
                .filter(|_| item.symbol_type() == "movie clip")
                .map(|t| ik_setups(&[(name.clone(), t)], &lookup, &bitmap_classes))
                .unwrap_or_default();
            // Its text fields with string IDs (the symbol's class gets
            // `__setStr___id0__holder_Layer1_0`, the symbol's name for the scene's).
            let strs = match (&strings_rt, timeline) {
                (Some(_), Some(t)) => {
                    let leaf = name.rsplit('/').next().unwrap_or(name).to_owned();
                    string_setups(&[(leaf, t)])
                }
                _ => Vec::new(),
            };
            let linkage = (item.linkage_export_for_as == Some(true))
                .then(|| item.linkage_class_name.clone().unwrap_or_default())
                .filter(|c| !c.is_empty());
            // A component's class that comes compiled has what it needs.
            let compiled = linkage.as_ref().is_some_and(|c| swc_classes.contains(c));
            // Its instances' accessibility (the symbol's class `Outer_1` gets
            // `__setAcc_inner_Outer_Layer1_0`).
            let acc = match timeline {
                Some(t) if item.symbol_type() == "movie clip" && !compiled => {
                    let leaf = name.rsplit('/').next().unwrap_or(name).to_owned();
                    accessibility_setups(&doc, &[(leaf, t)], false)
                }
                _ => Default::default(),
            };
            let none_acc = acc == as3c::Accessibility::default();
            // Its components' parameters (`__setProp_btn_Holder_Layer1_0`).
            let components = match timeline {
                Some(t) if item.symbol_type() == "movie clip" && !compiled => {
                    let leaf = name.rsplit('/').next().unwrap_or(name).to_owned();
                    component_setups(&doc, &[(leaf, t)], &clip_names)
                }
                _ => Vec::new(),
            };
            let base = item
                .linkage_base_class
                .clone()
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| {
                    // A button's is SimpleButton.
                    if item.symbol_type() == "button" {
                        "flash.display.SimpleButton".into()
                    } else {
                        "flash.display.MovieClip".into()
                    }
                });
            let (qname, provided) = match &linkage {
                Some(c) => (c.clone(), has_source(c)),
                None if !scripts.is_empty()
                    || !ik.is_empty()
                    || !strs.is_empty()
                    || !components.is_empty()
                    || !none_acc =>
                {
                    let q = format!("{pkg}.{}_{}", class_stem(name), n + 1);
                    generated.insert(q.clone());
                    (q, false)
                }
                None => continue,
            };
            class_of.insert(name.clone(), qname.clone());
            classes.push((name.clone(), qname.clone()));
            if linkage.is_some() {
                // What the class has to extend (c1 to c6).
                let expected = match item.symbol_type() {
                    "button" => "flash.display.SimpleButton",
                    _ => "flash.display.MovieClip",
                };
                expected_bases.push((qname.clone(), expected.to_owned()));
            }
            if provided
                && scripts.is_empty()
                && ik.is_empty()
                && strs.is_empty()
                && components.is_empty()
                && none_acc
            {
                roots.push(qname);
                continue;
            }
            let short = qname.rsplit('.').next().unwrap_or(&qname).to_owned();
            timeline_classes.push(as3c::TimelineClass {
                qualified_name: qname,
                base_class: base,
                class_provided: provided,
                unit_id: short,
                stage_instances: Vec::new(),
                frame_scripts: scripts,
                ik_setups: ik,
                component_setups: components,
                string_setups: strs,
                locale_setup: String::new(),
                constructor_setup: String::new(),
                rsl_setup: String::new(),
                accessibility: acc,
            });
        }

        // The main timeline: its scenes one after another.
        let mut main_scripts = Vec::new();
        let mut offset = 0;
        for (i, t) in doc.scenes().enumerate() {
            let name = t.name.clone().unwrap_or_else(|| format!("Scene {}", i + 1));
            main_scripts.extend(frame_scripts(&TimelineRef::Scene(i), t, offset, &name));
            offset += t.frame_count();
        }
        // Runtime armatures on the main timeline: set up from its class's constructor.
        let scenes: Vec<(String, &Timeline)> = doc
            .scenes()
            .enumerate()
            .map(|(i, t)| {
                let name = t.name.clone().unwrap_or_else(|| format!("Scene {}", i + 1));
                (name, t)
            })
            .collect();
        let main_ik = ik_setups(&scenes, &lookup, &bitmap_classes);
        let main_components = component_setups(&doc, &scenes, &clip_names);
        // Strings replaced at runtime: the fields' set-ups and fl.lang.Locale's, from the main
        // timeline's class.
        let strings = strings_rt.clone();
        let main_strings = if strings.is_some() {
            string_setups(&scenes)
        } else {
            Vec::new()
        };
        let main_acc = accessibility_setups(&doc, &scenes, true);
        // Fonts as DefineFont4 are registered by the main timeline's class.
        let register: String = doc
            .dom
            .fonts
            .iter()
            .flat_map(|l| l.iter())
            .filter(|f| f.is_define_font4 == Some(true) && f.linkage_export_for_as == Some(true))
            .filter(|f| {
                let key = f.name.clone().map(crate::Key::Font);
                key.is_some_and(|k| self.ids.contains_key(&k))
            })
            .filter_map(|f| f.linkage_class_name.as_deref())
            .map(|c| format!("flash.text.Font.registerFont({c});\n"))
            .collect();
        let main_class = !main_scripts.is_empty()
            || !register.is_empty()
            || !main_ik.is_empty()
            || !main_components.is_empty()
            || strings.is_some()
            || main_acc != as3c::Accessibility::default();
        plug_order.extend(timeline_classes.iter().map(|t| t.qualified_name.clone()));
        plug_order.extend(roots.iter().cloned());
        // Linked symbols' in the library's order; those only scripts use come after the main
        // timeline's (d7).
        let library = crate::library_order(&doc);
        let placed_anywhere = crate::placed_symbols(&doc);
        let linked_at = |c: &String| {
            library.iter().position(|i| {
                i.linkage_export_for_as == Some(true) && i.linkage_class_name.as_ref() == Some(c)
            })
        };
        let mut sorted: Vec<String> = plug_order
            .iter()
            .filter(|c| linked_at(c).is_some())
            .cloned()
            .collect();
        sorted.sort_by_key(|c| linked_at(c));
        let mut sorted = sorted.into_iter();
        for c in plug_order.iter_mut().filter(|c| linked_at(c).is_some()) {
            *c = sorted.next().expect("as many");
        }
        let (late, early): (Vec<String>, Vec<String>) = plug_order.into_iter().partition(|c| {
            linked_at(c)
                .map(|i| library[i])
                .filter(|i| i.linkage_export_in_first_frame == Some(false))
                .is_some_and(|i| i.name.as_ref().is_none_or(|n| !placed_anywhere.contains(n)))
        });
        let mut plug_order = early;
        // Stage instances: each timeline's named instances (frames in order, layers top
        // first), typed by their symbol's class.
        let import_class = |sym: &str| {
            let item = &doc.symbols.get(self.symbols.get(sym)?)?.item;
            (item.linkage_import_for_rs == Some(true))
                .then(|| item.linkage_class_name.clone())
                .flatten()
                .filter(|c| !c.is_empty())
        };
        let instances = |tl: &Timeline| -> Vec<as3c::StageInstance> {
            let mut out: Vec<as3c::StageInstance> = Vec::new();
            let layers: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
            // With the name of the graphic it is in.
            let mut keyed: Vec<(u32, usize, &PageElement, String)> = Vec::new();
            for (li, l) in layers.iter().enumerate() {
                for f in l.frames.iter().flat_map(|x| x.iter()) {
                    // Groups' members too.
                    // And 3D clips in graphics, which are placed here.
                    let at = f.index.unwrap_or(0);
                    // What is in groups first, in its order (b1 and d8), then the frame's own, the
                    // topmost first (v1).
                    let own: Vec<&PageElement> = (f.elements.iter().flat_map(|l| l.iter()))
                        .filter(|e| !matches!(e, PageElement::Group(_)))
                        .collect();
                    let mut all = crate::parts(f);
                    all.truncate(all.len() - own.len());
                    all.extend(own.into_iter().rev());
                    for e in all {
                        keyed.push((at, li, e, String::new()));
                        let inside = crate::three_d::in_graphics(&doc, &self.symbols, e);
                        keyed.extend(inside.into_iter().map(|(e, name)| (at, li, e, name)));
                    }
                }
            }
            // And the runtime armatures' in graphics.
            let lookup =
                |n: &str| timeline_in(&doc, &self.symbols, &TimelineRef::Symbol(n.to_owned()));
            for h in crate::ik_runtime::held(tl, &lookup) {
                let own = (layers[h.at].frames.iter().flat_map(|x| x.iter()))
                    .any(|f| std::ptr::eq(f, h.frame));
                if !own {
                    let at = h.first();
                    keyed.extend(
                        crate::parts(h.frame)
                            .into_iter()
                            .map(|e| (at, h.at, e, String::new())),
                    );
                }
            }
            keyed.sort_by_key(|k| (k.0, k.1));
            for (_, _, e, inside) in keyed {
                let (name, ty) = match e {
                    PageElement::SymbolInstance(i) => {
                        let name = Some(inside).filter(|n| !n.is_empty()).or(i.name.clone());
                        let Some(n) = name.filter(|n| !n.is_empty()) else {
                            continue;
                        };
                        let sym = i.library_item_name.clone().unwrap_or_default();
                        let ty = match i.symbol_type.as_deref() {
                            _ if i.is_compiled_clip() && as3_clips.contains_key(&sym) => {
                                as3_clips[&sym].clone()
                            }
                            Some("graphic") => continue,
                            // Imported: by its class, which isn't known.
                            _ if import_class(&sym).is_some() => {
                                import_class(&sym).unwrap_or_default()
                            }
                            Some("button") => class_of
                                .get(&sym)
                                .cloned()
                                .unwrap_or_else(|| "flash.display.SimpleButton".into()),
                            _ => class_of
                                .get(&sym)
                                .filter(|c| !generated.contains(*c))
                                .cloned()
                                .unwrap_or_else(|| "flash.display.MovieClip".into()),
                        };
                        (n, ty)
                    }
                    PageElement::Text(t) if t.kind != "DOMStaticText" => {
                        let Some(n) = t.name.clone().filter(|n| !n.is_empty()) else {
                            continue;
                        };
                        (n, "flash.text.TextField".to_owned())
                    }
                    // Embedded video (e1).
                    PageElement::Video(v) => {
                        let Some(n) = v.name.clone().filter(|n| !n.is_empty()) else {
                            continue;
                        };
                        (n, "flash.media.Video".to_owned())
                    }
                    _ => continue,
                };
                if !out.iter().any(|s| s.name == name) {
                    out.push(as3c::StageInstance {
                        name,
                        type_qname: ty,
                    });
                }
            }
            out
        };
        let doc_class = s.as3.document_class.trim().to_owned();
        let root_class = if !doc_class.is_empty() && !has_source(&doc_class) {
            // Not found: one is made, as the settings' dialog says.
            Some((doc_class.clone(), true, false))
        } else if !doc_class.is_empty() {
            expected_bases.push((doc_class.clone(), "flash.display.MovieClip".to_owned()));
            // Its stage instances are declared without any script on the timeline too.
            let main_class =
                main_class || s.as3.auto_declare && doc.scenes().any(|t| !instances(t).is_empty());
            if !main_class {
                roots.insert(0, doc_class.clone());
                plug_order.insert(0, doc_class.clone());
            }
            Some((doc_class.clone(), main_class, true))
        } else if main_class {
            Some((format!("{pkg}.MainTimeline"), true, false))
        } else {
            None
        };
        // The compiled clips' classes that no placed instance's type brings (FLVPlayback's
        // `fl.video.Icon`) are roots, resolved from the clips' SWCs, so every class SymbolClass
        // names is linked. (legacy 5.5's IDE hands its compiler the FLA's own SWCs as a "hash"
        // group, `swcHashKeys`, which as3c doesn't model: it links Icon last and orders the classes
        // otherwise.)
        // Placed: on a scene, where the instance's declaration brings the class. A clip used only
        // inside symbols (the UI components' ComponentShim) is a root.
        let on_scenes: std::collections::HashSet<&String> = doc
            .scenes()
            .flat_map(|t| t.layers.iter().flat_map(|l| l.iter()))
            .flat_map(|l| l.frames.iter().flat_map(|f| f.iter()))
            .flat_map(|f| f.elements.iter().flat_map(|e| e.iter()))
            .filter_map(|e| match e {
                PageElement::SymbolInstance(i) if i.is_compiled_clip() => {
                    i.library_item_name.as_ref()
                }
                _ => None,
            })
            .collect();
        let placed: std::collections::HashSet<&String> = as3_clips
            .iter()
            .filter(|(n, _)| on_scenes.contains(n))
            .map(|(_, c)| c)
            .collect();
        for (_, c) in &self.as3_clip_classes {
            if !placed.contains(c) && !roots.contains(c) {
                roots.push(c.clone());
            }
        }
        // The bitmaps' classes: compiled, a BitmapData with the bitmap's own size and pixels
        // (legacy 5.5's: `super(w, h)`).
        let mut units = Vec::new();
        // (The last one's goes in front.)
        for (_, class, ..) in bitmap_units.iter().rev() {
            if !roots.contains(class) {
                roots.insert(0, class.clone());
            }
        }
        for (_, class, provided, base) in &bitmap_units {
            if *provided {
                continue;
            }
            let (package, short) = class.rsplit_once('.').unwrap_or(("", class));
            // Exported ones: its size as the constructor's defaults (a9).
            let dynamic = if base.is_some() { "dynamic " } else { "" };
            let (base, w, h) = match base {
                Some((b, w, h)) => (b.as_str(), *w, *h),
                None => ("flash.display.BitmapData", 0, 0),
            };
            let (import, base) = import_of(base);
            units.push(as3c::SourceUnit {
                unit_id: short.to_owned(),
                qualified_name: class.clone(),
                text: format!(
                    "package {package}\n{{\n{import}public {dynamic}class {short} extends {base}\n{{\npublic function {short}(w:int = {w}, h:int = {h})\n{{\nsuper(w, h);\n}}\n}}\n}}\n"
                ),
            });
        }
        // Sounds' and fonts' classes: empty ones, of their base class, for those published.
        let mut linked: Vec<(crate::Key, String)> = Vec::new();
        let media = doc.dom.media.iter().flat_map(|l| l.iter());
        let sounds = media
            .filter(|m| m.kind == "DOMSoundItem")
            .map(|m| (m, "flash.media.Sound"));
        let fonts = doc.dom.fonts.iter().flat_map(|l| l.iter());
        for (m, base) in sounds.chain(fonts.map(|m| (m, "flash.text.Font"))) {
            let (Some(name), Some(class)) = (
                m.name.clone(),
                m.linkage_class_name.clone().filter(|c| !c.is_empty()),
            ) else {
                continue;
            };
            let key = if base == "flash.text.Font" {
                crate::Key::Font(name)
            } else {
                crate::Key::Sound(name)
            };
            if m.linkage_export_for_as != Some(true) || !self.ids.contains_key(&key) {
                continue;
            }
            if !has_source(&class) {
                let (package, short) = class.rsplit_once('.').unwrap_or(("", &class));
                let base = m
                    .linkage_base_class
                    .as_deref()
                    .filter(|b| !b.is_empty())
                    .unwrap_or(base);
                let (import, base) = import_of(base);
                units.push(as3c::SourceUnit {
                    unit_id: short.to_owned(),
                    qualified_name: class.clone(),
                    text: format!(
                        "package {package}\n{{\n{import}public dynamic class {short} extends {base}\n{{\n}}\n}}\n"
                    ),
                });
            }
            linked.push((key, class));
        }
        // Fonts' classes, bitmaps', then sounds', each in the library's order (d1).
        for font in [false, true] {
            let of_kind = |k: &crate::Key| matches!(k, crate::Key::Font(_)) == font;
            let before = roots.clone();
            let at = if font {
                0
            } else {
                bitmap_units.len().min(roots.len())
            };
            let new = linked
                .iter()
                .filter(|(k, c)| of_kind(k) && !before.contains(c))
                .map(|(_, c)| c.clone());
            roots.splice(at..at, new);
        }
        if let Some((_, (class, _))) = &asm_class
            && !roots.contains(class)
        {
            roots.push(class.clone());
        }
        if timeline_classes.is_empty() && roots.is_empty() && root_class.is_none() {
            return None;
        }

        for tc in &mut timeline_classes {
            if let Some((sym, _)) = classes.iter().find(|(_, c)| *c == tc.qualified_name)
                && let Some(t) = timeline_in(&doc, &self.symbols, &TimelineRef::Symbol(sym.clone()))
            {
                tc.stage_instances = instances(t);
            }
        }
        if let Some((qname, timeline, provided)) = &root_class
            && *timeline
        {
            let mut inst = Vec::new();
            for t in doc.scenes() {
                for i in instances(t) {
                    if !inst.iter().any(|x: &as3c::StageInstance| x.name == i.name) {
                        inst.push(i);
                    }
                }
            }
            // The main timeline's class comes first when it has no frame scripts, only generated
            // set-ups, else after the symbols'.
            let main_first = main_scripts.is_empty();
            let main_tc = as3c::TimelineClass {
                qualified_name: qname.clone(),
                base_class: "flash.display.MovieClip".into(),
                class_provided: *provided,
                unit_id: qname.rsplit('.').next().unwrap_or(qname).to_owned(),
                stage_instances: inst,
                frame_scripts: main_scripts,
                ik_setups: main_ik,
                component_setups: main_components,
                string_setups: main_strings,
                locale_setup: strings
                    .as_ref()
                    .map(ide_command::strings::Runtime::as3_setup)
                    .unwrap_or_default(),
                constructor_setup: register,
                rsl_setup: String::new(),
                accessibility: main_acc,
            };
            if main_first {
                plug_order.insert(0, main_tc.qualified_name.clone());
                timeline_classes.insert(0, main_tc);
            } else {
                plug_order.push(main_tc.qualified_name.clone());
                timeline_classes.push(main_tc);
            }
        }

        // The request.
        let target = target(&s.external_player, s.version);
        // Legacy 5.5's own playerglobal.swc when its "ActionScript 3.0" folder has one for the
        // target, otherwise SplashCraft's (crates/playerglobal), served from memory.
        let legacy_swc = config
            .as_ref()
            .map(|c| c.join(target.folder()).join(target.global_swc_name()))
            .filter(|p| fs.read(&p.to_string_lossy()).is_some());
        // The compiled clips' SWCs, from the document (their classes are linked).
        let mut clip_swcs = as3c::MemoryFs::new();
        let mut clip_libs = Vec::new();
        // SplashCraft's fl.lang.Locale (crates/aslibs/lang), linked when strings are replaced
        // at runtime.
        if strings.is_some()
            && let Some(b) = aslibs::swc("lang.swc")
        {
            let path = format!("{BUILTIN}/lang/lang.swc");
            clip_swcs.insert(&path, b.to_vec());
            clip_libs.push(path);
        }
        for (href, data) in &self.as3_swcs {
            let path = format!("{BUILTIN}/clips/{href}");
            clip_swcs.insert(&path, data.clone());
            clip_libs.push(path);
        }
        let fs: Arc<dyn as3c::SourceProvider> = Arc::new(as3c::Layered::new(vec![
            fs,
            Arc::new(builtin_files(&builtin_app_config)),
            Arc::new(clip_swcs),
        ]));
        let global_swc = match legacy_swc {
            Some(p) => p.to_string_lossy().into_owned(),
            None => format!(
                "{builtin_app_config}/ActionScript 3.0/{}/{}",
                target.folder(),
                target.global_swc_name()
            ),
        };
        // Library path entries by linkage. Runtime shared libraries are external when legacy 5.5's
        // own folder is there for the wrapping preloader (its flash.swc and loading animation),
        // otherwise linked into the movie.
        let animation = (s.as3.rsl_preloader_method == "wrap"
            && !self.opts.link_rsls
            && app_config.is_some()
            && !s.as3.rsl_preloader_swf.is_empty())
        .then(|| fs.read(&expand(&s.as3.rsl_preloader_swf)))
        .flatten();
        // The "event" method (the dialog's custom preloader loop): no wrapper; the root class loads
        // the RSLs itself.
        let event =
            s.as3.rsl_preloader_method == "event" && !self.opts.link_rsls && app_config.is_some();
        let mut library_paths = clip_libs;
        let mut external_library_paths: Vec<String> = global
            .external_library_paths
            .iter()
            .map(|p| expand(p))
            .collect();
        let mut rsl_libs: Vec<crate::rsl::RslLibrary> = Vec::new();
        // The libraries the settings preload with the wrapping preloader, whether or not this build
        // wraps (Test Movie links them in): legacy 5.5 warns that the movie won't stream.
        let wrap_planned = s.as3.rsl_preloader_method == "wrap"
            && app_config.is_some()
            && !s.as3.rsl_preloader_swf.is_empty();
        let mut planned: Vec<(crate::rsl::RslLibrary, Option<String>)> = Vec::new();
        for l in &s.as3.libraries {
            let path = expand(&l.path);
            if wrap_planned
                && l.linkage == crate::Linkage::Rsl
                && let Some(Ok(r)) = fs
                    .read(&path)
                    .map(|d| crate::rsl::RslLibrary::read(&path, &d, l.rsl_urls.clone()))
            {
                planned.push((r, l.feature.clone()));
            }
            match l.linkage {
                crate::Linkage::External => external_library_paths.push(path),
                crate::Linkage::Rsl if animation.is_some() || event => {
                    match fs
                        .read(&path)
                        .map(|d| crate::rsl::RslLibrary::read(&path, &d, l.rsl_urls.clone()))
                    {
                        Some(Ok(r)) => {
                            external_library_paths.push(path);
                            rsl_libs.push(r);
                        }
                        _ => library_paths.push(path),
                    }
                }
                _ => library_paths.push(path),
            }
        }
        library_paths.extend(global.library_paths.iter().map(|p| expand(p)));
        let fs = self.changed_modules(fs, &library_paths);
        plug_order.extend(late);
        let mut request = as3c::Request {
            target,
            global_swc,
            source_paths,
            library_paths,
            external_library_paths,
            swf_version: Some(s.version),
            strict: s.as3.strict,
            warnings: s.as3.warnings,
            debug: s.debugging || self.opts.assembly.as_ref().is_some_and(|a| a.listing),
            omit_trace: s.omit_trace,
            roots,
            timeline_classes,
            declare_stage_instances: s.as3.auto_declare,
            timeline_folder: format!("{fla_dir}/"),
            merge_abc: !self.separate_abc,
            // Publishing a SWC too: one DoABC per script, named for it.
            swc_export: s.swc_format && !self.separate_abc,
            plug_order,
            expected_bases,
            // Classes exported in a later frame: the loader frame's classes: the root's and those
            // of the symbols on stage before it.
            loader_frame: (s.as3.export_frame > 1)
                .then(|| root_class.as_ref().map(|r| r.0.clone()))
                .flatten()
                .map(|root| as3c::LoaderFrame {
                    root,
                    on_stage: classes
                        .iter()
                        .filter(|(sym, _)| {
                            self.ids
                                .get(&crate::Key::Symbol(sym.clone()))
                                .and_then(|id| defined.get(id))
                                .is_some_and(|&f| f < s.as3.export_frame)
                        })
                        .map(|(_, c)| c.clone())
                        .collect(),
                }),
            units,
            dialect: if s.as3.ecmascript {
                as3c::Dialect::Ecmascript
            } else {
                as3c::Dialect::As3
            },
            ..Default::default()
        };
        // Config constants (`NAMESPACE::NAME`; other names are skipped).
        if let Some(c) = &s.as3.config {
            request.config = c
                .iter()
                .filter_map(|(n, v)| {
                    let (ns, name) = n.split_once("::")?;
                    Some(as3c::ConfigConstant {
                        namespace: ns.trim().to_owned(),
                        name: name.trim().to_owned(),
                        value: v.clone(),
                    })
                })
                .collect();
        }
        // Compile to Assembly: each timeline's class and frame scripts.
        if self.opts.assembly.is_some() {
            for tc in &request.timeline_classes {
                let symbol = (classes.iter())
                    .find(|(_, c)| *c == tc.qualified_name)
                    .map(|(sym, _)| sym.clone());
                let main = root_class
                    .as_ref()
                    .is_some_and(|r| r.0 == tc.qualified_name);
                if symbol.is_none() && !main {
                    continue;
                }
                self.asm.as3.push(crate::assembly::As3Timeline {
                    symbol: if main { None } else { symbol },
                    class: tc.qualified_name.clone(),
                    frames: (tc.frame_scripts.iter())
                        .map(|f| (f.frame_index, f.source.clone()))
                        .collect(),
                });
            }
        }
        let mut reply = as3c::compile(&request, fs.clone());
        if reply.needs_flex_sdk {
            // `[Embed]` needs Flex's mx.core classes: legacy 5.5 offers to add
            // `$(FlexSDK)/frameworks/libs/flex.swc` (its Flex 4.0) and compiles again.
            let flex = if global.flex_sdk.trim().is_empty() {
                expand(FLEX_SWC)
            } else {
                expand(&format!(
                    "{}/frameworks/libs/flex.swc",
                    global.flex_sdk.trim().trim_end_matches(['/', '\\'])
                ))
            };
            let flex = if fs.read(&flex).is_some() {
                flex
            } else {
                format!(
                    "{builtin_app_config}/{}",
                    &FLEX_SWC["$(AppConfig)/".len()..]
                )
            };
            self.note(
                false,
                "",
                format!(
                    "[Embed] needs Flex's mx.core classes: {flex} is added to the library path."
                ),
            );
            request.library_paths.push(flex);
            reply = as3c::compile(&request, fs.clone());
        }
        // The movie uses a runtime shared library: its root class gets `__rslLoaders`, and the
        // movie is wrapped in the preloader (legacy 5.5's generateRSLPreloaderPlugs).
        let used: Vec<&crate::rsl::RslLibrary> = if reply.has_errors() {
            Vec::new()
        } else {
            rsl_libs
                .iter()
                .filter(|l| l.used_by(&reply.abc_blocks))
                .collect()
        };
        if !reply.has_errors() {
            self.rsl_preloaded = planned
                .iter()
                .filter(|(l, _)| l.used_by(&reply.abc_blocks))
                .map(|(l, f)| {
                    (
                        crate::rsl::rsl_file_name(&l.swc, &l.urls),
                        f.as_deref().map(crate::rsl::feature_label),
                    )
                })
                .collect();
        }
        if event
            && !used.is_empty()
            && let Some((root, _, provided)) = &root_class
        {
            // A document class without frame scripts gets the code too.
            if *provided
                && !request
                    .timeline_classes
                    .iter()
                    .any(|t| &t.qualified_name == root)
            {
                request.roots.retain(|r| r != root);
                request.timeline_classes.push(as3c::TimelineClass {
                    qualified_name: root.clone(),
                    base_class: "flash.display.MovieClip".into(),
                    class_provided: true,
                    unit_id: root.rsplit('.').next().unwrap_or(root).to_owned(),
                    ..Default::default()
                });
            }
            let tc = request
                .timeline_classes
                .iter_mut()
                .find(|t| &t.qualified_name == root)?;
            tc.rsl_setup = crate::rsl::in_class_preloader(&used);
            reply = as3c::compile(&request, fs.clone());
            if !reply.has_errors() {
                self.copy_rsl_files(&used, config.as_ref(), &fs);
            }
        }
        if let (false, Some((root, timeline, _)), Some(animation)) =
            (used.is_empty(), &root_class, animation)
        {
            if *timeline && let Some(tc) = request.timeline_classes.last_mut() {
                tc.stage_instances.push(as3c::StageInstance {
                    name: "__rslLoaders".into(),
                    type_qname: "Object".into(),
                });
                reply = as3c::compile(&request, fs.clone());
            }
            if !reply.has_errors() {
                match crate::rsl::compile_preloader(
                    &request,
                    root,
                    &used,
                    &format!("{fla_dir}/"),
                    fs.clone(),
                ) {
                    Ok(pre) => {
                        self.rsl_wrap = Some((pre, animation));
                        // RSL files named by relative URLs go next to the movie.
                        self.copy_rsl_files(&used, config.as_ref(), &fs);
                    }
                    Err(diags) => {
                        for d in diags.iter().filter(|d| d.severity == as3c::Severity::Error) {
                            self.note(true, "RSL preloader", format!("{}: {}", d.code, d.message));
                        }
                        return None;
                    }
                }
            }
        }
        for d in &reply.diagnostics {
            let error = d.severity == as3c::Severity::Error;
            let (unit, place) = match d.unit_id.split_once('\0') {
                Some((unit, n)) => (unit, n.parse::<usize>().ok()),
                None => (d.unit_id.as_str(), None),
            };
            let source = match place {
                Some(n) => places.borrow().get(n).cloned(),
                None => Source::file(unit),
            };
            // A warning's text begins "Warning: ".
            self.messages.push(Message {
                error,
                // What the main timeline's own class declares is the scene's.
                location: if unit == "MainTimeline" {
                    doc.scenes()
                        .next()
                        .and_then(|t| t.name.clone())
                        .unwrap_or_default()
                } else {
                    format!("{unit}, Line {}", d.line)
                },
                text: format!(
                    "{}{}: {}",
                    if error { "" } else { "Warning: " },
                    d.code,
                    d.message
                ),
                source,
                line: (d.line > 0).then_some(d.line),
            });
        }
        if reply.has_errors() {
            return None;
        }

        // The [Embed] assets' define tags (ids in the order as3c reports them), then DoABC,
        // then SymbolClass: the asset classes last first, the symbols' classes last met first,
        // then the root.
        let mut tags = Vec::new();
        let mut embedded: Vec<(u16, String)> = Vec::new();
        for a in &reply.embeds {
            let data = a.source.as_deref().and_then(|p| fs.read(p));
            let Some(data) = data else {
                self.note(
                    true,
                    a.unit_id.clone(),
                    format!(
                        "[Embed] source not found: {}",
                        a.source.as_deref().unwrap_or("?")
                    ),
                );
                continue;
            };
            let r = {
                let mut alloc = || self.alloc();
                crate::embed::define_tags(a, &data, &mut alloc)
            };
            match r {
                Ok((t, id)) => {
                    tags.extend(t);
                    embedded.push((id, a.class_name.clone()));
                }
                Err(e) => self.note(
                    false,
                    a.unit_id.clone(),
                    format!("[Embed] {}: {e}", a.class_name),
                ),
            }
        }
        if request.swc_export {
            self.catalog_deps = reply
                .abc_blocks
                .iter()
                .map(|b| (b.name.clone(), b.catalog_deps.clone()))
                .collect();
        }
        // Classes exported in frame N > 1: the loader frame's block in frame 1, the rest in frame
        // N. Each SymbolClass entry goes in the frame its character was defined in (a symbol first
        // placed later: there; the root and what was defined before the timeline: frame 1), else
        // the export frame's.
        let n = s.as3.export_frame.max(1);
        type Run = (Vec<u8>, Vec<(u16, String)>); // tags, SymbolClass entries
        let mut frames: std::collections::BTreeMap<u32, Run> = Default::default();
        frames.entry(n).or_default().0.extend(tags);
        for b in &reply.abc_blocks {
            let mut body = u32::from(b.lazy_init).to_le_bytes().to_vec();
            body.extend(b.name.as_bytes());
            body.push(0);
            body.extend(&b.bytes);
            let at = if b.loader_frame { 1 } else { n };
            frames
                .entry(at)
                .or_default()
                .0
                .extend(crate::short_or_long(82, &body));
        }
        let mut entries: Vec<(u16, String)> = embedded.into_iter().rev().collect();
        // The library's classes, before the root's.
        // The last character first.
        let mut own: Vec<(u16, String)> = Vec::new();
        for (item, class, ..) in &bitmap_units {
            if let Some(&id) = self.ids.get(&crate::Key::Bitmap(item.clone())) {
                own.push((id, class.clone()));
            }
        }
        for (key, class) in &linked {
            if let Some(&id) = self.ids.get(key) {
                own.push((id, class.clone()));
            }
        }
        for (sym, class) in classes.iter().rev() {
            if let Some(&id) = self.ids.get(&crate::Key::Symbol(sym.clone())) {
                own.push((id, class.clone()));
            }
        }
        own.sort_by_key(|(id, _)| std::cmp::Reverse(*id));
        entries.extend(own);
        // The compiled clips' classes, as they were written.
        entries.extend(self.as3_clip_classes.iter().cloned());
        if let Some((qname, _, _)) = &root_class {
            entries.push((0, qname.clone()));
        }
        for (id, class) in entries {
            let at = match defined.get(&id) {
                _ if id == 0 => 1,
                Some(&f) if f != n => f,
                _ => n,
            };
            frames.entry(at).or_default().1.push((id, class));
        }
        let frames = frames
            .into_iter()
            .rev()
            .map(|(f, (mut tags, entries))| {
                if !entries.is_empty() {
                    let mut body = (entries.len() as u16).to_le_bytes().to_vec();
                    for (id, c) in &entries {
                        body.extend(id.to_le_bytes());
                        body.extend(c.as_bytes());
                        body.push(0);
                    }
                    tags.extend(crate::short_or_long(76, &body));
                }
                (f, tags)
            })
            .filter(|(_, t)| !t.is_empty())
            .collect();
        Some(As3Output { frames })
    }
}

/// The main timeline frame (1-based) each character is defined in, from its define tag.
pub(crate) fn defined_frames(tags: &[u8]) -> std::collections::HashMap<u16, u32> {
    const DEFINES: &[u16] = &[
        2, 6, 7, 10, 11, 14, 20, 21, 22, 32, 33, 34, 35, 36, 37, 39, 46, 48, 60, 75, 83, 84, 87,
        90, 91,
    ];
    let mut out = std::collections::HashMap::new();
    let mut i = 0;
    let mut frame = 1;
    while i + 2 <= tags.len() {
        let cl = u16::from_le_bytes([tags[i], tags[i + 1]]);
        let (code, mut len, mut h) = (cl >> 6, (cl & 63) as usize, 2);
        if len == 63 && i + 6 <= tags.len() {
            len = u32::from_le_bytes(tags[i + 2..i + 6].try_into().unwrap_or([0; 4])) as usize;
            h = 6;
        }
        if code == 1 {
            frame += 1;
        } else if DEFINES.contains(&code) && len >= 2 && i + h + 2 <= tags.len() {
            let id = u16::from_le_bytes([tags[i + h], tags[i + h + 1]]);
            out.entry(id).or_insert(frame);
        }
        i += h + len;
    }
    out
}

/// The byte offset of the `n`th (1-based) ShowFrame tag in a run of tags, or the end.
pub(crate) fn nth_show_frame(tags: &[u8], n: u32) -> usize {
    let mut i = 0;
    let mut seen = 0;
    while i + 2 <= tags.len() {
        let cl = u16::from_le_bytes([tags[i], tags[i + 1]]);
        let (code, mut len, mut h) = (cl >> 6, (cl & 63) as usize, 2);
        if len == 63 && i + 6 <= tags.len() {
            len = u32::from_le_bytes(tags[i + 2..i + 6].try_into().unwrap_or([0; 4])) as usize;
            h = 6;
        }
        if code == 1 {
            seen += 1;
            if seen == n {
                return i;
            }
        }
        i += h + len;
    }
    tags.len()
}

/// Where SplashCraft's own SWCs appear to the compiler.
const BUILTIN: &str = "/splashcraft-builtin";

/// Legacy 5.5's flex.swc (its "Flex SDK path" is `$(AppConfig)/ActionScript 3.0/flex_sdk/4.0.0`).
const FLEX_SWC: &str = "$(AppConfig)/ActionScript 3.0/flex_sdk/4.0.0/frameworks/libs/flex.swc";

/// SplashCraft's own SWCs at legacy 5.5's paths under `root` (a stand-in for `$(AppConfig)`):
/// playerglobal.swc per player, TLF's textLayout.swc and Flex's flex.swc (crates/playerglobal,
/// crates/aslibs).
fn builtin_files(root: &str) -> as3c::MemoryFs {
    let mut mem = as3c::MemoryFs::new();
    for t in playerglobal::Target::ALL {
        mem.insert(
            &format!("{root}/ActionScript 3.0/{}/{}", t.folder(), t.file_name()),
            playerglobal::swc(t),
        );
    }
    for (path, file) in [
        (
            "ActionScript 3.0/libs/11.0/textLayout.swc",
            "textLayout.swc",
        ),
        (&FLEX_SWC["$(AppConfig)/".len()..], "flex.swc"),
        ("ActionScript 3.0/libs/ik.swc", "ik.swc"),
    ] {
        if let Some(b) = aslibs::swc(file) {
            mem.insert(&format!("{root}/{path}"), b);
        }
    }
    mem
}

/// The target a document's settings ask for: by its player's name, else by SWF version (players
/// later than 11.9 get 11.9, AIR later than 3.9 gets 3.9). AIR for Android and iOS are AIR.
impl Publisher<'_> {
    /// The files with the SWCs of WebAssembly modules (`ide_wasm`) that have changed since they
    /// were converted, converted again. The SWCs' own files stay as they are.
    fn changed_modules(
        &mut self,
        fs: Arc<dyn as3c::SourceProvider>,
        library_paths: &[String],
    ) -> Arc<dyn as3c::SourceProvider> {
        let mut new = as3c::MemoryFs::new();
        let mut any = false;
        for path in library_paths {
            if path.starts_with(BUILTIN) {
                continue;
            }
            // A SWC, or a folder of them.
            let path = path.trim_end_matches('/');
            let swcs = match fs.list_dir(path) {
                Some(names) => (names.iter())
                    .filter(|n| n.to_ascii_lowercase().ends_with(".swc"))
                    .map(|n| format!("{path}/{n}"))
                    .collect(),
                None => vec![path.to_owned()],
            };
            for swc in swcs {
                let Some(source) = fs.read(&swc).and_then(|b| ide_wasm::source_of(&b)) else {
                    continue;
                };
                let folder = swc.replace('\\', "/");
                let folder = folder.rsplit_once('/').map_or("", |(d, _)| d);
                let module = ide_command::source_path::resolve(&source.path, folder);
                let Some(again) = fs.read(&module).and_then(|wasm| source.again(&wasm)) else {
                    continue;
                };
                match again {
                    Ok(b) => {
                        new.insert(&swc, b);
                        any = true;
                    }
                    Err(e) => self.note(
                        true,
                        "",
                        format!("{module} has changed, and can't be converted again: {e}"),
                    ),
                }
            }
        }
        if any {
            Arc::new(as3c::Layered::new(vec![Arc::new(new), fs]))
        } else {
            fs
        }
    }
}

fn target(external: &str, version: u8) -> as3c::Target {
    use as3c::Target as T;
    let named = match external {
        "FlashPlayer10" | "FlashPlayer10.1" => Some(T::Fp10),
        "FlashPlayer11" => Some(T::Fp11_0),
        "FlashLite40" => Some(T::SwfLite4),
        "AdobeAIR2_5" => Some(T::Air2_5),
        "AdobeAIR2_6" => Some(T::Air2_6),
        _ => (external.strip_prefix("FlashPlayer")).and_then(|v| T::from_folder(&format!("FP{v}"))),
    };
    let air = ["AdobeAIR", "android", "PFI"];
    let air = air.iter().any(|p| external.starts_with(p));
    named.unwrap_or_else(|| {
        (T::ALL.into_iter())
            .filter(|t| *t != T::SwfLite4 && t.is_air() == air && t.swf_version() <= version)
            .max_by_key(|t| t.swf_version())
            .unwrap_or(if air { T::Air2_5 } else { T::Fp9 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        use as3c::Target as T;
        for (external, version, want) in [
            ("FlashPlayer9", 9, T::Fp9),
            ("", 9, T::Fp9),
            ("FlashPlayer10", 10, T::Fp10),
            ("FlashPlayer10.2", 11, T::Fp10_2),
            ("AdobeAIR2_6", 11, T::Air2_6),
            ("android_0", 11, T::Air2_6),
            ("PFI1_0", 11, T::Air2_6),
            ("android_13.0.0.83", 24, T::Air3_9),
            ("AdobeAIR3_2", 15, T::Air3_2),
            ("AdobeAIR2_7", 12, T::Air2_6),
            ("FlashPlayer10.3", 12, T::Fp10_3),
            ("FlashPlayer11.2", 15, T::Fp11_2),
            // CS6 files that kept another SWF version.
            ("FlashPlayer11.2", 10, T::Fp11_2),
            ("PFI1_0", 15, T::Air3_2),
            ("FlashPlayer11.9", 22, T::Fp11_9),
            ("FlashPlayer32.0", 43, T::Fp11_9),
            ("", 8, T::Fp9),
        ] {
            assert_eq!(target(external, version), want, "{external} {version}");
        }
    }

    fn layer(kind: Option<&str>, parent: Option<u32>) -> Layer {
        Layer {
            layer_type: kind.map(str::to_owned),
            parent_layer_index: parent,
            ..Default::default()
        }
    }

    /// as3c-m6-probes2 `layers`: A, M (mask), m1, m2, G (guide), g1 (guided), B compile as
    /// A m1 m2 M g1 B.
    #[test]
    fn mask_after_masked_guides_left_out() {
        let ls = vec![
            layer(None, None),
            layer(Some("mask"), None),
            layer(None, Some(1)),
            layer(None, Some(1)),
            layer(Some("guide"), None),
            layer(None, Some(4)),
            layer(None, None),
        ];
        assert_eq!(script_order(&ls), vec![0, 2, 3, 1, 5, 6]);
    }
}

/// The runtime armatures on a timeline (its scenes, in order) as the class sets them up: by first
/// frame, the lower layer first on the same frame (`s5`); from the constructor when each spans the
/// whole timeline, otherwise all from the frame handler with their spans (`s4`, `s6`). Scenes after
/// the first: frames counted within the scene (unprobed).
fn ik_setups<'d>(
    scenes: &[(String, &'d Timeline)],
    lookup: &dyn Fn(&str) -> Option<&'d Timeline>,
    bitmaps: &crate::ik_runtime::BitmapClasses,
) -> Vec<as3c::IkSetup> {
    let mut found = Vec::new();
    for (si, (name, t)) in scenes.iter().enumerate() {
        for h in crate::ik_runtime::held(t, lookup) {
            if let Some(a) = h.setup(name, bitmaps) {
                found.push((si, h.at, t.frame_count(), a));
            }
        }
    }
    found.sort_by_key(|(si, li, _, a)| (*si, a.index, std::cmp::Reverse(*li)));
    let whole = scenes.len() == 1
        && found
            .iter()
            .all(|(_, _, n, a)| a.index == 0 && a.duration >= *n);
    found
        .into_iter()
        .map(|(_, _, _, a)| as3c::IkSetup {
            frames: (!whole).then_some((a.index + 1, a.index + a.duration)),
            name: a.method,
            xml: a.xml,
            root_instance: a.root,
        })
        .collect()
}

/// An ActionScript 3.0 component parameter's value as source, as legacy 5.5 sets it in the timeline
/// class (FLVPlayback's 12 parameters): Booleans as Booleans, Numbers as numbers, a Color
/// (`#666666`) as its integer, everything else (List, String, Video Skin, Video Content Path) a
/// string, cue points as their flat array; Video Preview, no cue points, and empty Arrays and
/// Objects, aren't set.
pub(crate) fn as3_parameter_value(p: &crate::compiled_clip::Param) -> Option<String> {
    use crate::compiled_clip::{item, number, plain_number};
    let v = p.value.as_str();
    let list = |v: Vec<String>, ends: [&str; 2]| format!("{}{}{}", ends[0], v.join(", "), ends[1]);
    Some(match p.kind.as_str() {
        "Video Preview" => return None,
        "Video Cue Points" if v.is_empty() => return None,
        // The flat array legacy 5.5 sets.
        "Video Cue Points" => ide_command::cue_points::source(v),
        "Array" | "Object" | "Collection" | "List" if v.is_empty() => return None,
        // (v/*c3.swf, with the next ones.)
        "Array" => {
            let items = ide_command::component::array_items(v);
            list(items.iter().map(|x| item(x)).collect(), ["[", "]"])
        }
        "Object" => {
            let items = ide_command::component::object_items(v);
            let items = items
                .iter()
                .map(|(k, x)| format!("{}: {}", as3_quote(k), item(x)));
            list(items.collect(), ["{", "}"])
        }
        "Boolean" => (if v == "true" { "true" } else { "false" }).to_owned(),
        "Number" => plain_number(v).unwrap_or_else(|| "0".to_owned()),
        "Default" => item(v),
        "List" => number(v).unwrap_or_else(|| as3_quote(v)),
        "Color" => {
            let hex = v.trim_start_matches('#').trim_start_matches("0x");
            i64::from_str_radix(hex, 16).ok()?.to_string()
        }
        _ => as3_quote(v),
    })
}

/// The string set-ups of a timeline's text fields with string IDs (named by then), frames in order,
/// layers top first: `__setStr_<instance>_<scene>_<layer>_<frame>`
/// (`__setStr___id0__Scene1_Layer1_0`).
/// An ActionScript 3.0 string literal for accessibility values.
fn as3_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// What a symbol's generated class is called after, before its number: as [`setup_suffix`] cuts
/// it (`Out-er (1)` is `Out_1`; the same probe, t3).
fn class_stem(name: &str) -> String {
    let leaf = name.rsplit('/').next().unwrap_or(name);
    let cut: String = leaf
        .chars()
        .filter(|c| *c != ' ')
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    ident(&cut)
}

/// What follows `__setAcc_` and the like: the instance, scene, layer and frame. A function's name
/// ends where a character can't be in it, so legacy 5.5's does (layer "a-b": `…_a`).
fn setup_suffix(instance: &str, scene: &str, layer: &str, frame: u32) -> String {
    format!("{instance}_{scene}_{layer}_{frame}")
        .chars()
        .filter(|c| *c != ' ')
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

/// Set-ups of the same name get `_1`, `_2`, … (the same probe, t1 and t2).
fn number_repeated<'a>(names: impl Iterator<Item = &'a mut String>) {
    let mut seen = std::collections::HashSet::new();
    for n in names {
        if !seen.insert(n.clone()) {
            let new = (1..)
                .map(|k| format!("{n}_{k}"))
                .find(|m| !seen.contains(m))
                .unwrap_or_default();
            seen.insert(new.clone());
            *n = new;
        }
    }
}

/// An instance's accessibility set-up and tab index where found (scene, frame, layer).
type AccFound = (
    usize,
    u32,
    usize,
    Option<as3c::AccessibilitySetup>,
    Option<(String, String, u32)>,
);

/// The accessibility set-ups of a timeline's named movie clip, button, dynamic and input text
/// instances (frames in order, bottom layers first), as legacy 5.5 generates them:
/// `__setAcc_<instance>_<scene>_<layer>_<frame>` for one with settings (Not accessible as `silent`,
/// then name, description, shortcut, Children not accessible as `forceSimple`), `__setTab_…` for
/// one with a tab index. `root`: the document's settings (the main timeline only). A document that
/// isn't accessible gets none at all.
pub(crate) fn accessibility_setups(
    doc: &ide_model::Document,
    scenes: &[(String, &Timeline)],
    main: bool,
) -> as3c::Accessibility {
    let d = &doc.dom;
    if d.silent == Some(true) {
        return Default::default();
    }
    let mut acc = as3c::Accessibility::default();
    let mut found: Vec<AccFound> = Vec::new();
    for (si, (scene, t)) in scenes.iter().enumerate() {
        for (li, l) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
            let lname = l.name.clone().unwrap_or_default();
            for f in l.frames.iter().flat_map(|x| x.iter()) {
                let frame = f.index.unwrap_or(0);
                for e in crate::parts(f) {
                    let Some(a) = crate::as2::accessible(e) else {
                        continue;
                    };
                    let name = a.name.to_owned();
                    let suffix = setup_suffix(&name, scene, &lname, frame);
                    let props: Vec<(String, String)> = (a.props.iter())
                        .map(|(k, v)| {
                            let v = match v {
                                crate::as2::AccValue::Str(s) => as3_quote(s),
                                crate::as2::AccValue::True => "true".to_owned(),
                            };
                            ((*k).to_owned(), v)
                        })
                        .collect();
                    let setup = (!props.is_empty()).then(|| as3c::AccessibilitySetup {
                        name: format!("__setAcc_{suffix}"),
                        instance: name.clone(),
                        properties: props,
                    });
                    let tab = (a.tab).map(|t| (format!("__setTab_{suffix}"), name, t));
                    if setup.is_some() || tab.is_some() {
                        found.push((si, frame, li, setup, tab));
                    }
                }
            }
        }
    }
    // Bottom layers first.
    found.sort_by_key(|(s, f, l, _, _)| (*s, *f, std::cmp::Reverse(*l)));
    for (_, _, _, a, t) in found {
        acc.instances.extend(a);
        acc.tabs.extend(t);
    }
    number_repeated(acc.instances.iter_mut().map(|a| &mut a.name));
    number_repeated(acc.tabs.iter_mut().map(|t| &mut t.0));
    if main {
        for (k, v) in [("name", &d.acc_name), ("description", &d.description)] {
            if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
                acc.root.push((k.to_owned(), as3_quote(v)));
            }
        }
        if d.force_simple == Some(true) {
            acc.root.push(("forceSimple".into(), "true".into()));
        }
        if d.auto_labeling == Some(false) {
            acc.root.push(("noAutoLabeling".into(), "true".into()));
        }
    }
    acc
}

pub(crate) fn string_setups(scenes: &[(String, &Timeline)]) -> Vec<as3c::StringSetup> {
    let mut found: Vec<(usize, u32, usize, as3c::StringSetup)> = Vec::new();
    for (si, (scene, t)) in scenes.iter().enumerate() {
        for (li, l) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
            let lname = l.name.clone().unwrap_or_default();
            for f in l.frames.iter().flat_map(|x| x.iter()) {
                let frame = f.index.unwrap_or(0);
                for e in crate::parts(f) {
                    let PageElement::Text(t) = e else { continue };
                    if t.kind == "DOMStaticText" {
                        continue;
                    }
                    let (Some(name), Some(id)) = (
                        t.name.clone().filter(|n| !n.is_empty()),
                        t.localization_string_id.clone().filter(|i| !i.is_empty()),
                    ) else {
                        continue;
                    };
                    found.push((
                        si,
                        frame,
                        li,
                        as3c::StringSetup {
                            name: format!("__setStr_{}", setup_suffix(&name, scene, &lname, frame)),
                            instance: name,
                            id,
                        },
                    ));
                }
            }
        }
    }
    found.sort_by_key(|(s, f, l, _)| (*s, *f, *l));
    let mut found: Vec<_> = found.into_iter().map(|(_, _, _, c)| c).collect();
    number_repeated(found.iter_mut().map(|c| &mut c.name));
    found
}

/// A Collection parameter as the set-up builds it: each item's fields, a value that reads as a
/// number as a number (`1`), else a string (`"b"`).
fn collection_source(c: &ide_command::component::Collection) -> as3c::ComponentCollection {
    let value = |v: &str| {
        if !v.is_empty() && v.parse::<f64>().is_ok_and(f64::is_finite) && !v.contains(['e', 'E']) {
            v.to_owned()
        } else {
            as3_quote(v)
        }
    };
    as3c::ComponentCollection {
        class: c.class.clone(),
        item_class: c.item_class.clone(),
        items: c
            .items
            .iter()
            .map(|it| {
                c.fields
                    .iter()
                    .zip(it)
                    .map(|(f, v)| (f[0].clone(), value(v)))
                    .collect()
            })
            .collect(),
    }
}

/// The component set-ups of a timeline's ActionScript 3.0 compiled clip instances (`clips`:
/// their item names), frames in order, layers top first: `__setProp_<instance>_<scene>_<layer>_<frame>`
/// (spaces left out of the scene and layer names, the keyframe's 0-based index).
pub(crate) fn component_setups(
    doc: &ide_model::Document,
    scenes: &[(String, &Timeline)],
    clips: &std::collections::HashSet<String>,
) -> Vec<as3c::ComponentSetup> {
    let mut found: Vec<(usize, u32, usize, as3c::ComponentSetup)> = Vec::new();
    for (si, (scene, t)) in scenes.iter().enumerate() {
        for (li, l) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
            let lname = l.name.clone().unwrap_or_default();
            for f in l.frames.iter().flat_map(|x| x.iter()) {
                let frame = f.index.unwrap_or(0);
                for e in crate::parts(f) {
                    let PageElement::SymbolInstance(i) = e else {
                        continue;
                    };
                    let clip = i.is_compiled_clip()
                        && i.library_item_name
                            .as_ref()
                            .is_some_and(|n| clips.contains(n));
                    // An AS3 UI component: set up only when its parameters aren't its component's.
                    if !clip && !(i.is_component() && crate::component_params_changed(doc, i)) {
                        continue;
                    }
                    let Some(name) = i.name.clone().filter(|n| !n.is_empty()) else {
                        continue;
                    };
                    let text = i.extra.children.iter().find_map(|(_, n)| match n {
                        ide_xfl::xml::Node::Element(e) if e.name == "parametersAsXML" => {
                            Some(e.text())
                        }
                        _ => None,
                    });
                    let params = text
                        .map(|t| crate::compiled_clip::parameters(&t))
                        .unwrap_or_default();
                    let mut collections = Vec::new();
                    let properties = params
                        .iter()
                        .filter_map(|p| {
                            if p.kind == "Collection" {
                                let c = ide_command::component::Collection::parse(&p.value)?;
                                if c.items.is_empty() {
                                    return None;
                                }
                                collections.push((p.name.clone(), collection_source(&c)));
                                return Some((p.name.clone(), String::new()));
                            }
                            Some((p.name.clone(), as3_parameter_value(p)?))
                        })
                        .collect();
                    found.push((
                        si,
                        frame,
                        li,
                        as3c::ComponentSetup {
                            name: format!(
                                "__setProp_{}",
                                setup_suffix(&name, scene, &lname, frame)
                            ),
                            instance: name,
                            properties,
                            collections,
                        },
                    ));
                }
            }
        }
    }
    found.sort_by_key(|(s, f, l, _)| (*s, *f, *l));
    let mut found: Vec<_> = found.into_iter().map(|(_, _, _, c)| c).collect();
    number_repeated(found.iter_mut().map(|c| &mut c.name));
    found
}

#[cfg(test)]
mod value_tests {
    use super::as3_parameter_value;

    /// As legacy 5.5 wrote them (`00`: legacy 5.5 can't compile it).
    #[test]
    fn values_as_the_legacys() {
        for (v, item, number, list) in [
            ("010", "10", "10", "10"),
            ("0x10", "\"0x10\"", "0", "\"0x10\""),
            ("-5", "-5", "-5", "-5"),
            ("+5", "5", "5", "5"),
            ("007.5", "7.5", "7.5", "7.5"),
            ("08", "8", "8", "8"),
            ("-010", "-10", "-10", "-10"),
            ("5.", "5", "5", "5"),
            (" 5", "5", "5", "5"),
            ("00", "0", "0", "0"),
            ("true", "true", "0", "\"true\""),
            ("null", "\"null\"", "0", "\"null\""),
            ("NaN", "\"NaN\"", "0", "\"NaN\""),
            ("a\"b", "\"a\\\"b\"", "0", "\"a\\\"b\""),
        ] {
            let of = |kind: &str, value: &str| {
                as3_parameter_value(&crate::compiled_clip::Param {
                    name: "p".into(),
                    kind: kind.into(),
                    value: value.into(),
                })
                .unwrap()
            };
            assert_eq!(of("Array", &format!("{v},x")), format!("[{item}, \"x\"]"));
            let o = format!("{{\"a\": {item}, \"b\": \"x\"}}");
            assert_eq!(of("Object", &format!("a:{v},b:x")), o);
            assert_eq!(of("Number", v), number, "{v:?}");
            assert_eq!(of("Default", v), item, "{v:?}");
            assert_eq!(of("List", v), list, "{v:?}");
        }
    }
}
