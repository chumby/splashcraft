//! Points and segments (straight lines and quadratic curves) in legacy 5.5's edge coordinates.

/// A point in 1/256 twip, as edge strings store them (`ide_xfl::edges::Coord`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Pt {
    pub x: i64,
    pub y: i64,
}

/// Units of [`Pt`] per twip.
pub const PER_TWIP: i64 = 256;

impl Pt {
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }

    /// From whole twips.
    pub const fn twips(x: i64, y: i64) -> Self {
        Self::new(x * PER_TWIP, y * PER_TWIP)
    }

    pub fn f(self) -> (f64, f64) {
        (self.x as f64, self.y as f64)
    }

    /// The nearest point on the whole-twip grid (halves round up, as legacy 5.5 rounds).
    pub fn snapped(x: f64, y: f64) -> Self {
        let s = |v: f64| ((v / PER_TWIP as f64 + 0.5).floor() as i64) * PER_TWIP;
        Self::new(s(x), s(y))
    }
}

/// A straight line (`ctrl` is `None`) or a quadratic curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Seg {
    pub from: Pt,
    pub ctrl: Option<Pt>,
    pub to: Pt,
}

fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

impl Seg {
    pub fn line(from: Pt, to: Pt) -> Self {
        Self {
            from,
            ctrl: None,
            to,
        }
    }

    pub fn quad(from: Pt, ctrl: Pt, to: Pt) -> Self {
        Self {
            from,
            ctrl: Some(ctrl),
            to,
        }
    }

    /// Moved by `d` (edge units).
    pub fn shifted(&self, d: (f64, f64)) -> Self {
        let by = |p: Pt| Pt::new(p.x + d.0.round() as i64, p.y + d.1.round() as i64);
        Self {
            from: by(self.from),
            ctrl: self.ctrl.map(by),
            to: by(self.to),
        }
    }

    pub fn reversed(self) -> Self {
        Self {
            from: self.to,
            ctrl: self.ctrl,
            to: self.from,
        }
    }

    /// No length at all.
    pub fn is_degenerate(&self) -> bool {
        self.from == self.to && self.ctrl.is_none_or(|c| c == self.from)
    }

    /// The point at `t` in 0..=1.
    pub fn eval(&self, t: f64) -> (f64, f64) {
        let (a, b) = (self.from.f(), self.to.f());
        match self.ctrl {
            None => (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t),
            Some(c) => {
                let c = c.f();
                let u = 1.0 - t;
                (
                    u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                    u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
                )
            }
        }
    }

    /// The direction of travel leaving `from`.
    pub fn start_dir(&self) -> (f64, f64) {
        let a = self.from.f();
        let p = match self.ctrl {
            Some(c) if c != self.from => c.f(),
            _ => self.to.f(),
        };
        (p.0 - a.0, p.1 - a.1)
    }

    /// The direction leaving `from` as integers (the control point's, or the end's).
    pub fn start_vec(&self) -> (i64, i64) {
        let p = match self.ctrl {
            Some(c) if c != self.from => c,
            _ => self.to,
        };
        (p.x - self.from.x, p.y - self.from.y)
    }

    /// Signed curvature leaving `from`: positive turning clockwise on screen (y down), 0
    /// for lines.
    pub fn start_curvature(&self) -> f64 {
        match self.ctrl {
            Some(c) if c != self.from => {
                let (p0, c, p1) = (self.from.f(), c.f(), self.to.f());
                let d1 = (c.0 - p0.0, c.1 - p0.1);
                let d2 = (p1.0 - c.0, p1.1 - c.1);
                cross(d1, d2) / (2.0 * d1.0.hypot(d1.1).powi(3))
            }
            _ => 0.0,
        }
    }

    /// Twice the signed area this segment adds to a closed path (`∮ x dy − y dx`); positive
    /// for clockwise paths on screen (y down).
    pub fn area2(&self) -> f64 {
        let (a, b) = (self.from.f(), self.to.f());
        match self.ctrl {
            None => cross(a, b),
            Some(c) => {
                let c = c.f();
                (2.0 * (cross(a, c) + cross(c, b)) + cross(a, b)) / 3.0
            }
        }
    }

    /// Points along the segment (start excluded, end included), `n` per curve.
    pub fn flatten(&self, n: usize, out: &mut Vec<(f64, f64)>) {
        match self.ctrl {
            None => out.push(self.to.f()),
            Some(_) => {
                for i in 1..=n {
                    out.push(self.eval(i as f64 / n as f64));
                }
            }
        }
    }

    /// Bounding box of the control polygon: (x0, y0, x1, y1).
    pub fn hull_box(&self) -> (i64, i64, i64, i64) {
        let mut b = (
            self.from.x.min(self.to.x),
            self.from.y.min(self.to.y),
            self.from.x.max(self.to.x),
            self.from.y.max(self.to.y),
        );
        if let Some(c) = self.ctrl {
            b = (b.0.min(c.x), b.1.min(c.y), b.2.max(c.x), b.3.max(c.y));
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas() {
        // A clockwise (on screen) square of side 10: area 100, twice that.
        let p = [
            Pt::new(0, 0),
            Pt::new(10, 0),
            Pt::new(10, 10),
            Pt::new(0, 10),
        ];
        let a: f64 = (0..4)
            .map(|i| Seg::line(p[i], p[(i + 1) % 4]).area2())
            .sum();
        assert_eq!(a, 200.0);
        // A curve whose control point lies on the chord adds what the line does.
        let q = Seg::quad(Pt::new(0, 0), Pt::new(5, 0), Pt::new(10, 0));
        assert_eq!(q.area2(), Seg::line(Pt::new(0, 0), Pt::new(10, 0)).area2());
    }
}
