//! Bitmaps.

use crate::*;

/// Bitmap Properties' Test: the bytes a bitmap of `px` (premultiplied `0xAARRGGBB`, `w` ×
/// `h`) comes to as it would be published: lossless (zlib 9 of 32-bit pixels) or, with
/// `jpeg`, a JPEG at that quality (with its alpha's zlib when not opaque).
pub fn bitmap_size(px: &[u32], w: usize, h: usize, jpeg: Option<u8>, deblock: bool) -> usize {
    let opaque = px.iter().all(|p| p >> 24 == 0xFF);
    match jpeg {
        None => {
            let raw: Vec<u8> = px.iter().flat_map(|p| p.to_be_bytes()).collect();
            ide_deflate::zlib_compress(&raw, 9).len()
        }
        Some(q) => {
            let rgb: Vec<u8> = px
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                .collect();
            let mut n = jpeg::encode(&rgb, w, h, q.min(100), deblock).len();
            if !opaque {
                let alpha: Vec<u8> = px.iter().map(|p| (p >> 24) as u8).collect();
                n += ide_deflate::zlib_compress(&alpha, 9).len();
            }
            n
        }
    }
}

impl<'o> Publisher<'o> {
    /// Whether the element at `addr` is a bitmap an ActionScript 3.0 movie imports.
    pub(crate) fn imported_bitmap(&self, addr: usize) -> bool {
        let Some(PageElement::BitmapInstance(b)) = self.elements.get(&addr) else {
            return false;
        };
        self.settings.as_version >= 3
            && self.doc.dom.media.iter().flat_map(|l| l.iter()).any(|m| {
                m.kind == "DOMBitmapItem"
                    && m.name == b.library_item_name
                    && m.linkage_import_for_rs == Some(true)
            })
    }

    /// Export as Bitmap: the instance at `addr` drawn alone with its matrix's scale, rotation and
    /// skew, its colour effect and filters (Opaque: on its background colour) into
    /// DefineBitsLossless2 (premultiplied, zlib 9); a DefineShape filling the bitmap's box with it,
    /// clipped and smoothed (a placeholder bitmap fill first when the box doesn't start at 0, 0);
    /// and a one-frame DefineSprite holding the shape, or for a button a DefineButton2 showing it
    /// in every state. The box is the symbol's bounds through the matrix, from the nearest twip,
    /// whole pixels wide and high (a filter's reach: what it draws). Returns the sprite's id.
    pub(crate) fn exported_bitmap(&mut self, addr: usize) -> Option<u16> {
        let Some(PageElement::SymbolInstance(i)) = self.elements.get(&addr).cloned() else {
            return None;
        };
        let name = i.library_item_name.clone()?;
        let m = element_matrix(i.matrix.as_ref());
        let lin = swf::Matrix {
            tx: swf::Twips::ZERO,
            ty: swf::Twips::ZERO,
            ..m
        };
        let b = self
            .renderer
            .timeline_bounds(&TimelineRef::Symbol(name), 0, true)?;
        let (a, bb, c, d) = (
            lin.a.to_f64(),
            lin.b.to_f64(),
            lin.c.to_f64(),
            lin.d.to_f64(),
        );
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y) in [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])] {
            let (u, v) = (a * x + c * y, bb * x + d * y);
            (x0, y0, x1, y1) = (x0.min(u), y0.min(v), x1.max(u), y1.max(v));
        }
        let mut inst = i.clone();
        inst.matrix = i
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .cloned()
            .map(|mut mm| {
                mm.tx = None;
                mm.ty = None;
                ide_model::node::Wrapped::new("matrix", mm)
            });
        let lone = PageElement::SymbolInstance(inst);
        let mut view = ide_render::View::stage(&self.doc);
        view.background.a = 0;
        view.zoom = 1.0;
        // Filters reach past the box: as far as they draw.
        if i.filters.iter().flat_map(|l| l.iter()).next().is_some() {
            let pad = 200.0;
            let (ox, oy) = ((x0 / 20.0 - pad).floor(), (y0 / 20.0 - pad).floor());
            view.origin = (ox, oy);
            view.width = ((x1 - x0) / 20.0 + 2.0 * pad).ceil() as u32 + 1;
            view.height = ((y1 - y0) / 20.0 + 2.0 * pad).ceil() as u32 + 1;
            let img = self.renderer.render_lone(&lone, &view);
            let w = img.width as usize;
            for (k, &p) in img.argb.iter().enumerate() {
                if p >> 24 != 0 {
                    let (px, py) = ((k % w) as f64 + ox, (k / w) as f64 + oy);
                    x0 = x0.min(px * 20.0);
                    y0 = y0.min(py * 20.0);
                    x1 = x1.max((px + 1.0) * 20.0);
                    y1 = y1.max((py + 1.0) * 20.0);
                }
            }
        }
        let (tx, ty) = (x0.round() as i32, y0.round() as i32);
        let w = ((x1 - x0) / 20.0 - 1e-6).ceil().max(1.0) as u32;
        let h = ((y1 - y0) / 20.0 - 1e-6).ceil().max(1.0) as u32;
        view.origin = (f64::from(tx) / 20.0, f64::from(ty) / 20.0);
        view.width = w;
        view.height = h;
        let img = self.renderer.render_lone(&lone, &view);
        // Opaque: the picture on its background colour.
        let matte = (i.bits32 == Some(false)).then(|| {
            let hex = i.matte();
            u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xFF_FFFF)
        });
        let mut raw = Vec::with_capacity(img.argb.len() * 4);
        for &p in &img.argb {
            // Legacy 5.5 premultiplies as `c * a >> 8`, our renderer rounds: a level apart.
            let p = match matte {
                Some(bg) => {
                    let a = p >> 24;
                    let ch = |s: u32| {
                        let top = (p >> s) & 0xFF;
                        let under = (bg >> s) & 0xFF;
                        (top + (under * (255 - a) + 127) / 255).min(255)
                    };
                    0xFF00_0000 | ch(16) << 16 | ch(8) << 8 | ch(0)
                }
                None => p,
            };
            raw.extend(p.to_be_bytes());
        }
        let bitmap = self.alloc();
        let mut body = bitmap.to_le_bytes().to_vec();
        body.push(5);
        body.extend((w as u16).to_le_bytes());
        body.extend((h as u16).to_le_bytes());
        body.extend(ide_deflate::zlib_compress(&raw, 9));
        self.defs.extend(raw_tag(36, &body));
        // The shape: the box, drawn clockwise from its bottom right, the bitmap inside.
        let shape_id = self.alloc();
        let (bw, bh) = (w as i32 * 20, h as i32 * 20);
        let fill = |id: u16, tx: i32, ty: i32| swf::FillStyle::Bitmap {
            id,
            matrix: swf::Matrix {
                a: swf::Fixed16::from_f64(20.0),
                d: swf::Fixed16::from_f64(20.0),
                tx: swf::Twips::new(tx),
                ty: swf::Twips::new(ty),
                ..swf::Matrix::IDENTITY
            },
            is_smoothed: true,
            is_repeating: false,
        };
        let mut fills = Vec::new();
        if (tx, ty) != (0, 0) {
            fills.push(fill(u16::MAX, 0, 0));
        }
        fills.push(fill(bitmap, tx, ty));
        let n = fills.len() as u32;
        let rect = swf::Rectangle {
            x_min: swf::Twips::new(tx),
            x_max: swf::Twips::new(tx + bw),
            y_min: swf::Twips::new(ty),
            y_max: swf::Twips::new(ty + bh),
        };
        let edge = |dx: i32, dy: i32| swf::ShapeRecord::StraightEdge {
            delta: swf::PointDelta::new(swf::Twips::new(dx), swf::Twips::new(dy)),
        };
        let shape = swf::Shape {
            version: 1,
            id: shape_id,
            shape_bounds: rect,
            edge_bounds: rect,
            flags: swf::ShapeFlag::empty(),
            styles: swf::ShapeStyles {
                fill_styles: fills,
                line_styles: Vec::new(),
            },
            shape: vec![
                swf::ShapeRecord::StyleChange(Box::new(swf::StyleChangeData {
                    move_to: Some(swf::Point::new(
                        swf::Twips::new(tx + bw),
                        swf::Twips::new(ty + bh),
                    )),
                    fill_style_0: None,
                    fill_style_1: Some(n),
                    line_style: None,
                    new_styles: None,
                })),
                edge(-bw, 0),
                edge(0, -bh),
                edge(bw, 0),
                edge(0, bh),
            ],
        };
        self.defs
            .extend(convert::shape_tag(&shape, self.settings.version));
        if self.is_button(i.library_item_name.as_deref()) {
            let mut records = vec![0x0F];
            records.extend(shape_id.to_le_bytes());
            records.extend(1u16.to_le_bytes());
            records.extend(convert::matrix_record(&swf::Matrix::IDENTITY));
            records.extend(convert::cxform_record(None));
            records.push(0);
            return Some(self.button_tag(addr, &records));
        }
        let sprite = self.alloc();
        let place = Tag::PlaceObject(Box::new(swf::PlaceObject {
            version: 2,
            action: swf::PlaceObjectAction::Place(shape_id),
            depth: 1,
            matrix: Some(swf::Matrix::IDENTITY),
            color_transform: None,
            ratio: None,
            name: None,
            clip_depth: None,
            class_name: None,
            filters: None,
            background_color: None,
            blend_mode: None,
            clip_actions: None,
            has_image: false,
            is_bitmap_cached: None,
            is_visible: None,
            amf_data: None,
        }));
        let t = Tag::DefineSprite(swf::Sprite {
            id: sprite,
            num_frames: 1,
            tags: vec![place, Tag::ShowFrame],
        });
        self.defs.extend(tag_bytes(&t, self.settings.version));
        Some(sprite)
    }

    /// A library bitmap's definition as legacy 5.5 publishes it:
    /// - Lossless: DefineBitsLossless (format 5) when it is opaque, else DefineBitsLossless2.
    /// - Photo (the default): an imported JPEG at its imported quality is its own data, as
    ///   DefineBitsJPEG2, but for a progressive or a grey one (`keeps_jpeg`). Otherwise our encoder at the bitmap's quality (`quality`, 80 when left
    ///   out, with `useImportedJPEGData="false"`) or the document's (Publish Settings ▸ JPEG
    ///   quality): DefineBitsJPEG3 with an alpha channel; opaque, DefineBitsJPEG2 at its own
    ///   quality, or JPEGTables (empty) and DefineBits at the document's.
    pub(crate) fn bitmap_tags(&mut self, name: &str, id: u16) -> Option<Vec<u8>> {
        let item = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(name))
            .cloned()?;
        let lossless = item.compression_type.as_deref() == Some("lossless");
        let own = item.use_imported_jpeg_data == Some(false);
        let deblock = item.use_deblocking == Some(true) || (!own && self.settings.jpeg_deblocking);
        let mut out = Vec::new();
        // Always the long header, as legacy 5.5 writes bitmap tags: the real SWF Player ignores a
        // small DefineBitsLossless with a short one (Ruffle doesn't).
        let mut tag = |code: u16, body: &[u8]| out.extend(raw_tag(code, body));
        // An imported JPEG kept as it is.
        if !lossless && !own && item.is_jpeg == Some(true) {
            let href = item.bitmap_data_href.as_deref()?;
            let bytes = self.doc.other.get(&format!("bin/{href}"))?;
            if keeps_jpeg(bytes)
                && let Ok(ide_xfl::bitmap::BitmapData::Jpeg(j)) = ide_xfl::bitmap::decode(bytes)
            {
                // The stream up to its end marker (the .dat adds 16 bytes after it).
                let end = j
                    .windows(2)
                    .rposition(|w| w == [0xFF, 0xD9])
                    .map_or(j.len(), |e| e + 2);
                let mut b = id.to_le_bytes().to_vec();
                b.extend(&j[..end]);
                tag(21, &b);
                return Some(out);
            }
        }
        let (w, h, px) = self.renderer.bitmap_pixels(name)?;
        let opaque = px.iter().all(|p| p >> 24 == 0xFF);
        if lossless {
            // Format 5: 32-bit pixels, zlib-compressed; premultiplied ARGB with alpha, else
            // a pad byte and RGB.
            let mut raw = Vec::with_capacity(px.len() * 4);
            for p in &px {
                raw.extend_from_slice(&p.to_be_bytes());
            }
            // zlib level 9, as legacy 5.5 compresses bitmaps (`78 da`; ide-deflate is zlib's own
            // algorithm, byte for byte).
            let data = ide_deflate::zlib_compress(&raw, 9);
            let mut b = id.to_le_bytes().to_vec();
            b.push(5);
            b.extend((w as u16).to_le_bytes());
            b.extend((h as u16).to_le_bytes());
            b.extend(data);
            tag(if opaque { 20 } else { 36 }, &b);
            return Some(out);
        }
        let quality = self.bitmap_quality(&item);
        let rgb: Vec<u8> = px
            .iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect();
        let j = jpeg::encode(&rgb, w as usize, h as usize, quality, deblock);
        let mut b = id.to_le_bytes().to_vec();
        if !opaque {
            b.extend((j.len() as u32).to_le_bytes());
            b.extend(&j);
            let alpha: Vec<u8> = px.iter().map(|p| (p >> 24) as u8).collect();
            b.extend(ide_deflate::zlib_compress(&alpha, 9));
            tag(35, &b);
        } else if own {
            b.extend(&j);
            tag(21, &b);
        } else {
            // The document's quality: an empty JPEGTables once, then DefineBits.
            if !self.jpeg_tables {
                tag(8, &[]);
                self.jpeg_tables = true;
            }
            b.extend(&j);
            tag(6, &b);
        }
        Some(out)
    }

    /// A bitmap's bytes as the library stores it (its rows, or an imported JPEG's pixels at
    /// 32 bits) and its compression, as the size report puts them.
    pub(crate) fn bitmap_facts(
        &self,
        item: &ide_model::library::LibItem,
    ) -> Option<(usize, String)> {
        let href = item.bitmap_data_href.as_deref()?;
        let bytes = self.doc.other.get(&format!("bin/{href}"))?;
        let (w, h) = ide_xfl::bitmap::size(bytes)?;
        let row = match bytes.get(..4) {
            Some([0x03, _, a, b]) => usize::from(u16::from_le_bytes([*a, *b])),
            _ => w as usize * 4,
        };
        let own = item.use_imported_jpeg_data == Some(false);
        let kind = if item.compression_type.as_deref() == Some("lossless") {
            "Lossless".to_owned()
        } else if !own && item.is_jpeg == Some(true) && keeps_jpeg(bytes) {
            // The same for every JPEG.
            "Imported JPEG=102".to_owned()
        } else {
            format!("JPEG Quality={}", self.bitmap_quality(item))
        };
        Some((row * h as usize, kind))
    }

    /// The quality a bitmap is compressed at: its own, or the document's.
    pub(crate) fn bitmap_quality(&self, item: &ide_model::library::LibItem) -> u8 {
        if item.use_imported_jpeg_data == Some(false) {
            item.quality.unwrap_or(80).min(100) as u8
        } else {
            self.settings.jpeg_quality.min(100)
        }
    }
}
