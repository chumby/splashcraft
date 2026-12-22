//! Characters: which are defined, when, and sharing them.

use crate::*;

/// What a character is made from (each is defined once).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    /// An element (shape, primitive, text, bitmap instance) by its address in the document.
    Element(usize),
    /// A text field's border and background.
    TextBorder(usize),
    Symbol(String),
    /// A button instance's own DefineButton2 (legacy 5.5 writes one per instance, with the
    /// instance's `on (…)` handlers), by the instance's address.
    Button(usize),
    /// Shapes next to each other in depth, written as one (by their addresses and matrices,
    /// bottom first: `shapes::transformed`'s form).
    Merged(Vec<(usize, [i32; 6])>),
    /// Static text as DefineText (by the element's address).
    Text(usize),
    Bitmap(String),
    /// A library sound, by name.
    Sound(String),
    /// A font symbol, by name.
    Font(String),
    /// A library video item, by name (DefineVideoStream).
    Video(String),
    /// A shape tween, by its keyframe's address (DefineMorphShape).
    Morph(usize),
    /// A movie clip instance with Export as Bitmap: its picture as a bitmap in a sprite of
    /// its own, by the instance's address.
    Exported(usize),
    /// Nothing: the depth a mask inside a graphic clips up to (`Clip::Ends`).
    ClipEnd,
}

/// A shape tween being published: its keyframe and the next one (the end shape).
/// The place of `n` in `names`, added when new.
pub(crate) fn intern_name(names: &mut Vec<String>, n: &str) -> u16 {
    let i = names.iter().position(|x| x == n).unwrap_or_else(|| {
        names.push(n.to_owned());
        names.len() - 1
    });
    i as u16
}

#[derive(Debug, Clone)]
pub(crate) struct MorphInfo {
    pub(crate) start: ide_model::timeline::Frame,
    pub(crate) end: ide_model::timeline::Frame,
}

/// A shape and the bitmaps its fills use (by name).
pub(crate) type ShapeDef = (ide_render::rec::DefineShape, Vec<String>);

/// The symbols the first scene's first frame places itself, in the order it places them
/// (each once).
pub(crate) fn first_frame_order(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Some(tl) = doc.scenes().next() else {
        return out;
    };
    for l in tl.layers.iter().flat_map(|l| l.iter()) {
        if matches!(l.layer_type.as_deref(), Some("guide" | "folder")) {
            continue;
        }
        for f in l.frames.iter().flat_map(|l| l.iter()) {
            if f.index.unwrap_or(0) != 0 {
                continue;
            }
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                let mut found = Vec::new();
                instances(e, &mut found);
                for n in found
                    .into_iter()
                    .filter_map(|i| i.library_item_name.clone())
                {
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
        }
    }
    out
}

/// Every symbol the scenes and other symbols place.
pub(crate) fn placed_symbols(doc: &Document) -> HashSet<String> {
    let mut found = Vec::new();
    let timelines = doc
        .scenes()
        .chain(doc.symbols.values().filter_map(|s| s.item.timeline()));
    for f in timelines
        .flat_map(|t| t.layers.iter().flat_map(|l| l.iter()))
        .flat_map(|l| l.frames.iter().flat_map(|l| l.iter()))
    {
        for e in f.elements.iter().flat_map(|l| l.iter()) {
            instances(e, &mut found);
        }
    }
    found
        .into_iter()
        .filter_map(|i| i.library_item_name.clone())
        .collect()
}

/// The symbols that get into an ActionScript 2.0 SWF: those exported in the first frame, and
/// what the scenes and they place, at any depth.
pub(crate) fn as2_published_symbols(doc: &Document) -> HashSet<String> {
    let items: HashMap<&str, &ide_model::library::SymbolItem> = library_order(doc)
        .into_iter()
        .filter_map(|i| Some((i.name.as_deref()?, i)))
        .collect();
    let placed = |t: &ide_model::Timeline| -> Vec<String> {
        let mut found = Vec::new();
        for e in (t.layers.iter().flat_map(|l| l.iter()))
            .filter(|l| !matches!(l.layer_type.as_deref(), Some("guide" | "folder")))
            .flat_map(|l| l.frames.iter().flat_map(|f| f.iter()))
            .flat_map(|f| f.elements.iter().flat_map(|e| e.iter()))
        {
            instances(e, &mut found);
        }
        (found.into_iter())
            .filter_map(|i| i.library_item_name.clone())
            .collect()
    };
    let mut next: Vec<String> = doc.scenes().flat_map(placed).collect();
    next.extend(items.values().filter_map(|i| {
        let exported =
            i.linkage_export_for_as == Some(true) || i.linkage_export_for_rs == Some(true);
        (exported && i.linkage_export_in_first_frame != Some(false))
            .then(|| i.name.clone())
            .flatten()
    }));
    let mut out = HashSet::new();
    while let Some(n) = next.pop() {
        if let Some(t) = items.get(n.as_str()).and_then(|i| i.timeline())
            && !out.contains(&n)
        {
            next.extend(placed(t));
        }
        out.insert(n);
    }
    out
}

/// The symbols the first scene's first frame places itself (not inside other symbols).
pub(crate) fn first_frame_symbols(doc: &Document) -> HashSet<String> {
    let mut out = HashSet::new();
    let Some(tl) = doc.scenes().next() else {
        return out;
    };
    for l in tl.layers.iter().flat_map(|l| l.iter()) {
        if matches!(l.layer_type.as_deref(), Some("guide" | "folder")) {
            continue;
        }
        for f in l.frames.iter().flat_map(|l| l.iter()) {
            if f.index.unwrap_or(0) != 0 {
                continue;
            }
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                let mut found = Vec::new();
                instances(e, &mut found);
                out.extend(
                    found
                        .into_iter()
                        .filter_map(|i| i.library_item_name.clone()),
                );
            }
        }
    }
    out
}

pub(crate) fn library_order(doc: &Document) -> Vec<&ide_model::library::SymbolItem> {
    doc.dom
        .symbols
        .iter()
        .flat_map(|l| l.iter())
        .filter_map(|i| doc.symbols.get(&format!("LIBRARY/{}", i.href.as_deref()?)))
        .map(|s| &s.item)
        .collect()
}

impl<'o> Publisher<'o> {
    /// Notes, for each shape in the library's movie clips and buttons (library order, each
    /// timeline's layers from the bottom, its keyframes, their elements), the copy legacy 5.5
    /// writes for every shape equal to it: the first symbol's, its last copy there (`copies_mc`).
    /// Graphics aren't written as symbols: their shapes count where they are shown (`copies`).
    pub(crate) fn register_shapes(&mut self) {
        let doc = self.doc.clone();
        let placed = placed_symbols(&doc);
        for it in library_order(&doc) {
            // Nor do those of symbols that aren't in the movie: not placed, not exported (gk and
            // m_ga).
            let exported =
                it.linkage_export_for_as == Some(true) || it.linkage_export_for_rs == Some(true);
            if it.symbol_type.as_deref() == Some("graphic")
                || !(exported || it.name.as_ref().is_some_and(|n| placed.contains(n)))
            {
                continue;
            }
            let Some(tl) = it.timeline() else {
                continue;
            };
            let layers: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
            let owned: Vec<Layer> = layers.iter().map(|l| (*l).clone()).collect();
            let mut own = HashMap::new();
            for i in depth_order(&owned) {
                for f in layers[i].frames.iter().flat_map(|l| l.iter()) {
                    for leaf in self.layer_leaves(layers[i], None, f.index.unwrap_or(0)) {
                        let (a, m) = match &leaf.key {
                            Key::Element(a) => (*a, None),
                            Key::Merged(p) if p.len() == 1 => (p[0].0, Some(p[0].1)),
                            _ => continue,
                        };
                        if !self.mergeable(a) {
                            continue;
                        }
                        let m = m.unwrap_or(matrix_bits(&swf::Matrix::IDENTITY));
                        let Some((mut def, names)) = self.part_shape(a, m) else {
                            continue;
                        };
                        shapes::minimal_styles(&mut def);
                        let same = same_key(&def, &names);
                        let w = written(def, self.grouped.contains(&a));
                        own.insert(same, w);
                    }
                }
            }
            for (k, w) in own {
                self.reps.entry(k).or_insert(w);
            }
        }
    }

    /// The highest depth symbol `name`'s timeline places something at.
    pub(crate) fn symbol_top(&mut self, name: &str) -> u16 {
        if let Some(&t) = self.tops.get(name) {
            return t;
        }
        // A symbol inside itself is left out.
        self.tops.insert(name.to_owned(), 0);
        let t = TimelineRef::Symbol(name.to_owned());
        let doc = self.doc.clone();
        let top = match timeline_in(&doc, &self.symbols, &t) {
            Some(tl) => {
                let plan = self.plan(&t, tl);
                plan.spans
                    .values()
                    .flatten()
                    .flat_map(|s| s.depths.iter().flatten().chain(&s.clip))
                    .copied()
                    .max()
                    .unwrap_or(0)
            }
            None => 0,
        };
        self.tops.insert(name.to_owned(), top);
        top
    }

    /// Whether an element's shape may be written together with its neighbours' (a drawn
    /// shape or a bitmap).
    pub(crate) fn mergeable(&mut self, addr: usize) -> bool {
        if !matches!(
            self.elements.get(&addr),
            Some(
                PageElement::Shape(_) | PageElement::Primitive(_) | PageElement::BitmapInstance(_)
            )
        ) {
            return false;
        }
        // An imported bitmap has no shape.
        if self.imported_bitmap(addr) {
            return false;
        }
        self.cached_shape(addr, false).is_some()
    }

    /// A shape, primitive or bitmap through its matrix.
    pub(crate) fn part_shape(&mut self, addr: usize, m: [i32; 6]) -> Option<ShapeDef> {
        let (d, names) = self.cached_shape(addr, false)?;
        let mut d = shapes::transformed(&d, m);
        if matches!(
            self.elements.get(&addr),
            Some(PageElement::BitmapInstance(_))
        ) {
            shapes::bitmap_path(&mut d, m);
        }
        Some((d, names))
    }

    pub(crate) fn cached_shape(&mut self, addr: usize, border: bool) -> Option<ShapeDef> {
        if let Some(d) = self.shape_defs.get(&(addr, border)) {
            return d.clone();
        }
        let mut d = self.element_shape(addr, border);
        let primitive = matches!(self.elements.get(&addr), Some(PageElement::Primitive(_)));
        if let Some((def, _)) = &mut d {
            if primitive {
                shapes::primitive_order(def);
            }
            shapes::chain_order(def);
            shapes::as_legacy(def);
        }
        self.shape_defs.insert((addr, border), d.clone());
        d
    }

    /// The DefineShape of an element (or its text's border).
    pub(crate) fn element_shape(
        &mut self,
        addr: usize,
        border: bool,
    ) -> Option<(ide_render::rec::DefineShape, Vec<String>)> {
        let e = self.elements.get(&addr)?.clone();
        let doc = self.doc.clone();
        let mut names: Vec<String> = Vec::new();
        let mut ids = |n: &str| -> Option<(u16, bool)> {
            let i = intern_name(&mut names, n);
            Some((i, ide_render::bitmaps::Bitmaps::smoothing(&doc, n)))
        };
        let def = match &e {
            PageElement::Shape(s) => ide_render::shape::define_shape(s, &mut ids),
            PageElement::Primitive(p) => ide_render::shape::primitive_shape(p, &mut ids),
            PageElement::BitmapInstance(b) => {
                let name = b.library_item_name.clone().unwrap_or_default();
                let (w, h, _) = self.renderer.bitmap_pixels(&name)?;
                let (i, smooth) = ids(&name)?;
                let i = i | shapes::INSTANCE;
                ide_render::shape::bitmap_shape(i, (w as i32, h as i32), smooth)
            }
            PageElement::Text(t) if border => ide_render::text::border_shape(t)?,
            PageElement::Text(t) => {
                let Some(fonts) = self.opts.fonts.clone() else {
                    if !self.no_fonts_noted {
                        self.no_fonts_noted = true;
                        self.note(false, "", "No fonts were given: text is left out.");
                    }
                    return None;
                };
                let lay = ide_render::text::layout(t, &fonts, ide_render::text::Platform::Windows);
                for m in &lay.missing {
                    self.note_missing_font(m);
                }
                ide_render::text::text_shape(&lay)
            }
            _ => return None,
        };
        Some((def, names))
    }

    pub(crate) fn alloc(&mut self) -> u16 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    /// Whether library symbol `name` is imported for runtime sharing (ActionScript 1.0/2.0).
    pub(crate) fn imported(&self, name: &str) -> bool {
        self.symbols
            .get(name)
            .and_then(|k| self.doc.symbols.get(k))
            .is_some_and(|s| s.item.linkage_import_for_rs == Some(true))
    }

    /// ActionScript 1.0 and 2.0: the identifier a library item is exported by, for
    /// ActionScript or runtime sharing.
    pub(crate) fn shared_as(&self, it: &ide_model::library::LibItem) -> Option<String> {
        (self.settings.as_version <= 2
            && (it.linkage_export_for_as == Some(true) || it.linkage_export_for_rs == Some(true)))
        .then(|| as2_identifier(it))
        .flatten()
    }

    /// The character for `key`, defined (into `defs`) when first used.
    pub(crate) fn define(&mut self, key: &Key) -> Option<u16> {
        self.define_key(key)
    }

    /// Imported for runtime sharing, its own contents aren't written; None when it isn't.
    /// ActionScript 1.0 and 2.0: an ImportAssets2 (SWF 8 on) or ImportAssets naming it in its
    /// movie, where it is first used. ActionScript 3.0: an empty one for its movie, once, and the
    /// thing is placed or started by its class's name (c11, d5 and d6); the number returned stands
    /// for its character.
    pub(crate) fn import(&mut self, key: &Key) -> Option<u16> {
        let media = |name: &String, kind: &str| {
            let it = self.doc.dom.media.iter().flat_map(|l| l.iter());
            let mut it = it.filter(|i| i.kind == kind && i.name.as_ref() == Some(name));
            it.find(|i| i.linkage_import_for_rs == Some(true)).cloned()
        };
        let as2 = self.settings.as_version <= 2;
        let (url, ident, class, image) = match key {
            Key::Symbol(name) => {
                let s = &self
                    .symbols
                    .get(name)
                    .and_then(|k| self.doc.symbols.get(k))?
                    .item;
                if s.linkage_import_for_rs != Some(true) {
                    return None;
                }
                let s = s.clone();
                if !self.shown_symbols.contains(name) {
                    self.shown_symbols.push(name.clone());
                }
                (
                    s.linkage_url,
                    s.linkage_identifier,
                    s.linkage_class_name,
                    false,
                )
            }
            Key::Bitmap(name) if as2 => {
                let i = media(name, "DOMBitmapItem")?;
                (i.linkage_url, i.linkage_identifier, None, true)
            }
            // ActionScript 3.0: an imported bitmap as a shape's fill has nothing to stand for: the
            // movie is imported, the fill names character 65535.
            Key::Bitmap(name) => {
                let i = media(name, "DOMBitmapItem")?;
                let url = i.linkage_url.unwrap_or_default();
                if !self.import_urls.contains(&url) {
                    let mut b = url.clone().into_bytes();
                    b.extend_from_slice(&[0, 1, 0, 0, 0]);
                    self.defs.extend(raw_tag(71, &b));
                    self.import_urls.push(url);
                }
                return Some(u16::MAX);
            }
            Key::Element(a) if !as2 => {
                let Some(PageElement::BitmapInstance(b)) = self.elements.get(a) else {
                    return None;
                };
                let i = media(b.library_item_name.as_ref()?, "DOMBitmapItem")?;
                (i.linkage_url, None, i.linkage_class_name, true)
            }
            Key::Sound(name) => {
                let i = media(name, "DOMSoundItem")?;
                (
                    i.linkage_url,
                    i.linkage_identifier,
                    i.linkage_class_name,
                    false,
                )
            }
            _ => return None,
        };
        let mut b = url.clone().unwrap_or_default().into_bytes();
        b.push(0);
        let code = if self.settings.version >= 8 {
            b.extend_from_slice(&[1, 0]);
            71
        } else {
            57
        };
        if !as2 {
            let url = url.unwrap_or_default();
            if !self.import_urls.contains(&url) {
                b.extend_from_slice(&[0, 0]);
                self.defs.extend(raw_tag(code, &b));
                self.import_urls.push(url);
            }
            let id = u16::MAX - self.import_classes.len() as u16;
            self.import_classes
                .insert(id, (class.unwrap_or_default(), image));
            return Some(id);
        }
        let id = self.alloc();
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&id.to_le_bytes());
        b.extend_from_slice(ident.unwrap_or_default().as_bytes());
        b.push(0);
        // Always the long header.
        self.defs.extend(raw_tag(code, &b));
        Some(id)
    }

    pub(crate) fn define_key(&mut self, key: &Key) -> Option<u16> {
        if let Some(&id) = self.ids.get(key) {
            return Some(id);
        }
        let v = self.settings.version;
        if let Some(id) = self.import(key) {
            self.ids.insert(key.clone(), id);
            return Some(id);
        }
        match key {
            Key::ClipEnd => None,
            Key::Symbol(name) => {
                if self.defining.contains(name) {
                    return None;
                }
                if !self.symbol_order.contains(name) {
                    self.symbol_order.push(name.clone());
                }
                if !self.shown_symbols.contains(name) {
                    self.shown_symbols.push(name.clone());
                }
                let sym = self
                    .symbols
                    .get(name)
                    .and_then(|k| self.doc.symbols.get(k))
                    .map(|s| s.item.clone());
                let Some(sym) = sym else {
                    let id = if self.settings.as_version >= 3 {
                        self.define_as3_clip(name)
                    } else {
                        self.define_compiled_clip(name)
                    };
                    if let Some(id) = id {
                        self.ids.insert(key.clone(), id);
                        return Some(id);
                    }
                    // A compiled clip that couldn't be written has said why.
                    if self.clips.contains_key(name) {
                        return None;
                    }
                    self.note(true, "", format!("The symbol \"{name}\" is missing."));
                    return None;
                };
                self.defining.push(name.clone());
                let t = TimelineRef::Symbol(name.clone());
                let id = if sym.symbol_type.as_deref() == Some("button") {
                    self.button(&t, 0)
                } else {
                    let mut body = Vec::new();
                    let mut prev = BTreeMap::new();
                    let frames = self.timeline_frames(&t, 0, &mut body, &mut prev);
                    let id = self.alloc();
                    let mut b = Vec::new();
                    b.extend_from_slice(&id.to_le_bytes());
                    b.extend_from_slice(&(frames as u16).to_le_bytes());
                    b.extend(body);
                    b.extend(tag_bytes(&Tag::End, v));
                    self.defs.extend(raw_tag(39, &b));
                    // 9-slice guides follow the clip (as legacy 5.5 publishes them).
                    let content = self.renderer.timeline_bounds(&t, 0, false);
                    if let Some(r) = scale_grid(&sym, content) {
                        self.defs.extend(tag_bytes(
                            &Tag::DefineScalingGrid {
                                id,
                                splitter_rect: r,
                            },
                            v,
                        ));
                    }
                    id
                };
                self.defining.pop();
                for i in self.init_clips.get(name).into_iter().flatten() {
                    self.pending_init
                        .push((i.order.unwrap_or(0), id, i.actions.clone()));
                }
                // An ActionScript 2.0 linkage identifier (AS3 links classes with SymbolClass
                // instead).
                if self.settings.as_version <= 2
                    && (sym.linkage_export_for_as == Some(true)
                        || sym.linkage_export_for_rs == Some(true))
                    && let Some(ident) = sym.linkage_identifier.as_deref().filter(|s| !s.is_empty())
                {
                    self.defs.extend(export_assets(&[(id, ident)]));
                }
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Button(addr) => {
                let Some(PageElement::SymbolInstance(i)) = self.elements.get(addr) else {
                    return None;
                };
                let name = i.library_item_name.clone().unwrap_or_default();
                if !self.symbols.contains_key(&name) {
                    self.note(true, "", format!("The symbol \"{name}\" is missing."));
                    return None;
                }
                if self.defining.contains(&name) {
                    return None;
                }
                // Without `on()` handlers, the instances of a button share its one DefineButton2;
                // an imported one is imported.
                let plain = self.button_handlers.get(addr).is_none_or(Vec::is_empty);
                let menu = self.tracks_as_menu(*addr);
                if let (true, true, Some(&id)) = (plain, menu, self.menu_buttons.get(&name)) {
                    self.ids.insert(key.clone(), id);
                    return Some(id);
                }
                if self.imported(&name) || (plain && !menu) {
                    let id = self.define(&Key::Symbol(name))?;
                    self.ids.insert(key.clone(), id);
                    return Some(id);
                }
                if !self.shown_symbols.contains(&name) {
                    self.shown_symbols.push(name.clone());
                }
                self.defining.push(name.clone());
                let id = self.button(&TimelineRef::Symbol(name.clone()), *addr);
                self.defining.pop();
                if plain {
                    self.menu_buttons.insert(name.clone(), id);
                    // The symbol's class goes with it when no other instance came before.
                    self.ids.entry(Key::Symbol(name.clone())).or_insert(id);
                    if !self.symbol_order.contains(&name) {
                        self.symbol_order.push(name);
                    }
                }
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Text(addr) => {
                let Some(PageElement::Text(t)) = self.elements.get(addr).cloned() else {
                    return None;
                };
                let id = if t.kind == "DOMStaticText" && !self.static_as_field(&t) {
                    self.define_static_text(&t)?
                } else {
                    self.define_edit_text(&t)?
                };
                // Texts that come out the same share one.
                self.first_keys.entry(id).or_insert_with(|| key.clone());
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Video(name) => {
                let data = self.video_data(name)?;
                let (width, height) = video_size(data);
                // Embedded video: its frame count and codec.
                let media = ide_xfl::video::decode(data).filter(|v| v.codec != 0);
                let codec = match media.as_ref().map_or(0, |v| v.codec) {
                    2 => swf::VideoCodec::H263,
                    3 => swf::VideoCodec::ScreenVideo,
                    4 => swf::VideoCodec::Vp6,
                    5 => swf::VideoCodec::Vp6WithAlpha,
                    6 => swf::VideoCodec::ScreenVideoV2,
                    7 => swf::VideoCodec::H264,
                    _ => swf::VideoCodec::None,
                };
                let num_frames = media
                    .as_ref()
                    .map_or(0, |m| m.frames.len().min(65535) as u16);
                let id = self.alloc();
                let t = Tag::DefineVideoStream(swf::DefineVideoStream {
                    id,
                    num_frames,
                    width,
                    height,
                    is_smoothed: false,
                    deblocking: swf::VideoDeblocking::UseVideoPacketValue,
                    codec,
                });
                self.defs.extend(tag_bytes(&t, v));
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Exported(addr) => {
                let id = self.exported_bitmap(*addr)?;
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Bitmap(name) => {
                let id = self.alloc();
                let tags = self.bitmap_tags(name, id)?;
                self.defs.extend(tags);
                let items = self.doc.dom.media.iter().flat_map(|l| l.iter());
                let item = items
                    .filter(|i| i.kind == "DOMBitmapItem")
                    .find(|i| i.name.as_ref() == Some(name));
                if let Some(ident) = item.and_then(|i| self.shared_as(i)) {
                    self.defs.extend(export_assets(&[(id, &ident)]));
                }
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Font(name) => {
                let id = match self.font_items.get(name)? {
                    FontItem::Glyphs(k, fi) => {
                        let (k, fi) = (k.clone(), *fi);
                        self.font_id(&k, fi)
                    }
                    FontItem::Cff(face, chars) => {
                        let (face, chars) = (face.clone(), chars.clone());
                        let id = self.alloc();
                        match text::define_font4(id, &face, &chars) {
                            Ok(t) => self.defs.extend(t),
                            Err(e) => {
                                self.note(
                                    false,
                                    "",
                                    format!("The font \"{name}\" is left out: {e}"),
                                );
                                return None;
                            }
                        }
                        id
                    }
                };
                let fonts = self.doc.dom.fonts.iter().flat_map(|l| l.iter());
                let item = fonts.into_iter().find(|i| i.name.as_ref() == Some(name));
                if let Some(ident) = item.and_then(|i| self.shared_as(i)) {
                    self.defs.extend(export_assets(&[(id, &ident)]));
                }
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Sound(name) => {
                let it = self.sounds.get(name)?.clone();
                let Some(src) = sound::source(&self.doc, &it) else {
                    self.note(
                        false,
                        "",
                        format!("The sound \"{name}\" has no sound data: it is left out."),
                    );
                    return None;
                };
                let a = self.settings.audio;
                let by_settings =
                    a.override_sounds || (it.export_format.is_none() && it.export_bits.is_none());
                if by_settings && a.event_disabled {
                    return None;
                }
                let speech = if by_settings {
                    a.event.1 == 18
                } else {
                    it.export_format != Some(1) && it.export_bits == Some(18)
                };
                if speech && !self.speech_noted {
                    self.speech_noted = true;
                    self.note(
                        false,
                        "",
                        "Speech compression isn't available: sounds set to it are published as MP3.",
                    );
                }
                // Export device sounds: the device file itself, as format 15 with no sample count
                // (legacy 5.5, any player).
                let device = self
                    .settings
                    .device_sounds
                    .then_some(it.device_sound_href.as_deref())
                    .flatten()
                    .filter(|h| !h.is_empty())
                    .and_then(|h| {
                        let p = PathBuf::from(h);
                        let p = if p.is_absolute() {
                            p
                        } else {
                            self.opts.fla_dir.clone().unwrap_or_default().join(p)
                        };
                        std::fs::read(&p).ok()
                    });
                let e = sound::event_export(&it, &src, &a);
                let id = self.alloc();
                let defined = match device {
                    Some(bytes) => {
                        let mut body = id.to_le_bytes().to_vec();
                        body.push(0xF0);
                        body.extend(0u32.to_le_bytes());
                        body.extend(bytes);
                        Some((body, true))
                    }
                    None => sound::define_sound(id, &it, &src, &e),
                };
                let Some((body, _)) = defined else {
                    self.note(
                        false,
                        "",
                        format!("The sound \"{name}\" couldn't be read: it is left out."),
                    );
                    return None;
                };
                self.defs.extend(raw_tag(14, &body));
                // Exported for ActionScript 2.0: its identifier follows it.
                if let Some(ident) = self.shared_as(&it) {
                    self.defs.extend(export_assets(&[(id, &ident)]));
                }
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Morph(addr) => {
                let m = self.morphs.get(addr)?.clone();
                let doc = self.doc.clone();
                let mut names: Vec<String> = Vec::new();
                let mut ids = |n: &str| -> Option<(u16, bool)> {
                    let i = intern_name(&mut names, n);
                    Some((i, ide_render::bitmaps::Bitmaps::smoothing(&doc, n)))
                };
                let stored = m.start.morph_shape.as_ref()?;
                let stored = ide_render::morph::stored(stored, &m.start, &m.end, &mut ids)?;
                // Bitmap fills: their bitmaps defined first.
                let real: Vec<u16> = names
                    .iter()
                    .map(|n| self.define(&Key::Bitmap(n.clone())).unwrap_or(0))
                    .collect();
                let bitmap = |i: u16| real.get(i as usize).copied().unwrap_or(0);
                let id = self.alloc();
                let bytes = morph::define_morph(id, &stored, &bitmap);
                self.defs.extend(bytes);
                self.ids.insert(key.clone(), id);
                Some(id)
            }
            Key::Element(_) | Key::TextBorder(_) | Key::Merged(_) => {
                let (def, names) = match key {
                    Key::Merged(addrs) => {
                        // The topmost part's bitmaps come first.
                        let mut parts: Vec<_> = addrs
                            .iter()
                            .filter_map(|&(a, m)| self.part_shape(a, m))
                            .collect();
                        let mut names: Vec<String> = Vec::new();
                        for n in parts.iter().rev().flat_map(|(_, own)| own.iter().rev()) {
                            if !names.contains(n) {
                                names.push(n.clone());
                            }
                        }
                        names.reverse();
                        for (d, own) in &mut parts {
                            let at: Vec<u16> = own
                                .iter()
                                .filter_map(|n| Some(names.iter().position(|x| x == n)? as u16))
                                .collect();
                            shapes::renumber_bitmaps(d, &at);
                        }
                        let parts: Vec<_> = parts.into_iter().map(|p| p.0).collect();
                        (shapes::merged(&parts)?, names)
                    }
                    Key::TextBorder(addr) => self.cached_shape(*addr, true)?,
                    Key::Element(addr) => self.cached_shape(*addr, false)?,
                    _ => return None,
                };
                // Bitmap fills: their bitmaps defined first, the last (topmost) one first.
                let mut real: Vec<u16> = names
                    .iter()
                    .rev()
                    .map(|n| self.define(&Key::Bitmap(n.clone())).unwrap_or(0))
                    .collect();
                real.reverse();
                let bitmap = |i: u16| match i {
                    u16::MAX => i,
                    _ => {
                        let i = usize::from(i & !shapes::INSTANCE);
                        real.get(i).copied().unwrap_or(0)
                    }
                };
                // Identical shapes, up to a translation, share one character, as in legacy 5.5: the
                // first is written where it is, the others placed moved.
                let mut def = def;
                shapes::minimal_styles(&mut def);
                let (ox, oy) = shapes::origin(&def);
                let same = same_key(&def, &names);
                let grouped = matches!(key, Key::Element(a) if self.grouped.contains(a));
                self.last_copy
                    .insert(same.clone(), written(def.clone(), grouped));
                let id = match self.shapes.get(&same) {
                    Some(&(id, x, y)) => {
                        if (ox, oy) != (x, y) {
                            self.offsets.insert(key.clone(), (ox - x, oy - y));
                        }
                        self.ids.insert(key.clone(), id);
                        return Some(id);
                    }
                    None => self.alloc(),
                };
                // The copy written is the last met in the library's movie clips and buttons,
                // else the last one published (a first pass's), else this one: where it is, or
                // at the origin when it is in a group.
                let (def, origin) = match self.reps.get(&same).or_else(|| self.prefer.get(&same)) {
                    Some(r) => r.clone(),
                    None => written(def, grouped),
                };
                self.written_copy
                    .insert(same.clone(), (def.clone(), origin));
                if (ox, oy) != origin {
                    self.offsets
                        .insert(key.clone(), (ox - origin.0, oy - origin.1));
                }
                let shape = convert::shape(&shapes::with_placeholders(&def), id, &bitmap, v);
                self.defs.extend(convert::shape_tag(&shape, v));
                self.shapes.insert(same, (id, origin.0, origin.1));
                self.first_keys.insert(id, key.clone());
                self.ids.insert(key.clone(), id);
                Some(id)
            }
        }
    }
}
