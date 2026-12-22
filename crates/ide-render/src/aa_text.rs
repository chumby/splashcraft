//! Readability and custom anti-aliased text on the authoring stage, as legacy 5.5 draws them: each
//! pixel's coverage comes from its signed distance to the glyphs' outline (`d` pixels, positive
//! inside), `clamp((d + T) · S + 0.5)`, with `T` set by the thickness and `S` by the sharpness.
//! Fitted to legacy 5.5's stage at 18 pt Times (thickness −200…200 against sharpness −400, 0, 400):
//! every cell's ink within about 2%. Readability is thickness 0, sharpness 0 (identical in legacy
//! 5.5). Animation text keeps the plain anti-aliasing; published movies are drawn by the player,
//! not by this.

use crate::filters;
use crate::paint::{Canvas, Painter};
use crate::rec::{Cxform, DefineShape, Matrix as SwfMatrix};

/// The outline offset `T` (stage pixels) and edge steepness `S` (per device pixel) for a
/// text field's `fontRenderingMode`, or `None` for modes drawn otherwise.
pub fn params(mode: Option<&str>, thickness: f64, sharpness: f64) -> Option<(f64, f64)> {
    // No mode is readability (legacy 5.5 saves none for it; publishing reads it so too).
    let (t, s) = match mode {
        None | Some("advanced") => (0.0, 0.0),
        Some("customThicknessSharpness") => (
            thickness.clamp(-200.0, 200.0),
            sharpness.clamp(-400.0, 400.0),
        ),
        _ => return None,
    };
    Some((-0.1 + 0.002 * t, 0.9 * (0.5 * s / 400.0).exp()))
}

/// What [`draw`] worked out depends on (the renderer keeps it by this).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    /// The text's shape (the element's address).
    pub shape: usize,
    /// Its device matrix, translation less whole pixels, as bits.
    pub matrix: [u64; 6],
    pub cx: ([i32; 4], [i32; 4]),
    /// Offset, steepness and zoom, as bits.
    pub params: [u64; 3],
    /// The area drawn, from the whole-pixel translation, and its size.
    pub area: [i32; 4],
}

/// Text drawn by [`draw`]: premultiplied `0xAARRGGBB` pixels, row by row.
#[derive(Debug, Clone)]
pub struct Drawn {
    pub px: Vec<u32>,
}

/// `def` drawn through `m` (device units, translated so the area drawn starts at 0, 0) on a
/// `w` × `h` pixel area: aliased on a grid of `z` × `z` samples a pixel (8, fewer for large
/// areas), each pixel's coverage then taken from its signed distance to the glyphs moved out
/// by `off` pixels and steepened by `s`, in the colour of the samples it (or a neighbour)
/// covers. `None` when the area is too large.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    p: &Painter<'_>,
    def: &DefineShape,
    m: [f64; 6],
    cx: &Cxform,
    w: usize,
    h: usize,
    off: f64,
    s: f64,
    scale: f64,
) -> Option<Drawn> {
    const MAX: usize = 6 << 20;
    let mut z = 8usize;
    while z > 2 && w * h * z * z > MAX {
        z /= 2;
    }
    if w * h * z * z > MAX {
        return None;
    }
    let (bw, bh) = (w * z, h * z);
    let zf = z as f64;
    let mz = SwfMatrix::from_values(m.map(|v| v * zf));
    let mut big = Canvas::from_argb(&vec![0; bw * bh], bw as i32, bh as i32, false)?;
    let p = Painter {
        zoom: scale * zf,
        aa: false,
        fill_mask: p.fill_mask,
        bitmaps: p.bitmaps,
    };
    p.shape(&mut big, def, &mz, cx, None);
    let inside: Vec<bool> = (0..bw * bh).map(|i| big.get(i) >> 24 != 0).collect();
    let mut out = vec![0u32; w * h];
    if !inside.contains(&true) {
        return Some(Drawn { px: out });
    }
    let outside: Vec<bool> = inside.iter().map(|&v| !v).collect();
    let to_out = distance2(&outside, bw, bh);
    let to_in = distance2(&inside, bw, bh);
    // Each pixel's colour: its inside samples' premultiplied sum, and their count.
    let mut sums = vec![([0.0f32; 4], 0u32); w * h];
    for y in 0..bh {
        for x in 0..bw {
            let i = y * bw + x;
            if inside[i] {
                let px = filters::from_argb(big.get(i));
                let e = &mut sums[(y / z) * w + x / z];
                for (sum, v) in e.0.iter_mut().zip(px) {
                    *sum += v;
                }
                e.1 += 1;
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            let ci = (y * z + z / 2) * bw + x * z + z / 2;
            let dist = signed(ci, inside[ci], &to_out, &to_in, z);
            let cov = ((dist + off) * s + 0.5).clamp(0.0, 1.0) as f32;
            if cov <= 0.0 {
                continue;
            }
            // The colour from this pixel's samples, else a neighbour's.
            let col = [
                (0i32, 0i32),
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ]
            .into_iter()
            .filter_map(|(ox, oy)| {
                let (nx, ny) = (x as i32 + ox, y as i32 + oy);
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    return None;
                }
                let e = &sums[ny as usize * w + nx as usize];
                (e.1 > 0).then(|| e.0.map(|v| v / e.1 as f32))
            })
            .next();
            let Some(c) = col else { continue };
            if c[3] <= 0.0 {
                continue;
            }
            // The samples' colour at their alpha times the coverage.
            out[y * w + x] = filters::to_argb([c[0] * cov, c[1] * cov, c[2] * cov, c[3] * cov]);
        }
    }
    Some(Drawn { px: out })
}

/// Squared distances, in samples, from each sample to the nearest sample where `target`
/// holds (0 at those), exact Euclidean (Felzenszwalb and Huttenlocher's two passes).
pub fn distance2(target: &[bool], w: usize, h: usize) -> Vec<f32> {
    const INF: f32 = 1e20;
    let mut d: Vec<f32> = target.iter().map(|&t| if t { 0.0 } else { INF }).collect();
    let n = w.max(h);
    let (mut f, mut out, mut v, mut z) = (
        vec![0.0f32; n],
        vec![0.0f32; n],
        vec![0usize; n],
        vec![0.0f32; n + 1],
    );
    let mut pass = |d: &mut [f32], len: usize, at: &dyn Fn(usize) -> usize| {
        for i in 0..len {
            f[i] = d[at(i)];
        }
        one_d(&f[..len], &mut out[..len], &mut v, &mut z);
        for i in 0..len {
            d[at(i)] = out[i];
        }
    };
    for x in 0..w {
        pass(&mut d, h, &|y| y * w + x);
    }
    for y in 0..h {
        pass(&mut d, w, &|x| y * w + x);
    }
    d
}

/// The 1-D squared distance transform of `f` into `out`.
fn one_d(f: &[f32], out: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    let sq = |q: usize| (q * q) as f32;
    for q in 1..n {
        // z[0] is −∞, so this stops at k = 0.
        let mut s;
        loop {
            let p = v[k];
            s = ((f[q] + sq(q)) - (f[p] + sq(p))) / (2.0 * (q as f32 - p as f32));
            if s <= z[k] {
                k -= 1;
            } else {
                break;
            }
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        *o = dq * dq + f[p];
    }
}

/// The signed distance (device pixels, positive inside) of the device pixel whose centre is
/// sample `i` of a grid `z` samples to the pixel, from the squared distances to the nearest
/// outside (`to_out`) and inside (`to_in`) samples. Measured from sample centres, as the
/// constants were fitted with 8 samples to the pixel; other grids are brought to that.
pub fn signed(i: usize, inside: bool, to_out: &[f32], to_in: &[f32], z: usize) -> f64 {
    let zf = z as f64;
    let shift = 0.5 / 8.0 - 0.5 / zf;
    if inside {
        f64::from(to_out[i]).sqrt() / zf + shift
    } else {
        -(f64::from(to_in[i]).sqrt() / zf + shift)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances() {
        // One target sample in the middle of 5 × 3.
        let mut t = vec![false; 15];
        t[7] = true;
        let d = distance2(&t, 5, 3);
        assert_eq!(d[7], 0.0);
        assert_eq!(d[6], 1.0);
        assert_eq!(d[0], 5.0);
        assert_eq!(d[14], 5.0);
        assert_eq!(params(Some("standard"), 0.0, 0.0), None);
        let (t, s) = params(Some("advanced"), 50.0, 50.0).unwrap();
        assert!((t + 0.1).abs() < 1e-9 && (s - 0.9).abs() < 1e-9);
    }
}
