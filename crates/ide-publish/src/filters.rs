//! Filters and blend modes as legacy 5.5 publishes them: a placement with any of them is a
//! PlaceObject3 with the filter list and the blend mode.
//!
//! - Defaults are the document's (an attribute left out): blur 5 × 5, quality 1, angle 45°,
//!   distance 5, strength 100%, drop shadow and bevel shadow black, glow red, highlight white.
//! - Values are 16.16 fixed point (blur, distance; the angle in radians, truncated), the
//!   strength 8.8; quality is the number of passes. A bevel's highlight colour comes first.
//! - Adjust Color is a colour matrix: [`adjust_color`].

use ide_model::style::Filter;

/// SWF blend mode codes by the document's names (1 = normal is left out).
pub(crate) fn blend_code(mode: Option<&str>) -> Option<u8> {
    Some(match mode? {
        "layer" => 2,
        "multiply" => 3,
        "screen" => 4,
        "lighten" => 5,
        "darken" => 6,
        "difference" => 7,
        "add" => 8,
        "subtract" => 9,
        "invert" => 10,
        "alpha" => 11,
        "erase" => 12,
        "overlay" => 13,
        "hardlight" => 14,
        _ => return None,
    })
}

/// A 16.16 value as legacy 5.5 writes them: single precision, then truncated (a tweened blur of
/// 5.5333… is `24 89 05`, one of 7.99999… is 8: mt_fk_*).
fn fixed(out: &mut Vec<u8>, v: f64) {
    out.extend((((v as f32) * 65536.0).trunc() as i32).to_le_bytes());
}

/// An angle in radians, 16.16, truncated as legacy 5.5 does (45° is `0fc9 0000`, fl_bevel_props).
fn angle(out: &mut Vec<u8>, degrees: f64) {
    out.extend((((degrees.to_radians() as f32) * 65536.0).trunc() as i32).to_le_bytes());
}

fn fixed8(out: &mut Vec<u8>, v: f64) {
    out.extend(((v * 256.0 + 1e-6).floor() as i16).to_le_bytes());
}

fn rgba(out: &mut Vec<u8>, hex: Option<&str>, alpha: Option<f64>, default: u32) {
    let c = hex
        .and_then(|h| u32::from_str_radix(h.trim_start_matches('#'), 16).ok())
        .unwrap_or(default);
    let a = (alpha.unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    out.extend([(c >> 16) as u8, (c >> 8) as u8, c as u8, a]);
}

/// The filter's gradient entries (`<GradientEntry color alpha ratio>`): colour and ratio.
fn gradient(f: &Filter) -> Vec<(String, Option<f64>, f64)> {
    f.extra
        .children
        .iter()
        .filter_map(|(_, n)| match n {
            ide_xfl::xml::Node::Element(e) if e.name == "GradientEntry" => Some((
                e.attr("color").unwrap_or("#000000").to_owned(),
                e.attr("alpha").and_then(|v| v.parse().ok()),
                e.attr("ratio").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            )),
            _ => None,
        })
        .collect()
}

fn one(out: &mut Vec<u8>, f: &Filter) -> bool {
    let bx = f.blur_x.unwrap_or(5.0);
    let by = f.blur_y.unwrap_or(5.0);
    let passes = f.quality.unwrap_or(1).min(31) as u8;
    let deg = f.angle.unwrap_or(45.0);
    let distance = f.distance.unwrap_or(5.0);
    let strength = f.strength.unwrap_or(1.0);
    let inner = f.inner == Some(true);
    let knockout = f.knockout == Some(true);
    match f.kind.as_str() {
        "DropShadowFilter" => {
            out.push(0);
            rgba(out, f.color.as_deref(), f.alpha, 0x000000);
            fixed(out, bx);
            fixed(out, by);
            angle(out, deg);
            fixed(out, distance);
            fixed8(out, strength);
            let composite = f.hide_object != Some(true);
            out.push(
                (u8::from(inner) << 7)
                    | (u8::from(knockout) << 6)
                    | (u8::from(composite) << 5)
                    | passes,
            );
        }
        "BlurFilter" => {
            out.push(1);
            fixed(out, bx);
            fixed(out, by);
            out.push(passes << 3);
        }
        "GlowFilter" => {
            out.push(2);
            rgba(out, f.color.as_deref(), f.alpha, 0xFF0000);
            fixed(out, bx);
            fixed(out, by);
            fixed8(out, strength);
            out.push((u8::from(inner) << 7) | (u8::from(knockout) << 6) | (1 << 5) | passes);
        }
        "BevelFilter" | "GradientGlowFilter" | "GradientBevelFilter" => {
            let kind = f.filter_type.as_deref().unwrap_or("inner");
            let bevel = f.kind == "BevelFilter";
            if bevel {
                // The highlight first (the spec names the first colour the shadow's; legacy 5.5
                // writes the highlight there: fl_bevel, fl_bevel_props).
                out.push(3);
                rgba(
                    out,
                    f.highlight_color.as_deref(),
                    f.highlight_alpha,
                    0xFFFFFF,
                );
                rgba(out, f.shadow_color.as_deref(), f.shadow_alpha, 0x000000);
            } else {
                out.push(if f.kind == "GradientGlowFilter" { 4 } else { 7 });
                let g = gradient(f);
                out.push(g.len() as u8);
                for (c, a, _) in &g {
                    rgba(out, Some(c), *a, 0);
                }
                // Ratios 0..1 in the document, 0..255 here (0.5 is 128: fl_ggb_props).
                for (_, _, r) in &g {
                    out.push((r * 255.0).round().clamp(0.0, 255.0) as u8);
                }
            }
            fixed(out, bx);
            fixed(out, by);
            angle(out, deg);
            fixed(out, distance);
            fixed8(out, strength);
            let inner_flag = kind == "inner";
            let on_top = kind == "full";
            out.push(
                (u8::from(inner_flag) << 7)
                    | (u8::from(knockout) << 6)
                    | (1 << 5)
                    | (u8::from(on_top) << 4)
                    | passes.min(15),
            );
        }
        "AdjustColorFilter" => {
            out.push(6);
            let m = adjust_color(
                f.brightness.unwrap_or(0.0) as f32,
                f.contrast.unwrap_or(0.0) as f32,
                f.saturation.unwrap_or(0.0) as f32,
                f.hue.unwrap_or(0.0) as f32,
            );
            for v in m {
                out.extend(v.to_le_bytes());
            }
        }
        _ => return false,
    }
    true
}

/// Adjust Color's matrix as legacy 5.5 publishes it: `ide_render::filters::adjust_color_matrix`'s
/// formula, hue × (saturation × (contrast × brightness)), every operation in single precision (35
/// of 36 cases measured bit for bit; −30, 60, −40, −120 differs in the last bits).
pub(crate) fn adjust_color(b: f32, c: f32, s: f32, hue: f32) -> [f32; 20] {
    const DELTA: [f32; 101] = [
        0.0, 0.01, 0.02, 0.04, 0.05, 0.06, 0.07, 0.08, 0.1, 0.11, 0.12, 0.14, 0.15, 0.16, 0.17,
        0.18, 0.20, 0.21, 0.22, 0.24, 0.25, 0.27, 0.28, 0.30, 0.32, 0.34, 0.36, 0.38, 0.40, 0.42,
        0.44, 0.46, 0.48, 0.5, 0.53, 0.56, 0.59, 0.62, 0.65, 0.68, 0.71, 0.74, 0.77, 0.80, 0.83,
        0.86, 0.89, 0.92, 0.95, 0.98, 1.0, 1.06, 1.12, 1.18, 1.24, 1.30, 1.36, 1.42, 1.48, 1.54,
        1.60, 1.66, 1.72, 1.78, 1.84, 1.90, 1.96, 2.0, 2.12, 2.25, 2.37, 2.50, 2.62, 2.75, 2.87,
        3.0, 3.2, 3.4, 3.6, 3.8, 4.0, 4.3, 4.7, 4.9, 5.0, 5.5, 6.0, 6.5, 6.8, 7.0, 7.3, 7.5, 7.8,
        8.0, 8.4, 8.7, 9.0, 9.4, 9.6, 9.8, 10.0,
    ];
    type M = [[f32; 5]; 5];
    let id =
        || -> M { std::array::from_fn(|i| std::array::from_fn(|j| f32::from(u8::from(i == j)))) };
    let mul = |a: &M, b: &M| -> M {
        std::array::from_fn(|i| {
            std::array::from_fn(|j| (0..5).fold(0.0f32, |acc, k| acc + a[i][k] * b[k][j]))
        })
    };
    let mut bm = id();
    for r in &mut bm[..3] {
        r[4] = b;
    }
    let v = if c == 0.0 {
        127.0f32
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
        1.0f32
    } else if s > 0.0 {
        1.0 + 3.0 * s / 100.0
    } else {
        s / 100.0 + 1.0
    };
    let sub = 1.0 - v;
    let mut sm = id();
    for (col, l) in [0.3086f32, 0.6094, 0.0820].into_iter().enumerate() {
        for (r, row) in sm[..3].iter_mut().enumerate() {
            row[col] = sub * l + if r == col { v } else { 0.0 };
        }
    }
    let mut hm = id();
    if hue != 0.0 {
        let a = hue * std::f32::consts::PI / 180.0;
        let (cs, sn) = (f64::from(a).cos() as f32, f64::from(a).sin() as f32);
        let (lr, lg, lb) = (0.213f32, 0.715f32, 0.072f32);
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

/// A FILTERLIST of the enabled filters, or `None` when there are none.
pub(crate) fn filter_list(fs: &[Filter]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    let mut n = 0u8;
    for f in fs.iter().filter(|f| f.is_enabled != Some(false)) {
        if one(&mut body, f) {
            n = n.saturating_add(1);
        }
    }
    if n == 0 {
        return None;
    }
    let mut out = vec![n];
    out.extend(body);
    Some(out)
}
