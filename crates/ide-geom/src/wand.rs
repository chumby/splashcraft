//! The Lasso tool's Magic Wand: a click on a broken-apart bitmap selects the area of similar colour
//! around the clicked pixel, as legacy 5.5 does it:
//!
//! - **Pixels.** The pixels joined to the clicked one through their four neighbours whose
//!   colour is near the *clicked* pixel's (not their neighbour's): the differences of the
//!   premultiplied alpha, red, green and blue, summed, at most 3 × Threshold. (Exact on the
//!   probe's gray, red, green, blue, orange and alpha gradients: a 3-a-column red ramp takes
//!   ±10 columns at Threshold 10, gray ±3, a ramp of alpha over red ±5.) Only connected
//!   pixels: an equal colour elsewhere stays out.
//! - **Smoothing.** "Pixels" keeps the pixels' edges; Rough, Normal and Smooth round them
//!   with quadratic curves (SplashCraft's own fitting, as Trace Bitmap's: legacy 5.5's curves
//!   aren't reproduced point for point; there Normal and Smooth gave the same curves).
//!
//! The area comes back as a region map (fill 1 inside, see [`crate::ops::lasso_region`]) in
//! the bitmap's pixels as twips (a pixel is 20 twips), for the caller to place.

use crate::map::{Edge, Map};
use crate::trace::{boundaries, smooth, straight};

/// Magic Wand Settings' Smoothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Smoothing {
    Pixels,
    Rough,
    #[default]
    Normal,
    Smooth,
}

impl Smoothing {
    pub const ALL: [Smoothing; 4] = [Self::Pixels, Self::Rough, Self::Normal, Self::Smooth];

    /// The dialog's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pixels => "Pixels",
            Self::Rough => "Rough",
            Self::Normal => "Normal",
            Self::Smooth => "Smooth",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.name().eq_ignore_ascii_case(s.trim()))
    }

    /// Simplification tolerance (pixels); `None` keeps the pixels' edges.
    fn tolerance(self) -> Option<f64> {
        match self {
            Self::Pixels => None,
            Self::Rough => Some(0.75),
            Self::Normal | Self::Smooth => Some(1.0),
        }
    }
}

/// Magic Wand Settings (legacy 5.5's defaults: Threshold 10, Smoothing Normal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Threshold, 0–200.
    pub threshold: u32,
    pub smoothing: Smoothing,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            threshold: 10,
            smoothing: Smoothing::Normal,
        }
    }
}

/// The pixels a click on pixel `(x, y)` takes, of `width × height` premultiplied ARGB
/// pixels (rows top to bottom): `true` for each one in the area. Empty when the point is
/// outside the bitmap.
pub fn pixels(width: u32, height: u32, argb: &[u32], x: i64, y: i64, threshold: u32) -> Vec<bool> {
    let (w, h) = (width as usize, height as usize);
    if x < 0 || y < 0 || x as usize >= w || y as usize >= h || argb.len() < w * h {
        return Vec::new();
    }
    let lim = 3 * i64::from(threshold);
    let seed = argb[y as usize * w + x as usize];
    let near = |p: u32| -> bool {
        (0..4)
            .map(|k| (i64::from((p >> (8 * k)) & 0xFF) - i64::from((seed >> (8 * k)) & 0xFF)).abs())
            .sum::<i64>()
            <= lim
    };
    let mut inside = vec![false; w * h];
    let start = y as usize * w + x as usize;
    inside[start] = true;
    let mut stack = vec![start];
    while let Some(i) = stack.pop() {
        let (px, py) = (i % w, i / w);
        let mut visit = |j: usize| {
            if !inside[j] && near(argb[j]) {
                inside[j] = true;
                stack.push(j);
            }
        };
        if px + 1 < w {
            visit(i + 1);
        }
        if px > 0 {
            visit(i - 1);
        }
        if py + 1 < h {
            visit(i + w);
        }
        if py > 0 {
            visit(i - w);
        }
    }
    inside
}

/// The outline of `inside` (as [`pixels`] gives it) as a region map, smoothed.
pub fn region(width: u32, height: u32, inside: &[bool], smoothing: Smoothing) -> Map {
    let (w, h) = (width as usize, height as usize);
    let mut map = Map::default();
    if inside.len() < w * h || !inside.iter().any(|&b| b) {
        return map;
    }
    let fill = |x: isize, y: isize| -> u32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            return 0;
        }
        u32::from(inside[y as usize * w + x as usize])
    };
    for c in boundaries(w, h, &fill) {
        let segs = match smoothing.tolerance() {
            None => straight(&c.points),
            // Corners as Trace Bitmap's Normal Corner Threshold.
            Some(tol) => smooth(&c.points, c.closed, tol, 60.0),
        };
        for seg in segs {
            map.edges.push(Edge {
                seg,
                fill0: c.fill0,
                fill1: c.fill1,
                stroke: 0,
            });
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe's `w.png` columns: a 64-column ramp, 3 a column from 60, in `chan`.
    fn ramp(chan: impl Fn(u32) -> u32) -> Vec<u32> {
        (0..64u32).map(|x| chan(60 + 3 * x)).collect()
    }

    fn span(row: &[u32], x: i64, t: u32) -> (usize, usize) {
        let got = pixels(row.len() as u32, 1, row, x, 0, t);
        let a = got.iter().position(|&b| b).unwrap();
        let b = got.iter().rposition(|&b| b).unwrap();
        (a, b)
    }

    #[test]
    fn legacy_ramps() {
        // Legacy 5.5, Threshold 10, clicked column 21 (22 for green/blue).
        let gray = ramp(|v| 0xFF00_0000 | v << 16 | v << 8 | v);
        assert_eq!(span(&gray, 21, 10), (18, 24));
        let red = ramp(|v| 0xFF00_0000 | v << 16);
        assert_eq!(span(&red, 21, 10), (11, 31));
        let green = ramp(|v| 0xFF00_0000 | v << 8);
        assert_eq!(span(&green, 22, 10), (12, 32));
        let blue = ramp(|v| 0xFF00_0000 | v);
        assert_eq!(span(&blue, 22, 10), (12, 32));
        // Orange (v, v/2, 0), clicked at column 26: 20..32.
        let orange = ramp(|v| 0xFF00_0000 | v << 16 | (v / 2) << 8);
        assert_eq!(span(&orange, 26, 10), (20, 32));
        // Red with alpha v, premultiplied (255·v/255 = v), clicked at 26: 21..31.
        let alpha = ramp(|v| v << 24 | v << 16);
        assert_eq!(span(&alpha, 26, 10), (21, 31));
    }

    #[test]
    fn connected_only() {
        // Red, white, red: the far red stays out.
        let row = [0xFFFF_0000, 0xFFFF_FFFF, 0xFFFF_0000];
        let got = pixels(3, 1, &row, 0, 0, 10);
        assert_eq!(got, vec![true, false, false]);
    }

    #[test]
    fn pixels_outline() {
        // A 2×2 block in a 4×4 bitmap: one square loop of pixel edges, fill 1 inside.
        let mut inside = vec![false; 16];
        for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2)] {
            inside[y * 4 + x] = true;
        }
        let m = region(4, 4, &inside, Smoothing::Pixels);
        assert_eq!(m.edges.len(), 4);
        let k = crate::seg::PER_TWIP as f64;
        assert!(crate::map::odd(
            m.edges.iter().map(|e| e.seg),
            (40.0 * k, 40.0 * k)
        ));
        assert!(!crate::map::odd(
            m.edges.iter().map(|e| e.seg),
            (10.0 * k, 10.0 * k)
        ));
        assert!(m.edges.iter().all(|e| e.fill0 + e.fill1 == 1));
    }
}
