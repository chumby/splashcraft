//! Buttons.

use crate::*;

impl<'o> Publisher<'o> {
    /// Whether the library symbol `name` is a button.
    pub(crate) fn is_button(&self, name: Option<&str>) -> bool {
        name.and_then(|n| self.symbols.get(n))
            .and_then(|k| self.doc.symbols.get(k))
            .is_some_and(|s| s.item.symbol_type.as_deref() == Some("button"))
    }

    /// A button symbol as DefineButton2, as legacy 5.5 writes it: the Up, Over, Down and Hit states
    /// are frames 1 to 4, a state past the last frame showing the last frame; in the Hit state a
    /// movie clip of one shape is that shape. Records go by depth, one per run of states showing
    /// the same thing. Then the instance's `on (…)` handlers.
    pub(crate) fn button(&mut self, t: &TimelineRef, inst: usize) -> u16 {
        let doc = self.doc.clone();
        let (plan, count) = match timeline_in(&doc, &self.symbols, t) {
            Some(tl) => (self.plan(t, tl), tl.frame_count().max(1)),
            None => (
                Plan {
                    timeline: t.clone(),
                    order: Vec::new(),
                    masks: Vec::new(),
                    spans: HashMap::new(),
                },
                1,
            ),
        };
        // Per depth, per state: what it shows, and the masks it is under (b7).
        type States = [Option<(Shown, Vec<usize>)>; 4];
        let mut at: BTreeMap<u16, States> = BTreeMap::new();
        for state in 0..4u32 {
            let list = self.frame_list(&plan, state.min(count - 1), false);
            let masks: Vec<(u16, u16, usize)> = list
                .iter()
                .filter_map(|(&d, p)| Some((d, p.clip_depth?, p.source)))
                .collect();
            for (depth, p) in list {
                let under = masks.iter().filter(|m| m.0 < depth && depth < m.1);
                let under: Vec<usize> = under.map(|m| m.2).collect();
                let (filters, blend) = (p.display.filters, p.display.blend);
                let mut shown = (p.id, p.matrix, p.color, p.source, filters, blend);
                // (A 3D clip stays a clip: its matrix3D is set as the others'.)
                let turned = matches!(self.elements.get(&p.inst),
                    Some(PageElement::SymbolInstance(i)) if is_3d(i));
                if state == 3
                    && !turned
                    && let Some(name) = self.library_name(p.inst)
                    && let Some((id, m)) = self.hit_shape(&name)
                {
                    (shown.0, shown.1) = (id, concat(&p.matrix, &m));
                }
                // A button's records can't clip: legacy 5.5 writes the mask like the others, and
                // again at the depth it would clip up to, without the instance's own matrix (b1 to
                // b8).
                if let Some(end) = p.clip_depth {
                    let again = (shown.0, p.outer, shown.2, shown.3, None, None);
                    at.entry(end).or_default()[state as usize] = Some((again, under.clone()));
                }
                at.entry(depth).or_default()[state as usize] = Some((shown, under));
            }
        }
        // Cache as Bitmap does nothing in a button, which the Output panel says (d.out).
        if let (TimelineRef::Symbol(button), Some(tl)) = (t, timeline_in(&doc, &self.symbols, t)) {
            for l in tl.layers.iter().flat_map(|l| l.iter()) {
                for f in l.frames.iter().flat_map(|l| l.iter()) {
                    let mut inside = Vec::new();
                    for e in f.elements.iter().flat_map(|l| l.iter()) {
                        instances(e, &mut inside);
                    }
                    if inside.iter().any(|i| i.cache_as_bitmap == Some(true)) {
                        let place = format!(
                            "Symbol={button}, layer={}, frame={}",
                            l.name.as_deref().unwrap_or_default(),
                            f.index.unwrap_or(0) + 1
                        );
                        let text = "Runtime bitmap caching is not supported in buttons.";
                        if !self
                            .messages
                            .iter()
                            .any(|m| m.location == place && m.text == text)
                        {
                            self.note(false, &place, text);
                        }
                    }
                }
            }
        }
        // A state at a time, each depth's record for it and the states after it that show the same.
        let mut records = Vec::new();
        for s in 0..4 {
            for (depth, states) in &at {
                let Some(shown) = &states[s] else {
                    continue;
                };
                if s > 0 && states[s - 1].as_ref() == Some(shown) {
                    continue;
                }
                let mut flags = 0u8;
                for (n, _) in states[s..]
                    .iter()
                    .enumerate()
                    .take_while(|(_, x)| x.as_ref() == Some(shown))
                {
                    flags |= 1 << (s + n);
                }
                let shown = &shown.0;
                flags |= if shown.4.is_some() { 0x10 } else { 0 };
                flags |= if shown.5.is_some() { 0x20 } else { 0 };
                records.push(flags);
                records.extend_from_slice(&shown.0.to_le_bytes());
                records.extend_from_slice(&depth.to_le_bytes());
                records.extend(convert::matrix_record(&shown.1));
                records.extend(convert::cxform_record(shown.2.as_ref()));
                records.extend(shown.4.iter().flatten());
                records.extend(shown.5);
            }
        }
        records.push(0);
        // Its sounds: a sound starting on a state's frame plays on the change to that state (Up:
        // back to idle, Over, Down, Hit: released), each defined before the button. A Stop sound is
        // left out.
        let mut sounds: [Option<(u16, Vec<u8>)>; 4] = Default::default();
        if let Some(tl) = timeline_in(&doc, &self.symbols, t) {
            let layers: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
            for (state, slot) in sounds.iter_mut().enumerate() {
                let f = sound_frames(&layers).into_iter().find(|f| {
                    f.index.unwrap_or(0) as usize == state
                        && f.sound_sync.as_deref() != Some("stop")
                });
                if let Some(f) = f
                    && let Some(sid) =
                        self.define(&Key::Sound(f.sound_name.clone().unwrap_or_default()))
                {
                    *slot = Some((sid, sound::sound_info(&f)));
                }
            }
        }
        let id = self.button_tag(inst, &records);
        if sounds.iter().any(Option::is_some) {
            let mut b = id.to_le_bytes().to_vec();
            for s in &sounds {
                match s {
                    Some((sid, info)) => {
                        b.extend_from_slice(&sid.to_le_bytes());
                        b.extend_from_slice(info);
                    }
                    None => b.extend_from_slice(&[0, 0]),
                }
            }
            self.defs.extend(raw_tag(17, &b));
        }
        id
    }

    /// Writes the DefineButton2 of the button instance at `inst`: its state `records` and the
    /// instance's handlers.
    pub(crate) fn button_tag(&mut self, inst: usize, records: &[u8]) -> u16 {
        let handlers = self.button_handlers.get(&inst).cloned().unwrap_or_default();
        let mut actions = Vec::new();
        for (k, h) in handlers.iter().enumerate() {
            let size = if k + 1 == handlers.len() {
                0
            } else {
                4 + h.actions.len()
            };
            actions.extend_from_slice(&(size as u16).to_le_bytes());
            actions.extend_from_slice(&h.button_condition().to_le_bytes());
            actions.extend_from_slice(&h.actions);
        }
        let id = self.alloc();
        let mut body = Vec::new();
        body.extend_from_slice(&id.to_le_bytes());
        // Track as Menu Item (b4 and b5).
        body.push(u8::from(self.tracks_as_menu(inst)));
        let offset = if actions.is_empty() {
            0
        } else {
            2 + records.len()
        };
        body.extend_from_slice(&(offset as u16).to_le_bytes());
        body.extend(records);
        body.extend(actions);
        self.defs.extend(short_or_long(34, &body));
        id
    }

    /// Whether the button instance at `addr` tracks as a menu item.
    pub(crate) fn tracks_as_menu(&self, addr: usize) -> bool {
        matches!(self.elements.get(&addr),
            Some(PageElement::SymbolInstance(i)) if i.track_as_menu == Some(true))
    }

    /// A movie clip whose first frame is one shape: that shape's character and matrix (a
    /// button's Hit state shows it so).
    pub(crate) fn hit_shape(&mut self, name: &str) -> Option<(u16, swf::Matrix)> {
        if self.is_button(Some(name)) {
            return None;
        }
        let doc = self.doc.clone();
        let tl = timeline_in(&doc, &self.symbols, &TimelineRef::Symbol(name.to_owned()))?;
        let mut leaves = Vec::new();
        for l in tl.layers.iter().flat_map(|l| l.iter()) {
            leaves.extend(self.layer_leaves(l, None, 0));
        }
        let [leaf] = &leaves[..] else {
            return None;
        };
        let base = match leaf.key {
            Key::Element(_) | Key::Merged(_) => leaf.matrix,
            _ => return None,
        };
        let id = self.define(&leaf.key)?;
        let m = match self.offsets.get(&leaf.key) {
            Some(&(dx, dy)) => concat(
                &base,
                &swf::Matrix::translate(swf::Twips::new(dx), swf::Twips::new(dy)),
            ),
            None => base,
        };
        Some((id, m))
    }
}
