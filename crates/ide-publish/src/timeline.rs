//! Timelines: what is on each frame, spans, and the frames' tags.

use crate::*;

/// What a button record shows: character, matrix, colour transform.
/// What a button state shows at a depth: the character, matrix, colour, the element, its
/// filters and blend mode.
pub(crate) type Shown = (
    u16,
    swf::Matrix,
    Option<swf::ColorTransform>,
    usize,
    Option<Vec<u8>>,
    Option<u8>,
);

/// Elements that are one object over consecutive keyframes.
pub(crate) struct Obj {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) weight: u16,
    /// (span, entry) of each.
    pub(crate) entries: Vec<(usize, usize)>,
}

/// How a timeline's layers map to depths.
pub(crate) struct Plan {
    pub(crate) timeline: TimelineRef,
    pub(crate) order: Vec<usize>,
    /// Per layer: the layer it is masked by (its parent mask layer), and whether it is a mask.
    pub(crate) masks: Vec<(Option<usize>, bool)>,
    /// Per layer: its keyframe spans' depths.
    pub(crate) spans: HashMap<usize, Vec<Span>>,
}

impl Plan {
    /// Whether mask layer `i` has layers under it.
    pub(crate) fn has_masked(&self, i: usize) -> bool {
        let mut under = self.order.iter().map(|&j| self.masks[j]);
        under.any(|(m, mask)| m == Some(i) && !mask)
    }
}

/// The depths of one keyframe span of a layer, or of a part of it (a frame where a graphic
/// animates, the frames a mask is there).
#[derive(Debug, Clone, Default)]
pub(crate) struct Span {
    pub(crate) start: u32,
    /// Exclusive.
    pub(crate) end: u32,
    /// Per display-list entry of the keyframe: its depth (none: merged into a shape above).
    pub(crate) depths: Vec<Option<u16>>,
    /// Entries that are a run of shapes written as one: the shapes' addresses and matrices,
    /// bottom first.
    pub(crate) merged: HashMap<usize, Vec<(usize, [i32; 6])>>,
    /// A mask layer's span: the depth its content clips up to.
    pub(crate) clip: Option<u16>,
}

/// A tag's header and body, long form.
/// A symbol's 9-slice guides (`scaleGridLeft` … in pixels) as a DefineScalingGrid rectangle in
/// twips. A guide at or beyond the edge of the clip's content (`content`, twips, without strokes)
/// is moved one twip inside it (legacy 5.5: a left guide at -40.3 px of content from 0 publishes as
/// 1 twip).
pub(crate) fn scale_grid(
    sym: &ide_model::SymbolItem,
    content: Option<[f64; 4]>,
) -> Option<swf::Rectangle<swf::Twips>> {
    let t = |v: Option<f64>| v.map(|v| (v * 20.0).round() as i32);
    let mut r = [
        t(sym.scale_grid_left)?,
        t(sym.scale_grid_top)?,
        t(sym.scale_grid_right)?,
        t(sym.scale_grid_bottom)?,
    ];
    if let Some(c) = content.map(|c| c.map(|v| v.round() as i32)) {
        for i in 0..2 {
            if r[i] <= c[i] {
                r[i] = c[i] + 1;
            }
            if r[i + 2] >= c[i + 2] {
                r[i + 2] = c[i + 2] - 1;
            }
        }
    }
    Some(swf::Rectangle {
        x_min: swf::Twips::new(r[0]),
        x_max: swf::Twips::new(r[2]),
        y_min: swf::Twips::new(r[1]),
        y_max: swf::Twips::new(r[3]),
    })
}

pub(crate) fn timeline_key(t: &TimelineRef) -> String {
    match t {
        TimelineRef::Scene(i) => format!("scene:{i}"),
        TimelineRef::Symbol(n) => format!("symbol:{n}"),
    }
}

/// The graphic instances in `e` (itself, or in a group).
pub(crate) fn graphics<'e>(
    e: &'e PageElement,
    out: &mut Vec<&'e ide_model::element::SymbolInstance>,
) {
    let mut all = Vec::new();
    instances(e, &mut all);
    out.extend(
        all.into_iter()
            .filter(|i| i.symbol_type.as_deref() == Some("graphic")),
    );
}

/// Whether an instance's Display ▸ Visible is off (movie clips and buttons have it).
pub(crate) fn hidden(i: &ide_model::element::SymbolInstance) -> bool {
    i.is_visible == Some(false) && i.symbol_type.as_deref() != Some("graphic")
}

/// The instances (their addresses) of `layers` that are hidden at some time while they stay on the
/// stage: in a run of keyframes holding the same symbol by the same name. Their placements all say
/// whether they show, others don't.
pub(crate) fn sometimes_hidden(layers: &[&Layer]) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    for l in layers {
        // Each run's instances and whether one is hidden; the last keyframe's runs by what
        // they hold (the how-manieth of its kind there).
        type Run = (Vec<usize>, bool);
        let mut runs: Vec<Run> = Vec::new();
        let mut last: HashMap<(Option<&str>, Option<&str>, usize), usize> = HashMap::new();
        for f in l.frames.iter().flat_map(|l| l.iter()) {
            let mut here = Vec::new();
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                instances(e, &mut here);
            }
            let mut now = HashMap::new();
            for i in here {
                let (item, name) = (i.library_item_name.as_deref(), i.name.as_deref());
                let nth = (0..)
                    .find(|n| !now.contains_key(&(item, name, *n)))
                    .unwrap_or(0);
                let run = last.get(&(item, name, nth)).copied().unwrap_or_else(|| {
                    runs.push((Vec::new(), false));
                    runs.len() - 1
                });
                runs[run].0.push(i as *const _ as usize);
                runs[run].1 |= hidden(i);
                now.insert((item, name, nth), run);
            }
            last = now;
        }
        out.extend(runs.into_iter().filter(|r| r.1).flat_map(|r| r.0));
    }
    out
}

/// The symbol instances in `e` (itself, or in a group).
pub(crate) fn instances<'e>(
    e: &'e PageElement,
    out: &mut Vec<&'e ide_model::element::SymbolInstance>,
) {
    match e {
        PageElement::SymbolInstance(i) => out.push(i),
        PageElement::Group(g) => {
            for e in g.members.iter().flat_map(|l| l.iter()) {
                instances(e, out);
            }
        }
        _ => {}
    }
}

/// Whether a class's own name is among `names` (`names_in_scripts`).
pub(crate) fn in_names(names: &HashSet<String>, class: Option<&str>) -> bool {
    class.is_some_and(|c| names.contains(c.rsplit('.').next().unwrap_or(c)))
}

/// When an item was made, from its item ID (`6b0a2648-00003f0d`: both parts grow).
pub(crate) fn creation(id: Option<&str>) -> Option<(u64, u64)> {
    let (a, b) = id?.split_once('-')?;
    Some((
        u64::from_str_radix(a, 16).ok()?,
        u64::from_str_radix(b, 16).ok()?,
    ))
}

pub(crate) fn timeline_in<'d>(
    doc: &'d Document,
    symbols: &HashMap<String, String>,
    t: &TimelineRef,
) -> Option<&'d Timeline> {
    match t {
        TimelineRef::Scene(_) => doc.timeline(t),
        TimelineRef::Symbol(n) => symbols
            .get(n)
            .and_then(|k| doc.symbols.get(k))
            .and_then(|s| s.item.timeline()),
    }
}

impl<'o> Publisher<'o> {
    /// Writes timeline `t`'s frames into `out` (its frame 0 is frame `start` of the timeline
    /// being written, for the class blocks' export frame), diffing against `prev`. Returns
    /// how many frames it has.
    pub(crate) fn timeline_frames(
        &mut self,
        t: &TimelineRef,
        start: u32,
        out: &mut Vec<u8>,
        prev: &mut BTreeMap<u16, Placed>,
    ) -> u32 {
        // Elements are known by their address in the document, so the document is read
        // directly (never a copy).
        let doc = self.doc.clone();
        let Some(tl) = timeline_in(&doc, &self.symbols, t) else {
            return 0;
        };
        let v = self.settings.version;
        let count = tl.frame_count().max(1);
        let plan = self.plan(t, tl);
        let layers: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
        let key = timeline_key(t);
        let main = matches!(t, TimelineRef::Scene(_));
        // Sounds: the head (a stream's, or the movie's playback format), the event sounds
        // starting at each frame, the stream's blocks.
        let sound_frames = sound_frames(&layers);
        let video_audio = self.video_audio(&layers);
        let stream = self.timeline_stream(&sound_frames, video_audio);
        let head = match (&stream, self.playback) {
            (Some(st), Some(pb)) => Some(st.head(pb)),
            // Every movie clip of a movie with event sounds has one, sound or not (Ruffle's
            // avm1/sound test, published by legacy 5.5); a movie whose only sound is a stream has
            // none (corpus: 98 SWFs with event sounds have them, 11 with only a stream don't;
            // kitten_cs55).
            (None, Some(pb)) if self.event_sounds && (!main || start == 0) => {
                Some((45, vec![pb, 0, 0, 0]))
            }
            _ => None,
        };
        let flagged = if v >= 11 {
            sometimes_hidden(&layers)
        } else {
            self.invisible_unsupported(t, &layers);
            Default::default()
        };
        for frame in 0..count {
            if frame == 0
                && let Some((code, body)) = &head
            {
                out.extend(short_or_long(*code, body));
            }
            // This frame's event sounds. In a movie clip, defined before it; on the main timeline,
            // after the frame's placements, just before they start.
            let start_sounds = |me: &mut Self| {
                let mut starts = Vec::new();
                for f in sound_frames
                    .iter()
                    .filter(|f| f.index.unwrap_or(0) == frame)
                    .filter(|f| f.sound_sync.as_deref() != Some("stream"))
                {
                    if let Some(id) =
                        me.define(&Key::Sound(f.sound_name.clone().unwrap_or_default()))
                    {
                        let mut body = id.to_le_bytes().to_vec();
                        body.extend(sound::sound_info(f));
                        starts.push(body);
                    }
                }
                starts
            };
            let mut starts = if main { Vec::new() } else { start_sounds(self) };
            let mut now = self.frame_list(&plan, frame, main);
            for p in now.values_mut() {
                if p.display.visible.is_none() && flagged.contains(&p.inst) {
                    p.display.visible = Some(true);
                }
            }
            removals(prev, &now, v, out);
            // ActionScript 2.0 accessibility settings first, then the frame script, then (on the
            // main timeline) the definitions this frame is the first to use: the order legacy 5.5
            // writes.
            if self.settings.as_version <= 2 {
                for code in as2_accessibility(&doc, &layers, frame, main, main && start == 0) {
                    out.extend(raw_tag(12, &code));
                }
            }
            for code in self
                .scripts
                .get(&(key.clone(), frame))
                .into_iter()
                .flatten()
            {
                // Legacy 5.5 writes DoAction with the long header, whatever its length.
                out.extend(raw_tag(12, code));
            }
            // Classes exported in this frame: what is exported in the first frame is defined here.
            if main && start + frame + 1 == self.settings.as3.export_frame {
                for k in std::mem::take(&mut self.deferred) {
                    self.define(&k);
                }
            }
            if main {
                out.extend(std::mem::take(&mut self.defs));
            }
            // Labels.
            for l in &layers {
                if let Some(f) = l
                    .frames
                    .iter()
                    .flat_map(|l| l.iter())
                    .find(|f| f.index.unwrap_or(0) == frame)
                    && let Some(name) = f.name.as_deref()
                    && f.label_type.as_deref() != Some("comment")
                {
                    let s = swf::SwfStr::from_utf8_str(name);
                    out.extend(tag_bytes(
                        &Tag::FrameLabel(swf::FrameLabel {
                            label: s,
                            is_anchor: f.label_type.as_deref() == Some("anchor"),
                        }),
                        v,
                    ));
                }
            }
            // On the main timeline, the movie's frame (a later scene's ratios count on from
            // the scenes before).
            let at = if main { start + frame } else { frame };
            diff(prev, &now, v, at, &self.clip_handlers, out);
            out.extend(self.video_frame_tags(prev, &now));
            if main {
                starts = start_sounds(self);
                out.extend(std::mem::take(&mut self.defs));
            }
            for body in starts {
                let id = u16::from_le_bytes([body[0], body[1]]);
                match self.import_classes.get(&id) {
                    // StartSound2, by the imported sound's class.
                    Some((class, _)) => {
                        let mut b = class.clone().into_bytes();
                        b.push(0);
                        b.extend_from_slice(&body[2..]);
                        out.extend(short_or_long(89, &b));
                    }
                    None => out.extend(raw_tag(15, &body)),
                }
            }
            if let Some(st) = &stream
                && let Some(b) = frame
                    .checked_sub(st.start)
                    .and_then(|i| st.blocks.get(i as usize))
            {
                out.extend(raw_tag(19, b));
            }
            for p in now.values_mut() {
                p.pre.clear();
            }
            *prev = now;
            // The class blocks, in the export frame of the main timeline, then the linkage
            // classes' registrations.
            if main && start + frame + 1 == self.settings.export_frame {
                // Then the compiled clips' classes the document's didn't bring, copied: their
                // sprites have one frame.
                // The compiled clips' classes first, in their order, each from its clip
                // unless the document's scripts compiled it from `mx` sources on the class
                // path (then that code, still in the clips' order: corpus chumbylog's
                // TextArea); then the document's own.
                let own: Vec<(String, Vec<u8>)> = std::mem::take(&mut self.classes);
                let mut classes: Vec<(String, Vec<u8>, u16, Option<u16>)> = Vec::new();
                // With data binding, the classes compiled from source come first, in their compiled
                // order, as the document's own (no frame), keeping the numbers the compiled clips
                // gave them.
                let own_first = self.bindings_published;
                let mut bodies = std::mem::take(&mut self.clip_classes);
                if let Some(mut order) = self.class_order.take() {
                    let from = order.finish();
                    self.number_classes(&order, from);
                    for c in &order.done {
                        let full = format!("__Packages.{c}");
                        if let Some(i) = bodies.iter().position(|(n, _)| *n == full) {
                            let (n, b) = bodies.remove(i);
                            classes.push((n, b, 1, self.clip_class_ids.get(c).copied()));
                        }
                    }
                }
                for (n, c) in bodies {
                    if !classes.iter().any(|(m, ..)| *m == n) {
                        classes.push((n, c, 1, None));
                    }
                }
                let mut own = own;
                if own_first {
                    let mut first = Vec::new();
                    for (n, c) in std::mem::take(&mut own) {
                        let id = match classes.iter().position(|(m, ..)| *m == n) {
                            Some(i) => classes.remove(i).3,
                            None => None,
                        };
                        first.push((n, c, 0, id));
                    }
                    first.append(&mut classes);
                    classes = first;
                }
                for (n, c) in own {
                    if let Some(x) = classes.iter_mut().find(|(m, ..)| *m == n) {
                        // A class the document's scripts compiled from source (an `mx` class from
                        // the legacy Classes folder) is written as compiled, in the compiled clips'
                        // order: legacy 5.5 compiles those from its sources rather than copying the
                        // clips' (corpus: 526 of 546 mx classes as published, against 331 copied).
                        x.1 = c;
                    } else {
                        classes.push((n, c, 0, None));
                    }
                }
                for (name, code, frames, id) in classes {
                    let id = id.unwrap_or_else(|| self.alloc());
                    let mut body = Vec::new();
                    body.extend_from_slice(&id.to_le_bytes());
                    body.extend_from_slice(&frames.to_le_bytes());
                    body.extend(tag_bytes(&Tag::End, v));
                    out.extend(raw_tag(39, &body));
                    out.extend(export_assets(&[(id, &name)]));
                    out.extend(tag_bytes(
                        &Tag::DoInitAction {
                            id,
                            action_data: &code,
                        },
                        v,
                    ));
                }
                for (name, mut code) in std::mem::take(&mut self.registrations) {
                    if let Some(&id) = self.ids.get(&Key::Symbol(name)) {
                        // The symbol's own `#initclip` blocks follow its registration in the same
                        // DoInitAction.
                        let mut own: Vec<_> = Vec::new();
                        self.pending_init.retain(|i| {
                            if i.1 == id {
                                own.push(i.clone());
                                false
                            } else {
                                true
                            }
                        });
                        own.sort_by_key(|i| i.0);
                        for (_, _, c) in own {
                            code.pop();
                            code.extend(c);
                        }
                        out.extend(tag_bytes(
                            &Tag::DoInitAction {
                                id,
                                action_data: &code,
                            },
                            v,
                        ));
                    }
                }
            }
            // The `#initclip` blocks of the symbols defined so far, by their order (none counts as
            // 0), at the end of the frame.
            if main {
                let mut init = std::mem::take(&mut self.pending_init);
                init.sort_by_key(|i| i.0);
                for (_, id, code) in init {
                    out.extend(tag_bytes(
                        &Tag::DoInitAction {
                            id,
                            action_data: &code,
                        },
                        v,
                    ));
                }
            }
            out.extend(tag_bytes(&Tag::ShowFrame, v));
        }
        count
    }

    /// Depths for a timeline's layers, as legacy 5.5 gives them. Layers go from the bottom up, a
    /// mask layer just below the layers it masks. An element continuing from the keyframe before
    /// (the same name, or unnamed at the same place with the same symbol) is one object with it; a
    /// shape tween's morph is one by itself. Each object, in the order they appear, starts above
    /// everything held below it at any frame of its life, and holds one depth, or for a symbol
    /// instance one more than its symbol's highest depth.
    /// A mask group holds one more depth at its top, which the mask clips up to. Shapes next
    /// to each other in depth over the same frames are written as one, at the top one's depth.
    pub(crate) fn plan(&mut self, t: &TimelineRef, tl: &Timeline) -> Plan {
        let layers: Vec<Layer> = tl.layers.iter().flat_map(|l| l.iter()).cloned().collect();
        let order = depth_order(&layers);
        let masks: Vec<(Option<usize>, bool)> = layers
            .iter()
            .map(|l| {
                (
                    l.parent_layer_index.map(|p| p as usize),
                    l.layer_type.as_deref() == Some("mask"),
                )
            })
            .collect();
        let count = tl.frame_count().max(1) as usize;
        let mut spans: HashMap<usize, Vec<Span>> = HashMap::new();
        let doc = self.doc.clone();
        let Some(tl) = timeline_in(&doc, &self.symbols, t) else {
            return Plan {
                timeline: t.clone(),
                order,
                masks,
                spans,
            };
        };
        let real: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
        // The highest depth held at each frame.
        let mut top = vec![0u16; count + 1];
        let held = |top: &[u16], s: u32, e: u32| {
            top[s as usize..(e as usize).clamp(s as usize, count)]
                .iter()
                .copied()
                .max()
                .unwrap_or(0)
        };
        let hold = |top: &mut [u16], s: u32, e: u32, d: u16| {
            for t in top
                .iter_mut()
                .take((e as usize).min(count))
                .skip(s as usize)
            {
                *t = (*t).max(d);
            }
        };
        // Shapes that may merge: (start, end, depth, layer, span, entry, address, matrix).
        let mut runs: Vec<Run> = Vec::new();
        let mut k = 0;
        while k < order.len() {
            let i = order[k];
            // A mask layer and the layers it masks are one group.
            let group: Vec<usize> = if masks[i].1 {
                let n = order[k + 1..]
                    .iter()
                    .take_while(|&&j| masks[j].0 == Some(i) && !masks[j].1)
                    .count();
                order[k..k + 1 + n].to_vec()
            } else {
                vec![i]
            };
            k += group.len();
            // By frame, what the group's mask is where it masks: its symbol (none: a shape).
            let mut masking = vec![None; if masks[i].1 { count } else { 0 }];
            // Each mask's frames, depths held and spans.
            let mut clips: Vec<(u32, u32, u16, Vec<usize>)> = Vec::new();
            for &j in &group {
                let layer = real[j];
                // Objects: (start, end, weight, its entries as (span, entry)).
                let mut objs: Vec<Obj> = Vec::new();
                // The objects from the bottom up, as their depths are given.
                let mut upward: Vec<usize> = Vec::new();
                // The entries before: (entry, symbol, object).
                let mut prev: Vec<(Leaf, Option<String>, usize)> = Vec::new();
                let mut prev_end = u32::MAX;
                let mut list: Vec<(Span, Vec<Leaf>)> = Vec::new();
                // Spans whose contents change frame by frame (an animated graphic): their shapes
                // are never merged (`two`).
                let mut animated = Vec::new();
                for (start, end, at, anim, first) in self.plan_spans(layer, &masking, j != i) {
                    let shown = self.shown_symbols.len();
                    let mut leaves = self.layer_leaves(layer, None, at);
                    if !first {
                        // Noted when their frame is written.
                        self.shown_symbols.truncate(shown);
                    }
                    if j == i && masks[i].1 {
                        let (kept, on) = mask_contents(leaves, group.len() > 1);
                        leaves = kept;
                        let to = (end as usize).min(count);
                        let what = leaves.first().filter(|_| on);
                        let what = what.map(|l| self.library_name(l.inst));
                        masking[(start as usize).min(to)..to].fill(what);
                    } else if let Some(Some(mask)) = masking.get(start as usize) {
                        for l in &mut leaves {
                            l.place.under.push(mask.clone());
                        }
                    }
                    let (s, e) = (start, end);
                    let si = list.len();
                    animated.push(anim);
                    // Which of the entries before each one continues.
                    let mut taken = vec![false; prev.len()];
                    let libs: Vec<_> = leaves.iter().map(|l| self.library_name(l.inst)).collect();
                    let mut found: Vec<Option<usize>> = Vec::new();
                    for (leaf, lib) in leaves.iter().zip(&libs) {
                        let may = |x: usize, p: &(Leaf, Option<String>, usize)| {
                            let morph = |k: &Key| matches!(k, Key::Morph(_));
                            !taken[x]
                                && p.1 == *lib
                                && p.0.name == leaf.name
                                && p.0.place.under == leaf.place.under
                                && p.0.place.clip == leaf.place.clip
                                && (p.0.key == leaf.key || !morph(&p.0.key) && !morph(&leaf.key))
                        };
                        let find = |same: &dyn Fn(&Leaf) -> bool| {
                            let mut it = prev.iter().enumerate();
                            it.position(|(x, p)| may(x, p) && same(&p.0))
                        };
                        let x = if prev_end != s {
                            None
                        } else if leaf.name.is_some() {
                            find(&|_| true)
                        } else {
                            find(&|p| p.place.path == leaf.place.path).or_else(|| {
                                // After a graphic that had nothing in it.
                                let same = |p: &Leaf| {
                                    (p.inst, p.graphic) == (leaf.inst, leaf.graphic)
                                        && p.key == leaf.key
                                        && p.place.clip == Clip::No
                                };
                                find(&same).filter(|_| !first)
                            })
                        };
                        if let Some(x) = x {
                            taken[x] = true;
                        }
                        found.push(x.map(|x| prev[x].2));
                    }
                    let mut cur = Vec::new();
                    for (n, (leaf, lib)) in leaves.iter().zip(libs).enumerate() {
                        let o = match found[n] {
                            Some(o) => {
                                objs[o].end = e;
                                o
                            }
                            None => {
                                // A compiled clip's instance holds one depth.
                                // An imported one holds one depth too (`use`).
                                let w = match &lib {
                                    // Export as Bitmap: its sprite holds its shape at depth 1, so
                                    // two.
                                    _ if matches!(leaf.key, Key::Exported(_)) => 2,
                                    Some(l) if self.imported(l) => 1,
                                    Some(l) if self.symbols.contains_key(l) => {
                                        self.symbol_top(l).max(1).saturating_add(1)
                                    }
                                    _ => 1,
                                };
                                objs.push(Obj {
                                    start: s,
                                    end: e,
                                    weight: w,
                                    entries: Vec::new(),
                                });
                                let o = objs.len() - 1;
                                // Inside a keyframe, what appears in a graphic is under what
                                // is there above it (h2, h7).
                                let above = (!first)
                                    .then(|| found[n + 1..].iter().find_map(|f| *f))
                                    .flatten()
                                    .and_then(|a| upward.iter().position(|&u| u == a));
                                upward.insert(above.unwrap_or(upward.len()), o);
                                o
                            }
                        };
                        objs[o].entries.push((si, n));
                        cur.push((leaf.clone(), lib, o));
                    }
                    prev = cur;
                    prev_end = e;
                    list.push((
                        Span {
                            start: s,
                            end: e,
                            depths: vec![None; leaves.len()],
                            merged: HashMap::new(),
                            clip: None,
                        },
                        leaves,
                    ));
                }
                for o in upward.iter().map(|&o| &objs[o]) {
                    let d = held(&top, o.start, o.end) + 1;
                    hold(&mut top, o.start, o.end, d + o.weight - 1);
                    for &(si, n) in &o.entries {
                        list[si].0.depths[n] = Some(d);
                    }
                }
                if j == i && masks[i].1 {
                    // The masks: each the first entry of its spans, where they mask.
                    let on = |s: &Span| matches!(masking.get(s.start as usize), Some(Some(_)));
                    for o in &objs {
                        let of = o.entries.iter().filter(|x| x.1 == 0).map(|x| x.0);
                        let of: Vec<usize> = of.filter(|&si| on(&list[si].0)).collect();
                        if let (Some(&a), Some(&b)) = (of.first(), of.last()) {
                            clips.push((list[a].0.start, list[b].0.end, o.weight, of));
                        }
                    }
                }
                for (si, (span, leaves)) in list.iter().enumerate() {
                    for (n, leaf) in leaves.iter().enumerate() {
                        let parts = match &leaf.key {
                            // Its own matrix is the identity (else it is `Merged`).
                            Key::Element(a) => vec![(*a, matrix_bits(&swf::Matrix::IDENTITY))],
                            Key::Merged(p) if p.len() == 1 => p.clone(),
                            _ => continue,
                        };
                        // What masks is never merged; what is masked is (m_gs, gs).
                        let mask = leaf.place.clip != Clip::No
                            || n == 0
                                && j == i
                                && masks[i].1
                                && matches!(masking.get(span.start as usize), Some(Some(_)));
                        if let (false, Some(d)) = (mask, span.depths[n])
                            && !animated[si]
                            && self.mergeable(parts[0].0)
                        {
                            runs.push(Run {
                                start: span.start,
                                end: span.end,
                                depth: d,
                                layer: j,
                                span: si,
                                entry: n,
                                parts,
                                space: (leaf.graphic, matrix_bits(&leaf.matrix)),
                            });
                        }
                    }
                }
                spans.insert(j, list.into_iter().map(|(s, _)| s).collect());
            }
            // The group's extra depths, as many as the mask holds, over each mask's frames.
            for (s, e, weight, of) in clips {
                let c = held(&top, s, e) + 1;
                for si in of {
                    if let Some(sp) = spans.get_mut(&i).and_then(|l| l.get_mut(si)) {
                        sp.clip = Some(c);
                    }
                }
                hold(&mut top, s, e, c + weight - 1);
            }
        }
        // Runs of shapes one depth apart over the same frames, in the same space.
        runs.sort_by_key(|r| (r.start, r.end, r.depth));
        let mut x = 0;
        while x < runs.len() {
            let mut y = x + 1;
            while y < runs.len()
                && (runs[y].start, runs[y].end) == (runs[x].start, runs[x].end)
                && runs[y].depth == runs[y - 1].depth + 1
                && runs[y].space == runs[x].space
            {
                y += 1;
            }
            if y - x > 1 {
                // Each part in its parent's space (legacy 5.5 merges drawing objects with their own
                // matrices: shape publish batch, `al_bottom`).
                let addrs: Vec<(usize, [i32; 6])> =
                    runs[x..y].iter().flat_map(|r| r.parts.clone()).collect();
                for r in &runs[x..y - 1] {
                    if let Some(sp) = spans.get_mut(&r.layer).and_then(|l| l.get_mut(r.span)) {
                        sp.depths[r.entry] = None;
                    }
                }
                let last = &runs[y - 1];
                if let Some(sp) = spans
                    .get_mut(&last.layer)
                    .and_then(|l| l.get_mut(last.span))
                {
                    sp.merged.insert(last.entry, addrs);
                }
            }
            x = y;
        }
        Plan {
            timeline: t.clone(),
            order,
            masks,
            spans,
        }
    }

    /// The spans of `layer` that get depths of their own: its keyframes'; each frame by itself
    /// where a graphic animates (what it shows comes and goes); with `masked`, cut where the mask
    /// comes and goes (`masking`, by frame: what it
    /// masks is placed anew there, h11 and h12). Each: start, end, the frame to read, whether
    /// it animates, and whether it starts its keyframe.
    pub(crate) fn plan_spans(
        &self,
        layer: &Layer,
        masking: &[Option<Option<String>>],
        masked: bool,
    ) -> Vec<(u32, u32, u32, bool, bool)> {
        let mut out = Vec::new();
        for f in layer.frames.iter().flat_map(|l| l.iter()) {
            let s = f.index.unwrap_or(0);
            let e = s + f.duration().max(1);
            if e - s > 1 && self.animates(f) {
                out.extend((s..e).map(|t| (t, t + 1, t, true, t == s)));
                continue;
            }
            let mut from = s;
            for t in s + 1..e {
                let at = |t: u32| masking.get(t as usize);
                if masked && at(t).is_some_and(|m| Some(m) != at(t - 1)) {
                    out.push((from, t, s, false, from == s));
                    from = t;
                }
            }
            out.push((from, e, s, false, from == s));
        }
        out
    }

    /// The library symbol a display-list entry is an instance of.
    pub(crate) fn library_name(&self, inst: usize) -> Option<String> {
        match self.elements.get(&inst) {
            Some(PageElement::SymbolInstance(i)) if inst != 0 => i.library_item_name.clone(),
            _ => None,
        }
    }

    /// The display list of a planned timeline at `frame`. With `split`, the definitions each
    /// placement is the first to use are kept with it (`Placed::pre`) instead of in `defs`.
    pub(crate) fn frame_list(
        &mut self,
        plan: &Plan,
        frame: u32,
        split: bool,
    ) -> BTreeMap<u16, Placed> {
        let mut now = BTreeMap::new();
        let doc = self.doc.clone();
        let Some(tl) = timeline_in(&doc, &self.symbols, &plan.timeline) else {
            return now;
        };
        let layers: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
        for &i in &plan.order {
            let layer = layers[i];
            let Some(span) = plan
                .spans
                .get(&i)
                .and_then(|l| l.iter().find(|s| s.start <= frame && frame < s.end))
            else {
                continue;
            };
            let mut leaves = self.layer_leaves(layer, guide_of(&layers, layer), frame);
            if plan.masks[i].1 {
                leaves = mask_contents(leaves, plan.has_masked(i)).0;
            }
            let kinds: Vec<Clip> = leaves.iter().map(|l| l.place.clip).collect();
            for (n, (leaf, &depth)) in leaves.into_iter().zip(&span.depths).enumerate() {
                let Some(depth) = depth.filter(|_| leaf.place.clip != Clip::Ends) else {
                    continue;
                };
                // A mask clips up to the top of its group.
                let clip = if leaf.place.clip == Clip::Opens {
                    let mut open = 0;
                    let end = (n..kinds.len()).find(|&x| {
                        open += i32::from(kinds[x] == Clip::Opens);
                        open -= i32::from(kinds[x] == Clip::Ends);
                        open == 0
                    });
                    end.and_then(|x| *span.depths.get(x)?)
                } else {
                    span.clip.filter(|_| n == 0)
                };
                let key = match span.merged.get(&n) {
                    Some(a) => Key::Merged(a.clone()),
                    None => leaf.key.clone(),
                };
                let mark = self.defs.len();
                let Some(id) = self.define(&key) else {
                    continue;
                };
                // A merged shape holds its parts' matrices: this is the graphic's it is in.
                let base = leaf.matrix;
                // A shape drawn with another's character: moved to its place.
                let matrix = match self.offsets.get(&key) {
                    Some(&(dx, dy)) => concat(
                        &base,
                        &swf::Matrix::translate(swf::Twips::new(dx), swf::Twips::new(dy)),
                    ),
                    None => base,
                };
                let pre = if split {
                    self.defs.split_off(mark)
                } else {
                    Vec::new()
                };
                // A shape tween's frames: its ratio (the keyframe's own frame has none).
                let ratio = match &key {
                    Key::Morph(_) => leaf.ratio,
                    // Embedded video: its frame.
                    _ => leaf.video,
                };
                let unique = match self.elements.get(&leaf.inst) {
                    Some(PageElement::SymbolInstance(s)) if s.is_compiled_clip() => {
                        ide_model::XmlNode::to_xml(s)
                            .attr("uniqueID")
                            .map(|id| (plan.timeline.clone(), id.to_owned()))
                    }
                    _ => None,
                };
                now.insert(
                    depth,
                    Placed {
                        unique,
                        id,
                        matrix,
                        color: leaf.color,
                        name: leaf.name,
                        clip_depth: clip,
                        outer: match &key {
                            Key::Element(_) | Key::Merged(_) | Key::Morph(_) => matrix,
                            _ => leaf.place.outer.unwrap_or(swf::Matrix::IDENTITY),
                        },
                        inst: leaf.inst,
                        source: match &key {
                            Key::Element(a) | Key::Text(a) | Key::Morph(a) => *a,
                            Key::Merged(p) => p.first().map_or(0, |p| p.0),
                            _ => leaf.inst,
                        },
                        ratio,
                        video: leaf.video,
                        swap: match &key {
                            // Dynamic and input text (DefineEditText) are removed and placed.
                            Key::Element(a) | Key::Text(a)
                                if matches!(self.elements.get(a),
                                    Some(PageElement::Text(t)) if t.kind != "DOMStaticText") =>
                            {
                                Swap::No
                            }
                            k => Swap::of(k),
                        },
                        display: leaf.display.clone(),
                        class: self.import_classes.get(&id).cloned(),
                        pre,
                    },
                );
            }
        }
        now
    }

    /// The display list entries of `layer` at `frame`. `guide`: its motion guide.
    pub(crate) fn layer_leaves(
        &mut self,
        layer: &Layer,
        guide: Option<&Layer>,
        frame: u32,
    ) -> Vec<Leaf> {
        if matches!(layer.layer_type.as_deref(), Some("guide" | "folder")) {
            return Vec::new();
        }
        let Some(f) = layer.frames.iter().flat_map(|l| l.iter()).find(|f| {
            let i = f.index.unwrap_or(0);
            i <= frame && frame < i + f.duration()
        }) else {
            return Vec::new();
        };
        let offset = frame - f.index.unwrap_or(0);
        // Export as Bitmap in a tween: the clip itself all along. Legacy 5.5 shows the keyframe's
        // bitmap there and nothing at all in the frames between.
        let tweening = f.duration() > 1
            && (f.is_motion_object == Some(true)
                || matches!(
                    f.tween_type.as_deref(),
                    Some("motion" | "motion object" | "IK pose")
                ));
        // (A graphic's own frames are read in between.)
        let outer = std::mem::replace(&mut self.tweening, tweening);
        let mut out = self.frame_leaves(layer, guide, f, offset);
        number(&mut out);
        self.tweening = outer;
        out
    }

    /// [`Self::layer_leaves`], `offset` frames into the keyframe `f`.
    pub(crate) fn frame_leaves(
        &mut self,
        layer: &Layer,
        guide: Option<&Layer>,
        f: &ide_model::Frame,
        offset: u32,
    ) -> Vec<Leaf> {
        // A shape tween: one morph for its shapes (the next keyframe holds the end shape).
        // The frame's other elements aren't there.
        if f.tween_type.as_deref() == Some("shape")
            && f.morph_shape.is_some()
            && let Some(end) = layer
                .frames
                .iter()
                .flat_map(|l| l.iter())
                .find(|g| g.index.unwrap_or(0) == f.index.unwrap_or(0) + f.duration())
        {
            let addr = f as *const _ as usize;
            self.morphs.entry(addr).or_insert_with(|| MorphInfo {
                start: f.clone(),
                end: end.clone(),
            });
            // On the tween's first frame: 0 when the tween starts after its timeline's first
            // frame, else none (gmorph: a graphic's tween from its frame 1 placed again by the
            // loop has none).
            let ratio = (offset > 0 || f.index.unwrap_or(0) > 0).then(|| {
                morph::ratio(
                    offset,
                    f.duration(),
                    -f64::from(f.acceleration.unwrap_or(0)),
                )
            });
            return vec![Leaf {
                graphic: 0,
                place: Place::default(),
                ratio,
                display: Display::default(),
                key: Key::Morph(addr),
                inst: 0,
                video: None,
                matrix: swf::Matrix::IDENTITY,
                color: None,
                name: None,
            }];
        }
        // A tweened text field: the keyframe's, placed where the motion has it.
        if ide_tween::xfl::is_posed(f, offset)
            && let Some(text @ PageElement::Text(_)) = ide_tween::xfl::motion_target(f, offset)
        {
            let mut out = Vec::new();
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                self.leaves(e, &swf::Matrix::IDENTITY, offset, &mut out);
            }
            // `text` is gone after this frame, so nothing may be kept by its address.
            let mut there = Vec::new();
            self.leaves(&text, &swf::Matrix::IDENTITY, offset, &mut there);
            let PageElement::Text(t) = &text else {
                return out;
            };
            self.elements.remove(&(t as *const _ as usize));
            for (leaf, now) in out.iter_mut().zip(there) {
                leaf.matrix = now.matrix;
                leaf.display = now.display;
            }
            return out;
        }
        if offset > 0 {
            let tweened = ide_tween::xfl::motion_tween(f, offset).or_else(|| {
                (f.tween_type.as_deref() == Some("motion"))
                    .then(|| ide_tween::xfl::classic_tween(layer, guide, f, offset))
                    .flatten()
            });
            if let Some(i) = tweened {
                let mut out = Vec::new();
                let graphic = i.symbol_type.as_deref() == Some("graphic");
                self.leaves(
                    &PageElement::SymbolInstance(i),
                    &swf::Matrix::IDENTITY,
                    offset,
                    &mut out,
                );
                if graphic {
                    return out;
                }
                // The tweened instance is the keyframe's: its handlers and button.
                let mut found = Vec::new();
                for e in f.elements.iter().flat_map(|l| l.iter()) {
                    instances(e, &mut found);
                }
                if let (Some(leaf), Some(orig)) = (out.first_mut(), found.first()) {
                    let addr = *orig as *const _ as usize;
                    self.elements
                        .entry(addr)
                        .or_insert_with(|| PageElement::SymbolInstance((*orig).clone()));
                    leaf.inst = addr;
                    if matches!(leaf.key, Key::Button(_)) {
                        leaf.key = Key::Button(addr);
                    }
                }
                return out;
            }
        }
        // An armature's pose at this frame (its saved per-frame matrices): the moved
        // instances are still the keyframe's, so they are modified in place.
        let posed = (offset > 0)
            .then(|| ide_tween::xfl::ik_pose(f, offset))
            .flatten();
        let mut out = Vec::new();
        let items = f.elements.iter().flat_map(|l| l.items.iter()).enumerate();
        for (ei, it) in items {
            let ide_model::Item::Typed(e) = it else {
                continue;
            };
            let Some(moved) = posed.as_ref().and_then(|p| p.get(ei)?.as_ref()) else {
                self.leaves(e, &swf::Matrix::IDENTITY, offset, &mut out);
                continue;
            };
            let from = out.len();
            self.leaves(moved, &swf::Matrix::IDENTITY, offset, &mut out);
            if let PageElement::SymbolInstance(orig) = e {
                let addr = orig as *const _ as usize;
                self.elements.entry(addr).or_insert_with(|| e.clone());
                for leaf in &mut out[from..] {
                    if leaf.inst != 0 {
                        leaf.inst = addr;
                    }
                    if matches!(leaf.key, Key::Button(_)) {
                        leaf.key = Key::Button(addr);
                    }
                }
            }
        }
        out
    }

    /// The display-list entries of element `e` (in a group, under `parent`), `offset` frames
    /// into its keyframe.
    pub(crate) fn leaves(
        &mut self,
        e: &PageElement,
        parent: &swf::Matrix,
        offset: u32,
        out: &mut Vec<Leaf>,
    ) {
        let at = |m: swf::Matrix| concat(parent, &m);
        let addr = match e {
            PageElement::Shape(s) => s as *const _ as usize,
            PageElement::Primitive(p) => p as *const _ as usize,
            PageElement::BitmapInstance(b) => b as *const _ as usize,
            PageElement::Text(t) => t as *const _ as usize,
            _ => 0,
        };
        if addr != 0 {
            self.elements.entry(addr).or_insert_with(|| e.clone());
        }
        match e {
            // Drawing objects, shapes with a matrix (floating ones) and primitives: their matrix is
            // written into their geometry, as legacy 5.5 does (shape publish batch, `almix_*`,
            // `move_fill`).
            PageElement::Shape(s)
                if s.is_drawing_object == Some(true)
                    || element_matrix(s.matrix.as_ref()) != swf::Matrix::IDENTITY =>
            {
                let m = at(element_matrix(s.matrix.as_ref()));
                out.push(Leaf {
                    graphic: 0,
                    place: Place::default(),
                    ratio: None,
                    display: Display::default(),
                    key: Key::Merged(vec![(addr, matrix_bits(&m))]),
                    matrix: swf::Matrix::IDENTITY,
                    color: None,
                    name: None,
                    inst: 0,
                    video: None,
                });
            }
            PageElement::Shape(s) => out.push(Leaf {
                graphic: 0,
                place: Place::default(),
                ratio: None,
                display: Display::default(),
                key: Key::Element(s as *const _ as usize),
                matrix: at(element_matrix(s.matrix.as_ref())),
                color: None,
                name: None,
                inst: 0,
                video: None,
            }),
            PageElement::Group(g) => {
                // Members are stored in the group's parent space.
                let from = out.len();
                for e in g.members.iter().flat_map(|l| l.iter()) {
                    self.leaves(e, parent, offset, out);
                }
                for l in &out[from..] {
                    if let Key::Element(a) = l.key {
                        self.grouped.insert(a);
                    }
                }
            }
            PageElement::Primitive(p) => {
                let m = at(element_matrix(p.matrix.as_ref()));
                out.push(Leaf {
                    graphic: 0,
                    place: Place::default(),
                    ratio: None,
                    display: Display::default(),
                    key: Key::Merged(vec![(addr, matrix_bits(&m))]),
                    matrix: swf::Matrix::IDENTITY,
                    color: None,
                    name: None,
                    inst: 0,
                    video: None,
                });
            }
            // A bitmap's matrix is written into its shape too.
            PageElement::BitmapInstance(b) => {
                let m = at(element_matrix(b.matrix.as_ref()));
                // An imported one is placed by its class's name.
                let (key, matrix) = if self.imported_bitmap(addr) {
                    (Key::Element(addr), m)
                } else {
                    let key = Key::Merged(vec![(addr, matrix_bits(&m))]);
                    (key, swf::Matrix::IDENTITY)
                };
                out.push(Leaf {
                    graphic: 0,
                    place: Place::default(),
                    ratio: None,
                    display: Display::default(),
                    key,
                    matrix,
                    color: None,
                    name: None,
                    inst: 0,
                    video: None,
                });
            }
            // A video object: its item's DefineVideoStream, placed with the instance's matrix and
            // name.
            PageElement::Video(v) => {
                if let Some(item) = v.library_item_name.clone() {
                    // Embedded video shows its frame `offset` (the last past its end).
                    let video = self
                        .video_frames(&item)
                        .map(|n| offset.min(n.saturating_sub(1)).min(u32::from(u16::MAX)) as u16);
                    out.push(Leaf {
                        graphic: 0,
                        place: Place::default(),
                        ratio: None,
                        display: Display::default(),
                        key: Key::Video(item),
                        matrix: at(element_matrix(v.matrix.as_ref())),
                        color: None,
                        name: v.name.clone().filter(|n| !n.is_empty()),
                        inst: 0,
                        video,
                    });
                }
            }
            PageElement::Text(t) if self.opts.fonts.is_some() => {
                out.push(Leaf {
                    graphic: 0,
                    place: Place::default(),
                    ratio: None,
                    display: Display::of_text(t, self.settings.version),
                    key: Key::Text(addr),
                    matrix: at(element_matrix(t.matrix.as_ref())),
                    color: None,
                    name: t.name.clone().filter(|n| !n.is_empty()),
                    inst: 0,
                    video: None,
                });
            }
            PageElement::Text(t) => {
                let m = at(element_matrix(t.matrix.as_ref()));
                if ide_render::text::border_shape(t).is_some() {
                    out.push(Leaf {
                        graphic: 0,
                        place: Place::default(),
                        ratio: None,
                        display: Display::default(),
                        key: Key::TextBorder(t as *const _ as usize),
                        matrix: m,
                        color: None,
                        name: None,
                        inst: 0,
                        video: None,
                    });
                }
                // Glyph outlines are in sub-twips.
                let k = 1.0 / f64::from(ide_render::text::SUBTWIPS);
                let scale = swf::Matrix {
                    a: swf::Fixed16::from_f64(k),
                    d: swf::Fixed16::from_f64(k),
                    ..swf::Matrix::IDENTITY
                };
                out.push(Leaf {
                    graphic: 0,
                    place: Place::default(),
                    ratio: None,
                    display: Display::default(),
                    key: Key::Element(t as *const _ as usize),
                    matrix: concat(&m, &scale),
                    color: None,
                    name: t.name.clone().filter(|n| !n.is_empty()),
                    inst: 0,
                    video: None,
                });
            }
            PageElement::SymbolInstance(i)
                if i.symbol_type.as_deref() == Some("graphic")
                    && !self
                        .defining
                        .contains(i.library_item_name.as_ref().unwrap_or(&String::new())) =>
            {
                self.graphic_leaves(i, at(element_matrix(i.matrix.as_ref())), offset, out);
            }
            // Export as Bitmap: the instance drawn with its own matrix, colour effect and filters
            // into a bitmap, placed at its position only.
            PageElement::SymbolInstance(i)
                if i.export_as_bitmap == Some(true) && !self.tweening =>
            {
                let addr = i as *const _ as usize;
                self.elements.entry(addr).or_insert_with(|| e.clone());
                let m = element_matrix(i.matrix.as_ref());
                let moved = swf::Matrix {
                    tx: m.tx,
                    ty: m.ty,
                    ..swf::Matrix::IDENTITY
                };
                out.push(Leaf {
                    graphic: 0,
                    place: Place::default(),
                    ratio: None,
                    // Its filters are in the picture, its blend mode isn't.
                    display: Display {
                        filters: None,
                        cache: None,
                        background: None,
                        ..Display::of(i, self.settings.version)
                    },
                    key: Key::Exported(addr),
                    matrix: at(moved),
                    color: None,
                    name: i.name.clone().filter(|n| !n.is_empty()),
                    inst: addr,
                    video: None,
                });
            }
            PageElement::SymbolInstance(i) => {
                let addr = i as *const _ as usize;
                self.elements.entry(addr).or_insert_with(|| e.clone());
                let name = i.library_item_name.clone().unwrap_or_default();
                out.push(Leaf {
                    graphic: 0,
                    place: Place::default(),
                    ratio: None,
                    display: Display::default(),
                    key: if self.is_button(Some(&name)) {
                        Key::Button(addr)
                    } else {
                        Key::Symbol(name)
                    },
                    matrix: at(element_matrix(i.matrix.as_ref())),
                    color: color_of(i.color.as_ref()),
                    name: i.name.clone().filter(|n| !n.is_empty()),
                    inst: addr,
                    video: None,
                });
                if let Some(l) = out.last_mut() {
                    l.display = Display::of(i, self.settings.version);
                }
            }
        }
    }

    /// Whether keyframe `f` holds a graphic that shows more than one of its frames.
    pub(crate) fn animates(&self, f: &ide_model::Frame) -> bool {
        let mut found = Vec::new();
        for e in f.elements.iter().flat_map(|l| l.iter()) {
            graphics(e, &mut found);
        }
        found.into_iter().any(|i| {
            i.loop_mode.as_deref() != Some("single frame")
                && i.library_item_name.as_deref().is_some_and(|n| {
                    timeline_in(&self.doc, &self.symbols, &TimelineRef::Symbol(n.to_owned()))
                        .is_some_and(|t| t.frame_count() > 1)
                })
        })
    }

    /// A graphic symbol's instance: its contents at the frame it shows, placed in the parent
    /// (legacy 5.5 writes no sprite for a graphic: shape publish batch, `sym_graphic`,
    /// `sym_nested`). The frame: `firstFrame`, then `offset` frames on, looping, played once or
    /// held.
    pub(crate) fn graphic_leaves(
        &mut self,
        i: &ide_model::element::SymbolInstance,
        m: swf::Matrix,
        offset: u32,
        out: &mut Vec<Leaf>,
    ) {
        let name = i.library_item_name.clone().unwrap_or_default();
        let doc = self.doc.clone();
        let Some(tl) = timeline_in(&doc, &self.symbols, &TimelineRef::Symbol(name.clone())) else {
            return;
        };
        let count = tl.frame_count().max(1);
        let first = i.first_frame.unwrap_or(0);
        let frame = match i.loop_mode.as_deref() {
            Some("single frame") => first.min(count - 1),
            Some("play once") => (first + offset).min(count - 1),
            _ => (first + offset) % count,
        };
        let color = color_of(i.color.as_ref());
        let layers: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
        let owned: Vec<Layer> = layers.iter().map(|l| (*l).clone()).collect();
        if !self.shown_symbols.contains(&name) {
            self.shown_symbols.push(name.clone());
        }
        self.defining.push(name);
        let here = number(out);
        let order = depth_order(&owned);
        let is_mask = |k: usize| layers[k].layer_type.as_deref() == Some("mask");
        let under = |k: usize, mask: usize| {
            !is_mask(k) && layers[k].parent_layer_index.map(|p| p as usize) == Some(mask)
        };
        let mut at = 0;
        while at < order.len() {
            let first = order[at];
            // A mask layer and the layers it masks.
            let masked = match is_mask(first) {
                true => order[at + 1..]
                    .iter()
                    .take_while(|&&k| under(k, first))
                    .count(),
                false => 0,
            };
            let mut masking = false;
            // The mask: its instance and symbol.
            let mut mask = (0, None);
            for &k in &order[at..=at + masked] {
                let mut leaves = self.layer_leaves(layers[k], guide_of(&layers, layers[k]), frame);
                if is_mask(k) {
                    (leaves, masking) = mask_contents(leaves, masked > 0);
                    if let Some(l) = leaves.first_mut().filter(|_| masking) {
                        l.place.clip = Clip::Opens;
                        mask = (l.inst, self.library_name(l.inst));
                    }
                }
                for mut leaf in leaves {
                    if let Some(PageElement::SymbolInstance(c)) = self.elements.get(&leaf.inst)
                        && leaf.name.is_some()
                    {
                        let prefix = i.name.as_deref().unwrap_or_default();
                        leaf.name = three_d::placed_name(prefix, c, leaf.name.take());
                    }
                    leaf.matrix = concat(&m, &leaf.matrix);
                    leaf.color = compose_color(color.as_ref(), leaf.color.as_ref());
                    if leaf.graphic == 0 {
                        leaf.graphic = i as *const _ as usize;
                    }
                    let outer = leaf.place.outer.unwrap_or(swf::Matrix::IDENTITY);
                    leaf.place.outer = Some(concat(&m, &outer));
                    if masking && k != first {
                        leaf.place.under.push(mask.1.clone());
                    }
                    leaf.place.path.splice(0..0, [here, k as u32]);
                    out.push(leaf);
                }
            }
            if masking {
                out.push(Leaf {
                    display: Display::default(),
                    key: Key::ClipEnd,
                    // It holds as many depths as the mask (gcc).
                    inst: mask.0,
                    matrix: swf::Matrix::IDENTITY,
                    color: None,
                    name: None,
                    video: None,
                    ratio: None,
                    graphic: i as *const _ as usize,
                    place: Place {
                        path: vec![here, first as u32, u32::MAX],
                        clip: Clip::Ends,
                        ..Place::default()
                    },
                });
            }
            at += 1 + masked;
        }
        self.defining.pop();
    }
}
