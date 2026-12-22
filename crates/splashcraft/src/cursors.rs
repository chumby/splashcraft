//! The stage's tool cursors, drawn by SplashCraft over a hidden system cursor: which cursor each
//! tool shows where follows legacy 5.5; the drawings are SplashCraft's own small vector glyphs,
//! black with a white rim, the hot spot at the pointer.

use egui::{Color32, Painter, Pos2, Stroke, Vec2, vec2};

/// A stage cursor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cursor {
    /// The Selection tool over nothing.
    Arrow,
    /// The Selection tool over something it would move (a fill, an object, the selection).
    ArrowMove,
    /// Over a line with no fill beside it: drag to bend it.
    ArrowArc,
    /// Over a line's end or corner: drag to move the point.
    ArrowCorner,
    /// Over an armature's bone or joint.
    ArrowBone,
    /// Subselection, Gradient Transform.
    WhiteArrow,
    /// Line, Rectangle, Oval, PolyStar and the primitives: a dotted crosshair.
    Cross,
    /// Text: the crosshair with a T.
    TextCross,
    Pen,
    /// Pen over the path's first point: a click closes it.
    PenClose,
    Pencil,
    /// Brush and Eraser: the tip, `size` points across, of `shape`; `eraser` (outlined).
    Footprint {
        size: f32,
        shape: ide_geom::ops::BrushShape,
        eraser: bool,
    },
    Bucket,
    /// The Deco tool: a smaller bucket pouring, three small squares beside it (base/deco.png).
    Deco,
    /// The Spray Brush: a can, its spray to the left.
    Spray,
    /// The 3D tools on a handle of their gizmo: an arrowhead with the axis's letter (`X`,
    /// `Y`, `Z`), or alone.
    Axis(Option<char>),
    InkBottle,
    Eyedropper,
    Hand,
    ZoomIn,
    ZoomOut,
    Lasso,
    /// The Lasso's Magic Wand over a bitmap fill: a wand, its sparkle at the hot spot.
    MagicWand,
    /// Free Transform outside a corner.
    Rotate,
    /// Free Transform on a handle: a two-way arrow along `angle` (radians).
    Resize(f32),
    /// Free Transform on a side between handles: two opposite half arrows along the side
    /// (`angle`, radians).
    Skew(f32),
    /// Bone: a small crosshair and a bone.
    Bone,
    /// Bind with no shape armature to bind: a bone and ⊘.
    BindNone,
}

/// A point of a glyph, in points from the hot spot.
type P = (f32, f32);

const BLACK: Color32 = Color32::BLACK;
const WHITE: Color32 = Color32::WHITE;

/// Glyph drawing in points about the hot spot.
struct G<'a> {
    p: &'a Painter,
    at: Pos2,
}

impl G<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.at + vec2(x, y)
    }

    /// A line, rimmed in white.
    fn line(&self, pts: &[(f32, f32)], w: f32) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p
            .add(egui::Shape::line(pts.clone(), Stroke::new(w + 2.0, WHITE)));
        self.p.add(egui::Shape::line(pts, Stroke::new(w, BLACK)));
    }

    /// A polygon (any, not only convex) filled `fill` and outlined `edge`, rimmed in white.
    fn poly(&self, pts: &[(f32, f32)], fill: Color32, edge: Color32) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(egui::Shape::closed_line(
            pts.clone(),
            Stroke::new(3.0, WHITE),
        ));
        fill_polygon(self.p, &pts, fill);
        self.p
            .add(egui::Shape::closed_line(pts, Stroke::new(1.0, edge)));
    }

    fn circle(&self, c: (f32, f32), r: f32, fill: Color32, edge: Color32) {
        let c = self.pt(c.0, c.1);
        self.p.circle(c, r + 1.0, WHITE, Stroke::NONE);
        self.p.circle(c, r, fill, Stroke::new(1.0, edge));
    }

    /// Dots along a polyline, every `step` points, on a white line.
    fn dotted(&self, pts: &[(f32, f32)], step: f32) {
        let ps: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p
            .add(egui::Shape::line(ps.clone(), Stroke::new(1.0, WHITE)));
        for w in ps.windows(2) {
            let (a, b) = (w[0], w[1]);
            let n = ((b - a).length() / step).round().max(1.0) as i32;
            for k in 0..=n {
                let q = a + (b - a) * (k as f32 / n as f32);
                self.p
                    .rect_filled(egui::Rect::from_center_size(q, vec2(1.0, 1.0)), 0.0, BLACK);
            }
        }
    }

    /// A bone from `a` to `b`: a bar with two knobs at each end.
    fn bone(&self, a: (f32, f32), b: (f32, f32), fill: Color32) {
        let d = vec2(b.0 - a.0, b.1 - a.1);
        let n = vec2(-d.y, d.x).normalized() * 1.4;
        let u = d.normalized() * 0.6;
        let (pa, pb) = (vec2(a.0, a.1), vec2(b.0, b.1));
        let rim = |q: Vec2, r: f32| self.p.circle_filled(self.at + q, r, WHITE);
        let knob = |q: Vec2, r: f32| self.p.circle(self.at + q, r, fill, Stroke::new(1.0, BLACK));
        for q in [pa + n - u, pa - n - u, pb + n + u, pb - n + u] {
            rim(q, 2.6);
        }
        self.p
            .line_segment([self.at + pa, self.at + pb], Stroke::new(5.0, WHITE));
        self.p
            .line_segment([self.at + pa, self.at + pb], Stroke::new(3.0, BLACK));
        if fill != BLACK {
            self.p
                .line_segment([self.at + pa, self.at + pb], Stroke::new(1.2, fill));
        }
        for q in [pa + n - u, pa - n - u, pb + n + u, pb - n + u] {
            knob(q, 1.6);
        }
    }

    /// The Selection tool's arrow, `fill` black (white for Subselection).
    fn arrow(&self, fill: Color32) {
        let pts = [
            (0.0, 0.0),
            (0.0, 15.0),
            (3.6, 11.6),
            (6.4, 17.6),
            (8.8, 16.6),
            (6.1, 10.7),
            (11.0, 10.7),
        ];
        self.poly(&pts, fill, BLACK);
    }

    /// Two-way arrows (heads at both ends) from `a` to `b` for each pair: every white rim
    /// first, then the black, so crossing arrows stay clean.
    fn two_ways(&self, pairs: &[(P, P)], head: f32) {
        let mut lines = Vec::new();
        let mut heads = Vec::new();
        for &(a, b) in pairs {
            let d = vec2(b.0 - a.0, b.1 - a.1).normalized();
            let n = vec2(-d.y, d.x);
            for (p, dir) in [(b, d), (a, -d)] {
                let p = self.at + vec2(p.0, p.1);
                let base = p - dir * head;
                heads.push(vec![p, base + n * head * 0.8, base - n * head * 0.8]);
            }
            lines.push([self.at + vec2(a.0, a.1), self.at + vec2(b.0, b.1)]);
        }
        for l in &lines {
            self.p.line_segment(*l, Stroke::new(3.0, WHITE));
        }
        for h in &heads {
            self.p.add(egui::Shape::convex_polygon(
                h.clone(),
                WHITE,
                Stroke::new(2.0, WHITE),
            ));
        }
        for l in &lines {
            self.p.line_segment(*l, Stroke::new(1.0, BLACK));
        }
        for h in &heads {
            self.p
                .add(egui::Shape::convex_polygon(h.clone(), BLACK, Stroke::NONE));
        }
    }
}

/// Fills a simple polygon (convex or not) by ear clipping.
fn fill_polygon(p: &Painter, pts: &[Pos2], fill: Color32) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    // Clockwise or not: ears turn the polygon's way.
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    let sign = area.signum();
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let inside = |q: Pos2, a: Pos2, b: Pos2, c: Pos2| {
        let (d1, d2, d3) = (cross(a, b, q), cross(b, c, q), cross(c, a, q));
        d1 * sign > 0.0 && d2 * sign > 0.0 && d3 * sign > 0.0
    };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut mesh = egui::Mesh::default();
    for &q in pts {
        mesh.colored_vertex(q, fill);
    }
    let mut guard = 0;
    while idx.len() > 3 && guard < 1000 {
        guard += 1;
        let m = idx.len();
        let ear = (0..m).find(|&i| {
            let (a, b, c) = (
                pts[idx[(i + m - 1) % m]],
                pts[idx[i]],
                pts[idx[(i + 1) % m]],
            );
            cross(a, b, c) * sign > 0.0
                && !idx.iter().any(|&j| {
                    ![idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]].contains(&j)
                        && inside(pts[j], a, b, c)
                })
        });
        let Some(i) = ear else { break };
        mesh.add_triangle(
            idx[(i + m - 1) % m] as u32,
            idx[i] as u32,
            idx[(i + 1) % m] as u32,
        );
        idx.remove(i);
    }
    if idx.len() == 3 {
        mesh.add_triangle(idx[0] as u32, idx[1] as u32, idx[2] as u32);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Draws cursor `c` with its hot spot at `at`.
pub fn draw(p: &Painter, at: Pos2, c: Cursor) {
    let g = G { p, at };
    match c {
        Cursor::Arrow => g.arrow(BLACK),
        Cursor::WhiteArrow => g.arrow(WHITE),
        Cursor::ArrowMove => {
            g.arrow(BLACK);
            // A four-way cross below right.
            let (cx, cy) = (13.0, 15.0);
            g.two_ways(
                &[
                    ((cx - 5.0, cy), (cx + 5.0, cy)),
                    ((cx, cy - 5.0), (cx, cy + 5.0)),
                ],
                2.2,
            );
        }
        Cursor::ArrowArc => {
            g.arrow(BLACK);
            let pts: Vec<(f32, f32)> = (0..=8)
                .map(|k| {
                    let a = std::f32::consts::PI * (1.1 + 0.8 * k as f32 / 8.0);
                    (14.0 + 5.0 * a.cos(), 20.0 + 5.0 * a.sin())
                })
                .collect();
            g.dotted(&pts, 2.0);
        }
        Cursor::ArrowCorner => {
            g.arrow(BLACK);
            g.dotted(&[(11.0, 12.0), (11.0, 19.0), (18.0, 19.0)], 2.0);
        }
        Cursor::ArrowBone => {
            g.arrow(BLACK);
            g.bone((10.0, 19.0), (17.0, 12.0), BLACK);
        }
        Cursor::Cross => {
            g.dotted(&[(-8.0, 0.0), (8.0, 0.0)], 2.0);
            g.dotted(&[(0.0, -8.0), (0.0, 8.0)], 2.0);
        }
        Cursor::TextCross => {
            g.dotted(&[(-8.0, 0.0), (8.0, 0.0)], 2.0);
            g.dotted(&[(0.0, -8.0), (0.0, 8.0)], 2.0);
            g.line(&[(4.0, 4.0), (10.0, 4.0)], 1.5);
            g.line(&[(7.0, 4.0), (7.0, 11.0)], 1.5);
            g.line(&[(5.5, 11.0), (8.5, 11.0)], 1.0);
        }
        Cursor::Pen | Cursor::PenClose => {
            g.poly(
                &[
                    (0.0, 0.0),
                    (-4.0, 7.0),
                    (-4.0, 10.0),
                    (4.0, 10.0),
                    (4.0, 7.0),
                ],
                WHITE,
                BLACK,
            );
            p.line_segment([g.pt(0.0, 2.5), g.pt(0.0, 7.0)], Stroke::new(1.0, BLACK));
            g.poly(
                &[(-4.0, 11.0), (4.0, 11.0), (4.0, 14.0), (-4.0, 14.0)],
                BLACK,
                BLACK,
            );
            if c == Cursor::PenClose {
                g.circle((6.0, 3.0), 2.0, WHITE, BLACK);
            }
        }
        Cursor::Pencil => {
            // Tip at the hot spot, up and to the right.
            g.poly(
                &[
                    (0.0, 0.0),
                    (1.2, -4.8),
                    (10.2, -13.8),
                    (13.8, -10.2),
                    (4.8, -1.2),
                ],
                WHITE,
                BLACK,
            );
            g.poly(&[(0.0, 0.0), (0.6, -2.4), (2.4, -0.6)], BLACK, BLACK);
            p.line_segment([g.pt(1.2, -4.8), g.pt(4.8, -1.2)], Stroke::new(1.0, BLACK));
            g.poly(
                &[(8.4, -12.0), (10.2, -13.8), (13.8, -10.2), (12.0, -8.4)],
                BLACK,
                BLACK,
            );
        }
        Cursor::Footprint {
            size,
            shape,
            eraser,
        } => {
            let c = at;
            let (fill, edge) = if eraser {
                (Color32::from_rgba_unmultiplied(255, 255, 255, 160), BLACK)
            } else {
                (Color32::from_rgba_unmultiplied(0, 0, 0, 90), BLACK)
            };
            if shape == ide_geom::ops::BrushShape::Round {
                let r = (size / 2.0).max(1.0);
                p.circle(c, r, fill, Stroke::new(1.0, edge));
                p.circle_stroke(c, r + 1.0, Stroke::new(1.0, WHITE));
            } else {
                // The tip's outline, and a white one a pixel outside it.
                let ring = |d: f64| -> Vec<egui::Pos2> {
                    shape
                        .outline(f64::from(size.max(2.0)))
                        .into_iter()
                        .map(|(x, y)| {
                            let l = x.hypot(y).max(1e-9);
                            c + vec2((x + d * x / l) as f32, (y + d * y / l) as f32)
                        })
                        .collect()
                };
                p.add(egui::Shape::convex_polygon(
                    ring(0.0),
                    fill,
                    Stroke::new(1.0, edge),
                ));
                p.add(egui::Shape::closed_line(ring(1.0), Stroke::new(1.0, WHITE)));
            }
        }
        Cursor::Bucket => {
            // A tipped bucket pouring at the hot spot.
            g.poly(
                &[(-13.0, -7.0), (-7.0, -13.0), (-1.0, -7.0), (-7.0, -1.0)],
                WHITE,
                BLACK,
            );
            g.line(&[(-11.0, -9.0), (-12.5, -13.5), (-8.5, -14.5)], 1.0);
            g.poly(
                &[(-1.0, -7.0), (1.5, -8.0), (1.5, 0.0), (0.0, 0.0)],
                BLACK,
                BLACK,
            );
        }
        Cursor::Deco => {
            g.poly(
                &[(-11.0, -6.0), (-6.0, -11.0), (-1.0, -6.0), (-6.0, -1.0)],
                WHITE,
                BLACK,
            );
            g.line(&[(-9.0, -8.0), (-9.5, -12.5), (-7.0, -12.0)], 1.0);
            g.poly(
                &[(-1.0, -6.0), (1.0, -7.0), (1.0, 0.0), (0.0, 0.0)],
                BLACK,
                BLACK,
            );
            for (x, y) in [(1.0, -13.0), (4.0, -10.0), (4.0, -6.0)] {
                g.poly(
                    &[(x, y), (x + 2.0, y), (x + 2.0, y + 2.0), (x, y + 2.0)],
                    WHITE,
                    BLACK,
                );
            }
        }
        Cursor::Spray => {
            g.poly(
                &[(-1.0, 4.0), (8.0, 4.0), (8.0, 14.0), (-1.0, 14.0)],
                WHITE,
                BLACK,
            );
            g.poly(
                &[(2.0, 0.0), (5.0, 0.0), (5.0, 2.0), (2.0, 2.0)],
                WHITE,
                BLACK,
            );
            g.line(&[(1.0, 3.5), (6.0, 3.5)], 1.0);
            for (x, y) in [
                (-1.0, 1.0),
                (-3.0, 0.0),
                (-3.0, 2.0),
                (-5.0, 1.0),
                (-5.0, 3.0),
                (-7.0, 0.0),
                (-7.0, 2.0),
                (-7.0, 4.0),
            ] {
                let at = egui::Rect::from_center_size(g.pt(x, y), vec2(1.0, 1.0));
                g.p.rect_filled(at.expand(0.5), 0.0, WHITE);
                g.p.rect_filled(at, 0.0, BLACK);
            }
        }
        Cursor::Axis(letter) => {
            let strokes: &[&[P]] = match letter {
                Some('X') => &[&[(9.0, 8.0), (14.0, 14.0)], &[(14.0, 8.0), (9.0, 14.0)]],
                Some('Y') => &[
                    &[(9.0, 8.0), (11.5, 11.0), (14.0, 8.0)],
                    &[(11.5, 11.0), (11.5, 14.0)],
                ],
                Some('Z') => &[&[(9.0, 8.0), (14.0, 8.0), (9.0, 14.0), (14.0, 14.0)]],
                _ => &[],
            };
            for s in strokes {
                g.line(s, 1.0);
            }
            // Again without the rim, where one stroke's covered another.
            for s in strokes {
                let pts: Vec<Pos2> = s.iter().map(|&(x, y)| g.pt(x, y)).collect();
                g.p.add(egui::Shape::line(pts, Stroke::new(1.0, BLACK)));
            }
            g.poly(&[(0.0, 0.0), (0.0, 11.0), (7.5, 7.5)], BLACK, BLACK);
        }
        Cursor::InkBottle => {
            g.poly(
                &[
                    (0.0, 0.0),
                    (0.0, -9.0),
                    (5.0, -13.0),
                    (13.0, -5.0),
                    (9.0, 0.0),
                ],
                WHITE,
                BLACK,
            );
            g.poly(
                &[(0.0, 0.0), (0.0, -9.0), (3.0, -11.4), (3.0, 0.0)],
                BLACK,
                BLACK,
            );
            g.line(&[(5.0, -8.0), (9.0, -4.0)], 1.0);
            g.line(&[(7.0, -10.0), (11.0, -6.0)], 1.0);
        }
        Cursor::Eyedropper => {
            g.poly(
                &[
                    (0.0, 0.0),
                    (1.0, -3.0),
                    (8.0, -10.0),
                    (10.0, -8.0),
                    (3.0, -1.0),
                ],
                WHITE,
                BLACK,
            );
            g.circle((11.5, -11.5), 3.0, BLACK, BLACK);
            g.line(&[(7.0, -12.0), (12.0, -7.0)], 2.0);
        }
        Cursor::Hand => {
            for (x, top) in [(-4.5, -7.0), (-1.5, -9.0), (1.5, -9.0), (4.5, -7.5)] {
                g.poly(
                    &[
                        (x - 1.3, 0.0),
                        (x - 1.3, top),
                        (x + 1.3, top),
                        (x + 1.3, 0.0),
                    ],
                    WHITE,
                    BLACK,
                );
            }
            g.poly(
                &[
                    (-6.0, -1.0),
                    (6.0, -1.0),
                    (6.0, 5.0),
                    (3.0, 8.0),
                    (-3.0, 8.0),
                    (-6.0, 4.0),
                ],
                WHITE,
                BLACK,
            );
            g.poly(
                &[(-6.0, 1.0), (-9.5, -2.5), (-8.0, -4.0), (-5.5, -1.5)],
                WHITE,
                BLACK,
            );
        }
        Cursor::ZoomIn | Cursor::ZoomOut => {
            g.line(&[(3.5, 3.5), (8.0, 8.0)], 2.5);
            g.circle((0.0, 0.0), 5.0, WHITE, BLACK);
            p.line_segment([g.pt(-2.5, 0.0), g.pt(2.5, 0.0)], Stroke::new(1.5, BLACK));
            if c == Cursor::ZoomIn {
                p.line_segment([g.pt(0.0, -2.5), g.pt(0.0, 2.5)], Stroke::new(1.5, BLACK));
            }
        }
        Cursor::Lasso => {
            let loop_pts: Vec<(f32, f32)> = (0..=24)
                .map(|k| {
                    let a = std::f32::consts::TAU * k as f32 / 24.0;
                    (6.0 + 6.5 * a.cos(), -9.0 + 3.8 * a.sin())
                })
                .collect();
            g.line(&loop_pts, 1.2);
            g.line(&[(2.5, -6.0), (1.0, -3.0), (0.0, 0.0)], 1.2);
        }
        Cursor::MagicWand => {
            // As legacy 5.5's: the wand runs down to the right from an eight-ray sparkle centred on
            // the hot spot.
            g.line(&[(2.5, 2.5), (9.5, 9.5)], 2.2);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let r = if k % 2 == 0 { 4.0 } else { 3.0 };
                g.line(
                    &[(1.5 * a.cos(), 1.5 * a.sin()), (r * a.cos(), r * a.sin())],
                    1.0,
                );
            }
            g.circle((0.0, 0.0), 1.2, WHITE, BLACK);
        }
        Cursor::Rotate => {
            let arc: Vec<(f32, f32)> = (0..=16)
                .map(|k| {
                    let a = std::f32::consts::PI * (0.2 + 1.6 * k as f32 / 16.0);
                    (5.5 * a.cos(), 5.5 * a.sin())
                })
                .collect();
            g.line(&arc, 1.2);
            let end = *arc.last().unwrap_or(&(0.0, 0.0));
            g.poly(
                &[
                    (end.0 - 3.0, end.1 - 1.0),
                    (end.0 + 3.0, end.1 - 1.0),
                    (end.0, end.1 + 3.0),
                ],
                BLACK,
                BLACK,
            );
        }
        Cursor::Resize(a) => {
            let (s, c) = a.sin_cos();
            g.two_ways(&[((-7.0 * c, -7.0 * s), (7.0 * c, 7.0 * s))], 3.0);
        }
        Cursor::Skew(a) => {
            // Two shafts either side of the hot spot along the side, each with a half head
            // at the other end, pointing away from each other.
            let (s, c) = a.sin_cos();
            let at = |u: f32, v: f32| g.pt(u * c - v * s, u * s + v * c);
            let mut shafts = Vec::new();
            let mut heads = Vec::new();
            for (v, dir) in [(-2.5_f32, 1.0_f32), (2.5, -1.0)] {
                shafts.push([at(-7.0 * dir, v), at(5.0 * dir, v)]);
                heads.push(vec![
                    at(9.0 * dir, v),
                    at(4.0 * dir, v + 3.5 * v.signum()),
                    at(4.0 * dir, v),
                ]);
            }
            for l in &shafts {
                p.line_segment(*l, Stroke::new(3.0, WHITE));
            }
            for h in &heads {
                p.add(egui::Shape::convex_polygon(
                    h.clone(),
                    WHITE,
                    Stroke::new(2.0, WHITE),
                ));
            }
            for l in &shafts {
                p.line_segment(*l, Stroke::new(1.0, BLACK));
            }
            for h in &heads {
                p.add(egui::Shape::convex_polygon(h.clone(), BLACK, Stroke::NONE));
            }
        }
        Cursor::Bone => {
            g.line(&[(-4.0, 0.0), (4.0, 0.0)], 1.0);
            g.line(&[(0.0, -4.0), (0.0, 4.0)], 1.0);
            g.bone((6.0, 14.0), (13.0, 7.0), BLACK);
        }
        Cursor::BindNone => {
            g.bone((0.0, 7.0), (7.0, 0.0), BLACK);
            g.circle((9.0, 9.0), 3.5, WHITE, BLACK);
            p.line_segment([g.pt(6.6, 11.4), g.pt(11.4, 6.6)], Stroke::new(1.0, BLACK));
        }
    }
}

/// Every cursor, for the gallery.
const ALL: &[(&str, Cursor)] = &[
    ("Arrow", Cursor::Arrow),
    ("ArrowMove", Cursor::ArrowMove),
    ("ArrowArc", Cursor::ArrowArc),
    ("ArrowCorner", Cursor::ArrowCorner),
    ("ArrowBone", Cursor::ArrowBone),
    ("WhiteArrow", Cursor::WhiteArrow),
    ("Cross", Cursor::Cross),
    ("TextCross", Cursor::TextCross),
    ("Pen", Cursor::Pen),
    ("PenClose", Cursor::PenClose),
    ("Pencil", Cursor::Pencil),
    (
        "Brush",
        Cursor::Footprint {
            size: 10.0,
            shape: ide_geom::ops::BrushShape::Round,
            eraser: false,
        },
    ),
    (
        "Eraser",
        Cursor::Footprint {
            size: 10.0,
            shape: ide_geom::ops::BrushShape::Round,
            eraser: true,
        },
    ),
    ("Bucket", Cursor::Bucket),
    ("Deco", Cursor::Deco),
    ("Spray", Cursor::Spray),
    ("Axis X", Cursor::Axis(Some('X'))),
    ("Axis Y", Cursor::Axis(Some('Y'))),
    ("Axis Z", Cursor::Axis(Some('Z'))),
    ("Axis", Cursor::Axis(None)),
    ("InkBottle", Cursor::InkBottle),
    ("Eyedropper", Cursor::Eyedropper),
    ("Hand", Cursor::Hand),
    ("ZoomIn", Cursor::ZoomIn),
    ("ZoomOut", Cursor::ZoomOut),
    ("Lasso", Cursor::Lasso),
    ("MagicWand", Cursor::MagicWand),
    ("Rotate", Cursor::Rotate),
    ("Resize 45°", Cursor::Resize(std::f32::consts::FRAC_PI_4)),
    ("Resize 0°", Cursor::Resize(0.0)),
    ("Skew 0°", Cursor::Skew(0.0)),
    ("Bone", Cursor::Bone),
    ("BindNone", Cursor::BindNone),
];

/// A window showing every cursor on white and on red, hot spot marked (development aid,
/// `SPLASHCRAFT_SHOT_CURSORS`).
pub fn gallery(ctx: &egui::Context) {
    egui::Window::new("Cursors")
        .fixed_pos([10.0, 30.0])
        .show(ctx, |ui| {
            egui::Grid::new("cursor-gallery")
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    for (k, (name, c)) in ALL.iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                for bg in [Color32::WHITE, Color32::from_rgb(255, 0, 0)] {
                                    let (r, _) = ui.allocate_exact_size(
                                        vec2(48.0, 48.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(r, 0.0, bg);
                                    let at = r.center() - vec2(4.0, 4.0);
                                    draw(ui.painter(), at, *c);
                                    ui.painter().circle_filled(
                                        at,
                                        1.0,
                                        Color32::from_rgb(0, 160, 255),
                                    );
                                }
                            });
                            ui.label(*name);
                        });
                        if k % 6 == 5 {
                            ui.end_row();
                        }
                    }
                });
        });
}
