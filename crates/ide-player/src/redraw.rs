//! Test Movie's View ▸ Show Redraw Regions, as legacy 5.5's player shows them: every frame, each
//! thing whose look changed (moved, recoloured, redrawn, added or removed) marks the area of its
//! old and new bounds together, from 2 pixels before its first pixel to 2 after its last
//! (`floor(min) - 2` to `floor(max) + 2`); areas that overlap become one. Each area is outlined in
//! red, 1 pixel inside its edge. The player redraws only those areas, so outlines from earlier
//! frames stay where nothing has been redrawn since: an area clears the old outlines inside it
//! before drawing its own.

use std::collections::HashMap;

/// Something the player draws (its own content, not its children's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    /// Which object it is (the same from frame to frame while it lives).
    pub id: usize,
    /// Its bounds on the viewport, in physical pixels: x min, y min, x max, y max.
    pub bounds: [f64; 4],
    /// How it looks: transform, colour and content. A change redraws it.
    pub look: u64,
}

/// An area of pixels: x and y from `x0`, `y0` up to (not including) `x1`, `y1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl PixelRect {
    fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    fn intersects(&self, o: &PixelRect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }

    fn union(&self, o: &PixelRect) -> PixelRect {
        PixelRect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    /// The parts of `self` outside `cut` (at most four).
    fn minus(&self, cut: &PixelRect) -> Vec<PixelRect> {
        if !self.intersects(cut) {
            return vec![*self];
        }
        let mut out = Vec::new();
        let mut r = |x0, y0, x1, y1| {
            let p = PixelRect { x0, y0, x1, y1 };
            if !p.is_empty() {
                out.push(p);
            }
        };
        // Above and below the cut, full width; then left and right of it, between.
        r(self.x0, self.y0, self.x1, cut.y0);
        r(self.x0, cut.y1, self.x1, self.y1);
        let (y0, y1) = (self.y0.max(cut.y0), self.y1.min(cut.y1));
        r(self.x0, y0, cut.x0, y1);
        r(cut.x1, y0, self.x1, y1);
        out
    }

    /// The area marked for `bounds` (viewport pixels).
    fn around(b: [f64; 4]) -> PixelRect {
        PixelRect {
            x0: b[0].floor() as i32 - 2,
            y0: b[1].floor() as i32 - 2,
            x1: b[2].floor() as i32 + 2,
            y1: b[3].floor() as i32 + 2,
        }
    }

    /// Its 1-pixel outline, inside its edge.
    fn outline(&self) -> [PixelRect; 4] {
        let PixelRect { x0, y0, x1, y1 } = *self;
        [
            PixelRect {
                x0,
                y0,
                x1,
                y1: y0 + 1,
            },
            PixelRect {
                x0,
                y0: y1 - 1,
                x1,
                y1,
            },
            PixelRect {
                x0,
                y0,
                x1: x0 + 1,
                y1,
            },
            PixelRect {
                x0: x1 - 1,
                y0,
                x1,
                y1,
            },
        ]
    }
}

/// Show Redraw Regions while it is on: what was drawn last frame and the outlines shown.
#[derive(Debug, Default)]
pub struct RedrawRegions {
    last: Option<HashMap<usize, ([f64; 4], u64)>>,
    lines: Vec<PixelRect>,
}

impl RedrawRegions {
    /// Starts afresh: no outlines, and the next frame only notes what is drawn (turning it
    /// on, or the whole movie redrawn after a resize, shows no areas).
    pub fn reset(&mut self) {
        self.last = None;
        self.lines.clear();
    }

    /// The red pixels to show, as areas.
    pub fn lines(&self) -> &[PixelRect] {
        &self.lines
    }

    /// A frame drawn: returns the areas redrawn (and outlines them).
    pub fn frame(&mut self, drawn: &[Drawn]) -> Vec<PixelRect> {
        let now: HashMap<usize, ([f64; 4], u64)> =
            drawn.iter().map(|d| (d.id, (d.bounds, d.look))).collect();
        let Some(last) = self.last.replace(now) else {
            return Vec::new();
        };
        let now = self.last.as_ref().expect("just set");
        let mut areas = Vec::new();
        for d in drawn {
            match last.get(&d.id) {
                Some(&(b, look)) if b == d.bounds && look == d.look => {}
                Some(&(b, _)) => {
                    areas.push(PixelRect::around(b).union(&PixelRect::around(d.bounds)));
                }
                None => areas.push(PixelRect::around(d.bounds)),
            }
        }
        for (id, (b, _)) in &last {
            if !now.contains_key(id) {
                areas.push(PixelRect::around(*b));
            }
        }
        // Overlapping areas become one, until none overlap.
        let mut merged: Vec<PixelRect> = Vec::new();
        for a in areas {
            let mut a = a;
            while let Some(i) = merged.iter().position(|m| m.intersects(&a)) {
                a = a.union(&merged.swap_remove(i));
            }
            merged.push(a);
        }
        for a in &merged {
            self.lines = self.lines.iter().flat_map(|l| l.minus(a)).collect();
            self.lines.extend(a.outline());
        }
        merged
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: usize, x: f64, y: f64, w: f64, h: f64, look: u64) -> Drawn {
        Drawn {
            id,
            bounds: [x, y, x + w, y + h],
            look,
        }
    }

    /// The probe's moving box (40x40 at y 150, 150 → 180) and the turning square (its bounds ±13.66
    /// around 450, 60): the outlines measured in legacy 5.5's player.
    #[test]
    fn areas_as_legacy() {
        let mut r = RedrawRegions::default();
        let spin = |look| d(2, 436.34, 46.34, 27.32, 27.32, look);
        assert!(
            r.frame(&[d(1, 150.0, 150.0, 40.0, 40.0, 1), spin(1)])
                .is_empty()
        );
        let areas = r.frame(&[d(1, 180.0, 150.0, 40.0, 40.0, 2), spin(2)]);
        assert!(areas.contains(&PixelRect {
            x0: 148,
            y0: 148,
            x1: 222,
            y1: 192
        }));
        // Outlined at 434 and 464 (x), 44 and 74 (y).
        assert!(areas.contains(&PixelRect {
            x0: 434,
            y0: 44,
            x1: 465,
            y1: 75
        }));
        assert_eq!(r.lines().len(), 8);
        // Nothing changes: no new areas, the outlines stay.
        assert!(
            r.frame(&[d(1, 180.0, 150.0, 40.0, 40.0, 2), spin(2)])
                .is_empty()
        );
        assert_eq!(r.lines().len(), 8);
    }

    /// Two boxes 4 pixels apart become one area; a later area clears the old outlines
    /// inside it.
    #[test]
    fn overlapping_areas_merge() {
        let mut r = RedrawRegions::default();
        r.frame(&[
            d(1, 130.0, 40.0, 30.0, 30.0, 1),
            d(2, 164.0, 40.0, 30.0, 30.0, 1),
        ]);
        let areas = r.frame(&[
            d(1, 50.0, 40.0, 30.0, 30.0, 2),
            d(2, 84.0, 40.0, 30.0, 30.0, 2),
        ]);
        assert_eq!(
            areas,
            vec![PixelRect {
                x0: 48,
                y0: 38,
                x1: 196,
                y1: 72
            }]
        );
        // A new object over the area's top edge: the old outline inside its area goes.
        let still = [
            d(1, 50.0, 40.0, 30.0, 30.0, 2),
            d(2, 84.0, 40.0, 30.0, 30.0, 2),
        ];
        let areas = r.frame(&[still[0], still[1], d(3, 100.0, 30.0, 10.0, 20.0, 1)]);
        assert_eq!(
            areas,
            vec![PixelRect {
                x0: 98,
                y0: 28,
                x1: 112,
                y1: 52
            }]
        );
        let red = |x: i32, y: i32| {
            r.lines()
                .iter()
                .any(|l| l.x0 <= x && x < l.x1 && l.y0 <= y && y < l.y1)
        };
        assert!(red(60, 38), "the old top edge outside the new area stays");
        assert!(!red(105, 38), "inside the new area it is gone");
        assert!(red(98, 38), "the new area's left edge");
        assert!(red(105, 28), "and its top edge");
    }
}
