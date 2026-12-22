//! ActionScript 1.0 and 2.0: its classes, accessibility and strings.

use crate::*;

/// as2c's folder in this workspace (`compilers/as2c`), used when `Options::as2c_home` is unset
/// and the folder exists (a development build).
pub(crate) const AS2C_HOME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../compilers/as2c");

/// Check Syntax: `text` parsed as ActionScript 3.0 or, for SWF `version`, 2.0 or 1.0, its
/// errors as the Compiler Errors panel shows publishing's (`place`: where the script is, as
/// `Scene 1, Layer 'actions', Frame 1` or `Scene=Scene 1, layer=actions, frame=1`).
/// `script`: the version of ActionScript, 1 to 3.
pub fn check_syntax(script: u32, version: u8, place: &str, text: &str) -> Vec<Message> {
    let found: Vec<(bool, Option<u32>, String)> = if script >= 3 {
        as3c::check_syntax(place, text)
            .into_iter()
            .map(|d| {
                let text = format!("{}: {}", d.code, d.message);
                (d.severity == as3c::Severity::Error, Some(d.line), text)
            })
            .collect()
    } else {
        as2c::check_syntax_for(text, place, version, script == 1)
            .into_iter()
            .map(|d| {
                let line = d.span.as_ref().map(|s| s.line as u32);
                (d.severity == as2c::Severity::Error, line, d.message)
            })
            .collect()
    };
    found
        .into_iter()
        .map(|(error, line, text)| Message {
            error,
            location: match line {
                Some(n) => format!("{place}, Line {n}"),
                None => place.to_owned(),
            },
            text,
            source: None,
            line,
        })
        .collect()
}

/// Whether Auto Format's `after` compiles if `before` does: a format that breaks a script
/// isn't applied.
pub fn still_compiles(as3: bool, before: &str, after: &str) -> bool {
    let fine = |s: &str| {
        !check_syntax(if as3 { 3 } else { 2 }, 8, "", s)
            .iter()
            .any(|m| m.error)
    };
    !fine(before) || fine(after)
}

/// [`check_syntax`] of the script `source` of `doc`, whose text is `text`.
pub fn check_script(doc: &Document, source: &Source, text: &str) -> Vec<Message> {
    let settings = crate::Settings::of(doc);
    let as3 = settings.as_version >= 3;
    let (t, layer, frame) = match source {
        Source::File(p) => return check_syntax(settings.as_version, settings.version, p, text),
        Source::Frame {
            timeline,
            layer,
            frame,
        } => (timeline, *layer, *frame),
        Source::Instance(p) => (&p.timeline, p.layer, p.first_frame(doc).unwrap_or(0)),
    };
    let lname = (doc.timeline(t))
        .and_then(|t| t.layers.as_ref()?.iter().nth(layer)?.name.clone())
        .unwrap_or_default();
    let name = match t {
        TimelineRef::Scene(i) => (doc.scenes().nth(*i))
            .and_then(|t| t.name.clone())
            .unwrap_or_default(),
        TimelineRef::Symbol(n) if as3 => format!("Symbol '{n}'"),
        TimelineRef::Symbol(n) => n.clone(),
    };
    let place = if as3 {
        format!("{name}, Layer '{lname}', Frame {}", frame + 1)
    } else {
        as2_place(t, &name, &lname, frame)
    };
    let mut found = check_syntax(settings.as_version, settings.version, &place, text);
    for m in &mut found {
        m.source = Some(source.clone());
    }
    found
}

/// An ActionScript 2.0 script's place as legacy 5.5 names it, its frame's for a button's or clip's
/// too.
pub fn as2_place(t: &TimelineRef, name: &str, layer: &str, frame: u32) -> String {
    let kind = match t {
        TimelineRef::Scene(_) => "Scene",
        TimelineRef::Symbol(_) => "Symbol",
    };
    format!("{kind}={name}, layer={layer}, frame={}", frame + 1)
}

/// The symbol instances among `list` and in its groups, each with its path.
fn instance_paths<'e>(
    list: &'e ide_model::node::List<PageElement>,
    at: &mut Vec<usize>,
    out: &mut Vec<(&'e ide_model::element::SymbolInstance, Vec<usize>)>,
) {
    for (n, it) in list.items.iter().enumerate() {
        let ide_model::Item::Typed(e) = it else {
            continue;
        };
        at.push(n);
        match e {
            PageElement::SymbolInstance(i) => out.push((i, at.clone())),
            PageElement::Group(g) => {
                if let Some(l) = &g.members {
                    instance_paths(l, at, out);
                }
            }
            _ => {}
        }
        at.pop();
    }
}

/// What accessibility says of a thing on the Stage ([`accessible`]).
pub(crate) struct Accessible<'a> {
    pub name: &'a str,
    pub props: Vec<(&'static str, AccValue<'a>)>,
    pub tab: Option<u32>,
}

/// The accessibility settings of a named movie clip, button, or (x2 to y3) dynamic or input text:
/// Not accessible as `silent`, name, description, shortcut, Children not accessible as
/// `forceSimple`; and its tab index.
pub(crate) fn accessible(e: &PageElement) -> Option<Accessible<'_>> {
    let (name, silent, texts, simple, tab) = match e {
        PageElement::SymbolInstance(i) if i.symbol_type.as_deref() != Some("graphic") => (
            &i.name,
            i.silent,
            [&i.acc_name, &i.description, &i.shortcut],
            i.force_simple,
            i.tab_index,
        ),
        PageElement::Text(t) if t.kind != "DOMStaticText" => (
            &t.name,
            t.silent,
            [&t.acc_name, &t.description, &t.shortcut],
            None,
            t.tab_index,
        ),
        _ => return None,
    };
    let name = name.as_deref().filter(|n| !n.is_empty())?;
    let mut props = Vec::new();
    if silent == Some(true) {
        props.push(("silent", AccValue::True));
    }
    for (k, v) in ["name", "description", "shortcut"].into_iter().zip(texts) {
        if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
            props.push((k, AccValue::Str(v)));
        }
    }
    if simple == Some(true) {
        props.push(("forceSimple", AccValue::True));
    }
    Some(Accessible {
        name,
        props,
        tab: tab.filter(|&n| n > 0),
    })
}

/// Where SplashCraft's own ActionScript 2.0 classes appear to the compiler.
pub(crate) const AS2_BUILTIN: &str = "/splashcraft-builtin/as2";

/// Compile to Assembly's script file, compiled as a frame's script is.
const ASM_UNIT: &str = "splashcraft-assembly-file";

/// An ActionScript 2.0 accessibility DoAction: `target._accProps = new Object()`, then each
/// property set (`target` a variable: the document's `_accProps` itself when `None`), with a
/// constant pool, as legacy 5.5 compiles it (`new Object()`'s argument count pushed as a double 0,
/// booleans as `true`).
pub(crate) fn acc_props_action(target: Option<&str>, props: &[(&str, AccValue)]) -> Vec<u8> {
    let mut pool: Vec<String> = Vec::new();
    let idx = |s: &str, pool: &mut Vec<String>| -> u8 {
        if let Some(i) = pool.iter().position(|p| p == s) {
            return i as u8;
        }
        pool.push(s.to_owned());
        (pool.len() - 1) as u8
    };
    let t = target.map(|t| idx(t, &mut pool));
    let acc = idx("_accProps", &mut pool);
    let obj = idx("Object", &mut pool);
    let mut code = Vec::new();
    let push = |code: &mut Vec<u8>, items: &[u8]| {
        code.push(0x96);
        code.extend((items.len() as u16).to_le_bytes());
        code.extend(items);
    };
    let new_object = {
        let mut v = vec![0x08, acc, 0x06];
        v.extend([0u8; 8]);
        v.extend([0x08, obj]);
        v
    };
    match t {
        None => {
            push(&mut code, &new_object);
            code.extend([0x40, 0x1d]);
        }
        Some(t) => {
            push(&mut code, &[0x08, t]);
            code.push(0x1c);
            push(&mut code, &new_object);
            code.extend([0x40, 0x4f]);
        }
    }
    for (k, v) in props {
        match t {
            None => {
                push(&mut code, &[0x08, acc]);
                code.push(0x1c);
            }
            Some(t) => {
                push(&mut code, &[0x08, t]);
                code.push(0x1c);
                push(&mut code, &[0x08, acc]);
                code.push(0x4e);
            }
        }
        let key = idx(k, &mut pool);
        let val = match v {
            AccValue::Str(s) => vec![0x08, idx(s, &mut pool)],
            AccValue::True => vec![0x05, 0x01],
        };
        let mut items = vec![0x08, key];
        items.extend(val);
        push(&mut code, &items);
        code.push(0x4f);
    }
    code.push(0x00);
    let mut out = vec![0x88];
    let strings: Vec<u8> = pool
        .iter()
        .flat_map(|s| s.bytes().chain(std::iter::once(0)))
        .collect();
    out.extend(((strings.len() + 2) as u16).to_le_bytes());
    out.extend((pool.len() as u16).to_le_bytes());
    out.extend(strings);
    out.extend(code);
    out
}

/// An accessibility property's value.
pub(crate) enum AccValue<'a> {
    Str(&'a str),
    True,
}

/// `instance.tabIndex = n;` as legacy 5.5 compiles it (no constant pool, the number an int).
pub(crate) fn tab_index_action(instance: &str, n: u32) -> Vec<u8> {
    let mut code = vec![0x96];
    code.extend(((instance.len() + 2) as u16).to_le_bytes());
    code.push(0x00);
    code.extend(instance.bytes());
    code.extend([0x00, 0x1c, 0x96]);
    code.extend(((b"tabIndex".len() + 2 + 5) as u16).to_le_bytes());
    code.push(0x00);
    code.extend(b"tabIndex");
    code.extend([0x00, 0x07]);
    code.extend(n.to_le_bytes());
    code.extend([0x4f, 0x00]);
    code
}

/// The ActionScript 2.0 accessibility DoActions of a timeline's `frame`: the document's settings
/// (`document`: the first scene's first frame), each named movie clip or button instance's whose
/// keyframe starts here (layers top first), then their tab indexes. A document that isn't
/// accessible gets only `_accProps.silent = true`, and the main timeline's instances only their tab
/// indexes (a symbol's keep theirs: accA2).
pub(crate) fn as2_accessibility(
    doc: &Document,
    layers: &[&Layer],
    frame: u32,
    main: bool,
    first_scene: bool,
) -> Vec<Vec<u8>> {
    let d = &doc.dom;
    let silent = main && d.silent == Some(true);
    let mut out = Vec::new();
    if first_scene && frame == 0 {
        let silent = d.silent == Some(true);
        let mut props: Vec<(&str, AccValue)> = Vec::new();
        if silent {
            props.push(("silent", AccValue::True));
        } else {
            for (k, v) in [("name", &d.acc_name), ("description", &d.description)] {
                if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
                    props.push((k, AccValue::Str(v)));
                }
            }
            if d.force_simple == Some(true) {
                props.push(("forceSimple", AccValue::True));
            }
            if d.auto_labeling == Some(false) {
                props.push(("noAutoLabeling", AccValue::True));
            }
        }
        if !props.is_empty() {
            out.push(acc_props_action(None, &props));
        }
    }
    let mut tabs = Vec::new();
    for l in layers {
        let Some(f) = l
            .frames
            .iter()
            .flat_map(|x| x.iter())
            .find(|f| f.index.unwrap_or(0) == frame)
        else {
            continue;
        };
        for e in parts(f) {
            let Some(a) = accessible(e) else { continue };
            if !silent && !a.props.is_empty() {
                out.push(acc_props_action(Some(a.name), &a.props));
            }
            tabs.extend(a.tab.map(|n| tab_index_action(a.name, n)));
        }
    }
    out.extend(tabs);
    out
}

/// The Strings panel's runtime replacement, when the document has it.
pub(crate) fn strings_runtime(
    doc: &Document,
    opts: &Options,
) -> Option<ide_command::strings::Runtime> {
    let fla = opts
        .fla_name
        .clone()
        .or_else(|| opts.swf_name.clone())
        .unwrap_or_else(|| "Untitled".into());
    ide_command::strings::Runtime::of(doc, &fla)
}

/// ActionScript 2.0 with strings replaced at runtime, as legacy 5.5 publishes it: each text field
/// with a string ID named (its ID and a count, `IDS_HELLO1`, when it has no name) and set from its
/// keyframe's script; the set-up in the `#initclip` of an exported `__Locale.stringsActions` clip.
pub(crate) fn as2_strings(
    mut doc: Arc<Document>,
    rt: &ide_command::strings::Runtime,
) -> Arc<Document> {
    let d = Arc::make_mut(&mut doc);
    let mut refs: Vec<TimelineRef> = (0..d.scenes().count()).map(TimelineRef::Scene).collect();
    refs.extend(
        d.symbols
            .values()
            .filter_map(|s| s.item.name.clone())
            .map(TimelineRef::Symbol),
    );
    let mut counts: HashMap<String, u32> = HashMap::new();
    for r in &refs {
        let Some(t) = d.timeline_mut(r) else { continue };
        for l in t.layers.iter_mut().flat_map(|l| l.iter_mut()) {
            for f in l.frames.iter_mut().flat_map(|f| f.iter_mut()) {
                let mut code = String::new();
                for e in parts_mut(f) {
                    let PageElement::Text(t) = e else { continue };
                    if t.kind == "DOMStaticText" {
                        continue;
                    }
                    let Some(id) = t.localization_string_id.clone().filter(|i| !i.is_empty())
                    else {
                        continue;
                    };
                    if t.name.as_deref().is_none_or(str::is_empty) {
                        let n = counts.entry(id.clone()).or_insert(0);
                        *n += 1;
                        t.name = Some(format!("{id}{n}"));
                    }
                    let name = t.name.clone().unwrap_or_default();
                    code.push_str(&ide_command::strings::as2_field(&name, &id));
                }
                if !code.is_empty() {
                    let old = f.script().unwrap_or_default();
                    let sep = if old.is_empty() || old.ends_with('\n') {
                        ""
                    } else {
                        "\n"
                    };
                    f.set_script(Some(&format!("{old}{sep}{code}")));
                }
            }
        }
    }
    // (A name taken already leaves the movie without the set-up.)
    let _ = ide_command::strings::add_as2_setup_symbol(d, &rt.as2_setup());
    doc
}

/// `Object.registerClass(ident, class)` as legacy 5.5 writes it for a linkage class: the class by
/// its full dotted name through GetVariable, no constant pool. With Permit debugging (`debug`), one
/// value per push.
pub(crate) fn register_class(ident: &str, class: &str, debug: bool) -> Vec<u8> {
    fn push(out: &mut Vec<u8>, items: &[&[u8]]) {
        let len: usize = items.iter().map(|i| i.len()).sum();
        out.push(0x96);
        out.extend_from_slice(&(len as u16).to_le_bytes());
        for i in items {
            out.extend_from_slice(i);
        }
    }
    fn string(s: &str) -> Vec<u8> {
        let mut v = vec![0];
        v.extend_from_slice(s.as_bytes());
        v.push(0);
        v
    }
    let mut out = Vec::new();
    push(&mut out, &[&string(class)]);
    out.push(0x1C); // GetVariable
    let args: [&[u8]; 3] = [&string(ident), &[7, 2, 0, 0, 0], &string("Object")];
    if debug {
        for a in args {
            push(&mut out, &[a]);
        }
    } else {
        push(&mut out, &args);
    }
    out.push(0x1C);
    push(&mut out, &[&string("registerClass")]);
    out.push(0x52); // CallMethod
    out.push(0x17); // Pop
    out.push(0);
    out
}

/// ActionScript 1.0 and 2.0: what an item is exported by: its identifier, or the class when
/// there is none (Bitmap and Font Properties set that alone).
pub(crate) fn as2_identifier(it: &ide_model::library::LibItem) -> Option<String> {
    [&it.linkage_identifier, &it.linkage_class_name]
        .into_iter()
        .flatten()
        .find(|s| !s.is_empty())
        .cloned()
}

impl<'o> Publisher<'o> {
    /// The code for the last scene's data bindings (legacy 5.5 publishes only those), with its
    /// component instances' schemas, and the source that orders its classes
    /// ([`ide_command::databinding::class_order_source`]).
    pub(crate) fn binding_source(
        &self,
        doc: &Document,
        binding_classes: bool,
    ) -> (Option<String>, String) {
        use ide_command::databinding;
        // The edited components whose initialize handlers set their schemas, in document
        // order.
        let mut in_clip: Vec<databinding::Component> = Vec::new();
        if binding_classes {
            for t in doc.scenes() {
                for l in t.layers.iter().flat_map(|l| l.iter()) {
                    for f in l.frames.iter().flat_map(|l| l.iter()) {
                        let mut found = Vec::new();
                        for e in f.elements.iter().flat_map(|l| l.iter()) {
                            instances(e, &mut found);
                        }
                        for i in found {
                            if let Some(c) = databinding::of_extra(&i.extra.children)
                                .filter(databinding::Component::edited)
                                && !in_clip.contains(&c)
                            {
                                in_clip.push(c);
                            }
                        }
                    }
                }
            }
        }
        let refs: Vec<&databinding::Component> = in_clip.iter().collect();
        let Some(scene) = doc.scenes().last() else {
            return (None, String::new());
        };
        let bindings = scene
            .href_data_bindings_file
            .as_deref()
            .and_then(|h| doc.other.get(&format!("bin/{h}")))
            .map(databinding::parse_bindings)
            .unwrap_or_default();
        let mut list = Vec::new();
        for l in scene.layers.iter().flat_map(|l| l.iter()) {
            for f in l.frames.iter().flat_map(|l| l.iter()) {
                let mut found = Vec::new();
                for e in f.elements.iter().flat_map(|l| l.iter()) {
                    instances(e, &mut found);
                }
                for i in found {
                    let Some(id) = i.extra.attrs.iter().find(|(k, _)| k == "uniqueID") else {
                        continue;
                    };
                    if list.iter().any(|x: &databinding::Instance| x.id == id.1) {
                        continue;
                    }
                    list.push(databinding::Instance {
                        id: id.1.clone(),
                        name: i.name.clone().unwrap_or_default(),
                        component: databinding::of_extra(&i.extra.children).unwrap_or_default(),
                    });
                }
            }
        }
        (
            databinding::frame_source(&bindings, &list, binding_classes),
            databinding::class_order_source(&bindings, &list, binding_classes, &refs),
        )
    }

    /// Compiles the frame scripts (one unit per frame: its layers' scripts, top first) and the
    /// classes they use with as2c, in legacy 5.5's layout.
    pub(crate) fn compile_as2(&mut self) {
        let doc = self.doc.clone();
        let mut timelines: Vec<(TimelineRef, String)> = doc
            .scenes()
            .enumerate()
            .map(|(i, t)| (TimelineRef::Scene(i), t.name.clone().unwrap_or_default()))
            .collect();
        for s in doc.symbols.values() {
            if let Some(n) = &s.item.name {
                timelines.push((TimelineRef::Symbol(n.clone()), n.clone()));
            }
        }
        let fla_dir = self
            .opts
            .fla_dir
            .as_ref()
            .map(|d| d.to_string_lossy().trim_end_matches('/').to_owned())
            .unwrap_or_default();
        let mut units = Vec::new();
        let mut places: HashMap<String, (String, u32)> = HashMap::new();
        let mut where_: HashMap<String, (String, Source)> = HashMap::new();
        // Each unit's name in as2c's messages: what is in a file it includes, or in a class's,
        // has that file's.
        let mut unit_files: HashSet<String> = HashSet::new();
        // Permit debugging: each unit's name in the SWD, kind and text.
        let mut debug_names: HashMap<String, (String, u32, String)> = HashMap::new();
        // The size report: each unit's location and timeline.
        let mut report_names: HashMap<String, (String, String)> = HashMap::new();
        // Instance units: id → (instance address, is a button).
        let mut kinds: HashMap<String, (usize, bool)> = HashMap::new();
        // Compiled clips' parameter units (their first handler runs on Construct).
        let mut constructs: HashSet<String> = HashSet::new();
        // Data binding: with DataBindingClasses in the library, an edited component schema goes in
        // an initialize handler of its instance.
        let binding_classes = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .any(|m| m.name.as_deref() == Some("DataBindingClasses"));
        let in_report = |t: &TimelineRef, name: &str| match t {
            TimelineRef::Scene(_) => name.to_owned(),
            TimelineRef::Symbol(_) => report::leaf(name).to_owned(),
        };
        for (t, name) in &timelines {
            let Some(tl) = timeline_in(&doc, &self.symbols, t) else {
                continue;
            };
            // Legacy 5.5 compiles each layer's script on its own, top layer first, as one DoAction
            // each; a script of only comments or spaces still gets an (empty) DoAction.
            for (li, l) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
                if l.layer_type.as_deref() == Some("guide") {
                    continue;
                }
                let layer = l.name.clone().unwrap_or_default();
                for f in l.frames.iter().flat_map(|l| l.iter()) {
                    let Some(src) = f.script().filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let frame = f.index.unwrap_or(0);
                    let id = format!("{}#{frame}#{li}", timeline_key(t));
                    places.insert(id.clone(), (timeline_key(t), frame));
                    let at = Source::Frame {
                        timeline: t.clone(),
                        layer: li,
                        frame,
                    };
                    where_.insert(id.clone(), (as2_place(t, name, &layer, frame), at));
                    report_names.insert(
                        id.clone(),
                        (
                            format!("{}:{layer}:{}", in_report(t, name), frame + 1),
                            name.clone(),
                        ),
                    );
                    debug_names.insert(
                        id.clone(),
                        (
                            format!(
                                "Actions for {name}: Frame {} of Layer Name {layer}",
                                frame + 1
                            ),
                            1,
                            src.clone(),
                        ),
                    );
                    units.push(as2c::Unit {
                        id,
                        kind: as2c::UnitKind::Frame,
                        file: format!("{name}: {layer}: frame {}", frame + 1),
                        source: src.into_bytes(),
                        include_dir: fla_dir.clone(),
                    });
                }
                // Instance scripts (button and clip handlers).
                for (kf, f) in l.frames.iter().flat_map(|l| l.iter()).enumerate() {
                    let frame = f.index.unwrap_or(0);
                    let mut found = Vec::new();
                    if let Some(l) = &f.elements {
                        instance_paths(l, &mut Vec::new(), &mut found);
                    }
                    for (i, element) in found {
                        // A compiled clip's parameters, or a component's made in the document: set
                        // in its Construct handler, compiled as legacy 5.5 compiles them.
                        let glue = (i.is_compiled_clip() || i.is_component())
                            .then(|| {
                                i.extra.children.iter().find_map(|(_, n)| match n {
                                    ide_xfl::xml::Node::Element(e)
                                        if e.name == "parametersAsXML" =>
                                    {
                                        Some(e.text())
                                    }
                                    _ => None,
                                })
                            })
                            .flatten()
                            .map(|t| compiled_clip::parameters(&t))
                            .map(|p| match i.library_item_name.as_deref() {
                                Some(n) if i.is_component() => {
                                    compiled_clip::with_definition(p, definition_params(&doc, n))
                                }
                                _ => p,
                            })
                            .filter(|p| !p.is_empty())
                            .map(|p| compiled_clip::parameters_source(&p));
                        if glue.is_some() {
                            constructs.insert(format!("inst#{}", i as *const _ as usize));
                        }
                        let schema = (binding_classes
                            && (i.is_compiled_clip() || i.is_component()))
                        .then(|| ide_command::databinding::of_extra(&i.extra.children))
                        .flatten()
                        .filter(ide_command::databinding::Component::edited)
                        .map(|c| ide_command::databinding::init_source(&c));
                        let glue = match (glue, schema) {
                            (Some(g), Some(s)) => Some(format!("{g}\n{s}")),
                            (g, s) => g.or(s),
                        };
                        let Some(src) =
                            glue.or_else(|| i.script().filter(|s| !s.trim().is_empty()))
                        else {
                            continue;
                        };
                        let button = self.is_button(i.library_item_name.as_deref());
                        let addr = i as *const _ as usize;
                        let id = format!("inst#{addr}");
                        kinds.insert(id.clone(), (addr, button));
                        let what = i.name.as_deref().filter(|n| !n.is_empty()).map_or_else(
                            || i.library_item_name.clone().unwrap_or_default(),
                            str::to_owned,
                        );
                        // Named as its frame's script is (a8 and a9).
                        let at = Source::Instance(ide_command::ElementPath {
                            timeline: t.clone(),
                            layer: li,
                            keyframe: kf,
                            element,
                        });
                        where_.insert(id.clone(), (as2_place(t, name, &layer, frame), at));
                        report_names.insert(
                            id.clone(),
                            (
                                format!(
                                    "{}:{layer}:{}:{}({})",
                                    in_report(t, name),
                                    frame + 1,
                                    i.name
                                        .as_deref()
                                        .filter(|n| !n.is_empty())
                                        .unwrap_or("No instance name assigned"),
                                    report::leaf(
                                        i.library_item_name.as_deref().unwrap_or_default()
                                    )
                                ),
                                name.clone(),
                            ),
                        );
                        debug_names.insert(
                            id.clone(),
                            (
                                format!(
                                    "Actions for {} ({})",
                                    i.name
                                        .as_deref()
                                        .filter(|n| !n.is_empty())
                                        .unwrap_or("[No instance name assigned]"),
                                    i.library_item_name.as_deref().unwrap_or_default()
                                ),
                                if button { 2 } else { 3 },
                                src.clone(),
                            ),
                        );
                        units.push(as2c::Unit {
                            id,
                            kind: if button {
                                as2c::UnitKind::Button
                            } else {
                                as2c::UnitKind::Clip
                            },
                            file: format!("{name}: {layer}: frame {}: {what}", frame + 1),
                            source: src.into_bytes(),
                            include_dir: fla_dir.clone(),
                        });
                    }
                }
            }
        }
        // The last scene's data bindings, published in the movie's first frame before its scripts.
        let (binding_code, order) = self.binding_source(&doc, binding_classes);
        if !order.is_empty() {
            // Only for the class order: compiled first, not published.
            self.bindings_published = true;
            units.insert(
                0,
                as2c::Unit {
                    id: "bindings-order#".to_owned(),
                    kind: as2c::UnitKind::Frame,
                    file: "data binding classes".to_owned(),
                    source: order.into_bytes(),
                    include_dir: fla_dir.clone(),
                },
            );
        }
        if let Some(src) = binding_code {
            let id = BINDINGS_UNIT.to_owned();
            places.insert(id.clone(), (timeline_key(&TimelineRef::Scene(0)), 0));
            units.insert(
                usize::from(self.bindings_published),
                as2c::Unit {
                    id,
                    kind: as2c::UnitKind::Frame,
                    file: "data bindings".to_owned(),
                    source: src.into_bytes(),
                    include_dir: fla_dir.clone(),
                },
            );
        }
        // AS 2.0 linkage classes: compiled, and registered for their symbols. Legacy 5.5 takes them
        // in reverse library order, for both (RecipeFetch's fetcher.fla).
        let mut files: Vec<String> = Vec::new();
        let mut registers = Vec::new();
        // The class, its symbol and the symbol's first layer.
        let mut linked: Vec<(String, String, String)> = Vec::new();
        let published = crate::characters::as2_published_symbols(&doc);
        for it in library_order(&doc).into_iter().rev() {
            let (Some(name), Some(ident), Some(class)) = (
                it.name.as_deref(),
                it.linkage_identifier.as_deref().filter(|s| !s.is_empty()),
                it.linkage_class_name.as_deref().filter(|s| !s.is_empty()),
            ) else {
                continue;
            };
            if it.linkage_export_for_as != Some(true) {
                continue;
            }
            // Those of symbols that aren't published aren't compiled, so a class that is missing or
            // has errors isn't told of.
            if it.linkage_export_in_first_frame == Some(false) && !published.contains(name) {
                continue;
            }
            let file = format!("{}.as", class.replace('.', "/"));
            if !files.contains(&file) {
                files.push(file);
                let layer = (it.timeline())
                    .and_then(|t| t.layers.iter().flat_map(|l| l.iter()).next())
                    .and_then(|l| l.name.clone())
                    .unwrap_or_default();
                linked.push((class.to_owned(), name.to_owned(), layer));
            }
            let code = register_class(ident, class, self.settings.debugging);
            // In the size report: the symbol's top layer, frame 1 (d2's Clip).
            let layer = it
                .timeline()
                .and_then(|t| t.layers.iter().flat_map(|l| l.iter()).next())
                .and_then(|l| l.name.clone())
                .unwrap_or_default();
            self.report_scripts.push(report::Script {
                location: format!("{name}:{layer}:1"),
                owner: name.to_owned(),
                bytes: code.len(),
                find: code.clone(),
                kind: report::Kind::Init,
            });
            registers.push((name.to_owned(), code));
        }
        self.registrations = registers;
        // Compile to Assembly's file: a class compiled with the others, or a script as a
        // frame's (not put in the movie).
        let asm_file = self.opts.assembly.as_ref().and_then(|a| a.file.clone());
        if let Some(f) = &asm_file {
            match &f.class {
                Some((class, _)) => {
                    let file = format!("{}.as", class.replace('.', "/"));
                    if !files.contains(&file) {
                        files.push(file);
                    }
                }
                None => units.push(as2c::Unit {
                    id: ASM_UNIT.into(),
                    kind: as2c::UnitKind::Frame,
                    file: f.path.clone(),
                    source: f.text.clone().into_bytes(),
                    include_dir: (std::path::Path::new(&f.path).parent())
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                }),
            }
        }
        if units.is_empty() && files.is_empty() {
            return;
        }
        unit_files.extend(units.iter().map(|u| u.file.clone()));
        // as2c's intrinsic classes: its folder's when there is one (a build in this
        // workspace), else the copies built into as2c (an installed binary, the browser).
        let home = self
            .opts
            .as2c_home
            .clone()
            .or_else(|| Some(PathBuf::from(AS2C_HOME)))
            .filter(|p| p.is_dir());
        let mut class_paths = Vec::new();
        if let Some(home) = &home {
            let dir = |d: &str| format!("{}/", home.join(d).to_string_lossy());
            class_paths.push(dir("stdext"));
            for v in [10, 9, 8] {
                if self.settings.version >= v {
                    class_paths.push(dir(&format!("std{v}")));
                }
            }
            class_paths.push(dir("std"));
        }
        let rel = |p: &str| {
            if fla_dir.is_empty() || p.starts_with('/') || std::path::Path::new(p).is_absolute() {
                format!("{}/", p.trim_end_matches('/'))
            } else if p == "." {
                format!("{fla_dir}/")
            } else {
                format!("{fla_dir}/{}/", p.trim_end_matches('/'))
            }
        };
        // Compile to Assembly's class file: its package's folder first.
        if let Some((_, root)) = asm_file.as_ref().and_then(|f| f.class.as_ref()) {
            class_paths.push(format!("{}/", root.trim_end_matches(['/', '\\'])));
        }
        for p in &self.settings.package_paths {
            class_paths.push(rel(p));
        }
        class_paths.push(rel("."));
        // The global class path (legacy 5.5's ActionScript 2.0 preference), after the document's.
        for p in &self.opts.class_paths {
            let p = format!("{}/", p.to_string_lossy().trim_end_matches('/'));
            if !class_paths.contains(&p) {
                class_paths.push(p);
            }
        }
        // SplashCraft's mx.lang.Locale (crates/ide-publish/as2), last on the class path, for
        // strings replaced at runtime.
        class_paths.push(format!("{AS2_BUILTIN}/"));
        let opts = as2c::Options {
            class_paths,
            version: Some(self.settings.version),
            trace: self.settings.omit_trace.then(|| "no".to_owned()),
            frame: self.settings.export_frame,
            files,
            units,
            legacy_layout: true,
            flavor: flavor(&self.doc),
            debug: self.settings.debugging,
            lines: self.opts.assembly.as_ref().is_some_and(|a| a.listing),
            as1: self.settings.as_version == 1,
            lite: self.settings.external_player.starts_with("FlashLite"),
            scenes: Some(Arc::new(DocScenes::of(&self.doc))),
            ..as2c::Options::default()
        };
        let mut edited = as2c::MemoryFs::new();
        if let Some(f) = &asm_file {
            edited = edited.with(f.path.clone(), f.text.clone());
        }
        let fs: Arc<dyn as2c::SourceProvider> = Arc::new(as2c::Layered::new(vec![
            Arc::new(edited),
            Arc::new(as2c::DiskFs),
            Arc::new(as2c::MemoryFs::new().with(
                format!("{AS2_BUILTIN}/mx/lang/Locale.as"),
                include_str!("../as2/mx/lang/Locale.as"),
            )),
        ]));
        let c = as2c::compile(&opts, fs, as2c::Emit::Classes, None);
        for d in &c.diagnostics {
            let unit = d.unit.as_ref().and_then(|u| where_.get(u));
            let line = d.span.as_ref().map(|s| s.line as u32);
            let (location, line, source) = match (&d.span, unit) {
                // In a class file or one a script includes: its path (a1 to a5).
                (Some(s), _) if !unit_files.contains(&s.file) => {
                    (s.file.clone(), line, Source::file(&s.file))
                }
                (_, Some((place, source))) => (place.clone(), line, Some(source.clone())),
                // A symbol's class that isn't there: its first frame (a12).
                (None, None) => {
                    let of = (linked.iter())
                        .find(|l| d.message.contains(&format!("'{}'", l.0)))
                        .map(|(_, symbol, layer)| {
                            let t = TimelineRef::Symbol(symbol.clone());
                            let place = as2_place(&t, symbol, layer, 0);
                            let at = Source::Frame {
                                timeline: t,
                                layer: 0,
                                frame: 0,
                            };
                            (place, Some(1), Some(at))
                        });
                    of.unwrap_or_default()
                }
                _ => (String::new(), line, None),
            };
            // The line ends the location: "Scene=Scene 1, layer=Layer 1, frame=1, Line 2".
            let location = match line {
                Some(n) if location.is_empty() => format!("Line {n}"),
                Some(n) => format!("{location}, Line {n}"),
                None => location,
            };
            self.messages.push(Message {
                error: d.severity == as2c::Severity::Error,
                location,
                text: d.message.clone(),
                source,
                line,
            });
        }
        self.names_only = c.names_only;
        let debugging = self.settings.debugging;
        let flag_bytes = if self.settings.version >= 6 { 4 } else { 2 };
        for mut u in c.units {
            if constructs.contains(&u.id)
                && let Some(h) = u.handlers.first_mut()
            {
                h.events = swf::ClipEventFlag::CONSTRUCT.bits();
            }
            if let Some((location, owner)) = report_names.get(&u.id) {
                let button = kinds.get(&u.id).is_some_and(|k| k.1);
                for c in &u.init_clips {
                    self.report_scripts.push(report::Script {
                        location: location.clone(),
                        owner: owner.clone(),
                        bytes: c.actions.len(),
                        find: c.actions.clone(),
                        kind: report::Kind::Init,
                    });
                }
                let script = if kinds.contains_key(&u.id) {
                    // An instance: its clip actions (reserved, all events, the records, the
                    // end) or its button actions.
                    let bytes = if button {
                        u.handlers.iter().map(|h| 4 + h.actions.len()).sum()
                    } else {
                        2 + flag_bytes
                            + u.handlers
                                .iter()
                                .map(|h| {
                                    flag_bytes + 4 + usize::from(h.key.is_some()) + h.actions.len()
                                })
                                .sum::<usize>()
                            + flag_bytes
                    };
                    let find = u
                        .handlers
                        .first()
                        .map(|h| h.actions.clone())
                        .unwrap_or_default();
                    (bytes, find)
                } else {
                    (u.actions.len(), u.actions.clone())
                };
                self.report_scripts.push(report::Script {
                    location: location.clone(),
                    owner: owner.clone(),
                    bytes: script.0,
                    find: script.1,
                    kind: if kinds.contains_key(&u.id) {
                        report::Kind::Handler
                    } else {
                        report::Kind::Frame
                    },
                });
            }
            if self.opts.assembly.is_some() {
                let found = match (where_.get(&u.id), debug_names.get(&u.id)) {
                    (Some((_, at)), Some((name, kind, text))) => {
                        Some((at.clone(), name.clone(), text.clone(), *kind))
                    }
                    _ => (asm_file.as_ref()).filter(|_| u.id == ASM_UNIT).map(|f| {
                        (
                            Source::File(f.path.clone()),
                            f.path.clone(),
                            f.text.clone(),
                            1,
                        )
                    }),
                };
                if let Some((at, name, text, kind)) = found {
                    let kind = if kinds.get(&u.id).is_some_and(|k| k.1) {
                        2
                    } else {
                        kind
                    };
                    self.asm.as2.push(crate::assembly::As2Script::of_unit(
                        at, name, text, &u, kind,
                    ));
                }
            }
            if debugging && let Some((name, kind, text)) = debug_names.get(&u.id) {
                let mut pieces = Vec::new();
                if *kind == 1 {
                    pieces.push(swd::Piece {
                        place: swd::Place::Frame,
                        actions: u.actions.clone(),
                        lines: u.lines.clone(),
                    });
                }
                for c in &u.init_clips {
                    pieces.push(swd::Piece {
                        place: swd::Place::Init,
                        actions: c.actions.clone(),
                        lines: c.lines.clone(),
                    });
                }
                for h in &u.handlers {
                    pieces.push(swd::Piece {
                        place: if *kind == 2 {
                            swd::Place::Button
                        } else {
                            swd::Place::Clip(h.line)
                        },
                        actions: h.actions.clone(),
                        lines: h.lines.clone(),
                    });
                }
                self.debug_scripts.push(swd::Script {
                    name: name.clone(),
                    kind: *kind,
                    text: text.clone(),
                    pieces,
                });
            }
            if let Some(&(addr, button)) = kinds.get(&u.id) {
                let to = if button {
                    &mut self.button_handlers
                } else {
                    &mut self.clip_handlers
                };
                to.insert(addr, u.handlers);
                continue;
            }
            if let Some(place) = places.get(&u.id) {
                let list = self.scripts.entry(place.clone()).or_default();
                if u.id == BINDINGS_UNIT {
                    list.insert(0, u.actions);
                } else {
                    list.push(u.actions);
                }
                if !u.init_clips.is_empty()
                    && let Some(sym) = place.0.strip_prefix("symbol:")
                {
                    self.init_clips
                        .entry(sym.to_owned())
                        .or_default()
                        .extend(u.init_clips);
                }
            }
        }
        if self.opts.assembly.is_some() {
            for b in c
                .blocks
                .iter()
                .filter(|b| b.name.starts_with("__Packages."))
            {
                let edited = asm_file
                    .as_ref()
                    .filter(|f| crate::assembly::same_file(&f.path, &b.file));
                let (text, file) = match edited {
                    Some(f) => (f.text.clone(), f.path.clone()),
                    None => (
                        std::fs::read(&b.file)
                            .map(|t| String::from_utf8_lossy(&t).into_owned())
                            .unwrap_or_default(),
                        b.file.clone(),
                    ),
                };
                self.asm.as2.push(crate::assembly::As2Script {
                    source: Source::File(file),
                    name: format!("{}: {}", &b.name["__Packages.".len()..], b.file),
                    text,
                    pieces: vec![crate::assembly::As2Piece {
                        head: "initaction".into(),
                        actions: b.actions.clone(),
                        lines: b.lines.clone(),
                    }],
                });
            }
        }
        if debugging {
            for b in &c.blocks {
                let Some(class) = b.name.strip_prefix("__Packages.") else {
                    continue;
                };
                self.debug_scripts.push(swd::Script {
                    name: format!("{class}: {}", b.file),
                    kind: 1,
                    text: std::fs::read_to_string(&b.file).unwrap_or_default(),
                    pieces: vec![swd::Piece {
                        place: swd::Place::Init,
                        actions: b.actions.clone(),
                        lines: b.lines.clone(),
                    }],
                });
            }
        }
        self.classes = c
            .blocks
            .into_iter()
            .filter(|b| !b.name.is_empty())
            .map(|b| (b.name, b.actions))
            .collect();
    }

    /// The words in the document's frame scripts and, in its own folder and source paths, the
    /// document class's and the linkage classes' files: what may name an item's class.
    pub(crate) fn names_in_scripts(&self) -> HashSet<String> {
        fn words(s: &str, out: &mut HashSet<String>) {
            let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
            out.extend(
                s.split(|c| !word(c))
                    .filter(|w| !w.is_empty())
                    .map(str::to_owned),
            );
        }
        let mut out = HashSet::new();
        let doc = &self.doc;
        let timelines = doc
            .scenes()
            .chain(doc.symbols.values().filter_map(|s| s.item.timeline()));
        for f in timelines
            .flat_map(|t| t.layers.iter().flat_map(|l| l.iter()))
            .flat_map(|l| l.frames.iter().flat_map(|l| l.iter()))
        {
            if let Some(s) = f.script() {
                words(&s, &mut out);
            }
        }
        let media = doc.dom.media.iter().flat_map(|l| l.iter());
        let fonts = doc.dom.fonts.iter().flat_map(|l| l.iter());
        let classes = media
            .chain(fonts)
            .flat_map(|i| [i.linkage_class_name.clone(), i.linkage_base_class.clone()])
            .chain(doc.symbols.values().flat_map(|s| {
                [
                    s.item.linkage_class_name.clone(),
                    s.item.linkage_base_class.clone(),
                ]
            }))
            .flatten()
            .chain([self.settings.as3.document_class.trim().to_owned()]);
        for c in classes.filter(|c| !c.is_empty()) {
            let rel = format!("{}.as", c.replace('.', "/"));
            for p in &self.settings.as3.source_paths {
                let dir = match (&self.opts.fla_dir, std::path::Path::new(p)) {
                    (_, q) if q.is_absolute() => q.to_path_buf(),
                    (Some(d), q) => d.join(q),
                    (None, _) => continue,
                };
                if let Ok(s) = std::fs::read_to_string(dir.join(&rel)) {
                    words(&s, &mut out);
                    break;
                }
            }
        }
        out
    }
}

/// Each scene's name and 0-based first frame in the movie.
pub(crate) fn scene_starts(doc: &Document) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let mut start = 0u32;
    for t in doc.scenes() {
        out.push((t.name.clone().unwrap_or_default(), start));
        start += t.frame_count().max(1);
    }
    out
}

/// The document's scenes for `gotoAndPlay("Scene 2", 1)`, `nextScene()` and
/// `ifFrameLoaded("label")`: where each starts in the movie's frames.
struct DocScenes {
    /// (name, 0-based first frame) of each scene.
    starts: Vec<(String, u32)>,
    /// (label, 0-based frame) of each frame label, in scene order.
    labels: Vec<(String, u32)>,
}

impl DocScenes {
    fn of(doc: &Document) -> Self {
        let mut labels = Vec::new();
        let mut start = 0u32;
        for t in doc.scenes() {
            for l in t.layers.iter().flat_map(|l| l.iter()) {
                for f in l.frames.iter().flat_map(|l| l.iter()) {
                    if let Some(n) = f.name.as_deref().filter(|n| !n.is_empty())
                        && f.label_type.as_deref() != Some("comment")
                    {
                        labels.push((n.to_owned(), start + f.index.unwrap_or(0)));
                    }
                }
            }
            start += t.frame_count().max(1);
        }
        DocScenes {
            starts: scene_starts(doc),
            labels,
        }
    }

    /// The scene holding a unit: frame code of a scene's timeline (`scene:N#frame#layer`).
    fn scene_of(unit: &str) -> Option<usize> {
        unit.strip_prefix("scene:")?.split('#').next()?.parse().ok()
    }
}

impl as2c::SceneResolver for DocScenes {
    /// A scene the document doesn't have starts at frame 0: the legacy tool publishes such jumps
    /// without an error.
    fn scene_start(&self, _unit: &str, scene: &str) -> Option<u32> {
        let found = self.starts.iter().find(|(n, _)| n == scene);
        Some(found.map_or(0, |(_, s)| *s))
    }
    fn next_scene(&self, unit: &str) -> Option<u32> {
        let i = Self::scene_of(unit)?;
        self.starts.get(i + 1).map(|(_, s)| *s)
    }
    fn prev_scene(&self, unit: &str) -> Option<u32> {
        let i = Self::scene_of(unit)?;
        self.starts.get(i.checked_sub(1)?).map(|(_, s)| *s)
    }
    fn label_frame(&self, _unit: &str, label: &str) -> Option<u32> {
        self.labels
            .iter()
            .find(|(n, _)| n == label)
            .map(|(_, f)| *f + 1)
    }
}
