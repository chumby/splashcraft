//! Modify ▸ Bitmap ▸ Trace Bitmap on a bitmap instance: its pixels traced (`ide_geom::trace`),
//! placed where the instance shows them, as a selected floating shape in the instance's place (it
//! merges into the frame's shape when deselected, as legacy 5.5's `isFloating` shape does).
//! The library bitmap stays. One History step, "Trace Bitmap".

use std::sync::Arc;

use ide_geom::trace::{Settings, trace};
use ide_model::style::{Fill, FillStyle, SolidColor};
use ide_model::{Document, Item, List, PageElement};

use crate::{Command, Error, FramePath};

/// Traces the bitmap instance at `index` of keyframe `frame`. Returns the step; the shape
/// takes the instance's place in the list.
pub fn trace_bitmap(
    doc: &Document,
    frame: &FramePath,
    index: usize,
    s: &Settings,
) -> Result<Command, Error> {
    let f = crate::frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let list = f.elements.clone().ok_or(Error::NoElement)?;
    let Some(Item::Typed(PageElement::BitmapInstance(b))) = list.items.get(index) else {
        return Err(Error::Unsupported);
    };
    let name = b.library_item_name.clone().ok_or(Error::NoElement)?;
    let m = b
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
    let mut r = ide_render::Renderer::new(Arc::new(doc.clone()));
    let (w, h, argb) = r.bitmap_pixels(&name).ok_or(Error::NoElement)?;
    // Premultiplied ARGB to straight RGBA.
    let mut rgba = Vec::with_capacity(argb.len() * 4);
    for p in &argb {
        let a = (p >> 24) as u8;
        let un = |c: u32| -> u8 {
            let c = c & 0xFF;
            if a == 0 {
                0
            } else {
                ((c * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
            }
        };
        rgba.extend_from_slice(&[un(p >> 16), un(p >> 8), un(*p), a]);
    }
    let t = trace(w, h, &rgba, s);
    if t.map.edges.is_empty() {
        return Err(Error::NoElement);
    }
    let map = ide_geom::ops::transform(&t.map, [m[0], m[1], m[2], m[3], m[4] * 20.0, m[5] * 20.0]);
    let mut fills = List::new("fills");
    for (k, c) in t.colors.iter().enumerate() {
        fills.push(FillStyle {
            index: Some(k as u32 + 1),
            fill: Some(Fill::Solid(SolidColor {
                color: Some(format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])),
                ..Default::default()
            })),
            ..Default::default()
        });
    }
    let mut shape = ide_model::Shape {
        fills: Some(fills),
        is_floating: Some(true),
        ..Default::default()
    };
    ide_geom::xfl::store(&mut shape, &map);
    let mut list = list;
    list.items[index] = Item::Typed(PageElement::Shape(shape));
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}
