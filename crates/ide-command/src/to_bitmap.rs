//! Modify ▸ Convert to Bitmap, as legacy 5.5 does it (an oval, a rectangle at fractional
//! coordinates, an oval with a turned 60%-alpha clip instance):
//!
//! - The selected elements are drawn, as the stage shows them (colour effects, filters),
//!   onto a transparent bitmap covering their bounds with stroke widths: its top left at
//!   the bounds' top left (fractional pixels kept), its size the bounds' size rounded
//!   (101.3 × 60.5 → 101 × 61).
//! - A new library bitmap `Bitmap <n>` (the first number free): lossless, smoothing on,
//!   quality 50, its source the item's own name; legacy 5.5 also writes `LIBRARY/<name>.png`,
//!   which SplashCraft leaves out as it does for imports (the `bin/*.dat` holds the pixels).
//! - The elements are replaced by one instance of it (where the lowest of them was), which
//!   is selected. One History step, "Convert to Bitmap".

use std::sync::Arc;

use ide_model::element::BitmapInstance;
use ide_model::geom::Matrix;
use ide_model::node::Wrapped;
use ide_model::{Document, Item, List, PageElement};
use ide_render::{IDENTITY, Renderer, View, fonts::FontDb};

use crate::{Command, ElementPath, Error, FramePath};

/// The largest bitmap made (legacy 5.5's limit for bitmaps).
const MAX: f64 = 2880.0;

/// Converts elements `selected` (indices in keyframe `frame`'s element list) of the timeline
/// shown at frame `at`. Returns the step and where the new instance is.
pub fn convert(
    doc: &Document,
    fonts: Option<Arc<FontDb>>,
    frame: &FramePath,
    selected: &[usize],
    at: u32,
    now: u64,
) -> Result<(Command, ElementPath), Error> {
    let f = crate::keyframe_ref(doc, frame).ok_or(Error::NoElement)?;
    let elements: Vec<PageElement> = crate::list_ref(doc, frame)
        .ok_or(Error::NoElement)?
        .iter()
        .flat_map(|l| l.iter())
        .cloned()
        .collect();
    let mut chosen: Vec<usize> = selected
        .iter()
        .copied()
        .filter(|&i| i < elements.len())
        .collect();
    chosen.sort_unstable();
    chosen.dedup();
    if chosen.is_empty() {
        return Err(Error::NoElement);
    }
    let picked: Vec<PageElement> = chosen.iter().map(|&i| elements[i].clone()).collect();
    let (x0, y0, w, h, rgba) = render_alone(doc, fonts, frame, picked, at, 1.0)?;
    let dat = ide_xfl::bitmap::encode_lossless(w as u16, h as u16, &rgba);

    let mut media = doc.dom.media.clone().unwrap_or_else(|| List::new("media"));
    let name = free_name(&media);
    let href = crate::next_data_href(&media, now);
    media.push(ide_model::LibItem {
        kind: "DOMBitmapItem".into(),
        name: Some(name.clone()),
        item_id: Some(format!("{now:08x}-{:08x}", media.iter().count() + 1)),
        source_external_filepath: Some(name.clone()),
        source_last_imported: Some(now),
        allow_smoothing: Some(true),
        use_imported_jpeg_data: Some(false),
        compression_type: Some("lossless".into()),
        original_compression_type: Some("lossless".into()),
        quality: Some(50),
        href: Some(format!("{name}.png")),
        bitmap_data_href: Some(href.clone()),
        frame_right: Some(f64::from(w) * 20.0),
        frame_bottom: Some(f64::from(h) * 20.0),
        ..Default::default()
    });
    let tw = |v: f64| Some((v * 20.0).round() / 20.0).filter(|v| *v != 0.0);
    let instance = PageElement::BitmapInstance(BitmapInstance {
        library_item_name: Some(name),
        matrix: Some(Wrapped::new(
            "matrix",
            Matrix {
                tx: tw(x0),
                ty: tw(y0),
                ..Default::default()
            },
        )),
        ..Default::default()
    });
    let at_index = chosen[0];
    let mut list = f.elements.clone().unwrap_or_else(|| List::new("elements"));
    let mut kept: Vec<Item<PageElement>> = Vec::new();
    for (i, item) in list.items.drain(..).enumerate() {
        if i == at_index {
            kept.push(Item::Typed(instance.clone()));
        }
        if !chosen.contains(&i) {
            kept.push(item);
        }
    }
    list.items = kept;
    let cmd = Command::Batch(vec![
        Command::SetLibrary {
            media: Some(media),
            files: vec![(format!("bin/{href}"), Some(dat.into()))],
        },
        Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        },
    ]);
    let path = ElementPath {
        timeline: frame.timeline.clone(),
        layer: frame.layer,
        keyframe: frame.keyframe,
        element: vec![at_index],
    };
    Ok((cmd, path))
}

/// The first "Bitmap 1", "Bitmap 2", … the library hasn't.
fn free_name(media: &List<ide_model::LibItem>) -> String {
    (1..)
        .map(|n| format!("Bitmap {n}"))
        .find(|n| !media.iter().any(|m| m.name.as_deref() == Some(n.as_str())))
        .unwrap_or_default()
}

/// A picture copied in another program (`w` × `h`, straight RGBA) as legacy 5.5 pastes it: a new
/// bitmap "Bitmap 1", Photo, with no file of its own. Returns the library's change and an instance
/// of it at the origin.
pub fn pasted_picture(
    doc: &Document,
    w: u32,
    h: u32,
    rgba: &[u8],
    now: u64,
) -> Result<(Command, PageElement), crate::ImportError> {
    if w == 0 || h == 0 || rgba.len() != w as usize * h as usize * 4 {
        return Err(crate::ImportError::Decode("no picture".into()));
    }
    if f64::from(w.max(h)) > MAX {
        return Err(crate::ImportError::TooLarge(w, h));
    }
    let dat = ide_xfl::bitmap::encode_lossless(w as u16, h as u16, rgba);
    let mut media = doc.dom.media.clone().unwrap_or_else(|| List::new("media"));
    let name = free_name(&media);
    let href = crate::next_data_href(&media, now);
    media.push(ide_model::LibItem {
        kind: "DOMBitmapItem".into(),
        name: Some(name.clone()),
        item_id: Some(format!("{now:08x}-{:08x}", media.iter().count() + 1)),
        source_last_imported: Some(now),
        original_compression_type: Some("lossless".into()),
        quality: Some(50),
        href: Some(name.clone()),
        bitmap_data_href: Some(href.clone()),
        frame_right: Some(f64::from(w) * 20.0),
        frame_bottom: Some(f64::from(h) * 20.0),
        ..Default::default()
    });
    Ok((
        Command::SetLibrary {
            media: Some(media),
            files: vec![(format!("bin/{href}"), Some(dat.into()))],
        },
        PageElement::BitmapInstance(BitmapInstance {
            library_item_name: Some(name),
            ..Default::default()
        }),
    ))
}

/// `elements` drawn alone (on one layer of keyframe `frame`'s timeline, at frame `at`) at
/// `scale`: their bounds' left and top (pixels at 100%), the image's size and its straight
/// RGBA pixels, transparent around them.
fn render_alone(
    doc: &Document,
    fonts: Option<Arc<FontDb>>,
    frame: &FramePath,
    elements: Vec<PageElement>,
    at: u32,
    scale: f64,
) -> Result<(f64, f64, u32, u32, Vec<u8>), Error> {
    let f = crate::keyframe_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut only = doc.clone();
    {
        let tl = only.timeline_mut(&frame.timeline).ok_or(Error::NoElement)?;
        let layers = tl.layers.as_mut().ok_or(Error::NoElement)?;
        let mut layer = layers
            .iter()
            .nth(frame.layer)
            .cloned()
            .ok_or(Error::NoElement)?;
        let mut kf = f.clone();
        let mut list = List::new("elements");
        list.items = elements.into_iter().map(Item::Typed).collect();
        kf.elements = Some(list);
        let mut frames = List::new("frames");
        frames.items = vec![Item::Typed(kf)];
        layer.frames = Some(frames);
        layer.layer_type = None;
        layer.visible = None;
        layer.outline = None;
        layer.parent_layer_index = None;
        layers.items = vec![Item::Typed(layer)];
    }
    let mut r = Renderer::new(Arc::new(only));
    if let Some(fonts) = fonts {
        r = r.with_fonts(fonts);
    }
    let b = r
        .timeline_bounds(&frame.timeline, at, true)
        .ok_or(Error::NoElement)?;
    let (x0, y0) = (b[0] / 20.0, b[1] / 20.0);
    // Halves up (60.5 → 61).
    let size = |v: f64| ((v * scale / 20.0) + 0.5).floor().clamp(1.0, MAX) as u32;
    let (w, h) = (size(b[2] - b[0]), size(b[3] - b[1]));
    let view = View {
        width: w,
        height: h,
        zoom: scale,
        origin: (x0, y0),
        aa_n: 4,
        background: ide_render::Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        },
        stage: None,
        matrix: IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let img = r.render(&frame.timeline, at, &view);
    // Premultiplied ARGB to straight RGBA.
    let mut rgba = Vec::with_capacity(img.argb.len() * 4);
    for p in &img.argb {
        let a = (p >> 24) as u8;
        let un = |c: u32| -> u8 {
            let c = (c & 0xFF) as u16;
            if a == 0 {
                0
            } else {
                ((c * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8
            }
        };
        rgba.extend_from_slice(&[un(p >> 16), un(p >> 8), un(*p), a]);
    }
    Ok((x0, y0, w, h, rgba))
}

/// The selection as Edit ▸ Copy puts it on the system clipboard (legacy 5.5's Clipboard
/// preferences): `selected` elements of each keyframe of one timeline (lower layers first drawn),
/// `part` a selected piece of one keyframe's shape, drawn at `dpi` (72: 100%). `bits` 32 keeps the
/// transparency; 24 and 8 put the image on white, 8 also with a web-safe palette's colours. Its
/// width, height and RGBA pixels.
pub fn clipboard_image(
    doc: &Document,
    fonts: Option<Arc<FontDb>>,
    frames: &[(FramePath, Vec<usize>)],
    part: Option<(&FramePath, &ide_geom::select::Part)>,
    at: u32,
    dpi: u32,
    bits: u8,
) -> Option<(u32, u32, Vec<u8>)> {
    let first = frames.first().map(|(f, _)| f).or(part.map(|(f, _)| f))?;
    let mut work = doc.clone();
    let mut picked_of: Vec<(FramePath, Vec<usize>)> = frames.to_vec();
    // A piece of a shape: cut out into a drawing of its own first, as Convert to Bitmap does.
    if let Some((pf, part)) = part {
        let (list, at_i, shape, map) = crate::merge_state(&work, pf).ok()?;
        let piece = ide_geom::select::piece(&map, part);
        if !piece.edges.is_empty() {
            let rest = ide_geom::select::delete(&map, part);
            let mut cut = ide_model::Shape {
                fills: shape.fills.clone(),
                strokes: shape.strokes.clone(),
                ..Default::default()
            };
            ide_geom::xfl::store(&mut cut, &piece);
            let old: Vec<PageElement> = list
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Typed(e) => Some(e.clone()),
                    _ => None,
                })
                .collect();
            let mut new = crate::with_shape(list, at_i, shape, &rest)
                .unwrap_or_else(|| List::new("elements"));
            new.items.insert(0, Item::Typed(PageElement::Shape(cut)));
            crate::apply(
                &mut work,
                &Command::SetElements {
                    frame: pf.clone(),
                    elements: Some(new.clone()),
                },
            )
            .ok()?;
            // The selected elements' new places, and the piece's.
            let mut chosen = vec![0];
            if let Some((_, sel)) = picked_of.iter().find(|(f, _)| f == pf) {
                for &i in sel {
                    if let Some(e) = old.get(i)
                        && let Some(k) = new
                            .items
                            .iter()
                            .skip(1)
                            .position(|it| matches!(it, Item::Typed(x) if x == e))
                    {
                        chosen.push(k + 1);
                    }
                }
            }
            picked_of.retain(|(f, _)| f != pf);
            picked_of.push((pf.clone(), chosen));
        }
    }
    // Lower layers (higher indices) first.
    picked_of.retain(|(f, _)| f.timeline == first.timeline);
    picked_of.sort_by_key(|(f, _)| std::cmp::Reverse(f.layer));
    let mut elements = Vec::new();
    for (f, sel) in &picked_of {
        let list: Vec<PageElement> = crate::list_ref(&work, f)?
            .iter()
            .flat_map(|l| l.iter())
            .cloned()
            .collect();
        let mut sel = sel.clone();
        sel.sort_unstable();
        sel.dedup();
        elements.extend(sel.iter().filter_map(|&i| list.get(i).cloned()));
    }
    if elements.is_empty() {
        return None;
    }
    let (_, _, w, h, mut rgba) = render_alone(
        &work,
        fonts,
        first,
        elements,
        at,
        f64::from(dpi.max(1)) / 72.0,
    )
    .ok()?;
    if bits < 32 {
        for p in rgba.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            for c in &mut p[..3] {
                let v = (u32::from(*c) * a + 255 * (255 - a) + 127) / 255;
                *c = if bits == 8 {
                    // The nearest of the web palette's six levels.
                    (((v + 25) / 51) * 51) as u8
                } else {
                    v as u8
                };
            }
            p[3] = 255;
        }
    }
    Some((w, h, rgba))
}

/// [`convert`] of a selection that may include `part`, a selected piece of the keyframe's
/// shape (a raw shape clicked on the stage): the piece is cut out of the shape first and
/// converted with the selected elements, all one step.
pub fn convert_selection(
    doc: &Document,
    fonts: Option<Arc<FontDb>>,
    frame: &FramePath,
    selected: &[usize],
    part: Option<&ide_geom::select::Part>,
    at: u32,
    now: u64,
) -> Result<(Command, ElementPath), Error> {
    let Some(part) = part else {
        return convert(doc, fonts, frame, selected, at, now);
    };
    let (list, at_i, shape, map) = crate::merge_state(doc, frame)?;
    let piece = ide_geom::select::piece(&map, part);
    if piece.edges.is_empty() {
        return convert(doc, fonts, frame, selected, at, now);
    }
    let picked: Vec<PageElement> = selected
        .iter()
        .filter_map(|&i| match list.items.get(i) {
            Some(Item::Typed(e)) => Some(e.clone()),
            _ => None,
        })
        .collect();
    let rest = ide_geom::select::delete(&map, part);
    let mut cut = ide_model::Shape {
        fills: shape.fills.clone(),
        strokes: shape.strokes.clone(),
        ..Default::default()
    };
    ide_geom::xfl::store(&mut cut, &piece);
    let mut new =
        crate::with_shape(list, at_i, shape, &rest).unwrap_or_else(|| List::new("elements"));
    // The piece, a drawing of its own at the bottom (where the shape is drawn).
    new.items.insert(0, Item::Typed(PageElement::Shape(cut)));
    let mut chosen = vec![0];
    for e in &picked {
        if let Some(i) = new
            .items
            .iter()
            .enumerate()
            .skip(1)
            .position(|(_, it)| matches!(it, Item::Typed(x) if x == e))
        {
            chosen.push(i + 1);
        }
    }
    let first = Command::SetElements {
        frame: frame.clone(),
        elements: Some(new),
    };
    let mut work = doc.clone();
    crate::apply(&mut work, &first)?;
    let (c, path) = convert(&work, fonts, frame, &chosen, at, now)?;
    Ok((Command::Batch(vec![first, c]), path))
}
