//! The Lasso's Magic Wand on a frame's merge shape: a click on a bitmap fill gives the area of
//! similar colour around the clicked pixel ([`ide_geom::wand`]) placed where the fill shows it, for
//! the caller to select as a Lasso area. A click on any other fill, or off the shape, gives
//! nothing.

use std::sync::Arc;

use ide_geom::wand::Settings;
use ide_model::Document;

use crate::FramePath;

/// The frame's merge shape map and the indices of its bitmap fills (for the Magic Wand's
/// cursor, shown over those), or `None` without a merge shape.
pub fn bitmap_fills(doc: &Document, frame: &FramePath) -> Option<(ide_geom::Map, Vec<u32>)> {
    let (_, at, shape, map) = crate::merge_state(doc, frame).ok()?;
    at?;
    let fills = shape
        .fills
        .iter()
        .flat_map(|l| l.iter())
        .filter(|f| matches!(f.fill, Some(ide_model::style::Fill::Bitmap(_))))
        .filter_map(|f| f.index)
        .collect();
    Some((map, fills))
}

/// The area a Magic Wand click at stage point `p` (pixels) takes, as a region map in twips
/// (see [`ide_geom::ops::lasso_region`]), or `None` when it isn't on a bitmap fill.
pub fn region_at(
    doc: &Document,
    frame: &FramePath,
    p: (f64, f64),
    s: &Settings,
) -> Option<ide_geom::Map> {
    let (_, at, shape, map) = crate::merge_state(doc, frame).ok()?;
    at?;
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let faces = map.faces();
    let fill = ide_geom::ops::fill_at(&map, &faces, (p.0 * k, p.1 * k));
    if fill == 0 {
        return None;
    }
    let style = shape
        .fills
        .as_ref()?
        .iter()
        .find(|f| f.index == Some(fill))?;
    let Some(ide_model::style::Fill::Bitmap(b)) = style.fill.as_ref() else {
        return None;
    };
    let name = b.bitmap_path.clone()?;
    // Bitmap pixels to stage twips: the fill's matrix (translation in pixels), then the
    // shape's own.
    let f = b
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
    let mut m = [f[0], f[1], f[2], f[3], f[4] * 20.0, f[5] * 20.0];
    if let Some(sm) = shape.matrix.as_ref().and_then(|w| w.get()) {
        let s = sm.values();
        let s = [s[0], s[1], s[2], s[3], s[4] * 20.0, s[5] * 20.0];
        m = [
            s[0] * m[0] + s[2] * m[1],
            s[1] * m[0] + s[3] * m[1],
            s[0] * m[2] + s[2] * m[3],
            s[1] * m[2] + s[3] * m[3],
            s[0] * m[4] + s[2] * m[5] + s[4],
            s[1] * m[4] + s[3] * m[5] + s[5],
        ];
    }
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return None;
    }
    // The clicked pixel.
    let (x, y) = (p.0 * 20.0 - m[4], p.1 * 20.0 - m[5]);
    let u = (m[3] * x - m[2] * y) / det;
    let v = (m[0] * y - m[1] * x) / det;
    let mut r = ide_render::Renderer::new(Arc::new(doc.clone()));
    let (w, h, argb) = r.bitmap_pixels(&name)?;
    if w == 0 || h == 0 {
        return None;
    }
    let (mut px, mut py) = (u.floor() as i64, v.floor() as i64);
    // A repeating fill: the tile clicked.
    let (mut tx, mut ty) = (0, 0);
    if !b.bitmap_is_clipped.unwrap_or(false) {
        tx = px.div_euclid(i64::from(w));
        ty = py.div_euclid(i64::from(h));
        px -= tx * i64::from(w);
        py -= ty * i64::from(h);
    }
    let inside = ide_geom::wand::pixels(w, h, &argb, px, py, s.threshold);
    if inside.is_empty() {
        return None;
    }
    let region = ide_geom::wand::region(w, h, &inside, s.smoothing);
    // Region twips are pixels × 20: the matrix takes pixels.
    let (ox, oy) = ((tx * i64::from(w)) as f64, (ty * i64::from(h)) as f64);
    let place = [
        m[0] / 20.0,
        m[1] / 20.0,
        m[2] / 20.0,
        m[3] / 20.0,
        m[0] * ox + m[2] * oy + m[4],
        m[1] * ox + m[3] * oy + m[5],
    ];
    Some(ide_geom::ops::transform(&region, place))
}
