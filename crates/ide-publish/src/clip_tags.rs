//! Compiled clips and video.

use crate::*;

/// A video item's size from its data file (`bin/*.dat`): legacy 5.5's for a video object for
/// ActionScript has 160 × 120 as 16-bit numbers at bytes 29 and 33.
pub(crate) fn video_size(d: &[u8]) -> (u16, u16) {
    let at = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    match (at(29), at(33)) {
        (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
        _ => (160, 120),
    }
}

/// An ExportAssets tag, with the long header legacy 5.5 always gives it.
pub(crate) fn export_assets(list: &[(u16, &str)]) -> Vec<u8> {
    let mut body = (list.len() as u16).to_le_bytes().to_vec();
    for (id, name) in list {
        body.extend_from_slice(&id.to_le_bytes());
        body.extend_from_slice(name.as_bytes());
        body.push(0);
    }
    raw_tag(56, &body)
}

impl Publisher<'_> {
    /// Compiled clip item `name`'s movie, read once.
    pub(crate) fn compiled_clip(&mut self, name: &str) -> Option<std::rc::Rc<compiled_clip::Clip>> {
        if let Some(c) = self.clips.get(name) {
            return c.clone();
        }
        // ActionScript 3.0: the component's SWC (from the document's `swcCache`), its
        // `library.swf` as the movie.
        if self.settings.as_version >= 3 {
            let clip = self.as3_clip_movie(name);
            if clip.is_none() {
                self.note(
                    true,
                    "",
                    format!("The compiled clip \"{name}\" (an ActionScript 3.0 component) couldn't be read from its SWC."),
                );
            }
            self.clips.insert(name.to_owned(), clip.clone());
            return clip;
        }
        let item = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name));
        let clip = item.and_then(|item| {
            let attr = |k: &str| {
                item.extra
                    .attrs
                    .iter()
                    .find(|(a, _)| a == k)
                    .map(|(_, v)| v.as_str())
            };
            let data = self
                .doc
                .other
                .get(&format!("bin/{}", attr("swfScmHRef")?))?;
            compiled_clip::Clip::read(data, attr("rootSymbolLinkageID").unwrap_or(name))
        });
        if item.is_some() && clip.as_ref().is_none_or(|c| c.root.is_none()) {
            self.note(
                true,
                "",
                format!("The compiled clip \"{name}\" couldn't be read."),
            );
        }
        let clip = clip.filter(|c| c.root.is_some()).map(std::rc::Rc::new);
        self.clips.insert(name.to_owned(), clip.clone());
        clip
    }

    /// An ActionScript 3.0 compiled clip's movie: the `library.swf` of the SWC its item's
    /// `hashKey` names in the document's `swcCache` (`bin/<href>`, as FLVPlayback's). The SWC is
    /// kept for the compiler's library path.
    pub(crate) fn as3_clip_movie(
        &mut self,
        name: &str,
    ) -> Option<std::rc::Rc<compiled_clip::Clip>> {
        let item = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))?;
        let attr = |k: &str| {
            item.extra
                .attrs
                .iter()
                .find(|(a, _)| a == k)
                .map(|(_, v)| v.clone())
        };
        let key = attr("hashKey")?;
        let root = attr("rootSymbolLinkageID").unwrap_or_else(|| name.to_owned());
        let href = self.doc.dom.extra.children.iter().find_map(|(_, n)| {
            let ide_xfl::xml::Node::Element(c) = n else {
                return None;
            };
            if c.name != "swcCache" {
                return None;
            }
            c.children_named("Swc")
                .find(|s| s.attr("hashKey") == Some(key.as_str()))
                .and_then(|s| s.attr("href").map(str::to_owned))
        })?;
        let swc = self.doc.other.get(&format!("bin/{href}"))?.to_vec();
        let files = ide_xfl::XflFiles::from_zip(&swc).ok()?;
        let lib = files.get("library.swf")?;
        let clip = compiled_clip::Clip::read(lib, &root).filter(|c| c.root.is_some())?;
        if !self.as3_swcs.iter().any(|(h, _)| *h == href) {
            self.as3_swcs.push((href, swc));
        }
        Some(std::rc::Rc::new(clip))
    }

    /// Defines an ActionScript 3.0 compiled clip's characters (those its root symbol uses) and
    /// returns its root's: each written before the first that uses it, renumbered and re-encoded as
    /// legacy 5.5 writes them (shapes and sprites through the movie's own encoders), its classes
    /// kept for SymbolClass.
    pub(crate) fn define_as3_clip(&mut self, name: &str) -> Option<u16> {
        // A compiled clip made from a symbol of this document (Convert to Compiled Clip) whose
        // class the symbol still exports: the symbol, once (one copy of Box; legacy 5.5 leaves the
        // instance out there, SplashCraft places it).
        let class = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))
            .and_then(|m| {
                m.extra
                    .attrs
                    .iter()
                    .find(|(k, _)| k == "rootSymbolLinkageID")
                    .map(|(_, v)| v.clone())
            });
        if let Some(class) = class {
            let own = self.doc.symbols.values().find_map(|f| {
                (f.item.linkage_export_for_as == Some(true)
                    && f.item.linkage_class_name.as_deref() == Some(class.as_str()))
                .then(|| f.item.name.clone())
                .flatten()
            });
            if let Some(sym) = own {
                return self.define(&Key::Symbol(sym));
            }
        }
        let clip = self.compiled_clip(name)?;
        let v = self.settings.version;
        let by_id: HashMap<u16, &compiled_clip::RawTag> = clip
            .tags
            .iter()
            .filter(|t| compiled_clip::defines(t.code) && t.body.len() >= 2)
            .map(|t| (u16::from_le_bytes([t.body[0], t.body[1]]), t))
            .collect();
        let mut map: HashMap<u16, u16> = self.as3_clip_ids.get(name).cloned().unwrap_or_default();
        let mut visiting = HashSet::new();
        let root = clip.root?;
        self.emit_as3_char(&clip, &by_id, &mut map, &mut visiting, root, v);
        let id = map.get(&root).copied();
        self.as3_clip_ids.insert(name.to_owned(), map);
        id
    }

    pub(crate) fn emit_as3_char(
        &mut self,
        clip: &compiled_clip::Clip,
        by_id: &HashMap<u16, &compiled_clip::RawTag>,
        map: &mut HashMap<u16, u16>,
        visiting: &mut HashSet<u16>,
        id: u16,
        v: u8,
    ) {
        if map.contains_key(&id) || !visiting.insert(id) {
            return;
        }
        let Some(t) = by_id.get(&id).copied() else {
            return;
        };
        for r in compiled_clip::as3_refs(t.code, &t.body, v) {
            self.emit_as3_char(clip, by_id, map, visiting, r, v);
        }
        let new = self.alloc();
        map.insert(id, new);
        self.flex_chars.insert(new);
        let mut buf = Vec::with_capacity(t.body.len() + 6);
        buf.extend_from_slice(&((t.code << 6) | 0x3f).to_le_bytes());
        buf.extend_from_slice(&(t.body.len() as u32).to_le_bytes());
        buf.extend_from_slice(&t.body);
        // Shapes and sprites written again as Flex's SWF transcoder writes them, as legacy 5.5
        // copies an AS3 component's characters (two style index bits for one style, 1-bit zero
        // translations, short PlaceObject2 headers).
        let bytes = match swf::read::Reader::new(&buf, v).read_tag() {
            Ok(tag @ (Tag::DefineShape(_) | Tag::DefineSprite(_))) => {
                match embed::rewrite(&tag, map) {
                    Ok(b) => b,
                    Err(_) => {
                        let mut body = compiled_clip::renumber(t.code, &t.body, map);
                        body[..2].copy_from_slice(&new.to_le_bytes());
                        raw_tag(t.code, &body)
                    }
                }
            }
            _ => {
                let mut body = compiled_clip::renumber(t.code, &t.body, map);
                body[..2].copy_from_slice(&new.to_le_bytes());
                raw_tag(t.code, &body)
            }
        };
        self.defs.extend(bytes);
        for n in clip.names_of(id) {
            if !self.as3_clip_classes.iter().any(|(_, c)| c == n) {
                self.as3_clip_classes.push((new, n.to_owned()));
            }
        }
    }

    /// Defines compiled clip `name`'s symbols (those its root symbol uses, that no other compiled
    /// clip brought yet) and returns its root symbol's character (`compiled_clip`'s notes).
    pub(crate) fn define_compiled_clip(&mut self, name: &str) -> Option<u16> {
        let clip = self.compiled_clip(name)?;
        // Its classes are placed (and numbered) before its symbols are written.
        let catalogs: Vec<(String, compiled_clip::Catalog)> = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .filter(|m| m.kind == "DOMCompiledClipItem")
            .filter_map(|m| {
                let text = m.extra.children.iter().find_map(|(_, n)| match n {
                    ide_xfl::xml::Node::Element(e) if e.name == "classProperties" => Some(e.text()),
                    _ => None,
                })?;
                Some((m.name.clone()?, compiled_clip::Catalog::read(&text)?))
            })
            .collect();
        if self.class_order.is_none() {
            self.class_order = Some(compiled_clip::ClassOrder::new(
                catalogs.iter().map(|(_, c)| c),
            ));
        }
        if let Some(cat) = catalogs.iter().find(|(n, _)| n == name).map(|(_, c)| c)
            && let Some(mut order) = self.class_order.take()
        {
            let from = order.define(cat);
            self.number_classes(&order, from);
            self.class_order = Some(order);
        }
        // The characters to write: reachable from the root, stopping at symbols already in
        // the movie (by export name).
        let mut map: HashMap<u16, u16> = HashMap::new();
        let mut need: HashSet<u16> = HashSet::new();
        let by_id: HashMap<u16, &compiled_clip::RawTag> = clip
            .tags
            .iter()
            .filter(|t| t.code != 56 && t.code != 59 && t.body.len() >= 2)
            .map(|t| (u16::from_le_bytes([t.body[0], t.body[1]]), t))
            .collect();
        let mut stack: Vec<u16> = clip.root.into_iter().collect();
        while let Some(c) = stack.pop() {
            if need.contains(&c) || map.contains_key(&c) {
                continue;
            }
            if let Some(&id) = clip.names_of(c).find_map(|n| self.clip_exports.get(n)) {
                map.insert(c, id);
                continue;
            }
            need.insert(c);
            if let Some(t) = by_id.get(&c) {
                stack.extend(
                    compiled_clip::refs(t.code, &t.body)
                        .into_iter()
                        .map(|(_, r)| r),
                );
            }
        }
        // Each character is written when first needed, from the root symbol down: the characters it
        // uses first, then it and its export names (legacy 5.5 writes a symbol's parts just before
        // it, not where the clip's movie has them).
        let mut visiting = HashSet::new();
        if let Some(root) = clip.root {
            self.emit_clip_char(&clip, &by_id, &need, &mut map, &mut visiting, root);
        }
        // A class several clips have: the newest copy, by their catalogs' time stamps (the UI
        // components' EventDispatcher over DataBindingClasses' older one), else the first.
        let stamps = catalogs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| c.modified.clone())
            .unwrap_or_default();
        for (n, c) in &clip.classes {
            let stamp = stamps.get(n).copied();
            match self.clip_classes.iter().position(|(m, _)| m == n) {
                None => {
                    self.clip_classes.push((n.clone(), c.clone()));
                    if let Some(s) = stamp {
                        self.clip_class_stamps.insert(n.clone(), s);
                    }
                }
                Some(i) => {
                    if let (Some(s), Some(&old)) = (stamp, self.clip_class_stamps.get(n))
                        && s > old
                    {
                        self.clip_classes[i].1 = c.clone();
                        self.clip_class_stamps.insert(n.clone(), s);
                    }
                }
            }
        }
        clip.root.and_then(|r| map.get(&r).copied())
    }

    /// Writes compiled clip character `id` (after the characters it uses), its export names
    /// and its `#initclip` blocks.
    pub(crate) fn emit_clip_char(
        &mut self,
        clip: &compiled_clip::Clip,
        by_id: &HashMap<u16, &compiled_clip::RawTag>,
        need: &HashSet<u16>,
        map: &mut HashMap<u16, u16>,
        visiting: &mut HashSet<u16>,
        id: u16,
    ) {
        if map.contains_key(&id) || !need.contains(&id) || !visiting.insert(id) {
            return;
        }
        let Some(t) = by_id.get(&id).copied() else {
            return;
        };
        for (_, r) in compiled_clip::refs(t.code, &t.body) {
            self.emit_clip_char(clip, by_id, need, map, visiting, r);
        }
        let mut body = compiled_clip::renumber(t.code, &t.body, map);
        if t.code == 39 {
            body = compiled_clip::reheader_sprite(&body);
        }
        let mut key = body.clone();
        key[..2].copy_from_slice(&[0, 0]);
        let unnamed = clip.names_of(id).next().is_none();
        if unnamed && let Some(&same) = self.clip_bodies.get(&(t.code, key.clone())) {
            map.insert(id, same);
            return;
        }
        let new = self.alloc();
        map.insert(id, new);
        body[..2].copy_from_slice(&new.to_le_bytes());
        if t.code == 39 {
            self.clip_sprites.insert(new);
        }
        self.clip_bodies.insert((t.code, key), new);
        self.defs.extend(raw_tag(t.code, &body));
        let names: Vec<String> = clip
            .names_of(id)
            .filter(|n| !n.starts_with("__Packages.") && !self.clip_exports.contains_key(*n))
            .map(str::to_owned)
            .collect();
        for n in names {
            self.defs.extend(export_assets(&[(new, &n)]));
            self.clip_exports.insert(n, new);
        }
        for code in clip.init.get(&id).into_iter().flatten() {
            self.pending_init.push((0, new, code.clone()));
        }
    }

    /// Gives ids to the compiled clips' classes placed from `from` on.
    pub(crate) fn number_classes(&mut self, order: &compiled_clip::ClassOrder, from: usize) {
        for c in &order.done[from..] {
            if !self.clip_class_ids.contains_key(c) {
                let id = self.alloc();
                self.clip_class_ids.insert(c.clone(), id);
            }
        }
    }

    /// Video item `name`'s data file.
    pub(crate) fn video_data(&self, name: &str) -> Option<&[u8]> {
        let item = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(name))?;
        let href = item.video_data_href.as_deref()?;
        self.doc.other.get(&format!("bin/{href}"))
    }

    /// Embedded video `name`'s frame count (`None` for a video object for ActionScript).
    pub(crate) fn video_frames(&self, name: &str) -> Option<u32> {
        let v = ide_xfl::video::decode(self.video_data(name)?)?;
        (v.codec != 0).then_some(v.frames.len() as u32)
    }

    /// The VideoFrame tags of this frame's embedded videos: each video whose frame changed writes
    /// it (after the frame's placements; an empty frame writes none).
    pub(crate) fn video_frame_tags(
        &self,
        prev: &BTreeMap<u16, Placed>,
        now: &BTreeMap<u16, Placed>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        for (depth, p) in now {
            let Some(r) = p.video else { continue };
            if prev
                .get(depth)
                .is_some_and(|q| q.id == p.id && q.video == Some(r))
            {
                continue;
            }
            let Some(name) = self.ids.iter().find_map(|(k, &id)| match k {
                Key::Video(n) if id == p.id => Some(n),
                _ => None,
            }) else {
                continue;
            };
            let Some(v) = self.video_data(name).and_then(ide_xfl::video::decode) else {
                continue;
            };
            let n = usize::from(r);
            if v.frames.get(n).is_none_or(|f| f.1.is_empty()) {
                continue;
            }
            let Some(data) = v.published(n) else {
                continue;
            };
            let mut body = p.id.to_le_bytes().to_vec();
            body.extend(r.to_le_bytes());
            body.extend(data);
            out.extend(raw_tag(61, &body));
        }
        out
    }
}
