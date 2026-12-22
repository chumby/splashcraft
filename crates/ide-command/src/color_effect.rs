//! Properties ▸ Color Effect (and JSFL `setInstanceAlpha`, `setInstanceBrightness`,
//! `setInstanceTint`, `element.colorMode` and the `color…` properties) on symbol instances, as
//! legacy 5.5 saves them:
//! - Alpha: `alphaMultiplier` the percentage in 256ths, rounded (40 % is 102/256).
//! - Brightness: `brightness` a fraction, through legacy 5.5's 8-bit rounding: darker, the
//!   multiplier rounded up in 256ths; lighter, the offset rounded up in 255ths; then cut
//!   to whole percent (−45 is saved −0.44, −60 −0.59, 30 0.3).
//! - Tint: `tintMultiplier` (the amount) and `tintColor`.
//! - Advanced: the multipliers (256ths) and offsets.
//! - None: no `<Color>`.

use crate::{Command, ElementPath, Error};
use ide_model::geom::ColorTransform;
use ide_model::{Document, PageElement};

/// A Color Effect style and its settings.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    None,
    /// Percent, −100 to 100.
    Brightness(f64),
    /// `#RRGGBB` and percent.
    Tint(String, f64),
    /// Percent.
    Alpha(f64),
    /// Percentages (red, green, blue, alpha) and offsets (−255 to 255).
    Advanced {
        percent: [f64; 4],
        offset: [f64; 4],
    },
}

impl Effect {
    /// An instance's colour effect, as the Properties panel shows it.
    pub fn of(c: Option<&ColorTransform>) -> Self {
        let Some(c) = c else { return Effect::None };
        if let Some(b) = c.brightness {
            return Effect::Brightness(b * 100.0);
        }
        // (A tint of 0% is saved without its multiplier.)
        if c.tint_multiplier.is_some() || c.tint_color.is_some() {
            let m = c.tint_multiplier.unwrap_or(0.0);
            return Effect::Tint(c.tint_color.clone().unwrap_or("#000000".into()), m * 100.0);
        }
        let mult = [
            c.red_multiplier,
            c.green_multiplier,
            c.blue_multiplier,
            c.alpha_multiplier,
        ];
        let off = [c.red_offset, c.green_offset, c.blue_offset, c.alpha_offset];
        if !c.advanced && mult[..3].iter().chain(off.iter()).all(Option::is_none) {
            return match c.alpha_multiplier {
                Some(a) => Effect::Alpha(a * 100.0),
                None => Effect::None,
            };
        }
        Effect::Advanced {
            percent: mult.map(|m| m.unwrap_or(1.0) * 100.0),
            offset: off.map(|o| o.unwrap_or(0.0)),
        }
    }

    /// The effect as Advanced's percentages (red, green, blue, alpha) and offsets: what Advanced
    /// starts from when a script sets one of them (brightness 30 gives 70% and +77 for each
    /// colour).
    pub fn terms(&self) -> ([f64; 4], [f64; 4]) {
        match self {
            Effect::None => ([100.0; 4], [0.0; 4]),
            Effect::Alpha(a) => ([100.0, 100.0, 100.0, *a], [0.0; 4]),
            Effect::Brightness(b) => {
                let k = 100.0 - b.abs();
                let off = if *b > 0.0 { b / 100.0 * 255.0 } else { 0.0 };
                ([k, k, k, 100.0], [off, off, off, 0.0])
            }
            Effect::Tint(col, p) => {
                let rgb = u32::from_str_radix(col.trim_start_matches('#'), 16).unwrap_or(0);
                let ch = |s: u32| f64::from((rgb >> s) & 0xFF) * p / 100.0;
                let k = 100.0 - p;
                ([k, k, k, 100.0], [ch(16), ch(8), ch(0), 0.0])
            }
            Effect::Advanced { percent, offset } => (*percent, *offset),
        }
    }

    /// The `<Color>` to save (`None`: no effect).
    pub fn color(&self) -> Option<ColorTransform> {
        let q256 = |p: f64| (p / 100.0 * 256.0).round() / 256.0;
        let mut c = ColorTransform::default();
        match self {
            Effect::None => return None,
            Effect::Alpha(p) => {
                if (*p - 100.0).abs() < 1e-9 {
                    return None;
                }
                c.alpha_multiplier = Some(q256(*p));
            }
            Effect::Brightness(b) => {
                let b = b.clamp(-100.0, 100.0) / 100.0;
                let saved = if b < 0.0 {
                    let m = ((1.0 + b) * 256.0 - 1e-9).ceil() / 256.0;
                    m - 1.0
                } else {
                    ((b * 255.0 - 1e-9).ceil()) / 255.0
                };
                // (All of it is 1.)
                let pct = if b.abs() == 1.0 {
                    b * 100.0
                } else {
                    (saved * 100.0 + if saved < 0.0 { 1e-9 } else { -1e-9 }).trunc()
                };
                if pct == 0.0 {
                    return None;
                }
                c.brightness = Some(pct / 100.0);
            }
            Effect::Tint(col, p) => {
                c.tint_multiplier = (*p != 0.0).then_some(p / 100.0);
                c.tint_color = Some(col.to_ascii_uppercase());
            }
            Effect::Advanced { percent, offset } => {
                let m = |p: f64| ((p - 100.0).abs() > 1e-9).then(|| q256(p));
                let o = |v: f64| (v != 0.0).then_some(v.round());
                c.red_multiplier = m(percent[0]);
                c.green_multiplier = m(percent[1]);
                c.blue_multiplier = m(percent[2]);
                c.alpha_multiplier = m(percent[3]);
                c.red_offset = o(offset[0]);
                c.green_offset = o(offset[1]);
                c.blue_offset = o(offset[2]);
                c.alpha_offset = o(offset[3]);
                if c == ColorTransform::default() {
                    return None;
                }
                c.advanced = true;
            }
        }
        Some(c)
    }
}

/// Sets the colour effect of the symbol instances at `paths` (others skipped).
pub fn set(doc: &Document, paths: &[ElementPath], e: &Effect) -> Result<Command, Error> {
    let mut cmds = Vec::new();
    for p in paths {
        let Some(PageElement::SymbolInstance(i)) = crate::element(doc, p) else {
            continue;
        };
        let mut i = i.clone();
        i.color = e.color().map(|c| ide_model::node::Wrapped::new("color", c));
        cmds.push(Command::Replace {
            path: p.clone(),
            element: Box::new(PageElement::SymbolInstance(i)),
        });
    }
    Ok(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_as_legacy() {
        let a = |p| Effect::Alpha(p).color().unwrap().alpha_multiplier.unwrap();
        assert_eq!((a(40.0), a(33.0)), (0.3984375, 0.328125));
        let b = |p| Effect::Brightness(p).color().unwrap().brightness.unwrap();
        assert_eq!((b(30.0), b(-45.0), b(-60.0)), (0.3, -0.44, -0.59));
        assert_eq!((b(100.0), b(-100.0)), (1.0, -1.0));
        let t = Effect::Tint("#0000ff".into(), 50.0).color().unwrap();
        assert_eq!(
            (t.tint_multiplier, t.tint_color.as_deref()),
            (Some(0.5), Some("#0000FF"))
        );
        let adv = Effect::Advanced {
            percent: [50.0, 100.0, 100.0, 80.0],
            offset: [0.0, 100.0, -20.0, 0.0],
        }
        .color()
        .unwrap();
        assert_eq!(adv.alpha_multiplier, Some(0.80078125));
        assert_eq!(
            (adv.green_offset, adv.blue_offset),
            (Some(100.0), Some(-20.0))
        );
        assert_eq!(Effect::of(Some(&adv)).color(), Some(adv));
        assert_eq!(Effect::None.color(), None);
    }
}
