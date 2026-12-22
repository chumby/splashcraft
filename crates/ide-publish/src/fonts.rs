//! Text and the fonts it needs.

use crate::*;

/// A font symbol to be published.
pub(crate) enum FontItem {
    /// DefineFont3 (2 before SWF 8): the movie's font it is (shared with text in that face).
    Glyphs(text::FontKey, usize),
    /// Classic text's newer DefineFont4, with an OpenType CFF font (`ide-cff`).
    Cff(Box<ide_render::fonts::FaceInfo>, Vec<char>),
}

/// A shape that may be written together with its neighbours.
pub(crate) struct Run {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) depth: u16,
    pub(crate) layer: usize,
    pub(crate) span: usize,
    pub(crate) entry: usize,
    /// The shapes, each with the matrix into its parent's space.
    pub(crate) parts: Vec<(usize, [i32; 6])>,
    /// The graphic they are in and its matrix: only shapes in one space are merged.
    pub(crate) space: (usize, [i32; 6]),
}

impl<'o> Publisher<'o> {
    /// Lays out every static text element of the document, noting the characters each font
    /// is used for (a font is defined once, with every glyph the movie uses from it).
    pub(crate) fn collect_fonts(&mut self) {
        let Some(fonts) = self.opts.fonts.clone() else {
            return;
        };
        fn walk<'d>(e: &'d PageElement, out: &mut Vec<&'d ide_model::element::Text>) {
            match e {
                PageElement::Text(t) => out.push(t),
                PageElement::Group(g) => {
                    for e in g.members.iter().flat_map(|l| l.iter()) {
                        walk(e, out);
                    }
                }
                _ => {}
            }
        }
        let doc = self.doc.clone();
        let mut found = Vec::new();
        let timelines = doc
            .scenes()
            .chain(doc.symbols.values().filter_map(|s| s.item.timeline()));
        for tl in timelines {
            for l in tl.layers.iter().flat_map(|l| l.iter()) {
                for f in l.frames.iter().flat_map(|l| l.iter()) {
                    for e in f.elements.iter().flat_map(|l| l.iter()) {
                        walk(e, &mut found);
                    }
                }
            }
        }
        for t in found {
            let field = t.kind != "DOMStaticText";
            let embeds = field && t.include_outlines == Some(true);
            // The faces the runs ask for, by the face they get (a missing face, such as
            // reversi_2p's Vintage, falls back to another; its font item is still its own).
            let mut asked: Vec<(String, String)> = Vec::new();
            if embeds {
                for r in t.text_runs.iter().flat_map(|l| l.iter()) {
                    let a = r
                        .text_attrs
                        .as_ref()
                        .and_then(|w| w.get())
                        .cloned()
                        .unwrap_or_default();
                    let want = a.face.clone().unwrap_or_default();
                    if let Some(f) = fonts
                        .find(&want, a.bold == Some(true), a.italic == Some(true))
                        .or_else(|| {
                            if !want.is_empty() {
                                self.note_missing_font(&want);
                            }
                            fonts.substitute(&want, a.bold == Some(true), a.italic == Some(true))
                        })
                    {
                        asked.push((f.postscript.clone(), want));
                    }
                }
            }
            for (key, face, mut chars) in self.run_fonts(t, &fonts) {
                // Embedded outlines: the ranges and characters of the font item of the face (legacy
                // 5.5 makes them from older documents' character options: corpus reversi_2p).
                if embeds {
                    chars.extend(self.font_item_chars(&key.postscript));
                    for (got, want) in &asked {
                        if *got == key.postscript && *want != key.postscript {
                            chars.extend(self.font_item_chars(want));
                        }
                    }
                }
                let i = match self.font_keys.get(&key) {
                    Some(&i) => i,
                    None => {
                        self.fonts.push(text::FontUse {
                            face,
                            chars: Default::default(),
                            layout: false,
                            id: None,
                            device_only: true,
                            item: None,
                        });
                        self.font_keys.insert(key, self.fonts.len() - 1);
                        self.fonts.len() - 1
                    }
                };
                // Text drawn with device fonts embeds no outlines: its font is defined without
                // glyphs.
                if text::device_text(t) {
                    continue;
                }
                self.fonts[i].device_only = false;
                // A password field shows stars.
                if field && t.line_type.as_deref() == Some("password") {
                    chars.push('*');
                }
                // A space brings its no-break twin (text publish batch, `tx_insert`).
                if chars.contains(&' ') {
                    self.fonts[i].chars.insert('\u{a0}');
                }
                self.fonts[i].chars.extend(chars);
                self.fonts[i].layout |= field || self.static_as_field(t);
            }
        }
        // Font symbols exported for ActionScript or sharing: their characters, all of Latin 1 when
        // none are chosen (d9), in the font text in that face shares (a6).
        for it in doc.dom.fonts.iter().flat_map(|l| l.iter()) {
            let (Some(name), Some(want)) = (&it.name, &it.font) else {
                continue;
            };
            if it.linkage_export_for_as != Some(true) && it.linkage_export_for_rs != Some(true) {
                continue;
            }
            let (bold, italic) = (it.bold == Some(true), it.italic == Some(true));
            let Some(face) = fonts
                .find(want, bold, italic)
                .or_else(|| {
                    self.note_missing_font(want);
                    fonts.substitute(want, bold, italic)
                })
                .cloned()
            else {
                continue;
            };
            let chars = self.chars_of_font_item(it);
            if it.is_define_font4 == Some(true) && self.settings.as_version >= 3 {
                self.font_items
                    .insert(name.clone(), FontItem::Cff(Box::new(face), chars));
                continue;
            }
            let whole = chars.is_empty();
            let chars = if whole {
                text::all_characters(&face)
            } else {
                chars
            };
            let attrs = ide_model::element::TextAttrs {
                bold: it.bold,
                italic: it.italic,
                size: it.size,
                ..Default::default()
            };
            let key = text::FontKey::of(&face, &attrs, it.bitmap == Some(true), None);
            let i = *self.font_keys.entry(key.clone()).or_insert_with(|| {
                self.fonts.push(text::FontUse {
                    face,
                    chars: Default::default(),
                    layout: false,
                    id: None,
                    device_only: false,
                    item: Some(whole || it.bitmap == Some(true)),
                });
                self.fonts.len() - 1
            });
            self.fonts[i].device_only = false;
            self.fonts[i].layout = true;
            self.fonts[i].chars.extend(chars);
            self.font_items
                .insert(name.clone(), FontItem::Glyphs(key, i));
        }
    }

    /// The fonts a text element's runs use (in run order, each once), with the characters
    /// each run has.
    /// The characters font item of face `postscript` embeds: its ranges' and its own.
    pub(crate) fn font_item_chars(&self, postscript: &str) -> Vec<char> {
        let Some(item) = self
            .doc
            .dom
            .fonts
            .iter()
            .flat_map(|l| l.iter())
            .find(|i| i.font.as_deref() == Some(postscript))
        else {
            return Vec::new();
        };
        self.chars_of_font_item(item)
    }

    pub(crate) fn chars_of_font_item(&self, item: &ide_model::library::LibItem) -> Vec<char> {
        let mut out: Vec<char> = item
            .embedded_characters
            .as_deref()
            .unwrap_or("")
            .chars()
            .collect();
        if let Some(ids) = item.embed_ranges.as_deref() {
            let ranges = (self.opts.embed_ranges.as_ref())
                .unwrap_or_else(|| ide_command::char_ranges::built_in());
            for id in ids.split('|').filter_map(|v| v.trim().parse::<u32>().ok()) {
                if let Some(r) = ranges.iter().find(|r| r.id == id) {
                    out.extend(r.chars());
                }
            }
        }
        out
    }

    /// Static text published as a field ([`text::static_as_field`]); in ActionScript 3.0 also text
    /// in a font symbol's face (ActionScript 2.0 keeps it static).
    pub(crate) fn static_as_field(&self, t: &ide_model::element::Text) -> bool {
        text::static_as_field(t)
            || (self.settings.as_version >= 3
                && t.kind == "DOMStaticText"
                && text::runs(t).iter().any(|(_, a)| {
                    a.face
                        .as_deref()
                        .is_some_and(|f| ide_render::fonts::font_symbol(f).is_some())
                }))
    }

    pub(crate) fn run_fonts(
        &self,
        t: &ide_model::element::Text,
        fonts: &ide_render::fonts::FontDb,
    ) -> Vec<(text::FontKey, ide_render::fonts::FaceInfo, Vec<char>)> {
        let bitmap = t.font_rendering_mode.as_deref() == Some("bitmap") && !text::device_text(t);
        let vertical = t.kind == "DOMStaticText" && ide_render::text::vertical_of(t).is_some();
        let mut out: Vec<(text::FontKey, ide_render::fonts::FaceInfo, Vec<char>)> = Vec::new();
        for (chars, a) in text::runs(t) {
            let name = a.face.as_deref().unwrap_or("Times New Roman");
            let (bold, italic) = (a.bold == Some(true), a.italic == Some(true));
            let Some(face) = fonts
                .find(name, bold, italic)
                .or_else(|| fonts.substitute(name, bold, italic))
            else {
                continue;
            };
            let vertical = vertical.then(|| a.rotation == Some(true));
            let key = text::FontKey::of(face, &a, bitmap, vertical);
            let chars: Vec<char> = chars
                .chars()
                .filter(|c| !matches!(c, '\r' | '\n'))
                .collect();
            match out.iter_mut().find(|o| o.0 == key) {
                Some(o) => o.2.extend(chars),
                None => out.push((key, face.clone(), chars)),
            }
        }
        out
    }

    /// Static text `t` as DefineText (its fonts defined first), character `id` allocated
    /// here; None when it has no fonts.
    pub(crate) fn define_static_text(&mut self, t: &ide_model::element::Text) -> Option<u16> {
        let fonts = self.opts.fonts.clone()?;
        let bitmap = t.font_rendering_mode.as_deref() == Some("bitmap");
        let lay =
            ide_render::text::layout_with(t, &fonts, ide_render::text::Platform::Windows, bitmap);
        for m in &lay.missing {
            self.note_missing_font(m);
        }
        // Its fonts, also those of runs with nothing to draw.
        for (key, _, _) in self.run_fonts(t, &fonts) {
            if let Some(&fi) = self.font_keys.get(&key) {
                self.font_id(&key, fi);
            }
        }
        let mut placed = Vec::new();
        for g in &lay.glyphs {
            if g.ch == '\n' {
                continue;
            }
            let Some(info) = g.face.and_then(|i| lay.faces.get(i)) else {
                continue;
            };
            let key = text::FontKey {
                postscript: info.postscript.clone(),
                small: bitmap.then(|| (g.size as f64 / 20.0).round() as u32),
                vertical: g.vertical.map(|v| v.rotated),
                faux: g
                    .face
                    .and_then(|i| lay.faux.get(i))
                    .copied()
                    .unwrap_or_default(),
                device: None,
            };
            let Some(&fi) = self.font_keys.get(&key) else {
                continue;
            };
            let font = self.font_id(&key, fi);
            let index = self.fonts[fi]
                .chars
                .iter()
                .position(|&c| c == g.ch)
                .unwrap_or(0) as u32;
            let rotated = g.vertical.is_some_and(|v| v.rotated);
            let ink = info.face().and_then(|f| {
                let b = f.glyph_bounding_box(f.glyph_index(g.ch)?)?;
                let k = f64::from(g.size) / f64::from(f.units_per_em());
                let r = |v: i16| (f64::from(v) * k).round() as i32;
                Some(if rotated {
                    // Turned 90° clockwise: up is +x, the advance +y.
                    [
                        g.x + r(b.y_min),
                        g.x + r(b.y_max),
                        g.y + r(b.x_min),
                        g.y + r(b.x_max),
                    ]
                } else {
                    [
                        g.x + r(b.x_min),
                        g.x + r(b.x_max),
                        g.y - r(b.y_max),
                        g.y - r(b.y_min),
                    ]
                })
            });
            placed.push(text::Placed {
                font,
                index,
                x: g.x,
                y: g.y,
                advance: g.advance,
                size: g.size,
                color: [g.color.r, g.color.g, g.color.b, g.color.a],
                ink,
                vertical: g.vertical,
            });
        }
        if ide_render::text::vertical_of(t).is_some() {
            return Some(self.define_vertical_text(t, placed, bitmap));
        }
        let mut origin = (t.left.unwrap_or(0.0) * 20.0).round() as i32;
        if bitmap {
            origin = origin.div_euclid(20) * 20 + if origin.rem_euclid(20) >= 10 { 20 } else { 0 };
        }
        // The same text laid out the same (another keyframe's copy, moved): one character, as
        // legacy 5.5 defines it (the corpus's glam templates: a DefineText moved on the next
        // keyframe).
        // CSMTextSettings is a SWF 8 tag: none before.
        let csm = !bitmap
            && t.font_rendering_mode.as_deref() != Some("standard")
            && self.settings.version >= 8;
        let aa = text::custom_aa(t);
        let same = (
            text::define_text(0, origin, &placed),
            csm,
            [aa.0.to_bits(), aa.1.to_bits()],
        );
        if let Some(&id) = self.static_texts.get(&same) {
            return Some(id);
        }
        let id = self.alloc();
        self.defs.extend(text::define_text(id, origin, &placed));
        if csm {
            self.defs.extend(text::csm(id, aa));
        }
        self.static_texts.insert(same, id);
        Some(id)
    }

    /// Vertical static text as legacy 5.5 publishes it: its upright glyphs in one DefineText (from
    /// the box's top left), its rotated ones in another turned 90° (each glyph placed on its own),
    /// both with CSMTextSettings, in a sprite that is the character placed.
    pub(crate) fn define_vertical_text(
        &mut self,
        t: &ide_model::element::Text,
        placed: Vec<text::Placed>,
        bitmap: bool,
    ) -> u16 {
        let left = (t.left.unwrap_or(0.0) * 20.0).round() as i32;
        let top = (t.top.unwrap_or(0.0) * 20.0).round() as i32;
        let bounds = text::ink_bounds(&placed).unwrap_or([left, left, top, top]);
        let font = placed.first().map_or(0, |g| g.font);
        let (mut up, mut rot) = (Vec::new(), Vec::new());
        let mut src: Vec<(text::Placed, ide_render::text::Vertical)> = Vec::new();
        for g in placed {
            match g.vertical {
                Some(v) => src.push((g, v)),
                None => up.push(g),
            }
        }
        for (g, v) in &src {
            if v.rotated {
                // In the turned text's records: x down the column, y the negated across.
                rot.push(text::Placed {
                    x: g.y - left,
                    y: -top - g.x,
                    advance: 0,
                    ink: g.ink,
                    ..*g
                });
            } else {
                // Each glyph's advance runs to where the next character would stand in its
                // column, so records only move down.
                up.push(text::Placed {
                    advance: v.chain,
                    ..*g
                });
            }
        }
        let all: Vec<text::Placed> = up.iter().chain(rot.iter()).cloned().collect();
        let bits = text::record_bits(&all);
        // CSMTextSettings is a SWF 8 tag: none before.
        let csm = !bitmap
            && t.font_rendering_mode.as_deref() != Some("standard")
            && self.settings.version >= 8;
        let upright = self.alloc();
        self.defs.extend(text::define_text_with(
            upright,
            &swf::Matrix::translate(swf::Twips::new(left), swf::Twips::new(top)),
            (left, top),
            bits,
            bounds,
            &up,
        ));
        if csm {
            self.defs.extend(text::csm(upright, text::custom_aa(t)));
        }
        let turned = self.alloc();
        let m = swf::Matrix {
            a: swf::Fixed16::ZERO,
            b: swf::Fixed16::ONE,
            c: -swf::Fixed16::ONE,
            d: swf::Fixed16::ZERO,
            tx: swf::Twips::new(-top),
            ty: swf::Twips::new(left),
        };
        self.defs.extend(text::define_text_with(
            turned,
            &m,
            (0, 0),
            bits,
            bounds,
            &rot,
        ));
        if csm {
            self.defs.extend(text::csm(turned, text::custom_aa(t)));
        }
        let sprite = self.alloc();
        self.defs
            .extend(text::vertical_sprite(sprite, font, upright, turned));
        sprite
    }

    /// The character of font `fi`, defined (into `defs`) when first used.
    pub(crate) fn font_id(&mut self, key: &text::FontKey, fi: usize) -> u16 {
        match self.fonts[fi].id {
            Some(id) => id,
            None => {
                let id = self.alloc();
                self.fonts[fi].id = Some(id);
                let bytes = text::define_font(id, key, &self.fonts[fi], self.settings.version);
                self.defs.extend(bytes);
                id
            }
        }
    }

    /// A dynamic or input text field as DefineEditText (its font defined first).
    pub(crate) fn define_edit_text(&mut self, t: &ide_model::element::Text) -> Option<u16> {
        let fonts = self.opts.fonts.clone()?;
        let bitmap = t.font_rendering_mode.as_deref() == Some("bitmap");
        let runs = text::runs(t);
        let first = runs.first().map(|r| r.1.clone()).unwrap_or_default();
        let face_of = |a: &ide_model::element::TextAttrs| {
            fonts
                .find(
                    a.face.as_deref().unwrap_or("Times New Roman"),
                    a.bold == Some(true),
                    a.italic == Some(true),
                )
                .or_else(|| {
                    fonts.substitute(
                        a.face.as_deref().unwrap_or("Times New Roman"),
                        a.bold == Some(true),
                        a.italic == Some(true),
                    )
                })
                .cloned()
        };
        let size = first.size.unwrap_or(12.0);
        let face = face_of(&first)?;
        let device = text::device_text(t);
        let key = text::FontKey::of(&face, &first, bitmap && !device, None);
        // Every run's font is defined.
        for (key, _, _) in self.run_fonts(t, &fonts) {
            if let Some(&fi) = self.font_keys.get(&key) {
                self.font_id(&key, fi);
            }
        }
        let fi = *self.font_keys.get(&key)?;
        let font = self.font_id(&key, fi);
        let color = |a: &ide_model::element::TextAttrs| {
            let c = a.fill_color.as_deref().unwrap_or("#000000");
            let v = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
            let alpha = (a.alpha.unwrap_or(1.0) * 255.0).round() as u8;
            [(v >> 16) as u8, (v >> 8) as u8, v as u8, alpha]
        };
        let align = |a: &ide_model::element::TextAttrs| match a.alignment.as_deref() {
            Some("right") => (1u8, "right"),
            Some("center") => (2, "center"),
            Some("justify") => (3, "justify"),
            _ => (0, "left"),
        };
        let mut html = text::field_html(Some(&fonts), t, false);
        // Before SWF 8 the text is plain, its characters as they are, unless the field renders as
        // HTML (SWF Lite 1.x and 2.x, Player 5; the corpus's reversi at SWF 7: only its two Render
        // as HTML fields are HTML).
        let mut as_html = self.settings.version >= 8 || t.render_as_html == Some(true);
        // Static text made a field for its font symbol: its characters as they are, ending with a
        // return, not HTML.
        let symbol_field = t.kind == "DOMStaticText" && !text::static_as_field(t);
        if symbol_field {
            as_html = false;
        }
        if !as_html {
            html = runs.iter().map(|(chars, _)| chars.as_str()).collect();
        }
        if symbol_field {
            html = html.replace('\n', "\r");
            html.push('\r');
        }
        let left = (t.left.unwrap_or(0.0) * 20.0).round() as i32;
        let width = (t.width.unwrap_or(0.0) * 20.0).round() as i32;
        let height = (t.height.unwrap_or(0.0) * 20.0).round() as i32;
        let line = t.line_type.as_deref().unwrap_or("single line");
        let input = t.kind == "DOMInputText";
        let tw = |v: Option<f64>| (v.unwrap_or(0.0) * 20.0).round() as i32;
        let was_static = t.kind == "DOMStaticText";
        // A static text's field: its box with 2 px of padding a side, times 1.125 (six sizes and
        // lengths fit exactly).
        let bounds = if was_static {
            let grow = |v: f64| ((v + 4.0) * 20.0 * 1.125).floor() as i32 - 40;
            [
                -40,
                grow(t.width.unwrap_or(0.0)),
                -40,
                grow(t.height.unwrap_or(0.0)),
            ]
        } else {
            [left - 40, left + width + 40, -40, height + 40]
        };
        let field = text::EditField {
            bounds,
            was_static,
            outlines: text::uses_outlines(t),
            word_wrap: line == "multiline",
            multiline: was_static || matches!(line, "multiline" | "multiline no wrap"),
            password: line == "password",
            read_only: !input,
            no_select: !input && t.is_selectable == Some(false),
            border: t.border == Some(true),
            max_length: t.max_characters.filter(|&m| m > 0).map(|m| m as u16),
            font,
            height: (size * 20.0).round() as u16,
            color: color(&first),
            layout: (
                align(&first).0,
                tw(first.left_margin) as u16,
                tw(first.right_margin) as u16,
                tw(first.indent) as u16,
                tw(Some(first.line_spacing.unwrap_or(2.0))) as i16,
            ),
            variable: t.variable_name.clone().unwrap_or_default(),
            html,
            is_html: as_html,
        };
        let id = self.alloc();
        self.defs.extend(text::define_edit_text(id, &field));
        if !bitmap
            && !device
            && t.font_rendering_mode.as_deref() != Some("standard")
            && self.settings.version >= 8
        {
            let left = matches!(first.alignment.as_deref(), None | Some("left"));
            self.defs
                .extend(text::csm_fit(id, left && !was_static, text::custom_aa(t)));
        }
        Some(id)
    }
}
