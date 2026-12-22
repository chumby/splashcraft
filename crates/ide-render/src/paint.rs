//! Drawing converted shapes ([`crate::rec::DefineShape`]) with tiny-skia: fills, strokes,
//! gradients, bitmap fills, colour transforms and mask clipping.
//!
//! - A shape's edges carry a fill on each side (`fill_style0` left, `fill_style1` right).
//!   Each fill's edges are joined into closed contours (edges with the fill on their right
//!   forward, on their left reversed) and filled even-odd (non-zero with the shape's
//!   winding-rule flag).
//! - Within each style group (a style change with new styles starts one) fills draw in
//!   style order, then strokes in style order. Consecutive connected edges of one stroke
//!   style form one stroked path, closed where it ends at its start.
//! - Strokes are stroked in device space: width = the style's width times the matrix's
//!   average axis scale (scaling strokes) or the view's zoom (non-scaling), at least one
//!   pixel; width 0 is a one-pixel hairline.
//! - Gradients map their square (−16384…16384 twips) through their matrix; focal
//!   gradients are two-point conical gradients from the focal point to the circle. Linear
//!   RGB interpolation mixes in linear light (the sRGB curve), as stops 1/[`LINEAR_STEPS`] of
//!   each segment apart.
//!
//! Matrices handed to the renderer map twips to device units of 1/[`SUB`] pixel.

use std::collections::HashMap;

use tiny_skia as sk;

use crate::bitmaps::Bitmaps;
use crate::rec::{
    CapStyle, Cxform, DefineShape, FillStyle, Gradient, JoinStyle, LineStyle, Matrix, Rgba,
    ShapeRecord, ShapeStyles, SpreadMode,
};

/// Device units per pixel in the matrices passed to [`Canvas::shape`].
pub const SUB: i32 = 16;

/// A pixel buffer being drawn on.
#[derive(Debug)]
pub struct Canvas {
    pub pixmap: sk::Pixmap,
    /// Antialiasing on.
    pub aa: bool,
}

/// Premultiplied `0xAARRGGBB` to tiny-skia's pixel.
fn to_sk(v: u32) -> sk::PremultipliedColorU8 {
    let a = (v >> 24) as u8;
    let c = |s: u32| ((v >> s) as u8).min(a);
    sk::PremultipliedColorU8::from_rgba(c(16), c(8), c(0), a)
        .unwrap_or(sk::PremultipliedColorU8::TRANSPARENT)
}

fn from_sk(p: sk::PremultipliedColorU8) -> u32 {
    u32::from(p.alpha()) << 24
        | u32::from(p.red()) << 16
        | u32::from(p.green()) << 8
        | u32::from(p.blue())
}

impl Canvas {
    /// A canvas holding `argb` (premultiplied, `w * h`). `None` for an empty size.
    pub fn from_argb(argb: &[u32], w: i32, h: i32, aa: bool) -> Option<Self> {
        let mut pixmap = sk::Pixmap::new(w.max(0) as u32, h.max(0) as u32)?;
        for (d, &s) in pixmap.pixels_mut().iter_mut().zip(argb) {
            *d = to_sk(s);
        }
        Some(Self { pixmap, aa })
    }

    /// Writes the pixels back as premultiplied `0xAARRGGBB`.
    pub fn write_argb(&self, out: &mut [u32]) {
        for (d, &s) in out.iter_mut().zip(self.pixmap.pixels()) {
            *d = from_sk(s);
        }
    }

    pub fn width(&self) -> i32 {
        self.pixmap.width() as i32
    }

    pub fn height(&self) -> i32 {
        self.pixmap.height() as i32
    }

    /// Pixel `i` (row-major) as premultiplied `0xAARRGGBB`.
    pub fn get(&self, i: usize) -> u32 {
        self.pixmap.pixels().get(i).map_or(0, |&p| from_sk(p))
    }

    pub fn set(&mut self, i: usize, v: u32) {
        if let Some(p) = self.pixmap.pixels_mut().get_mut(i) {
            *p = to_sk(v);
        }
    }

    /// A mask of this canvas's size covering `paths` (device pixels), within `outer` if
    /// given.
    pub fn mask(&self, paths: &[sk::Path], outer: Option<&sk::Mask>) -> Option<sk::Mask> {
        let mut m = sk::Mask::new(self.pixmap.width(), self.pixmap.height())?;
        for p in paths {
            m.fill_path(p, sk::FillRule::Winding, self.aa, sk::Transform::identity());
        }
        if let Some(o) = outer {
            for (a, &b) in m.data_mut().iter_mut().zip(o.data()) {
                *a = ((u16::from(*a) * u16::from(b) + 127) / 255) as u8;
            }
        }
        Some(m)
    }
}

/// Our matrix (twips → device units) as tiny-skia's (twips → pixels).
pub fn device(m: &Matrix) -> sk::Transform {
    let [a, b, c, d, tx, ty] = m.values();
    let k = 1.0 / f64::from(SUB);
    sk::Transform::from_row(
        (a * k) as f32,
        (b * k) as f32,
        (c * k) as f32,
        (d * k) as f32,
        (tx * k) as f32,
        (ty * k) as f32,
    )
}

fn local(m: &Matrix) -> sk::Transform {
    let [a, b, c, d, tx, ty] = m.values();
    sk::Transform::from_row(a as f32, b as f32, c as f32, d as f32, tx as f32, ty as f32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seg {
    from: (i32, i32),
    ctrl: Option<(i32, i32)>,
    to: (i32, i32),
}

impl Seg {
    fn reversed(self) -> Self {
        Self {
            from: self.to,
            ctrl: self.ctrl,
            to: self.from,
        }
    }
}

/// One style group of a shape: its styles, each fill's edges and each stroke's paths.
struct Group<'a> {
    styles: &'a ShapeStyles,
    fills: Vec<Vec<Seg>>,
    /// Per line style: runs of connected edges.
    lines: Vec<Vec<Vec<Seg>>>,
}

impl<'a> Group<'a> {
    fn new(styles: &'a ShapeStyles) -> Self {
        Self {
            styles,
            fills: vec![Vec::new(); styles.fill_styles.len()],
            lines: vec![Vec::new(); styles.line_styles.len()],
        }
    }
}

fn groups(def: &DefineShape) -> Vec<Group<'_>> {
    let mut out = vec![Group::new(&def.styles)];
    let (mut f0, mut f1, mut ln) = (0usize, 0usize, 0usize);
    let mut pen = (0, 0);
    // A move breaks stroke runs.
    let mut moved = true;
    let add = |out: &mut Vec<Group<'_>>, s: Seg, f0: usize, f1: usize, ln: usize, moved: bool| {
        let Some(g) = out.last_mut() else { return };
        if let Some(v) = f1.checked_sub(1).and_then(|i| g.fills.get_mut(i)) {
            v.push(s);
        }
        // An edge with the same fill on both sides goes in both ways (the two cancel), so
        // the contours through it still close.
        if let Some(v) = f0.checked_sub(1).and_then(|i| g.fills.get_mut(i)) {
            v.push(s.reversed());
        }
        if let Some(runs) = ln.checked_sub(1).and_then(|i| g.lines.get_mut(i)) {
            match runs.last_mut() {
                Some(run) if !moved && run.last().is_some_and(|l| l.to == s.from) => run.push(s),
                _ => runs.push(vec![s]),
            }
        }
    };
    for r in &def.records {
        match r {
            ShapeRecord::StyleChange(c) => {
                if let Some(st) = &c.new_styles {
                    out.push(Group::new(st));
                    (f0, f1, ln) = (0, 0, 0);
                }
                if let Some((x, y)) = c.move_to {
                    pen = (x.0, y.0);
                    moved = true;
                }
                if let Some(v) = c.fill_style0 {
                    f0 = v as usize;
                }
                if let Some(v) = c.fill_style1 {
                    f1 = v as usize;
                }
                if let Some(v) = c.line_style {
                    ln = v as usize;
                    moved = true;
                }
            }
            ShapeRecord::StraightEdge { dx, dy } => {
                let to = (pen.0 + dx.0, pen.1 + dy.0);
                add(
                    &mut out,
                    Seg {
                        from: pen,
                        ctrl: None,
                        to,
                    },
                    f0,
                    f1,
                    ln,
                    moved,
                );
                pen = to;
                moved = false;
            }
            ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let c = (pen.0 + control_dx.0, pen.1 + control_dy.0);
                let to = (c.0 + anchor_dx.0, c.1 + anchor_dy.0);
                add(
                    &mut out,
                    Seg {
                        from: pen,
                        ctrl: Some(c),
                        to,
                    },
                    f0,
                    f1,
                    ln,
                    moved,
                );
                pen = to;
                moved = false;
            }
        }
    }
    out
}

fn pt(p: (i32, i32)) -> (f32, f32) {
    (p.0 as f32, p.1 as f32)
}

fn push_seg(b: &mut sk::PathBuilder, s: &Seg) {
    let (x, y) = pt(s.to);
    match s.ctrl {
        Some(c) => {
            let (cx, cy) = pt(c);
            b.quad_to(cx, cy, x, y);
        }
        None => b.line_to(x, y),
    }
}

/// A fill's edges joined into closed contours.
fn fill_path(segs: &[Seg]) -> Option<sk::Path> {
    if segs.is_empty() {
        return None;
    }
    let mut starts: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate().rev() {
        starts.entry(s.from).or_default().push(i);
    }
    let mut used = vec![false; segs.len()];
    let mut b = sk::PathBuilder::new();
    for first in 0..segs.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let start = segs[first].from;
        let (x, y) = pt(start);
        b.move_to(x, y);
        push_seg(&mut b, &segs[first]);
        let mut at = segs[first].to;
        while at != start {
            let Some(next) = starts.get_mut(&at).and_then(|v| {
                while let Some(i) = v.pop() {
                    if !used[i] {
                        return Some(i);
                    }
                }
                None
            }) else {
                break;
            };
            used[next] = true;
            push_seg(&mut b, &segs[next]);
            at = segs[next].to;
        }
        b.close();
    }
    b.finish()
}

fn line_path(run: &[Seg], close: bool) -> Option<sk::Path> {
    let first = run.first()?;
    let mut b = sk::PathBuilder::new();
    let (x, y) = pt(first.from);
    b.move_to(x, y);
    for s in run {
        push_seg(&mut b, s);
    }
    if close && run.len() > 1 && run.last().is_some_and(|l| l.to == first.from) {
        b.close();
    }
    b.finish()
}

/// A one-pixel stroke's path (device pixels) with its points moved to pixel centres, so it covers
/// whole pixels as legacy 5.5's hairlines do (legacy 5.5's Export PNG: a hairline on a pixel
/// boundary fills the row below it). Wider strokes are left as they are.
fn snapped(path: sk::Path, stroke: &sk::Stroke) -> Option<sk::Path> {
    if stroke.width > 1.0 {
        return Some(path);
    }
    let c = |v: f32| v.floor() + 0.5;
    let mut b = sk::PathBuilder::new();
    for seg in path.segments() {
        match seg {
            sk::PathSegment::MoveTo(p) => b.move_to(c(p.x), c(p.y)),
            sk::PathSegment::LineTo(p) => b.line_to(c(p.x), c(p.y)),
            sk::PathSegment::QuadTo(q, p) => b.quad_to(q.x, q.y, c(p.x), c(p.y)),
            sk::PathSegment::CubicTo(q, r, p) => b.cubic_to(q.x, q.y, r.x, r.y, c(p.x), c(p.y)),
            sk::PathSegment::Close => b.close(),
        }
    }
    b.finish()
}

fn color(c: Rgba, cx: &Cxform) -> sk::Color {
    let c = cx.apply(c);
    sk::Color::from_rgba8(c.r, c.g, c.b, c.a)
}

/// How strokes and paint are drawn: antialiasing, the view's zoom (non-scaling strokes)
/// and the bitmaps fills refer to.
#[derive(Debug)]
pub struct Painter<'a> {
    pub aa: bool,
    /// Solid fills black, gradient and bitmap fills white ([`crate::Renderer::fill_mask`]).
    pub fill_mask: bool,
    /// Device pixels per stage pixel.
    pub zoom: f64,
    pub bitmaps: &'a Bitmaps,
}

impl Painter<'_> {
    /// Draws `def` through `m` (twips → device units) and `cx`, clipped by `mask`.
    pub fn shape(
        &self,
        canvas: &mut Canvas,
        def: &DefineShape,
        m: &Matrix,
        cx: &Cxform,
        mask: Option<&sk::Mask>,
    ) {
        if cx.is_invisible() {
            return;
        }
        let ts = device(m);
        let rule = if def.flags.uses_fill_winding_rule {
            sk::FillRule::Winding
        } else {
            sk::FillRule::EvenOdd
        };
        for g in groups(def) {
            self.fills(canvas, &g, ts, cx, rule, mask);
            for (i, runs) in g.lines.iter().enumerate() {
                let ls = &g.styles.line_styles[i];
                for run in runs {
                    let Some(outline) = self.stroke_outline(run, ls, ts) else {
                        continue;
                    };
                    self.fill(
                        canvas,
                        &outline,
                        &ls.fill,
                        ts,
                        cx,
                        sk::FillRule::Winding,
                        mask,
                        sk::BlendMode::SourceOver,
                    );
                }
            }
        }
    }

    /// Draws a style group's fills. Several fills go through a layer where they add up (Plus), so
    /// where two fills share an edge their antialiased coverage sums to full, as in legacy 5.5's
    /// one-pass scan converter; drawn one over the other, the background would show through along
    /// the edge.
    #[allow(clippy::too_many_arguments)]
    fn fills(
        &self,
        canvas: &mut Canvas,
        g: &Group<'_>,
        ts: sk::Transform,
        cx: &Cxform,
        rule: sk::FillRule,
        mask: Option<&sk::Mask>,
    ) {
        let paths: Vec<(usize, sk::Path)> = g
            .fills
            .iter()
            .enumerate()
            .filter_map(|(i, segs)| Some((i, fill_path(segs)?.transform(ts)?)))
            .collect();
        if paths.len() < 2 || !self.aa {
            for (i, path) in &paths {
                let f = &g.styles.fill_styles[*i];
                self.fill(
                    canvas,
                    path,
                    f,
                    ts,
                    cx,
                    rule,
                    mask,
                    sk::BlendMode::SourceOver,
                );
            }
            return;
        }
        // The layer: the fills' bounds within the canvas, whole pixels.
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (_, p) in &paths {
            let b = p.bounds();
            (x0, y0) = (x0.min(b.left()), y0.min(b.top()));
            (x1, y1) = (x1.max(b.right()), y1.max(b.bottom()));
        }
        let x0 = (x0.floor() as i32).max(0);
        let y0 = (y0.floor() as i32).max(0);
        let x1 = (x1.ceil() as i32 + 1).min(canvas.width());
        let y1 = (y1.ceil() as i32 + 1).min(canvas.height());
        let Some(mut layer) = sk::Pixmap::new((x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32)
            .map(|pixmap| Canvas { pixmap, aa: true })
        else {
            return;
        };
        let shift = sk::Transform::from_translate(-x0 as f32, -y0 as f32);
        let lts = ts.post_concat(shift);
        for (i, path) in &paths {
            let Some(path) = path.clone().transform(shift) else {
                continue;
            };
            let f = &g.styles.fill_styles[*i];
            self.fill(
                &mut layer,
                &path,
                f,
                lts,
                cx,
                rule,
                None,
                sk::BlendMode::Plus,
            );
        }
        canvas.pixmap.draw_pixmap(
            x0,
            y0,
            layer.pixmap.as_ref(),
            &sk::PixmapPaint::default(),
            sk::Transform::identity(),
            mask,
        );
    }

    /// The device-space outlines of `def` through `m`: its fills, and its strokes' outlines
    /// too with `strokes` (masks are fills only; bounds count strokes).
    pub fn outlines(&self, def: &DefineShape, m: &Matrix, strokes: bool, out: &mut Vec<sk::Path>) {
        let ts = device(m);
        for g in groups(def) {
            for segs in &g.fills {
                if let Some(p) = fill_path(segs).and_then(|p| p.transform(ts)) {
                    out.push(p);
                }
            }
            if !strokes {
                continue;
            }
            for (i, runs) in g.lines.iter().enumerate() {
                let ls = &g.styles.line_styles[i];
                for run in runs {
                    if let Some(p) = self.stroke_outline(run, ls, ts) {
                        out.push(p);
                    }
                }
            }
        }
    }

    /// The outline (device pixels) of a run of edges stroked in `ls`. A scaling stroke wider than a
    /// pixel is stroked in the shape's space and then transformed, so a non-uniform scale thins it
    /// along the squashed axis as in SWF Player; one-pixel, hairline and non-scaling strokes are
    /// stroked in device space.
    fn stroke_outline(&self, run: &[Seg], ls: &LineStyle, ts: sk::Transform) -> Option<sk::Path> {
        let local = line_path(run, ls.close_path)?;
        let stroke = self.stroke_style(ls, ts);
        if ls.width.0 > 0 && ls.allow_scale_x && ls.allow_scale_y && stroke.width > 1.0 {
            let k = (f64::from(ts.sx).hypot(f64::from(ts.ky))
                + f64::from(ts.kx).hypot(f64::from(ts.sy)))
                / 2.0;
            let own = sk::Stroke {
                width: ls.width.0 as f32,
                ..stroke
            };
            return local.stroke(&own, (k as f32).max(1e-3))?.transform(ts);
        }
        snapped(local.transform(ts)?, &stroke)?.stroke(&stroke, 1.0)
    }

    fn stroke_style(&self, ls: &LineStyle, ts: sk::Transform) -> sk::Stroke {
        let sx = f64::from(ts.sx).hypot(f64::from(ts.ky));
        let sy = f64::from(ts.kx).hypot(f64::from(ts.sy));
        let scale = match (ls.allow_scale_x, ls.allow_scale_y) {
            (true, true) => (sx + sy) / 2.0,
            (true, false) => sx,
            (false, true) => sy,
            (false, false) => self.zoom / 20.0,
        };
        // Up to 1.5 pixels is a one-pixel stroke (snapped to pixel centres: [`snapped`]).
        let width = match f64::from(ls.width.0) * scale {
            _ if ls.width.0 == 0 => 1.0,
            w if w <= 1.5 => 1.0,
            w => w,
        };
        let cap = |c: CapStyle| match c {
            CapStyle::Round => sk::LineCap::Round,
            CapStyle::None => sk::LineCap::Butt,
            CapStyle::Square => sk::LineCap::Square,
        };
        let (join, miter) = match ls.join {
            JoinStyle::Round => (sk::LineJoin::Round, 4.0),
            JoinStyle::Bevel => (sk::LineJoin::Bevel, 4.0),
            JoinStyle::Miter(m) => (sk::LineJoin::MiterClip, (f32::from(m) / 256.0).max(1.0)),
        };
        // tiny-skia strokes one cap style; legacy 5.5's shapes use the same at both ends.
        let _ = ls.end_cap;
        sk::Stroke {
            width: width as f32,
            miter_limit: miter,
            line_cap: cap(ls.start_cap),
            line_join: join,
            dash: None,
        }
    }

    /// Fills `path` (device pixels) with `fill` (whose matrices are in the shape's twips,
    /// `ts` taking them to device pixels).
    #[allow(clippy::too_many_arguments)]
    fn fill(
        &self,
        canvas: &mut Canvas,
        path: &sk::Path,
        fill: &FillStyle,
        ts: sk::Transform,
        cx: &Cxform,
        rule: sk::FillRule,
        mask: Option<&sk::Mask>,
        blend_mode: sk::BlendMode,
    ) {
        // Declared before the paint, which borrows them.
        let (held, tinted);
        let mut paint = sk::Paint {
            anti_alias: self.aa,
            blend_mode,
            ..Default::default()
        };
        if self.fill_mask {
            match fill {
                // Translucent solids are dithered as gradients are.
                FillStyle::Solid(c) if color(*c, cx).alpha() >= 1.0 => {
                    paint.set_color(sk::Color::BLACK);
                }
                _ => paint.set_color(sk::Color::WHITE),
            }
            canvas
                .pixmap
                .fill_path(path, &paint, rule, sk::Transform::identity(), mask);
            return;
        }
        match fill {
            FillStyle::Solid(c) => paint.set_color(color(*c, cx)),
            FillStyle::LinearGradient(g) => paint.shader = gradient(g, None, false, ts, cx),
            FillStyle::RadialGradient(g) => paint.shader = gradient(g, None, true, ts, cx),
            FillStyle::FocalGradient {
                gradient: g,
                focal_point,
            } => paint.shader = gradient(g, Some(*focal_point), true, ts, cx),
            FillStyle::Bitmap {
                id,
                matrix,
                repeating,
                smoothed,
            } => {
                let Some(b) = self.bitmaps.get(*id) else {
                    return;
                };
                held = b;
                let pm: &sk::Pixmap = if cx.is_identity() {
                    &held.pixmap
                } else {
                    tinted = tint(&held.pixmap, cx);
                    &tinted
                };
                paint.shader = sk::Pattern::new(
                    pm.as_ref(),
                    if *repeating {
                        sk::SpreadMode::Repeat
                    } else {
                        sk::SpreadMode::Pad
                    },
                    if *smoothed {
                        sk::FilterQuality::Bilinear
                    } else {
                        sk::FilterQuality::Nearest
                    },
                    1.0,
                    ts.pre_concat(local(matrix)),
                );
            }
        }
        canvas
            .pixmap
            .fill_path(path, &paint, rule, sk::Transform::identity(), mask);
    }
}

/// A gradient shader (`ts`: the shape's twips to device pixels). A degenerate one is its
/// last colour.
fn gradient(
    g: &Gradient,
    focal: Option<i16>,
    radial: bool,
    ts: sk::Transform,
    cx: &Cxform,
) -> sk::Shader<'static> {
    let mut stops: Vec<sk::GradientStop> = Vec::new();
    for (i, r) in g.records.iter().enumerate() {
        let (at, c) = (f32::from(r.ratio) / 255.0, color(r.color, cx));
        if g.interpolation == crate::rec::InterpolationMode::LinearRgb
            && let Some(p) = i.checked_sub(1).map(|k| &g.records[k])
        {
            let (from, a) = (f32::from(p.ratio) / 255.0, color(p.color, cx));
            for k in 1..LINEAR_STEPS {
                let u = k as f32 / LINEAR_STEPS as f32;
                stops.push(sk::GradientStop::new(
                    from + (at - from) * u,
                    mix_linear(a, c, u),
                ));
            }
        }
        stops.push(sk::GradientStop::new(at, c));
    }
    let last = g
        .records
        .last()
        .map_or(sk::Color::BLACK, |r| color(r.color, cx));
    let mode = match g.spread {
        SpreadMode::Pad => sk::SpreadMode::Pad,
        SpreadMode::Reflect => sk::SpreadMode::Reflect,
        SpreadMode::Repeat => sk::SpreadMode::Repeat,
    };
    let t = ts.pre_concat(local(&g.matrix));
    const R: f32 = 16384.0;
    let shader = if radial {
        let f = f32::from(focal.unwrap_or(0)).clamp(-255.0, 255.0) / 256.0 * R;
        sk::RadialGradient::new(
            sk::Point::from_xy(f, 0.0),
            0.0,
            sk::Point::from_xy(0.0, 0.0),
            R,
            stops,
            mode,
            t,
        )
    } else {
        sk::LinearGradient::new(
            sk::Point::from_xy(-R, 0.0),
            sk::Point::from_xy(R, 0.0),
            stops,
            mode,
            t,
        )
    };
    shader.unwrap_or(sk::Shader::SolidColor(last))
}

/// How many steps a linear-RGB gradient's segment is drawn in.
const LINEAR_STEPS: usize = 32;

/// `a` to `b` at `u` mixed in linear light (alpha straight).
fn mix_linear(a: sk::Color, b: sk::Color, u: f32) -> sk::Color {
    let lin = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let srgb = |v: f32| {
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    let m = |x: f32, y: f32| srgb(lin(x) + (lin(y) - lin(x)) * u).clamp(0.0, 1.0);
    sk::Color::from_rgba(
        m(a.red(), b.red()),
        m(a.green(), b.green()),
        m(a.blue(), b.blue()),
        a.alpha() + (b.alpha() - a.alpha()) * u,
    )
    .unwrap_or(b)
}

/// A bitmap's pixels through a colour transform.
fn tint(pm: &sk::Pixmap, cx: &Cxform) -> sk::Pixmap {
    let mut out = pm.clone();
    for p in out.pixels_mut() {
        let c = p.demultiply();
        let c = cx.apply(Rgba::new(c.red(), c.green(), c.blue(), c.alpha()));
        *p = sk::ColorU8::from_rgba(c.r, c.g, c.b, c.a).premultiply();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec::{ShapeFlags, StyleChange, Twips};

    fn square(fill: FillStyle) -> DefineShape {
        let e = |dx, dy| ShapeRecord::StraightEdge {
            dx: Twips(dx),
            dy: Twips(dy),
        };
        DefineShape {
            version: 4,
            id: 0,
            shape_bounds: Default::default(),
            edge_bounds: None,
            flags: ShapeFlags::default(),
            styles: ShapeStyles {
                fill_styles: vec![fill],
                line_styles: Vec::new(),
            },
            // Edges out of order and with the fill on either side, as XFL edges are.
            records: vec![
                ShapeRecord::StyleChange(Box::new(StyleChange {
                    move_to: Some((Twips(0), Twips(0))),
                    fill_style1: Some(1),
                    fill_style0: Some(0),
                    ..Default::default()
                })),
                e(200, 0),
                ShapeRecord::StyleChange(Box::new(StyleChange {
                    move_to: Some((Twips(0), Twips(200))),
                    fill_style1: Some(0),
                    fill_style0: Some(1),
                    ..Default::default()
                })),
                e(200, 0),
                e(0, -200),
                ShapeRecord::StyleChange(Box::new(StyleChange {
                    move_to: Some((Twips(0), Twips(200))),
                    fill_style0: Some(0),
                    fill_style1: Some(1),
                    ..Default::default()
                })),
                e(0, -200),
            ],
        }
    }

    #[test]
    fn edges_join_into_a_filled_square() {
        let bitmaps = Bitmaps::default();
        let p = Painter {
            aa: true,
            fill_mask: false,
            zoom: 1.0,
            bitmaps: &bitmaps,
        };
        let mut c = Canvas::from_argb(&[0; 400], 20, 20, true).unwrap();
        let m = Matrix {
            a: (SUB << 16) / 20,
            d: (SUB << 16) / 20,
            tx: Twips(SUB * 5),
            ty: Twips(SUB * 5),
            ..Matrix::IDENTITY
        };
        p.shape(
            &mut c,
            &square(FillStyle::Solid(Rgba::new(255, 0, 0, 255))),
            &m,
            &Cxform::IDENTITY,
            None,
        );
        // 10 × 10 pixels from (5, 5).
        assert_eq!(c.get(5 * 20 + 5), 0xFFFF_0000);
        assert_eq!(c.get(14 * 20 + 14), 0xFFFF_0000);
        assert_eq!(c.get(15 * 20 + 15), 0);
        assert_eq!(c.get(4 * 20 + 10), 0);
    }
}
