//! The document made ready: one scene or symbol alone, hidden layers, components' names.

use crate::*;

/// Control ▸ Test Scene: `doc` with scene `scene` alone, and its movie's name, the document's
/// `stem` and the scene's ("two_Scene 2.swf").
pub fn scene_alone(doc: &Document, scene: usize, stem: &str) -> (Document, String) {
    let mut doc = doc.clone();
    let mut name = String::new();
    if let Some(l) = &mut doc.dom.timelines {
        let mut k = 0;
        l.items.retain(|it| {
            let ide_model::Item::Typed(t) = it else {
                return true;
            };
            let keep = k == scene;
            if keep {
                name = t.name.clone().unwrap_or_default();
            }
            k += 1;
            keep
        });
    }
    (doc, format!("{stem}_{name}.swf"))
}

/// Export SWF… (Library) and `symbolItem.exportSWF`: symbol `name`'s timeline published as a
/// movie of its own (the document's settings, its first scene's layers replaced by the
/// symbol's). `None` when it has no timeline.
pub fn symbol_swf(doc: &Document, name: &str, opts: &Options) -> Option<Published> {
    let tl = ide_command::library::symbol_item(doc, name).and_then(|it| it.timeline().cloned())?;
    let mut doc = doc.clone();
    if let Some(l) = &mut doc.dom.timelines {
        let mut first = true;
        l.items.retain(|it| {
            let keep = !matches!(it, ide_model::Item::Typed(_)) || first;
            if matches!(it, ide_model::Item::Typed(_)) {
                first = false;
            }
            keep
        });
        if let Some(ide_model::Item::Typed(t)) = l
            .items
            .iter_mut()
            .find(|i| matches!(i, ide_model::Item::Typed(_)))
        {
            t.layers = tl.layers.clone();
        }
    }
    Some(publish(Arc::new(doc), opts))
}

/// [`publish`]; with `separate_abc`, one DoABC per script (a SWC's `library.swf`).
/// The document with every hidden layer taken out of every timeline (Include hidden layers off):
/// legacy 5.5 then numbers depths as if they weren't there. Mask and folder parents are renumbered;
/// a layer whose parent went has none.
pub(crate) fn without_hidden_layers(doc: Arc<Document>) -> Arc<Document> {
    fn strip(tl: &mut ide_model::Timeline) {
        let Some(list) = tl.layers.as_mut() else {
            return;
        };
        let mut map: Vec<Option<u32>> = Vec::new();
        let mut next = 0u32;
        for it in &list.items {
            if let ide_model::Item::Typed(l) = it {
                if l.visible == Some(false) {
                    map.push(None);
                } else {
                    map.push(Some(next));
                    next += 1;
                }
            }
        }
        if map.iter().all(Option::is_some) {
            return;
        }
        list.items
            .retain(|it| !matches!(it, ide_model::Item::Typed(l) if l.visible == Some(false)));
        for l in list.iter_mut() {
            if let Some(p) = l.parent_layer_index {
                l.parent_layer_index = map.get(p as usize).copied().flatten();
            }
        }
    }
    let mut d = (*doc).clone();
    for tl in d.dom.timelines.iter_mut().flat_map(|l| l.iter_mut()) {
        strip(tl);
    }
    for f in d.symbols.values_mut() {
        for tl in f.item.timeline.iter_mut().flat_map(|l| l.iter_mut()) {
            strip(tl);
        }
    }
    Arc::new(d)
}

/// The document with the filter lists of each classic tween's two keyframes made alike
/// (`ide_tween::xfl::align_filters`).
pub(crate) fn with_tween_filters(doc: Arc<Document>) -> Arc<Document> {
    fn layers(
        tls: &mut Option<ide_model::node::List<Timeline>>,
    ) -> impl Iterator<Item = &mut Layer> {
        tls.iter_mut()
            .flat_map(|l| l.iter_mut())
            .flat_map(|t| t.layers.iter_mut())
            .flat_map(|l| l.iter_mut())
    }
    let mut d = (*doc).clone();
    let mut changed = false;
    for l in layers(&mut d.dom.timelines) {
        changed |= ide_tween::xfl::align_filters(l);
    }
    for s in d.symbols.values_mut() {
        for l in layers(&mut s.item.timeline) {
            changed |= ide_tween::xfl::align_filters(l);
        }
    }
    if changed { Arc::new(d) } else { doc }
}

/// A keyframe's elements, a group's members instead of the group: those of the groups first, then
/// its own. Legacy 5.5 sets up what is in groups (accessibility, strings, component parameters, 3D)
/// like the rest (`g_*`).
pub(crate) fn parts(f: &ide_model::Frame) -> Vec<&PageElement> {
    fn add<'a>(of: &'a ide_model::node::List<PageElement>, out: &mut Vec<&'a PageElement>) {
        let (groups, own): (Vec<_>, Vec<_>) =
            of.iter().partition(|e| matches!(e, PageElement::Group(_)));
        for g in groups {
            if let PageElement::Group(g) = g {
                g.members.iter().for_each(|l| add(l, out));
            }
        }
        out.extend(own);
    }
    let mut out = Vec::new();
    f.elements.iter().for_each(|l| add(l, &mut out));
    out
}

/// [`parts`], to change.
pub(crate) fn parts_mut(f: &mut ide_model::Frame) -> Vec<&mut PageElement> {
    fn add<'a>(of: &'a mut ide_model::node::List<PageElement>, out: &mut Vec<&'a mut PageElement>) {
        let (groups, own): (Vec<_>, Vec<_>) = of
            .iter_mut()
            .partition(|e| matches!(e, PageElement::Group(_)));
        for g in groups {
            if let PageElement::Group(g) = g {
                g.members.iter_mut().for_each(|l| add(l, out));
            }
        }
        out.extend(own);
    }
    let mut out = Vec::new();
    f.elements.iter_mut().for_each(|l| add(l, &mut out));
    out
}

/// Instances are what their own type says, as in legacy 5.5, not what their symbol is: a movie clip
/// used as a button gives a DefineButton2 of its first four frames, a button used as a movie clip a
/// clip that plays. Such instances get a copy of their symbol of the other type here, without its
/// linkage; the shapes are shared.
pub(crate) fn by_instance_type(doc: Arc<Document>) -> Arc<Document> {
    let types: HashMap<String, String> = doc
        .symbols
        .values()
        .filter_map(|s| Some((s.item.name.clone()?, s.item.symbol_type().to_owned())))
        .collect();
    // The symbol's type, the instance's.
    let odd = |i: &ide_model::element::SymbolInstance| -> Option<(String, bool)> {
        if i.is_compiled_clip() || i.is_component() {
            return None;
        }
        let name = i.library_item_name.clone()?;
        let (of, is) = (types.get(&name)?, i.symbol_type.as_deref());
        match (of.as_str(), is.unwrap_or("movie clip")) {
            ("button", "movie clip") => Some((name, false)),
            ("movie clip" | "graphic", "button") => Some((name, true)),
            _ => None,
        }
    };
    fn frames(
        tls: &mut Option<ide_model::node::List<Timeline>>,
    ) -> impl Iterator<Item = &mut ide_model::Frame> {
        tls.iter_mut()
            .flat_map(|l| l.iter_mut())
            .flat_map(|t| t.layers.iter_mut())
            .flat_map(|l| l.iter_mut())
            .flat_map(|l| l.frames.iter_mut())
            .flat_map(|l| l.iter_mut())
    }
    let mut d = (*doc).clone();
    let mut copies: BTreeMap<(String, bool), String> = BTreeMap::new();
    let mut redirect = |f: &mut ide_model::Frame| {
        for e in parts_mut(f) {
            if let PageElement::SymbolInstance(i) = e
                && let Some(key) = odd(i)
            {
                let next = copies.entry(key).or_insert_with_key(|(name, button)| {
                    let mut n = format!("{name} ({})", if *button { "button" } else { "clip" });
                    while types.contains_key(&n) {
                        n.push('\'');
                    }
                    n
                });
                i.library_item_name = Some(next.clone());
            }
        }
    };
    frames(&mut d.dom.timelines).for_each(&mut redirect);
    for s in d.symbols.values_mut() {
        frames(&mut s.item.timeline).for_each(&mut redirect);
    }
    if copies.is_empty() {
        return doc;
    }
    for ((name, button), copy) in copies {
        let Some((path, s)) = (d.symbols.iter())
            .find(|(_, s)| s.item.name.as_ref() == Some(&name))
            .map(|(p, s)| (p.clone(), s.clone()))
        else {
            continue;
        };
        let mut s = s;
        let it = &mut s.item;
        it.name = Some(copy.clone());
        it.symbol_type = button.then(|| "button".to_owned());
        it.linkage_export_for_as = None;
        it.linkage_export_for_rs = None;
        it.linkage_export_in_first_frame = None;
        it.linkage_identifier = None;
        it.linkage_class_name = None;
        it.linkage_base_class = None;
        d.symbols.insert(format!("{path}\u{0}{button}"), s);
    }
    Arc::new(d)
}

/// ActionScript 3.0 compiled clip instances without a name get legacy 5.5's `__id<n>_` (an unnamed
/// FLVPlayback is `__id0_`, in its placement and as the timeline class's variable), counted over
/// the scenes, then the symbols.
///
/// With strings replaced at runtime, text fields with a string ID are named the same way
/// (`__id0_`).
pub(crate) fn name_components(mut doc: Arc<Document>, strings: bool) -> Arc<Document> {
    let clips: HashSet<String> = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .filter(|m| m.kind == "DOMCompiledClipItem")
        .filter(|m| {
            m.extra
                .attrs
                .iter()
                .any(|(a, v)| a == "actionscriptVersion" && v == "3")
        })
        .filter_map(|m| m.name.clone())
        .collect();
    // 3D clips are named too: their frames' code finds them by name (legacy 5.5 names an unnamed
    // one `__id0_`).
    let unnamed = |i: &ide_model::element::SymbolInstance| {
        i.name.as_deref().is_none_or(str::is_empty)
            && ((i.is_compiled_clip()
                && i.library_item_name
                    .as_ref()
                    .is_some_and(|n| clips.contains(n)))
                || is_3d(i))
    };
    let mut refs: Vec<TimelineRef> = (0..doc.scenes().count()).map(TimelineRef::Scene).collect();
    let mut names: Vec<String> = doc
        .symbols
        .values()
        // (What components hold isn't counted.)
        .filter(|s| !s.item.is_component())
        .filter_map(|s| s.item.name.clone())
        .collect();
    names.sort();
    refs.extend(names.into_iter().map(TimelineRef::Symbol));
    // Unnamed AS3 UI components whose parameters were changed (they get named).
    let mut changed: HashSet<(usize, usize, usize, usize)> = HashSet::new();
    for (ri, r) in refs.iter().enumerate() {
        let Some(t) = doc.timeline(r) else { continue };
        for (li, l) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
            for (fi, f) in l.frames.iter().flat_map(|f| f.iter()).enumerate() {
                for (ei, e) in parts(f).into_iter().enumerate() {
                    if let PageElement::SymbolInstance(i) = e
                        && i.is_component()
                        && i.name.as_deref().is_none_or(str::is_empty)
                        && component_params_changed(&doc, i)
                    {
                        changed.insert((ri, li, fi, ei));
                    }
                }
            }
        }
    }
    let any = !changed.is_empty()
        || refs.iter().any(|r| {
            doc.timeline(r).is_some_and(|t| {
                t.layers.iter().flat_map(|l| l.iter()).any(|l| {
                    l.frames.iter().flat_map(|f| f.iter()).any(|f| {
                        parts(f).into_iter().any(|e| match e {
                            PageElement::SymbolInstance(i) => unnamed(i),
                            PageElement::Text(t) => strings && unnamed_text(t),
                            _ => false,
                        })
                    })
                })
            })
        });
    if !any {
        return doc;
    }
    let d = Arc::make_mut(&mut doc);
    let mut n = 0;
    for (ri, r) in refs.iter().enumerate() {
        let Some(t) = d.timeline_mut(r) else { continue };
        for (li, l) in t.layers.iter_mut().flat_map(|l| l.iter_mut()).enumerate() {
            for (fi, f) in l.frames.iter_mut().flat_map(|f| f.iter_mut()).enumerate() {
                for (ei, e) in parts_mut(f).into_iter().enumerate() {
                    match e {
                        PageElement::SymbolInstance(i) if unnamed(i) => {
                            i.name = Some(format!("__id{n}_"));
                            n += 1;
                        }
                        // An AS3 UI component: counted, named only when it's set up (the List
                        // `__id1_`, the ComboBox `__id3_`).
                        PageElement::SymbolInstance(i)
                            if i.is_component() && i.name.as_deref().is_none_or(str::is_empty) =>
                        {
                            if changed.contains(&(ri, li, fi, ei)) {
                                i.name = Some(format!("__id{n}_"));
                            }
                            n += 1;
                        }
                        PageElement::Text(t) if strings && unnamed_text(t) => {
                            t.name = Some(format!("__id{n}_"));
                            n += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    doc
}

/// Whether component instance `i`'s parameters aren't its component item's: legacy 5.5 names and
/// sets up only those (the List and ComboBox with items, not the six left as placed).
pub(crate) fn component_params_changed(
    doc: &Document,
    i: &ide_model::element::SymbolInstance,
) -> bool {
    let text = |extra: &ide_model::xmlmap::Extra| {
        extra.children.iter().find_map(|(_, n)| match n {
            ide_xfl::xml::Node::Element(e) if e.name == "parametersAsXML" => Some(e.text()),
            _ => None,
        })
    };
    let values = |t: Option<String>| -> Vec<(String, String)> {
        t.map(|t| compiled_clip::parameters(&t))
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.name, p.value))
            .collect()
    };
    let item = doc
        .symbols
        .values()
        .find(|s| s.item.name.is_some() && s.item.name == i.library_item_name);
    let Some(item) = item else { return false };
    values(text(&i.extra)) != values(text(&item.item.extra))
}

/// A dynamic or input text field with a string ID and no name (named for the Strings
/// panel's runtime replacement).
pub(crate) fn unnamed_text(t: &ide_model::element::Text) -> bool {
    t.kind != "DOMStaticText"
        && t.localization_string_id
            .as_deref()
            .is_some_and(|i| !i.is_empty())
        && t.name.as_deref().is_none_or(str::is_empty)
}

/// A 3D movie clip (its `matrix3D` set by the frame's code when published).
pub(crate) fn is_3d(i: &ide_model::element::SymbolInstance) -> bool {
    i.matrix_3d.is_some()
        && !i.is_compiled_clip()
        && i.symbol_type.as_deref().is_none_or(|t| t == "movie clip")
}
