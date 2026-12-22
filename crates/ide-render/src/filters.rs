//! Filters on an instance drawn into its own buffer, as SWF Player applies them: on premultiplied
//! pixels, sizes in device pixels.
//!
//! Blur is `quality` passes of a box blur `blur` pixels wide (separately in x and y).
//! Drop shadow and glow are the blurred alpha of the object, coloured, scaled by `strength`
//! and moved by `distance` at `angle` (glow: no move); outer ones go under the object,
//! inner ones inside it. `knockout` leaves only the effect; `hideObject` (drop shadow)
//! hides the object. Bevels compare the blurred alpha moved towards and away from the
//! light: highlight on one side, shadow on the other (inner: inside the object, outer:
//! outside, full: both); gradient glows and bevels look that up in their gradient.
//! Adjust Color is the colour matrix legacy 5.5 publishes for it (`adjust_color_matrix`).

use ide_model::style::Filter;

/// A buffer of premultiplied pixels as floats (r, g, b, a in 0..=1).
pub type Px = [f32; 4];

pub fn from_argb(v: u32) -> Px {
    let c = |s: u32| ((v >> s) & 0xFF) as f32 / 255.0;
    [c(16), c(8), c(0), c(24)]
}

pub fn to_argb(p: Px) -> u32 {
    let c = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    c(p[3]) << 24 | c(p[0]) << 16 | c(p[1]) << 8 | c(p[2])
}

/// One pass of a box blur `n` pixels wide along rows (`horizontal`) or columns.
fn box_pass(buf: &mut [Px], w: usize, h: usize, n: usize, horizontal: bool) {
    if n <= 1 {
        return;
    }
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: usize, i: usize| {
        if horizontal {
            line * w + i
        } else {
            i * w + line
        }
    };
    let left = n / 2;
    let mut tmp = vec![[0.0f32; 4]; len];
    for line in 0..lines {
        let mut sum = [0.0f32; 4];
        // Window [i - left, i - left + n).
        for k in 0..n {
            let j = k as isize - left as isize;
            if (0..len as isize).contains(&j) {
                let p = buf[at(line, j as usize)];
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
        }
        for (i, t) in tmp.iter_mut().enumerate() {
            *t = sum.map(|v| v / n as f32);
            let out = i as isize - left as isize;
            let inn = out + n as isize;
            if (0..len as isize).contains(&out) {
                let p = buf[at(line, out as usize)];
                for c in 0..4 {
                    sum[c] -= p[c];
                }
            }
            if (0..len as isize).contains(&inn) {
                let p = buf[at(line, inn as usize)];
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
        }
        for (i, t) in tmp.iter().enumerate() {
            buf[at(line, i)] = *t;
        }
    }
}

/// Blurs in place: `passes` box blurs `bx` × `by` pixels.
pub fn blur(buf: &mut [Px], w: usize, h: usize, bx: f64, by: f64, passes: u32) {
    let (nx, ny) = (bx.round().max(1.0) as usize, by.round().max(1.0) as usize);
    for _ in 0..passes.clamp(1, 15) {
        box_pass(buf, w, h, nx, true);
        box_pass(buf, w, h, ny, false);
    }
}

fn color_of(hex: Option<&str>, alpha: Option<f64>) -> Px {
    let c = crate::shape::color(hex, None);
    let a = alpha.unwrap_or(1.0).clamp(0.0, 1.0) as f32;
    [
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        a,
    ]
}

/// Applies the enabled `filters` in order to `buf` (premultiplied, `w` × `h`). `scale` is
/// device pixels per stage pixel (filter sizes are in stage pixels).
pub fn apply(filters: &[&Filter], buf: &mut [Px], w: usize, h: usize, scale: f64) {
    for f in filters {
        if f.is_enabled == Some(false) {
            continue;
        }
        let bx = f.blur_x.unwrap_or(5.0) * scale;
        let by = f.blur_y.unwrap_or(5.0) * scale;
        let q = f.quality.unwrap_or(1);
        match f.kind.as_str() {
            "BlurFilter" => blur(buf, w, h, bx, by, q),
            "DropShadowFilter" | "GlowFilter" => {
                let shadow = f.kind == "DropShadowFilter";
                let (dx, dy) = if shadow {
                    let d = f.distance.unwrap_or(5.0) * scale;
                    let a = f.angle.unwrap_or(45.0).to_radians();
                    (
                        (d * a.cos()).round() as isize,
                        (d * a.sin()).round() as isize,
                    )
                } else {
                    (0, 0)
                };
                let color = color_of(
                    f.color
                        .as_deref()
                        .or(Some(if shadow { "#000000" } else { "#FF0000" })),
                    f.alpha,
                );
                let strength = f.strength.unwrap_or(1.0) as f32;
                let inner = f.inner.unwrap_or(false);
                let knockout = f.knockout.unwrap_or(false);
                let hide = shadow && f.hide_object.unwrap_or(false);
                // The effect's mask: the object's alpha (outer) or its inverse (inner).
                let mut m: Vec<Px> = buf
                    .iter()
                    .map(|p| {
                        let a = if inner { 1.0 - p[3] } else { p[3] };
                        [0.0, 0.0, 0.0, a]
                    })
                    .collect();
                blur(&mut m, w, h, bx, by, q);
                let mut out = vec![[0.0f32; 4]; buf.len()];
                for y in 0..h {
                    for x in 0..w {
                        let i = y * w + x;
                        let (sx, sy) = (x as isize - dx, y as isize - dy);
                        let ma = if (0..w as isize).contains(&sx) && (0..h as isize).contains(&sy) {
                            m[sy as usize * w + sx as usize][3]
                        } else if inner {
                            1.0
                        } else {
                            0.0
                        };
                        let ea = (ma * strength).clamp(0.0, 1.0) * color[3];
                        let effect = [color[0] * ea, color[1] * ea, color[2] * ea, ea];
                        let src = buf[i];
                        out[i] = if inner {
                            // Inside the object only.
                            let e = effect.map(|c| c * src[3]);
                            if knockout { e } else { over(e, src) }
                        } else if knockout {
                            effect.map(|c| c * (1.0 - src[3]))
                        } else if hide {
                            effect
                        } else {
                            over(src, effect)
                        };
                    }
                }
                buf.copy_from_slice(&out);
            }
            "BevelFilter" | "GradientBevelFilter" | "GradientGlowFilter" => {
                bevel_like(f, buf, w, h, bx, by, q, scale);
            }
            "AdjustColorFilter" => {
                let m = adjust_color_matrix(
                    f.brightness.unwrap_or(0.0),
                    f.contrast.unwrap_or(0.0),
                    f.saturation.unwrap_or(0.0),
                    f.hue.unwrap_or(0.0),
                );
                for p in buf.iter_mut() {
                    *p = color_matrix(&m, *p);
                }
            }
            _ => {}
        }
    }
}

/// A filter's gradient (`<GradientEntry color alpha ratio>` children) as 256 premultiplied
/// colours.
fn gradient_lut(f: &Filter) -> Vec<Px> {
    let mut stops: Vec<(f32, Px)> = f
        .extra
        .children
        .iter()
        .filter_map(|(_, n)| match n {
            ide_xfl::xml::Node::Element(e) if e.name == "GradientEntry" => {
                let a = e.attr("alpha").and_then(|v| v.parse().ok());
                let r: f32 = e.attr("ratio").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                Some((r, color_of(Some(e.attr("color").unwrap_or("#000000")), a)))
            }
            _ => None,
        })
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    if stops.is_empty() {
        stops = vec![(0.0, [1.0, 1.0, 1.0, 0.0]), (1.0, [0.0, 0.0, 0.0, 1.0])];
    }
    (0..256)
        .map(|i| {
            let t = i as f32 / 255.0;
            let k = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len());
            let c = if k == 0 {
                stops[0].1
            } else if k == stops.len() {
                stops[k - 1].1
            } else {
                let (a, b) = (stops[k - 1], stops[k]);
                let u = if b.0 > a.0 {
                    (t - a.0) / (b.0 - a.0)
                } else {
                    1.0
                };
                std::array::from_fn(|c| a.1[c] + (b.1[c] - a.1[c]) * u)
            };
            [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
        })
        .collect()
}

/// Bevel, gradient bevel and gradient glow: the effect from the blurred alpha (moved by
/// `distance` at `angle`), placed inside, outside or both (`type`).
#[allow(clippy::too_many_arguments)]
fn bevel_like(
    f: &Filter,
    buf: &mut [Px],
    w: usize,
    h: usize,
    bx: f64,
    by: f64,
    q: u32,
    scale: f64,
) {
    let d = f.distance.unwrap_or(5.0) * scale;
    let ang = f.angle.unwrap_or(45.0).to_radians();
    let (dx, dy) = (
        (d * ang.cos()).round() as isize,
        (d * ang.sin()).round() as isize,
    );
    let strength = f.strength.unwrap_or(1.0) as f32;
    let knockout = f.knockout.unwrap_or(false);
    let kind = f.filter_type.as_deref().unwrap_or("inner");
    let mut m: Vec<Px> = buf.iter().map(|p| [0.0, 0.0, 0.0, p[3]]).collect();
    blur(&mut m, w, h, bx, by, q);
    let at = |x: isize, y: isize| {
        if (0..w as isize).contains(&x) && (0..h as isize).contains(&y) {
            m[y as usize * w + x as usize][3]
        } else {
            0.0
        }
    };
    let lut = (f.kind != "BevelFilter").then(|| gradient_lut(f));
    let hi = color_of(
        Some(f.highlight_color.as_deref().unwrap_or("#FFFFFF")),
        f.highlight_alpha,
    );
    let sh = color_of(
        Some(f.shadow_color.as_deref().unwrap_or("#000000")),
        f.shadow_alpha,
    );
    let mut out = vec![[0.0f32; 4]; buf.len()];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (xi, yi) = (x as isize, y as isize);
            let effect: Px = if f.kind == "GradientGlowFilter" {
                let v = (at(xi - dx, yi - dy) * strength).clamp(0.0, 1.0);
                lut.as_ref()
                    .map_or([0.0; 4], |l| l[(v * 255.0).round() as usize])
            } else {
                // Light comes from the side opposite the shadow.
                let lit = at(xi + dx, yi + dy) - at(xi - dx, yi - dy);
                let v = (lit * strength).clamp(-1.0, 1.0);
                match &lut {
                    // The SWF Player puts the gradient's far end on the lit side.
                    Some(l) => l[((1.0 + v) * 127.5).round().clamp(0.0, 255.0) as usize],
                    None => {
                        let (c, a) = if v >= 0.0 { (hi, v) } else { (sh, -v) };
                        let a = a * c[3];
                        [c[0] * a, c[1] * a, c[2] * a, a]
                    }
                }
            };
            let src = buf[i];
            let inside = effect.map(|c| c * src[3]);
            let outside = effect.map(|c| c * (1.0 - src[3]));
            let e = match kind {
                "outer" => outside,
                "full" => effect,
                _ => inside,
            };
            out[i] = if knockout {
                e
            } else if kind == "outer" {
                over(src, e)
            } else {
                over(e, src)
            };
        }
    }
    buf.copy_from_slice(&out);
}

/// Adjust Color's 4 × 5 colour matrix (offsets in 0.=255), as legacy 5.5 computes it
/// (`fl.motion.AdjustColor`): hue × saturation × contrast × brightness; contrast above 0 goes
/// through legacy 5.5's table of whole steps. Matches legacy 5.5's published ColorMatrixFilters
/// within float rounding (36 cases).
pub fn adjust_color_matrix(b: f64, c: f64, s: f64, hue: f64) -> [f64; 20] {
    const DELTA: [f64; 101] = [
        0.0, 0.01, 0.02, 0.04, 0.05, 0.06, 0.07, 0.08, 0.1, 0.11, 0.12, 0.14, 0.15, 0.16, 0.17,
        0.18, 0.20, 0.21, 0.22, 0.24, 0.25, 0.27, 0.28, 0.30, 0.32, 0.34, 0.36, 0.38, 0.40, 0.42,
        0.44, 0.46, 0.48, 0.5, 0.53, 0.56, 0.59, 0.62, 0.65, 0.68, 0.71, 0.74, 0.77, 0.80, 0.83,
        0.86, 0.89, 0.92, 0.95, 0.98, 1.0, 1.06, 1.12, 1.18, 1.24, 1.30, 1.36, 1.42, 1.48, 1.54,
        1.60, 1.66, 1.72, 1.78, 1.84, 1.90, 1.96, 2.0, 2.12, 2.25, 2.37, 2.50, 2.62, 2.75, 2.87,
        3.0, 3.2, 3.4, 3.6, 3.8, 4.0, 4.3, 4.7, 4.9, 5.0, 5.5, 6.0, 6.5, 6.8, 7.0, 7.3, 7.5, 7.8,
        8.0, 8.4, 8.7, 9.0, 9.4, 9.6, 9.8, 10.0,
    ];
    type M = [[f64; 5]; 5];
    let id =
        || -> M { std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j)))) };
    let mul = |a: &M, b: &M| -> M {
        std::array::from_fn(|i| std::array::from_fn(|j| (0..5).map(|k| a[i][k] * b[k][j]).sum()))
    };
    let mut bm = id();
    for r in &mut bm[..3] {
        r[4] = b;
    }
    let v = if c == 0.0 {
        127.0
    } else if c > 0.0 {
        DELTA[(c as usize).min(100)] * 127.0 + 127.0
    } else {
        c / 100.0 * 127.0 + 127.0
    };
    let mut cm = id();
    for (r, row) in cm[..3].iter_mut().enumerate() {
        row[r] = v / 127.0;
        row[4] = 0.5 * (127.0 - v);
    }
    let v = if s == 0.0 {
        1.0
    } else if s > 0.0 {
        1.0 + 3.0 * s / 100.0
    } else {
        s / 100.0 + 1.0
    };
    let mut sm = id();
    for (col, l) in [0.3086, 0.6094, 0.0820].into_iter().enumerate() {
        for (r, row) in sm[..3].iter_mut().enumerate() {
            row[col] = (1.0 - v) * l + if r == col { v } else { 0.0 };
        }
    }
    let mut hm = id();
    if hue != 0.0 {
        let a = hue * std::f64::consts::PI / 180.0;
        let (cs, sn) = (a.cos(), a.sin());
        let (lr, lg, lb) = (0.213, 0.715, 0.072);
        let cosm = [
            [1.0 - lr, -lg, -lb],
            [-lr, 1.0 - lg, -lb],
            [-lr, -lg, 1.0 - lb],
        ];
        let sinm = [
            [-lr, -lg, 1.0 - lb],
            [0.143, 0.140, -0.283],
            [-(1.0 - lr), lg, lb],
        ];
        let base = [lr, lg, lb];
        for i in 0..3 {
            for j in 0..3 {
                hm[i][j] = base[j] + cosm[i][j] * cs + sinm[i][j] * sn;
            }
        }
    }
    let m = mul(&hm, &mul(&sm, &mul(&cm, &bm)));
    std::array::from_fn(|k| m[k / 5][k % 5])
}

/// A colour matrix on a premultiplied pixel (applied to its unpremultiplied colour, offsets in
/// 0.=255, as legacy 5.5's ColorMatrixFilter does).
pub fn color_matrix(m: &[f64; 20], p: Px) -> Px {
    let a = f64::from(p[3]);
    let un = |c: f32| {
        if a > 0.0 {
            f64::from(c) / a * 255.0
        } else {
            0.0
        }
    };
    let v = [un(p[0]), un(p[1]), un(p[2]), a * 255.0];
    let row = |r: usize| {
        (m[r * 5] * v[0]
            + m[r * 5 + 1] * v[1]
            + m[r * 5 + 2] * v[2]
            + m[r * 5 + 3] * v[3]
            + m[r * 5 + 4])
            .clamp(0.0, 255.0)
            / 255.0
    };
    let na = row(3) as f32;
    [
        row(0) as f32 * na,
        row(1) as f32 * na,
        row(2) as f32 * na,
        na,
    ]
}

/// Composites premultiplied `src` onto `dst` with an XFL/SWF blend mode (`normal` and `layer`
/// are plain source-over). Separable modes use the usual premultiplied form
/// `(1 − αd)·Cs + (1 − αs)·Cd + αs·αd·B(cs, cd)` on unpremultiplied `cs`, `cd`.
pub fn blend(mode: &str, src: Px, dst: Px) -> Px {
    let (sa, da) = (src[3], dst[3]);
    let un = |p: Px, a: f32, i: usize| if a > 0.0 { p[i] / a } else { 0.0 };
    let b: fn(f32, f32) -> f32 = match mode {
        "multiply" => |s, d| s * d,
        "screen" => |s, d| s + d - s * d,
        "lighten" => |s, d| s.max(d),
        "darken" => |s, d| s.min(d),
        "difference" => |s, d| (s - d).abs(),
        "add" => |s, d| (s + d).min(1.0),
        "subtract" => |s, d| (d - s).max(0.0),
        "overlay" => |s, d| {
            if d < 0.5 {
                2.0 * s * d
            } else {
                1.0 - 2.0 * (1.0 - s) * (1.0 - d)
            }
        },
        "hardlight" => |s, d| {
            if s < 0.5 {
                2.0 * s * d
            } else {
                1.0 - 2.0 * (1.0 - s) * (1.0 - d)
            }
        },
        "invert" => |_, d| 1.0 - d,
        "alpha" => return dst.map(|c| c * sa),
        "erase" => return dst.map(|c| c * (1.0 - sa)),
        _ => return over(src, dst),
    };
    let mut out = [0.0; 4];
    for i in 0..3 {
        out[i] =
            (1.0 - da) * src[i] + (1.0 - sa) * dst[i] + sa * da * b(un(src, sa, i), un(dst, da, i));
    }
    out[3] = sa + da - sa * da;
    out
}

/// Premultiplied `top` over `bottom`.
pub fn over(top: Px, bottom: Px) -> Px {
    let k = 1.0 - top[3];
    [
        top[0] + bottom[0] * k,
        top[1] + bottom[1] * k,
        top[2] + bottom[2] * k,
        top[3] + bottom[3] * k,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_blur_spreads_and_keeps_total() {
        let (w, h) = (9, 1);
        let mut b = vec![[0.0f32; 4]; w];
        b[4] = [1.0, 1.0, 1.0, 1.0];
        blur(&mut b, w, h, 3.0, 1.0, 1);
        let total: f32 = b.iter().map(|p| p[3]).sum();
        assert!((total - 1.0).abs() < 1e-5);
        assert!((b[3][3] - 1.0 / 3.0).abs() < 1e-5 && (b[5][3] - 1.0 / 3.0).abs() < 1e-5);
        assert_eq!(b[2][3], 0.0);
    }

    /// Legacy 5.5's published ColorMatrixFilter for brightness 50, contrast -20, saturation 30, hue
    /// 90 (an Adjust Color filter published by legacy 5.5).
    #[test]
    fn adjust_color_as_legacy_publishes_it() {
        let m = adjust_color_matrix(-100.0, 0.0, 0.0, 0.0);
        assert_eq!(m[4], -100.0);
        let m = adjust_color_matrix(0.0, -1.0, 0.0, 0.0);
        assert!((m[0] - 0.99).abs() < 1e-6 && (m[4] - 0.635).abs() < 1e-6);
        // Contrast 12.5 uses step 12 of the table (0.15).
        let m = adjust_color_matrix(0.0, 12.5, 0.0, 0.0);
        assert!((m[0] - 1.15).abs() < 1e-9);
    }

    #[test]
    fn argb_round_trip() {
        for v in [0u32, 0xFF00_0000, 0x8040_2010, 0xFFFF_FFFF] {
            assert_eq!(to_argb(from_argb(v)), v);
        }
    }
}
