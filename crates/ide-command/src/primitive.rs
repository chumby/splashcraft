//! Rectangle and oval primitives: making one (the Rectangle Primitive and Oval Primitive tools) and
//! changing its options (Properties panel ▸ Rectangle Options / Oval Options), written as legacy
//! 5.5 writes them.

use crate::{Command, ElementPath, Error, FramePath};
use ide_model::node::Wrapped;
use ide_model::{Document, PageElement, Primitive};

/// The tools' and the Properties panel's options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Corner radii in pixels: top left, top right, bottom right, bottom left (negative
    /// cuts the corner in). With `lock`, all four are the first.
    pub radii: [f64; 4],
    pub lock: bool,
    /// Start and end angles in degrees (clockwise from 3 o'clock); equal angles make the
    /// whole ellipse.
    pub start: f64,
    pub end: f64,
    /// Inner radius, percent of the oval.
    pub inner: f64,
    pub close: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            radii: [0.0; 4],
            lock: true,
            start: 0.0,
            end: 0.0,
            inner: 0.0,
            close: true,
        }
    }
}

impl Options {
    /// A primitive's options.
    pub fn of(p: &Primitive) -> Self {
        Self {
            radii: ide_geom::primitive::radii(p),
            lock: p.lock_flag == Some(true),
            start: p.start_angle.unwrap_or(0.0),
            end: p.end_angle.unwrap_or(0.0),
            inner: p.inner_radius.unwrap_or(0.0),
            close: p.close_path.unwrap_or(true),
        }
    }

    /// Writes the options into `p` (its kind's only), leaving out what legacy 5.5 leaves out: zero
    /// radii, `lockFlag` unless set, a zero start angle and inner radius, and `closePath` unless
    /// cleared (the end angle is always written). An open path loses its fill, as in legacy 5.5.
    pub fn apply(&self, p: &mut Primitive) {
        let nz = |v: f64| (v != 0.0).then_some(v);
        if p.kind == "DOMOvalObject" {
            p.start_angle = nz(self.start.rem_euclid(360.0));
            p.end_angle = Some(self.end.rem_euclid(360.0));
            p.inner_radius = nz(self.inner.clamp(0.0, 99.0));
            p.close_path = (!self.close).then_some(false);
            if !self.close {
                p.fill = None;
            }
        } else {
            let clamp = |v: f64| v.clamp(-9999.0, 9999.0);
            p.lock_flag = self.lock.then_some(true);
            if self.lock {
                let r = nz(clamp(self.radii[0]));
                p.top_left_radius = r;
                p.top_right_radius = r;
                p.bottom_right_radius = r;
                p.bottom_left_radius = r;
            } else {
                p.top_left_radius = nz(clamp(self.radii[0]));
                p.top_right_radius = nz(clamp(self.radii[1]));
                p.bottom_right_radius = nz(clamp(self.radii[2]));
                p.bottom_left_radius = nz(clamp(self.radii[3]));
            }
        }
    }
}

/// A new primitive (an oval if `oval`) filling the box from (`l`, `t`) to (`r`, `b`)
/// (pixels), with the toolbar's fill and stroke (a gradient or bitmap fill fitted to it).
pub fn new(
    oval: bool,
    (l, t, r, b): (f64, f64, f64, f64),
    fill: Option<&ide_geom::xfl::Paint>,
    stroke: Option<&ide_geom::xfl::Pen>,
    options: &Options,
) -> Primitive {
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    let (x0, y0, x1, y1) = (tw(l.min(r)), tw(t.min(b)), tw(l.max(r)), tw(t.max(b)));
    let mut p = Primitive {
        kind: if oval {
            "DOMOvalObject"
        } else {
            "DOMRectangleObject"
        }
        .into(),
        object_width: Some(x1 - x0),
        object_height: Some(y1 - y0),
        x: Some(x0),
        y: Some(y0),
        ..Default::default()
    };
    options.apply(&mut p);
    if let Some(pen) = stroke {
        p.stroke = Some(Wrapped::new("stroke", ide_geom::xfl::stroke_of(pen)));
    }
    if let Some(paint) = fill
        && options.close | !oval
    {
        let area: Vec<ide_geom::Seg> = ide_geom::primitive::outline(&p)
            .contours
            .into_iter()
            .flatten()
            .collect();
        p.fill = Some(Wrapped::new("fill", ide_geom::xfl::fill_of(paint, &area)));
    }
    p
}

/// Adds `p` on top of the frame's elements.
pub fn add(doc: &Document, frame: &FramePath, p: Primitive) -> Result<Command, Error> {
    let f = crate::frame_ref(doc, frame).ok_or(Error::NoElement)?;
    let mut list = f
        .elements
        .clone()
        .unwrap_or_else(|| ide_model::List::new("elements"));
    list.items
        .push(ide_model::Item::Typed(PageElement::Primitive(p)));
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}

/// Sets a primitive's options (its kind's only). `None` when nothing changes.
pub fn set_options(
    doc: &Document,
    path: &ElementPath,
    options: &Options,
) -> Result<Option<Command>, Error> {
    let Some(PageElement::Primitive(p)) = crate::element(doc, path) else {
        return Err(Error::NoElement);
    };
    let mut q = p.clone();
    options.apply(&mut q);
    if &q == p {
        return Ok(None);
    }
    Ok(Some(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Primitive(q)),
    }))
}

/// Properties ▸ W or H (`width`) set to `want` pixels on a primitive, as legacy 5.5's panel does
/// it: a rectangle is resized, its own width or height changed so its stroke stays as drawn; an
/// oval is scaled, by `want` over its size without the stroke. Either keeps its left and top.
/// (JSFL's `element.width` scales instead, about the transformation point: see
/// `align::resize_factor`.) `None` when nothing changes.
pub fn set_size(
    doc: &Document,
    path: &ElementPath,
    width: bool,
    want: f64,
) -> Result<Option<Command>, Error> {
    let Some(PageElement::Primitive(p)) = crate::element(doc, path) else {
        return Err(Error::NoElement);
    };
    let b = crate::align::bounds(doc, path).ok_or(Error::NoElement)?;
    let (l, t) = (b[0] / 20.0, b[1] / 20.0);
    let have = if width { b[2] - b[0] } else { b[3] - b[1] } / 20.0;
    if want <= 0.0 || have <= 0.0 || (want - have).abs() < 1e-9 {
        return Ok(None);
    }
    let e = PageElement::Primitive(p.clone());
    let [ma, mb, mc, md, mx, my] =
        crate::element_matrix(&e).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    let axis_aligned = mb == 0.0 && mc == 0.0 && ma != 0.0 && md != 0.0;
    if p.kind == "DOMRectangleObject" && axis_aligned {
        let mut q = p.clone();
        let (k, size, at) = if width {
            (ma, &mut q.object_width, &mut q.x)
        } else {
            (md, &mut q.object_height, &mut q.y)
        };
        let old = size.unwrap_or(0.0);
        let new = tw(want / k.abs());
        *size = Some(new);
        // Flipped, the box's far side is the left (or top): move it to stay put.
        if k < 0.0 {
            *at = Some(tw(at.unwrap_or(0.0) + old - new));
        }
        return Ok(Some(Command::Replace {
            path: path.clone(),
            element: Box::new(PageElement::Primitive(q)),
        }));
    }
    // A scale about the left and top, the factor in 16.16 fixed point.
    let k = (want / have * 65536.0).floor() / 65536.0;
    let (sx, sy) = if width { (k, 1.0) } else { (1.0, k) };
    let m = [
        ma * sx,
        mb * sy,
        mc * sx,
        md * sy,
        tw(l + (mx - l) * sx),
        tw(t + (my - t) * sy),
    ];
    Ok(Some(Command::SetMatrix {
        path: path.clone(),
        matrix: m,
    }))
}

/// [`set_size`] with Properties' W/H lock on: the other side follows in proportion, as for
/// other elements (not probed on primitives), as one step.
pub fn set_size_locked(
    doc: &Document,
    path: &ElementPath,
    width: bool,
    want: f64,
) -> Result<Option<Command>, Error> {
    let b = crate::align::bounds(doc, path).ok_or(Error::NoElement)?;
    let (w, h) = ((b[2] - b[0]) / 20.0, (b[3] - b[1]) / 20.0);
    let (have, other) = if width { (w, h) } else { (h, w) };
    let Some(first) = set_size(doc, path, width, want)? else {
        return Ok(None);
    };
    if have <= 0.0 || other <= 0.0 {
        return Ok(Some(first));
    }
    let mut after = doc.clone();
    crate::apply(&mut after, &first)?;
    let Some(second) = set_size(&after, path, !width, other * want / have)? else {
        return Ok(Some(first));
    };
    Ok(Some(match (first, second) {
        // A rectangle resized twice: the second replacement holds both sizes.
        (Command::Replace { .. }, r @ Command::Replace { .. }) => r,
        (a, b) => Command::Batch(vec![a, b]),
    }))
}

/// A primitive's Selection-tool handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// A rectangle's corner: 0 top left, 1 top right, 2 bottom right, 3 bottom left.
    Corner(usize),
    /// An oval's start and end angle handles, and its inner radius handles (on the inner
    /// outline at the start angle and at the end angle).
    Start,
    End,
    Inner,
    InnerEnd,
}

/// The oval's box: centre and half sizes (pixels, the primitive's own coordinates).
fn ellipse(p: &Primitive) -> ((f64, f64), (f64, f64)) {
    let (x, y) = (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0));
    let (w, h) = (
        p.object_width.unwrap_or(0.0),
        p.object_height.unwrap_or(0.0),
    );
    ((x + w / 2.0, y + h / 2.0), (w / 2.0, h / 2.0))
}

/// A primitive's handles and where they are (pixels, its own coordinates, before its matrix): a
/// rectangle's corners (moved in along the top or bottom edge by the radius), an oval's angle
/// handles on its outline and its inner radius handles on the inner outline at each angle (at the
/// centre without an inner radius).
pub fn handles(p: &Primitive) -> Vec<(Handle, (f64, f64))> {
    let (x, y) = (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0));
    let (w, h) = (
        p.object_width.unwrap_or(0.0),
        p.object_height.unwrap_or(0.0),
    );
    if p.kind == "DOMOvalObject" {
        let (c, (rx, ry)) = ellipse(p);
        let at = |deg: f64, k: f64| {
            let a = deg.to_radians();
            (c.0 + k * rx * a.cos(), c.1 + k * ry * a.sin())
        };
        let o = Options::of(p);
        return vec![
            (Handle::End, at(o.end, 1.0)),
            (Handle::Start, at(o.start, 1.0)),
            (Handle::Inner, at(o.start, o.inner / 100.0)),
            (Handle::InnerEnd, at(o.end, o.inner / 100.0)),
        ];
    }
    let r = Options::of(p).radii.map(|v| v.max(0.0));
    vec![
        (Handle::Corner(0), (x + r[0], y)),
        (Handle::Corner(1), (x + w - r[1], y)),
        (Handle::Corner(2), (x + w - r[2], y + h)),
        (Handle::Corner(3), (x + r[3], y + h)),
    ]
}

/// The options after dragging handle `h` to `to` (pixels, the primitive's own coordinates), as
/// legacy 5.5 does it:
/// - a corner: the radius is how far the point is in from that corner, the larger of across
///   and down, from 0 to half the shorter side; all four corners while they are locked;
/// - an angle handle: the angle of the point on the oval squashed to a circle, in whole
///   degrees. While start and end are one point, a drag clockwise moves the start and one
///   anticlockwise the end; within 2° of the other handle it joins it;
/// - the inner radius: how far the point is along the line from the centre to its angle's
///   point on the outline, as a whole percentage from 0 to 99 (
///   a drag the other way leaves it 0).
pub fn drag(p: &Primitive, h: Handle, to: (f64, f64)) -> Options {
    let mut o = Options::of(p);
    let (x, y) = (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0));
    let (w, h_) = (
        p.object_width.unwrap_or(0.0),
        p.object_height.unwrap_or(0.0),
    );
    match h {
        Handle::Corner(i) => {
            let (dx, dy) = match i {
                0 => (to.0 - x, to.1 - y),
                1 => (x + w - to.0, to.1 - y),
                2 => (x + w - to.0, y + h_ - to.1),
                _ => (to.0 - x, y + h_ - to.1),
            };
            let r = dx.max(dy).clamp(0.0, w.min(h_) / 2.0).round();
            if o.lock {
                o.radii = [r; 4];
            } else {
                o.radii[i.min(3)] = r;
            }
        }
        Handle::Start | Handle::End | Handle::Inner | Handle::InnerEnd => {
            let (c, (rx, ry)) = ellipse(p);
            let (nx, ny) = ((to.0 - c.0) / rx.max(1e-9), (to.1 - c.1) / ry.max(1e-9));
            if matches!(h, Handle::Inner | Handle::InnerEnd) {
                // Along the line from the centre to the angle's point on the outline, as a
                // share of that line.
                let a = if h == Handle::Inner { o.start } else { o.end }.to_radians();
                let u = (rx * a.cos(), ry * a.sin());
                let v = (to.0 - c.0, to.1 - c.1);
                let along = (v.0 * u.0 + v.1 * u.1) / (u.0 * u.0 + u.1 * u.1).max(1e-9);
                o.inner = (along * 100.0).round().clamp(0.0, 99.0);
            } else {
                let mut a = ny.atan2(nx).to_degrees().rem_euclid(360.0).round() % 360.0;
                // Together, the direction decides: clockwise (0 to 180°) is the start.
                let start = if o.start == o.end {
                    let d = (a - o.start).rem_euclid(360.0);
                    d > 0.0 && d <= 180.0
                } else {
                    h == Handle::Start
                };
                // Within 2° of the other handle, it joins it: a whole oval (Snap to Objects on or
                // off).
                let other = if start { o.end } else { o.start };
                let off = (a - other).rem_euclid(360.0);
                if off <= 2.0 || off >= 358.0 {
                    a = other;
                }
                if start {
                    o.start = a;
                } else {
                    o.end = a;
                }
            }
        }
    }
    o
}

#[cfg(test)]
mod handle_tests {
    use super::*;

    fn rect(lock: bool) -> Primitive {
        let mut p = new(
            false,
            (40.0, 120.0, 200.0, 220.0),
            None,
            None,
            &Options {
                lock,
                ..Options::default()
            },
        );
        p.lock_flag = lock.then_some(true);
        p
    }

    /// Legacy 5.5's results for each drag.
    #[test]
    fn drags_as_legacy() {
        let r = rect(true);
        let corner = |h, to| drag(&r, Handle::Corner(h), to).radii;
        assert_eq!(corner(0, (60.0, 120.0)), [20.0; 4]);
        assert_eq!(corner(0, (40.0, 140.0)), [20.0; 4]);
        assert_eq!(corner(0, (55.0, 145.0)), [25.0; 4]);
        assert_eq!(corner(0, (140.0, 120.0)), [50.0; 4]);
        assert_eq!(corner(1, (180.0, 120.0)), [20.0; 4]);
        assert_eq!(corner(0, (30.0, 120.0)), [0.0; 4]);
        let u = rect(false);
        assert_eq!(
            drag(&u, Handle::Corner(0), (60.0, 135.0)).radii,
            [20.0, 0.0, 0.0, 0.0]
        );
        let o = new(
            true,
            (300.0, 120.0, 460.0, 240.0),
            None,
            None,
            &Options::default(),
        );
        // The two angle handles start together at 0°: whichever is picked, the direction
        // decides.
        for h in [Handle::Start, Handle::End] {
            let a = |to| {
                let x = drag(&o, h, to);
                (x.start, x.end)
            };
            assert_eq!(a((380.0, 120.0)), (0.0, 270.0));
            assert_eq!(a((460.0, 240.0)), (45.0, 0.0));
            assert_eq!(a((450.0, 150.0)), (0.0, 330.0));
            assert_eq!(a((400.0, 230.0)), (73.0, 0.0));
        }
        assert_eq!(drag(&o, Handle::Inner, (420.0, 180.0)).inner, 50.0);
    }

    /// A 200 × 160 oval at (150, 120), its centre (250, 200), dragged as legacy 5.5's log shows
    /// (pointer positions in stage pixels).
    #[test]
    fn oval_angles_as_legacy() {
        let mut o = new(
            true,
            (150.0, 120.0, 350.0, 280.0),
            None,
            None,
            &Options::default(),
        );
        let mut step = |h, to, want: (f64, f64, f64)| {
            drag(&o, h, to).apply(&mut o);
            let x = Options::of(&o);
            assert_eq!((x.start, x.end, x.inner), want, "{h:?} to {to:?}");
        };
        step(Handle::Start, (321.0, 258.0), (46.0, 0.0, 0.0));
        step(Handle::End, (300.0, 132.0), (46.0, 300.0, 0.0));
        // Across the start angle's line: nothing.
        step(Handle::Inner, (200.0, 201.0), (46.0, 300.0, 0.0));
        step(Handle::Inner, (285.0, 229.0), (46.0, 300.0, 50.0));
        step(Handle::InnerEnd, (290.0, 146.0), (46.0, 300.0, 79.0));
        // The start passes the end freely.
        step(Handle::Start, (250.0, 121.0), (270.0, 300.0, 79.0));
        step(Handle::Start, (158.0, 170.0), (202.0, 300.0, 79.0));
        // 203° here, joined to the start at 202°.
        step(Handle::End, (158.0, 169.0), (202.0, 202.0, 79.0));
        // Together again: anticlockwise moves the end.
        step(Handle::Start, (156.0, 227.0), (202.0, 160.0, 79.0));
        step(Handle::End, (196.0, 269.0), (202.0, 122.0, 79.0));
    }
    /// The same oval, start 90° and end 0°; the end handle dropped beside the start one joins it
    /// within 2° (rounded), wherever the point is.
    #[test]
    fn angle_handles_join_within_two_degrees() {
        let mut o = new(
            true,
            (150.0, 120.0, 350.0, 280.0),
            None,
            None,
            &Options::default(),
        );
        Options {
            start: 90.0,
            ..Options::default()
        }
        .apply(&mut o);
        let end = |to| drag(&o, Handle::End, to).end;
        for (x, want) in [(251.0, 90.0), (253.0, 90.0), (254.0, 90.0), (255.0, 87.0)] {
            assert_eq!(end((x, 280.0)), want, "{x}");
        }
        assert_eq!(end((246.0, 280.0)), 90.0);
        assert_eq!(end((245.0, 280.0)), 93.0);
        // 40 px away, 2° off: joined; 7° off: not.
        assert_eq!(end((252.0, 240.0)), 90.0);
        assert_eq!(end((256.0, 240.0)), 83.0);
        // Another element's corner doesn't pull it.
        assert_eq!(end((340.0, 248.0)), 34.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(p: &Primitive) -> String {
        use ide_model::XmlNode;
        // The start tag.
        let e = p.to_xml();
        let attrs: String = e
            .attrs
            .iter()
            .map(|(k, v)| format!(" {k}=\"{v}\""))
            .collect();
        format!("<{}{attrs}>", e.name)
    }

    #[test]
    fn written_as_legacy_writes_them() {
        let red = ide_geom::xfl::Paint::solid("#FF0000");
        let black = ide_geom::xfl::Pen {
            paint: ide_geom::xfl::Paint::solid("#000000"),
            weight: 1.0,
            caps: None,
            joints: None,
            style: None,
            more: Default::default(),
        };
        let r = new(
            false,
            (110.0, 70.0, 10.0, 20.0),
            Some(&red),
            Some(&black),
            &Options::default(),
        );
        let x = xml(&r);
        assert!(
            x.starts_with(
                r#"<DOMRectangleObject objectWidth="100" objectHeight="50" x="10" y="20" lockFlag="true">"#
            ),
            "{x}"
        );
        let o = new(
            true,
            (10.0, 20.0, 110.0, 80.0),
            Some(&red),
            Some(&black),
            &Options::default(),
        );
        let x = xml(&o);
        assert!(
            x.starts_with(
                r#"<DOMOvalObject objectWidth="100" objectHeight="60" x="10" y="20" endAngle="0">"#
            ),
            "{x}"
        );
        let mut opts = Options {
            start: 30.0,
            end: 300.0,
            inner: 40.0,
            ..Options::default()
        };
        let mut p = o.clone();
        opts.apply(&mut p);
        assert!(xml(&p).starts_with(
            r#"<DOMOvalObject objectWidth="100" objectHeight="60" x="10" y="20" startAngle="30" innerRadius="40" endAngle="300">"#
        ));
        opts.close = false;
        opts.inner = 0.0;
        opts.apply(&mut p);
        assert!(xml(&p).starts_with(
            r#"<DOMOvalObject objectWidth="100" objectHeight="60" x="10" y="20" closePath="false" startAngle="30" endAngle="300">"#
        ));
        assert!(p.fill.is_none());
        let mut q = r.clone();
        Options {
            radii: [5.0, 10.0, 20.0, 40.0],
            lock: false,
            ..Options::default()
        }
        .apply(&mut q);
        assert!(xml(&q).starts_with(
            r#"<DOMRectangleObject objectWidth="100" objectHeight="50" x="10" y="20" topLeftRadius="5" topRightRadius="10" bottomLeftRadius="40" bottomRightRadius="20">"#
        ));
        Options {
            radii: [12.0; 4],
            ..Options::default()
        }
        .apply(&mut q);
        assert!(xml(&q).starts_with(
            r#"<DOMRectangleObject objectWidth="100" objectHeight="50" x="10" y="20" lockFlag="true" topLeftRadius="12" topRightRadius="12" bottomLeftRadius="12" bottomRightRadius="12">"#
        ));
    }
}

#[cfg(test)]
mod break_apart_tests {
    use super::*;
    use ide_model::TimelineRef;

    /// Legacy 5.5: a 100 × 50 rectangle primitive at (10, 20) with corner
    /// radius 10, scaled 2 × 1.5 about its centre, then broken apart.
    #[test]
    fn scaled_rectangle_breaks_apart_as_legacy() {
        let mut d = Document::new_blank("t");
        let frame = FramePath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let red = ide_geom::xfl::Paint::solid("#FF0000");
        let black = ide_geom::xfl::Pen {
            paint: ide_geom::xfl::Paint::solid("#000000"),
            weight: 1.0,
            caps: None,
            joints: None,
            style: None,
            more: Default::default(),
        };
        let mut p = new(
            false,
            (10.0, 20.0, 110.0, 70.0),
            Some(&red),
            Some(&black),
            &Options {
                radii: [10.0; 4],
                ..Options::default()
            },
        );
        p.matrix = Some(Wrapped::new(
            "matrix",
            ide_model::geom::Matrix {
                a: Some(2.0),
                d: Some(1.5),
                tx: Some(-60.0),
                ty: Some(-22.5),
                ..Default::default()
            },
        ));
        let c = add(&d, &frame, p).unwrap();
        crate::apply(&mut d, &c).unwrap();
        let c = crate::break_apart(&d, &frame, 0).unwrap();
        crate::apply(&mut d, &c).unwrap();
        let map = crate::merge_map(&d, &frame).unwrap();
        let cmds = ide_xfl::edges::parse("!2800 150|-400 150!-400 150[-800 150 -800 450!-800 450|-800 1350!-800 1350[-800 1650 -400 1650!-400 1650|2800 1650!2800 1650[3200 1650 3200 1350!3200 1350|3200 450!3200 450[3200 150 2800 150").unwrap();
        let pt = |q: ide_xfl::edges::Point| ide_geom::Pt::new(i64::from(q.x.0), i64::from(q.y.0));
        let want: ide_geom::Map = ide_geom::Map {
            edges: ide_xfl::edges::segments(&cmds)
                .map(|g| ide_geom::Edge {
                    seg: ide_geom::Seg {
                        from: pt(g.from),
                        ctrl: g.ctrl.map(pt),
                        to: pt(g.to),
                    },
                    fill0: 1,
                    fill1: 0,
                    stroke: 1,
                })
                .collect(),
        };
        assert_eq!(
            ide_geom::ops::canonical(&map),
            ide_geom::ops::canonical(&want)
        );
    }

    /// Properties' W with the lock on: a rectangle primitive is resized on both sides, an
    /// oval scaled on both, each in proportion and as one command.
    #[test]
    fn locked_size_keeps_proportions() {
        for oval in [false, true] {
            let mut d = Document::new_blank("t");
            let frame = FramePath {
                timeline: TimelineRef::Scene(0),
                layer: 0,
                keyframe: 0,
                group: Vec::new(),
            };
            let red = ide_geom::xfl::Paint::solid("#FF0000");
            let p = new(
                oval,
                (50.0, 50.0, 150.0, 100.0),
                Some(&red),
                None,
                &Options::default(),
            );
            let c = add(&d, &frame, p).unwrap();
            crate::apply(&mut d, &c).unwrap();
            let path = ElementPath {
                timeline: TimelineRef::Scene(0),
                layer: 0,
                keyframe: 0,
                element: vec![0],
            };
            let c = set_size_locked(&d, &path, true, 200.0).unwrap().unwrap();
            crate::apply(&mut d, &c).unwrap();
            let b = crate::align::bounds(&d, &path).unwrap().map(|v| v / 20.0);
            assert_eq!(b, [50.0, 50.0, 250.0, 150.0], "oval: {oval}");
        }
    }
}
