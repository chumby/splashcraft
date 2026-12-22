//! A uniform grid over boxes, for finding the edges, points or faces near a place without
//! looking at all of them (shapes from the corpus reach 150,000 edges).

use std::collections::HashMap;

/// A box: (x0, y0, x1, y1), edge units.
pub type BBox = (i64, i64, i64, i64);

/// Items (by index) in the grid cells their boxes cover.
#[derive(Debug, Default)]
pub struct Grid {
    cell: i64,
    cells: HashMap<(i64, i64), Vec<usize>>,
    /// Query stamp per item, so each comes back once.
    seen: Vec<u32>,
    stamp: u32,
}

impl Grid {
    /// A grid for `boxes`, sized so a typical box covers a cell or two.
    pub fn new(boxes: &[BBox]) -> Self {
        let n = boxes.len().max(1);
        // Cell side: the median box size, at least 64 twips.
        let mut sizes: Vec<i64> = boxes.iter().map(|b| (b.2 - b.0).max(b.3 - b.1)).collect();
        sizes.sort_unstable();
        let median = sizes.get(sizes.len() / 2).copied().unwrap_or(0);
        let cell = median.max(64 * crate::seg::PER_TWIP);
        let mut g = Self {
            cell,
            cells: HashMap::with_capacity(n),
            seen: vec![0; boxes.len()],
            stamp: 0,
        };
        for (i, b) in boxes.iter().enumerate() {
            g.insert(i, *b);
        }
        g
    }

    fn range(&self, b: BBox) -> (i64, i64, i64, i64) {
        (
            b.0.div_euclid(self.cell),
            b.1.div_euclid(self.cell),
            b.2.div_euclid(self.cell),
            b.3.div_euclid(self.cell),
        )
    }

    /// Adds item `i` (indices may grow past the boxes given at first).
    pub fn insert(&mut self, i: usize, b: BBox) {
        if i >= self.seen.len() {
            self.seen.resize(i + 1, 0);
        }
        let (x0, y0, x1, y1) = self.range(b);
        // A box spanning very many cells (a long edge) is listed in each; that's fine
        // unless it is huge, so cap the work with a coarse fallback cell.
        if (x1 - x0 + 1) * (y1 - y0 + 1) > 4096 {
            self.cells.entry((i64::MIN, i64::MIN)).or_default().push(i);
            return;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cells.entry((x, y)).or_default().push(i);
            }
        }
    }

    /// The items whose cells meet box `b` (a superset of those whose boxes do), each once.
    pub fn query(&mut self, b: BBox, out: &mut Vec<usize>) {
        out.clear();
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.seen.iter_mut().for_each(|s| *s = 0);
            self.stamp = 1;
        }
        let (x0, y0, x1, y1) = self.range(b);
        let mut visit = |items: &Vec<usize>, seen: &mut Vec<u32>, stamp: u32| {
            for &i in items {
                if seen[i] != stamp {
                    seen[i] = stamp;
                    out.push(i);
                }
            }
        };
        let stamp = self.stamp;
        if let Some(items) = self.cells.get(&(i64::MIN, i64::MIN)) {
            visit(items, &mut self.seen, stamp);
        }
        if (x1 - x0 + 1) * (y1 - y0 + 1) > 4096 {
            // A huge query: everything.
            for items in self.cells.values() {
                visit(items, &mut self.seen, stamp);
            }
            return;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                if let Some(items) = self.cells.get(&(x, y)) {
                    visit(items, &mut self.seen, stamp);
                }
            }
        }
    }
}

/// `b` grown by `r` on every side.
pub fn grow(b: BBox, r: i64) -> BBox {
    (b.0 - r, b.1 - r, b.2 + r, b.3 + r)
}

/// Whether two boxes meet.
pub fn meets(a: BBox, b: BBox) -> bool {
    a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_is_near() {
        let k = crate::seg::PER_TWIP;
        let boxes: Vec<BBox> = (0..1000)
            .map(|i| {
                let x = (i % 40) * 500 * k;
                let y = (i / 40) * 500 * k;
                (x, y, x + 100 * k, y + 100 * k)
            })
            .collect();
        let mut g = Grid::new(&boxes);
        let mut out = Vec::new();
        let q = (1000 * k, 1000 * k, 1050 * k, 1050 * k);
        g.query(q, &mut out);
        let want: Vec<usize> = (0..1000).filter(|&i| meets(boxes[i], q)).collect();
        assert!(want.iter().all(|i| out.contains(i)));
        assert!(out.len() < 20, "{}", out.len());
        // Each once.
        let mut o = out.clone();
        o.sort_unstable();
        o.dedup();
        assert_eq!(o.len(), out.len());
    }
}
