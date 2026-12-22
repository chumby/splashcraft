//! The Swatches panel's colours (legacy 5.5's default palette, or a document's own lists), and
//! adding and removing swatches. Generated defaults: the most common lists in the corpus
//! (`swatchLists`, 252 solids in legacy 5.5's 21-column grid: greys, primaries, a black spacer
//! column, then 18 columns of web-safe colours; `extendedSwatchLists`, 7 gradients).

/// Legacy 5.5's default solid swatches, in its order (21 to a row).
pub const DEFAULT_SOLIDS: [&str; 252] = [
    "#000000", "#000000", "#000000", "#000000", "#003300", "#006600", "#009900", "#00CC00",
    "#00FF00", "#330000", "#333300", "#336600", "#339900", "#33CC00", "#33FF00", "#660000",
    "#663300", "#666600", "#669900", "#66CC00", "#66FF00", "#000000", "#333333", "#000000",
    "#000033", "#003333", "#006633", "#009933", "#00CC33", "#00FF33", "#330033", "#333333",
    "#336633", "#339933", "#33CC33", "#33FF33", "#660033", "#663333", "#666633", "#669933",
    "#66CC33", "#66FF33", "#000000", "#666666", "#000000", "#000066", "#003366", "#006666",
    "#009966", "#00CC66", "#00FF66", "#330066", "#333366", "#336666", "#339966", "#33CC66",
    "#33FF66", "#660066", "#663366", "#666666", "#669966", "#66CC66", "#66FF66", "#000000",
    "#999999", "#000000", "#000099", "#003399", "#006699", "#009999", "#00CC99", "#00FF99",
    "#330099", "#333399", "#336699", "#339999", "#33CC99", "#33FF99", "#660099", "#663399",
    "#666699", "#669999", "#66CC99", "#66FF99", "#000000", "#CCCCCC", "#000000", "#0000CC",
    "#0033CC", "#0066CC", "#0099CC", "#00CCCC", "#00FFCC", "#3300CC", "#3333CC", "#3366CC",
    "#3399CC", "#33CCCC", "#33FFCC", "#6600CC", "#6633CC", "#6666CC", "#6699CC", "#66CCCC",
    "#66FFCC", "#000000", "#FFFFFF", "#000000", "#0000FF", "#0033FF", "#0066FF", "#0099FF",
    "#00CCFF", "#00FFFF", "#3300FF", "#3333FF", "#3366FF", "#3399FF", "#33CCFF", "#33FFFF",
    "#6600FF", "#6633FF", "#6666FF", "#6699FF", "#66CCFF", "#66FFFF", "#000000", "#FF0000",
    "#000000", "#990000", "#993300", "#996600", "#999900", "#99CC00", "#99FF00", "#CC0000",
    "#CC3300", "#CC6600", "#CC9900", "#CCCC00", "#CCFF00", "#FF0000", "#FF3300", "#FF6600",
    "#FF9900", "#FFCC00", "#FFFF00", "#000000", "#00FF00", "#000000", "#990033", "#993333",
    "#996633", "#999933", "#99CC33", "#99FF33", "#CC0033", "#CC3333", "#CC6633", "#CC9933",
    "#CCCC33", "#CCFF33", "#FF0033", "#FF3333", "#FF6633", "#FF9933", "#FFCC33", "#FFFF33",
    "#000000", "#0000FF", "#000000", "#990066", "#993366", "#996666", "#999966", "#99CC66",
    "#99FF66", "#CC0066", "#CC3366", "#CC6666", "#CC9966", "#CCCC66", "#CCFF66", "#FF0066",
    "#FF3366", "#FF6666", "#FF9966", "#FFCC66", "#FFFF66", "#000000", "#FFFF00", "#000000",
    "#990099", "#993399", "#996699", "#999999", "#99CC99", "#99FF99", "#CC0099", "#CC3399",
    "#CC6699", "#CC9999", "#CCCC99", "#CCFF99", "#FF0099", "#FF3399", "#FF6699", "#FF9999",
    "#FFCC99", "#FFFF99", "#000000", "#00FFFF", "#000000", "#9900CC", "#9933CC", "#9966CC",
    "#9999CC", "#99CCCC", "#99FFCC", "#CC00CC", "#CC33CC", "#CC66CC", "#CC99CC", "#CCCCCC",
    "#CCFFCC", "#FF00CC", "#FF33CC", "#FF66CC", "#FF99CC", "#FFCCCC", "#FFFFCC", "#000000",
    "#FF00FF", "#000000", "#9900FF", "#9933FF", "#9966FF", "#9999FF", "#99CCFF", "#99FFFF",
    "#CC00FF", "#CC33FF", "#CC66FF", "#CC99FF", "#CCCCFF", "#CCFFFF", "#FF00FF", "#FF33FF",
    "#FF66FF", "#FF99FF", "#FFCCFF", "#FFFFFF",
];

/// A gradient swatch: radial?, stops (position, colour, alpha).
pub type GradientSwatch = (bool, &'static [(f64, &'static str, f64)]);

/// Legacy 5.5's default gradient swatches.
pub const DEFAULT_GRADIENTS: [GradientSwatch; 7] = [
    (false, &[(0.0, "#FFFFFF", 1.0), (1.0, "#000000", 1.0)]),
    (true, &[(0.0, "#FFFFFF", 1.0), (1.0, "#000000", 1.0)]),
    (true, &[(0.0, "#FF0000", 1.0), (1.0, "#000000", 1.0)]),
    (true, &[(0.0, "#00FF00", 1.0), (1.0, "#000000", 1.0)]),
    (true, &[(0.0, "#0000FF", 1.0), (1.0, "#000000", 1.0)]),
    (
        false,
        &[
            (0.0, "#0066FD", 1.0),
            (0.376470588235294, "#FFFFFF", 1.0),
            (0.47843137254902, "#FFFFFF", 1.0),
            (0.501960784313725, "#996600", 1.0),
            (0.666666666666667, "#FFCC00", 1.0),
            (1.0, "#FFFFFF", 1.0),
        ],
    ),
    (
        false,
        &[
            (0.0, "#FF0000", 1.0),
            (0.164705882352941, "#FFFF00", 1.0),
            (0.364705882352941, "#00FF00", 1.0),
            (0.498039215686275, "#00FFFF", 1.0),
            (0.666666666666667, "#0000FF", 1.0),
            (0.831372549019608, "#FF00FF", 1.0),
            (1.0, "#FF0000", 1.0),
        ],
    ),
];

use ide_geom::xfl::GradientPaint;
use ide_model::Document;
use ide_xfl::xml::{Element, Node};

use crate::Command;

/// The swatches a document offers: solid colours (`#RRGGBB`, alpha) and gradients.
#[derive(Debug, Clone, PartialEq)]
pub struct Swatches {
    pub solids: Vec<(String, f64)>,
    pub gradients: Vec<GradientPaint>,
}

/// Legacy 5.5's default palette.
pub fn defaults() -> Swatches {
    Swatches {
        solids: DEFAULT_SOLIDS
            .iter()
            .map(|c| ((*c).to_owned(), 1.0))
            .collect(),
        gradients: DEFAULT_GRADIENTS
            .iter()
            .map(|(radial, stops)| GradientPaint {
                radial: *radial,
                stops: stops
                    .iter()
                    .map(|(p, c, a)| (*p, (*c).to_owned(), *a))
                    .collect(),
                ..Default::default()
            })
            .collect(),
    }
}

/// The document's own swatch list `name` (`swatchLists`, `extendedSwatchLists`) and its
/// position among `DOMDocument`'s children.
fn child<'a>(doc: &'a Document, name: &str) -> Option<(usize, &'a Element)> {
    doc.dom.extra.children.iter().find_map(|(i, n)| match n {
        Node::Element(e) if e.name == name => Some((*i, e)),
        _ => None,
    })
}

fn attr<'a>(e: &'a Element, k: &str) -> Option<&'a str> {
    e.attrs
        .iter()
        .find(|(n, _)| n == k)
        .map(|(_, v)| v.as_str())
}

/// The items of a swatch list element (`<swatchList><swatches>…`).
fn items(e: &Element) -> impl Iterator<Item = &Element> {
    fn elems(e: &Element) -> impl Iterator<Item = &Element> {
        e.children.iter().filter_map(|n| match n {
            Node::Element(c) => Some(c),
            _ => None,
        })
    }
    elems(e)
        .filter(|c| c.name == "swatchList")
        .flat_map(elems)
        .filter(|c| c.name == "swatches")
        .flat_map(elems)
}

/// The document's swatches: its own lists where it has them, legacy 5.5's defaults otherwise.
pub fn of(doc: &Document) -> Swatches {
    let d = defaults();
    let solids = child(doc, "swatchLists").map_or(d.solids, |(_, e)| {
        items(e)
            .filter(|c| c.name == "SolidSwatchItem")
            .map(|c| {
                (
                    attr(c, "color").unwrap_or("#000000").to_ascii_uppercase(),
                    attr(c, "alpha").and_then(|a| a.parse().ok()).unwrap_or(1.0),
                )
            })
            .collect()
    });
    let gradients = child(doc, "extendedSwatchLists").map_or(d.gradients, |(_, e)| {
        items(e)
            .filter_map(|c| {
                let radial = match c.name.as_str() {
                    "LinearGradientSwatchItem" => false,
                    "RadialGradientSwatchItem" => true,
                    _ => return None,
                };
                let stops = c
                    .children
                    .iter()
                    .filter_map(|n| match n {
                        Node::Element(g) if g.name == "GradientEntry" => Some((
                            attr(g, "ratio").and_then(|v| v.parse().ok()).unwrap_or(0.0),
                            attr(g, "color").unwrap_or("#000000").to_ascii_uppercase(),
                            attr(g, "alpha").and_then(|v| v.parse().ok()).unwrap_or(1.0),
                        )),
                        _ => None,
                    })
                    .collect();
                Some(GradientPaint {
                    radial,
                    stops,
                    ..Default::default()
                })
            })
            .collect()
    });
    Swatches { solids, gradients }
}

/// Hue, saturation and lightness as stored with a solid swatch (0–240 scales).
pub type Hsl = (u32, u32, u32);

/// A solid swatch: colour, alpha and, when known, the hue, saturation and lightness legacy 5.5
/// stored with it (from the document or a colour set). Legacy 5.5's values differ from [`hsl`]'s
/// for a few colours, and Sort by Color orders by them, so they are kept.
type Kept = (String, f64, Option<Hsl>);

/// The document's solids with their stored HSL (legacy 5.5's defaults: none stored).
fn solids_kept(doc: &Document) -> Vec<Kept> {
    match child(doc, "swatchLists") {
        Some((_, e)) => items(e)
            .filter(|c| c.name == "SolidSwatchItem")
            .map(|c| {
                let n = |k: &str| attr(c, k).and_then(|v| v.parse().ok()).unwrap_or(0);
                (
                    attr(c, "color").unwrap_or("#000000").to_ascii_uppercase(),
                    attr(c, "alpha").and_then(|a| a.parse().ok()).unwrap_or(1.0),
                    Some((n("hue"), n("saturation"), n("brightness"))),
                )
            })
            .collect(),
        None => DEFAULT_SOLIDS
            .iter()
            .map(|c| ((*c).to_owned(), 1.0, None))
            .collect(),
    }
}

/// The document's solids' stored HSL, in order (none for legacy 5.5's defaults).
pub fn solid_hsl(doc: &Document) -> Vec<Option<Hsl>> {
    solids_kept(doc).into_iter().map(|k| k.2).collect()
}

/// A colour's hue, saturation and lightness as legacy 5.5 stores them with a swatch (0–240 scales,
/// saturation at most 239; all 252 default swatches agree).
pub fn hsl(color: &str) -> (u32, u32, u32) {
    let v = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
    let (r, g, b) = (
        f64::from((v >> 16) & 255) / 255.0,
        f64::from((v >> 8) & 255) / 255.0,
        f64::from(v & 255) / 255.0,
    );
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    let (h, s) = if mx == mn {
        (0.0, 0.0)
    } else {
        let d = mx - mn;
        let s = if l > 0.5 {
            d / (2.0 - mx - mn)
        } else {
            d / (mx + mn)
        };
        let h = if mx == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if mx == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h / 6.0, s)
    };
    let q = |v: f64| v.round_ties_even() as u32;
    (
        q(h * 240.0) % 240,
        q(s * 240.0).min(239),
        q(l * 240.0).min(240),
    )
}

/// A number as legacy 5.5 writes it: up to 15 significant digits.
fn num(v: f64) -> String {
    let q: f64 = format!("{v:.14e}").parse().unwrap_or(v);
    q.to_string()
}

fn el(name: &str, attrs: Vec<(&str, String)>, children: Vec<Element>) -> Element {
    let mut e = Element::new(name);
    e.attrs = attrs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    e.children = children.into_iter().map(Node::Element).collect();
    e
}

fn list(name: &str, items: Vec<Element>) -> Element {
    el(
        name,
        vec![],
        vec![el(
            "swatchList",
            vec![],
            vec![el("swatches", vec![], items)],
        )],
    )
}

fn solids_element(solids: &[(String, f64)]) -> Element {
    let kept: Vec<Kept> = solids.iter().map(|(c, a)| (c.clone(), *a, None)).collect();
    kept_element(&kept)
}

fn kept_element(solids: &[Kept]) -> Element {
    let items = solids
        .iter()
        .map(|(c, a, stored)| {
            let (h, s, l) = stored.unwrap_or_else(|| hsl(c));
            let mut at = Vec::new();
            if !c.eq_ignore_ascii_case("#000000") {
                at.push(("color", c.to_ascii_uppercase()));
            }
            if *a < 1.0 {
                at.push(("alpha", num(*a)));
            }
            for (k, v) in [("hue", h), ("saturation", s), ("brightness", l)] {
                if v != 0 {
                    at.push((k, v.to_string()));
                }
            }
            el("SolidSwatchItem", at, vec![])
        })
        .collect();
    list("swatchLists", items)
}

fn gradients_element(gradients: &[GradientPaint]) -> Element {
    let items = gradients
        .iter()
        .map(|g| {
            let entries = g
                .stops
                .iter()
                .map(|(p, c, a)| {
                    let mut at = Vec::new();
                    if !c.eq_ignore_ascii_case("#000000") {
                        at.push(("color", c.to_ascii_uppercase()));
                    }
                    if *a < 1.0 {
                        at.push(("alpha", num(*a)));
                    }
                    at.push(("ratio", num((p.clamp(0.0, 1.0) * 255.0).round() / 255.0)));
                    el("GradientEntry", at, vec![])
                })
                .collect();
            let kind = if g.radial {
                "RadialGradientSwatchItem"
            } else {
                "LinearGradientSwatchItem"
            };
            el(kind, vec![], entries)
        })
        .collect();
    list("extendedSwatchLists", items)
}

/// Sets the document's list `name` to `e`, where it was (or at the end, solids before
/// gradients).
fn set(doc: &Document, name: &str, e: Element) -> Command {
    let at = child(doc, name).map_or_else(
        || {
            let last = doc.dom.extra.children.iter().map(|(i, _)| *i).max();
            last.map_or(1000, |l| l.max(1000)) + if name == "swatchLists" { 1 } else { 2 }
        },
        |(i, _)| i,
    );
    Command::SetDocumentChild {
        name: name.to_owned(),
        child: Some((at, e)),
    }
}

/// Swatches panel ▸ Replace Colors / Load Default Colors / Clear Colors: the document's swatches
/// become `sw` (its own lists, written even when they equal legacy 5.5's defaults).
pub fn replace(doc: &Document, sw: &Swatches) -> Command {
    replace_with_hsl(doc, sw, &[])
}

/// [`replace`], with the solids' stored HSL where known (a colour set's: `hsl[i]` for
/// solid `i`).
pub fn replace_with_hsl(doc: &Document, sw: &Swatches, hsl: &[Option<Hsl>]) -> Command {
    Command::Batch(vec![
        set(doc, "swatchLists", kept_element(&with_hsl(sw, hsl))),
        set(doc, "extendedSwatchLists", gradients_element(&sw.gradients)),
    ])
}

fn with_hsl(sw: &Swatches, hsl: &[Option<Hsl>]) -> Vec<Kept> {
    sw.solids
        .iter()
        .enumerate()
        .map(|(i, (c, a))| (c.clone(), *a, hsl.get(i).copied().flatten()))
        .collect()
}

/// The document's solids set to `colors` (opaque); its gradients kept.
pub fn replace_solids(doc: &Document, colors: &[&str]) -> Command {
    let solids: Vec<(String, f64)> = colors.iter().map(|c| ((*c).to_owned(), 1.0)).collect();
    set(doc, "swatchLists", solids_element(&solids))
}

/// Swatches panel ▸ Add Colors: `sw`'s solids and gradients after the document's own (its
/// solids' stored HSL kept).
pub fn add(doc: &Document, sw: &Swatches) -> Command {
    add_with_hsl(doc, sw, &[])
}

/// [`add`], with the added solids' stored HSL where known.
pub fn add_with_hsl(doc: &Document, sw: &Swatches, hsl: &[Option<Hsl>]) -> Command {
    let mut solids = solids_kept(doc);
    solids.extend(with_hsl(sw, hsl));
    let mut gradients = of(doc).gradients;
    gradients.extend(sw.gradients.iter().cloned());
    Command::Batch(vec![
        set(doc, "swatchLists", kept_element(&solids)),
        set(doc, "extendedSwatchLists", gradients_element(&gradients)),
    ])
}

/// Adds a solid swatch at the end of the document's solids (writing legacy 5.5's defaults first if
/// the document has no list of its own).
pub fn add_solid(doc: &Document, color: &str, alpha: f64) -> Command {
    let mut s = solids_kept(doc);
    s.push((color.to_ascii_uppercase(), alpha, None));
    set(doc, "swatchLists", kept_element(&s))
}

/// Adds a gradient swatch.
pub fn add_gradient(doc: &Document, g: &GradientPaint) -> Command {
    let mut gs = of(doc).gradients;
    gs.push(g.clone());
    set(doc, "extendedSwatchLists", gradients_element(&gs))
}

/// Removes solid (or gradient) swatch `index`.
pub fn remove(doc: &Document, gradient: bool, index: usize) -> Option<Command> {
    let sw = of(doc);
    if gradient {
        let mut gs = sw.gradients;
        (index < gs.len()).then(|| {
            gs.remove(index);
            set(doc, "extendedSwatchLists", gradients_element(&gs))
        })
    } else {
        let mut s = solids_kept(doc);
        (index < s.len()).then(|| {
            s.remove(index);
            set(doc, "swatchLists", kept_element(&s))
        })
    }
}

/// Swatches panel ▸ Duplicate Swatch: a copy of solid (or gradient) swatch `index` at the end of
/// its list, as legacy 5.5 puts it (the copy is then selected).
pub fn duplicate(doc: &Document, gradient: bool, index: usize) -> Option<Command> {
    let sw = of(doc);
    if gradient {
        let mut gs = sw.gradients;
        let g = gs.get(index)?.clone();
        gs.push(g);
        Some(set(doc, "extendedSwatchLists", gradients_element(&gs)))
    } else {
        let mut s = solids_kept(doc);
        let c = s.get(index)?.clone();
        s.push(c);
        Some(set(doc, "swatchLists", kept_element(&s)))
    }
}

/// Swatches panel ▸ Web 216: legacy 5.5's default palette (its 216 web-safe colours with its greys
/// and primaries, and its gradients). Legacy 5.5 then keeps no lists of the document's own (probe
/// 2026-11-10), so they are removed.
pub fn web216(doc: &Document) -> Option<Command> {
    let cmds: Vec<Command> = ["swatchLists", "extendedSwatchLists"]
        .into_iter()
        .filter(|n| child(doc, n).is_some())
        .map(|n| Command::SetDocumentChild {
            name: n.to_owned(),
            child: None,
        })
        .collect();
    (!cmds.is_empty()).then_some(Command::Batch(cmds))
}

/// Swatches panel ▸ Sort by Color: the solids by hue (as stored with a swatch), then by lightness,
/// greys (no saturation) last by lightness; gradients stay as they are. Legacy 5.5's own order
/// (on 255 colours) agrees but for 4 colours that tie on hue and lightness, which it
/// orders some other way.
pub fn sort_by_color(doc: &Document) -> Command {
    let mut s = solids_kept(doc);
    let key = |(c, _, stored): &Kept| {
        let (h, sat, _) = stored.unwrap_or_else(|| hsl(c));
        let v = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
        let ch = [(v >> 16) & 255, (v >> 8) & 255, v & 255];
        let light = ch.iter().max().unwrap_or(&0) + ch.iter().min().unwrap_or(&0);
        (sat == 0, if sat == 0 { 0 } else { h }, light)
    };
    s.sort_by_key(key);
    set(doc, "swatchLists", kept_element(&s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_as_legacy_stores_it() {
        assert_eq!(hsl("#003300"), (80, 239, 24));
        assert_eq!(hsl("#339933"), (80, 120, 96));
        assert_eq!(hsl("#FFFFFF"), (0, 0, 240));
        assert_eq!(hsl("#000000"), (0, 0, 0));
    }

    #[test]
    fn adding_writes_the_lists_and_undo_removes_them() {
        let mut d = Document::new_blank("t");
        let before = crate::tests_support::dom_bytes(&d);
        assert_eq!(of(&d), defaults());
        let mut h = crate::History::default();
        let c = add_solid(&d, "#123456", 1.0);
        h.run(&mut d, "Add Swatch", c).unwrap();
        let s = of(&d);
        assert_eq!(s.solids.len(), 253);
        assert_eq!(s.solids[252], ("#123456".to_owned(), 1.0));
        let xml = String::from_utf8(crate::tests_support::dom_bytes(&d)).unwrap();
        assert!(
            xml.contains(
                r##"<SolidSwatchItem color="#003300" hue="80" saturation="239" brightness="24"/>"##
            ),
            "{xml}"
        );
        assert!(
            xml.contains(r##"<SolidSwatchItem color="#123456""##),
            "{xml}"
        );
        let g = GradientPaint::two(true, "#FF0000", "#00FF00");
        let c = add_gradient(&d, &g);
        h.run(&mut d, "Add Swatch", c).unwrap();
        assert_eq!(of(&d).gradients.len(), 8);
        let xml = String::from_utf8(crate::tests_support::dom_bytes(&d)).unwrap();
        assert!(
            xml.contains(r##"<GradientEntry color="#FFFFFF" ratio="0.376470588235294"/>"##),
            "{xml}"
        );
        let c = remove(&d, false, 0).unwrap();
        h.run(&mut d, "Delete Swatch", c).unwrap();
        for _ in 0..3 {
            h.undo(&mut d).unwrap();
        }
        assert_eq!(crate::tests_support::dom_bytes(&d), before);
    }

    /// Duplicate Swatch appends; Web 216 drops the document's own lists; Sort by Color by
    /// hue then lightness, greys last.
    #[test]
    fn duplicate_web216_sort() {
        let mut doc = Document::new_blank("t");
        let run = |doc: &mut Document, c: Command| {
            crate::apply(doc, &c).unwrap();
        };
        let c = duplicate(&doc, false, 1).unwrap();
        run(&mut doc, c);
        let sw = of(&doc);
        assert_eq!(sw.solids.len(), DEFAULT_SOLIDS.len() + 1);
        assert_eq!(sw.solids.last(), sw.solids.get(1));
        let c = duplicate(&doc, true, 6).unwrap();
        run(&mut doc, c);
        assert_eq!(of(&doc).gradients.len(), 8);
        assert!(duplicate(&doc, true, 99).is_none());
        let c = web216(&doc).unwrap();
        run(&mut doc, c);
        assert_eq!(of(&doc), defaults());
        assert!(child(&doc, "swatchLists").is_none());
        assert!(web216(&doc).is_none());
        let picked = [
            "#FFFFFF", "#0000FF", "#800000", "#000000", "#FF0000", "#00FF00", "#808080",
        ];
        let c = crate::swatches::replace_solids(&doc, &picked);
        run(&mut doc, c);
        let c = sort_by_color(&doc);
        run(&mut doc, c);
        let order: Vec<String> = of(&doc).solids.into_iter().map(|c| c.0).collect();
        assert_eq!(
            order,
            [
                "#800000", "#FF0000", "#00FF00", "#0000FF", "#000000", "#808080", "#FFFFFF"
            ]
        );
    }
}
