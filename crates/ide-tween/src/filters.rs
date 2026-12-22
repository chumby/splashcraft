//! Filters in classic tweens, as legacy 5.5 publishes them.

use ide_model::style::Filter;
use ide_xfl::xml::{Element, Node};

/// Both keyframes' lists made alike, filter for filter of the same kind, as legacy 5.5 makes them
/// (it stores them so): one that the other list has no partner for gets one without effect there.
/// The partners are found from the top: where the kinds differ, the filters of `a` before the next
/// one of `b`'s kind have none; with no such one, those of `b` before the next one of `a`'s kind;
/// with neither, all that are left.
pub fn align(a: &[Filter], b: &[Filter]) -> (Vec<Filter>, Vec<Filter>) {
    let (mut i, mut j) = (0, 0);
    let (mut x, mut y) = (Vec::new(), Vec::new());
    while i < a.len() || j < b.len() {
        let (mut drop_a, mut drop_b) = (a.len() - i, b.len() - j);
        if let (Some(p), Some(q)) = (a.get(i), b.get(j)) {
            if let Some(n) = a[i..].iter().position(|f| f.kind == q.kind) {
                (drop_a, drop_b) = (n, 0);
            } else if let Some(n) = b[j..].iter().position(|f| f.kind == p.kind) {
                (drop_a, drop_b) = (0, n);
            }
        }
        for f in &a[i..i + drop_a] {
            x.push(f.clone());
            y.push(without_effect(f));
        }
        for f in &b[j..j + drop_b] {
            x.push(without_effect(f));
            y.push(f.clone());
        }
        (i, j) = (i + drop_a, j + drop_b);
        if let (Some(p), Some(q)) = (a.get(i), b.get(j)) {
            x.push(p.clone());
            y.push(q.clone());
            (i, j) = (i + 1, j + 1);
        }
    }
    (x, y)
}

/// `f` with nothing to see of it: no blur, strength, distance or adjustment.
fn without_effect(f: &Filter) -> Filter {
    let mut f = f.clone();
    let zero = Some(0.0);
    if f.kind == "AdjustColorFilter" {
        (f.brightness, f.contrast, f.saturation, f.hue) = (zero, zero, zero, zero);
        return f;
    }
    (f.blur_x, f.blur_y) = (zero, zero);
    if f.kind != "BlurFilter" {
        f.strength = zero;
    }
    if !matches!(f.kind.as_str(), "BlurFilter" | "GlowFilter") {
        f.distance = zero;
    }
    f
}

/// The filters at the eased fraction `k` between the lists `a` and `b`. One that is off at
/// either end is off; what isn't a number (a knockout, the type) is the first keyframe's.
pub fn between(a: &[Filter], b: &[Filter], k: f64) -> Vec<Filter> {
    let (a, b) = align(a, b);
    // Legacy 5.5's fraction is 16.16 fixed point.
    let k = (k * 65536.0).round() / 65536.0;
    let on = |f: &Filter| f.is_enabled != Some(false);
    (a.iter().zip(&b))
        .filter(|(p, q)| on(p) && on(q))
        .map(|(p, q)| one(p, q, k))
        .collect()
}

fn one(a: &Filter, b: &Filter, k: f64) -> Filter {
    let mut f = a.clone();
    let mix = |x: Option<f64>, y: Option<f64>, d: f64| {
        let (x, y) = (x.unwrap_or(d), y.unwrap_or(d));
        Some(x + (y - x) * k)
    };
    if a.kind == "AdjustColorFilter" {
        f.brightness = mix(a.brightness, b.brightness, 0.0);
        f.contrast = mix(a.contrast, b.contrast, 0.0);
        f.saturation = mix(a.saturation, b.saturation, 0.0);
        f.hue = mix(a.hue, b.hue, 0.0);
        return f;
    }
    f.blur_x = mix(a.blur_x, b.blur_x, 5.0);
    f.blur_y = mix(a.blur_y, b.blur_y, 5.0);
    let quality = |f: &Filter| f64::from(f.quality.unwrap_or(1));
    f.quality = Some((quality(a) + (quality(b) - quality(a)) * k) as u32);
    if a.kind == "BlurFilter" {
        return f;
    }
    // Whole percents.
    let percent = |f: &Filter| (f.strength.unwrap_or(1.0) * 100.0).round();
    f.strength = Some((percent(a) + (percent(b) - percent(a)) * k).floor() / 100.0);
    if a.kind != "GlowFilter" {
        f.angle = mix(a.angle, b.angle, 45.0);
        f.distance = mix(a.distance, b.distance, 5.0);
    }
    type Pick = (
        fn(&Filter) -> (&Option<String>, Option<f64>),
        fn(&mut Filter) -> (&mut Option<String>, &mut Option<f64>),
    );
    const PLAIN: Pick = (|f| (&f.color, f.alpha), |f| (&mut f.color, &mut f.alpha));
    const SHADOW: Pick = (
        |f| (&f.shadow_color, f.shadow_alpha),
        |f| (&mut f.shadow_color, &mut f.shadow_alpha),
    );
    const HIGHLIGHT: Pick = (
        |f| (&f.highlight_color, f.highlight_alpha),
        |f| (&mut f.highlight_color, &mut f.highlight_alpha),
    );
    let picks: &[(Pick, u32)] = match a.kind.as_str() {
        "DropShadowFilter" => &[(PLAIN, 0)],
        "GlowFilter" => &[(PLAIN, 0xFF0000)],
        "BevelFilter" => &[(SHADOW, 0), (HIGHLIGHT, 0xFFFFFF)],
        _ => &[],
    };
    for &((get, set), default) in picks {
        let bytes = |f: &Filter| {
            let (c, a) = get(f);
            rgba(c.as_deref(), a, default)
        };
        let v = mix_rgba(bytes(a), bytes(b), k);
        let (c, alpha) = set(&mut f);
        (*c, *alpha) = (Some(hex(v)), Some(f64::from(v[3]) / 255.0));
    }
    if a.kind.starts_with("Gradient") {
        gradient(&mut f, b, k);
    }
    f
}

/// The gradient's entries between `f`'s and `to`'s. The list with fewer goes on with its last.
fn gradient(f: &mut Filter, to: &Filter, k: f64) {
    let entries = |f: &Filter| -> Vec<([u8; 4], f64)> {
        (f.extra.children.iter())
            .filter_map(|(_, n)| match n {
                Node::Element(e) if e.name == "GradientEntry" => {
                    let num = |a: &str| e.attr(a).and_then(|v| v.parse::<f64>().ok());
                    let ratio = (num("ratio").unwrap_or(0.0) * 255.0).round();
                    Some((rgba(e.attr("color"), num("alpha"), 0), ratio))
                }
                _ => None,
            })
            .collect()
    };
    let (a, b) = (entries(f), entries(to));
    let (Some(&la), Some(&lb)) = (a.last(), b.last()) else {
        return;
    };
    let at = (f.extra.children.iter())
        .find(|(_, n)| matches!(n, Node::Element(e) if e.name == "GradientEntry"))
        .map_or(0, |(at, _)| *at);
    (f.extra.children).retain(|(_, n)| !matches!(n, Node::Element(e) if e.name == "GradientEntry"));
    for i in 0..a.len().max(b.len()) {
        let (p, q) = (a.get(i).unwrap_or(&la), b.get(i).unwrap_or(&lb));
        let c = mix_rgba(p.0, q.0, k);
        let ratio = (p.1 + (q.1 - p.1) * k).floor() / 255.0;
        let mut e = Element::new("GradientEntry");
        e.attrs = vec![
            ("color".into(), hex(c)),
            ("alpha".into(), (f64::from(c[3]) / 255.0).to_string()),
            ("ratio".into(), ratio.to_string()),
        ];
        f.extra.children.push((at, Node::Element(e)));
    }
}

fn rgba(color: Option<&str>, alpha: Option<f64>, default: u32) -> [u8; 4] {
    let c = color
        .and_then(|h| u32::from_str_radix(h.trim_start_matches('#'), 16).ok())
        .unwrap_or(default);
    let a = (alpha.unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, a]
}

fn hex([r, g, b, _]: [u8; 4]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Each part moved by the whole levels of its share, as legacy 5.5.
fn mix_rgba(a: [u8; 4], b: [u8; 4], k: f64) -> [u8; 4] {
    std::array::from_fn(|i| {
        let (x, y) = (f64::from(a[i]), f64::from(b[i]));
        (x + ((y - x) * k).trunc()) as u8
    })
}
