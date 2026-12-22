//! `splashcraft-cli text-check`: compare `ide-render`'s text layout with the `DefineText` records
//! legacy 5.5 published in each document's sibling SWF.
//!
//! DefineText holds glyph indices, not characters, so each static text element is paired
//! with the SWF text of the same glyph count whose advances are closest. Reported: how many
//! advances match exactly, and line-start x and baseline y differences (twips).

use crate::corpus::{self, Doc};
use crate::swfrec;
use ide_model::{Document, PageElement, Timeline};
use ide_render::fonts::FontDb;
use ide_render::text;
use std::path::{Path, PathBuf};

/// One line of laid-out text: start x, baseline y, advances.
type Lines = Vec<(i32, i32, Vec<i32>)>;

pub fn run(roots: &[PathBuf], show: usize) -> Result<(), String> {
    let fonts = crate::render::load_fonts(&crate::render::default_font_dirs());
    let (mut texts, mut paired, mut no_font) = (0, 0, 0);
    let (mut adv_ok, mut adv_all) = (0usize, 0usize);
    let (mut y_ok, mut x_ok, mut lines_all) = (0usize, 0usize, 0usize);
    let (mut first_ok, mut first_all) = (0usize, 0usize);
    let mut samples = Vec::new();
    for doc in corpus::find_docs(roots) {
        let Some(swf) = corpus::sibling_swf(&doc) else {
            continue;
        };
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(model) = x.and_then(|x| Document::load(&x).ok()) else {
            continue;
        };
        let ours = our_texts(&model, &fonts);
        let theirs = swf_texts(&swf);
        texts += ours.len();
        let mut used = vec![false; theirs.len()];
        for (name, chars, o, missing) in &ours {
            if *missing {
                no_font += 1;
                continue;
            }
            let best = theirs
                .iter()
                .enumerate()
                .filter(|(i, (c, _))| !used[*i] && c == chars)
                .min_by_key(|(_, (_, t))| distance(o, t))
                .map(|(i, (_, t))| (i, t));
            let Some((i, t)) = best else { continue };
            used[i] = true;
            paired += 1;
            let oa: Vec<i32> = o.iter().flat_map(|l| l.2.iter().copied()).collect();
            let ta: Vec<i32> = t.iter().flat_map(|l| l.2.iter().copied()).collect();
            adv_all += oa.len();
            adv_ok += oa.iter().zip(&ta).filter(|(a, b)| a == b).count();
            let mut bad = Vec::new();
            for (k, (ol, tl)) in o.iter().zip(t.iter()).enumerate() {
                lines_all += 1;
                if k == 0 {
                    first_all += 1;
                    first_ok += usize::from(ol.1 == tl.1);
                }
                if ol.1 == tl.1 {
                    y_ok += 1;
                } else {
                    bad.push(format!("line {k} y {} vs {}", ol.1, tl.1));
                }
                if ol.0 == tl.0 {
                    x_ok += 1;
                } else {
                    bad.push(format!("line {k} x {} vs {}", ol.0, tl.0));
                }
            }
            if oa != ta {
                let k = oa.iter().zip(&ta).position(|(a, b)| a != b).unwrap_or(0);
                bad.push(format!("advance {k}: {} vs {}", oa[k], ta[k]));
            }
            if !bad.is_empty() && samples.len() < show {
                samples.push(format!(
                    "{} {name}: {}",
                    doc.path().display(),
                    bad.join("; ")
                ));
            }
        }
    }
    println!(
        "{texts} static texts ({no_font} in missing fonts, skipped), {paired} paired with a DefineText; advances exact {adv_ok}/{adv_all}; \
         line baselines exact {y_ok}/{lines_all} (first lines {first_ok}/{first_all}), line starts exact {x_ok}/{lines_all}"
    );
    for s in samples {
        println!("  {s}");
    }
    Ok(())
}

fn distance(a: &Lines, b: &Lines) -> i64 {
    let x: Vec<i32> = a.iter().flat_map(|l| l.2.iter().copied()).collect();
    let y: Vec<i32> = b.iter().flat_map(|l| l.2.iter().copied()).collect();
    x.iter()
        .zip(&y)
        .map(|(p, q)| i64::from((p - q).abs()))
        .sum::<i64>()
        + a.iter()
            .zip(b)
            .map(|(p, q)| i64::from((p.1 - q.1).abs() + (p.0 - q.0).abs()))
            .sum::<i64>()
}

/// Every static text element in the document, laid out: a label, its characters (spaces
/// and line breaks removed), its lines.
fn our_texts(doc: &Document, fonts: &FontDb) -> Vec<(String, String, Lines, bool)> {
    let mut out = Vec::new();
    let platform = text::Platform::Windows;
    let mut visit = |tl: &Timeline, label: &str| {
        for layer in tl.layers.iter().flat_map(|l| l.iter()) {
            for f in layer.frames.iter().flat_map(|l| l.iter()) {
                for e in f.elements.iter().flat_map(|l| l.iter()) {
                    collect(e, fonts, platform, label, &mut out);
                }
            }
        }
    };
    for s in doc.scenes() {
        visit(s, s.name.as_deref().unwrap_or("scene"));
    }
    for s in doc.symbols.values() {
        if let Some(tl) = s.item.timeline() {
            visit(tl, s.item.name.as_deref().unwrap_or("symbol"));
        }
    }
    out
}

fn collect(
    e: &PageElement,
    fonts: &FontDb,
    platform: text::Platform,
    label: &str,
    out: &mut Vec<(String, String, Lines, bool)>,
) {
    match e {
        PageElement::Text(t) if t.kind == "DOMStaticText" => {
            let lay = text::layout(t, fonts, platform);
            let mut lines: Lines = Vec::new();
            for g in lay.glyphs.iter().filter(|g| g.ch != '\n') {
                match lines.last_mut() {
                    Some(l) if l.1 == g.y && l.0 + l.2.iter().sum::<i32>() == g.x => {
                        l.2.push(g.advance)
                    }
                    _ => lines.push((g.x, g.y, vec![g.advance])),
                }
            }
            let shown: String = lay.glyphs.iter().map(|g| g.ch).take(24).collect();
            let chars: String = lay
                .glyphs
                .iter()
                .map(|g| g.ch)
                .filter(|c| !c.is_whitespace())
                .collect();
            let missing = !lay.missing.is_empty();
            let a = t
                .text_runs
                .iter()
                .flat_map(|l| l.iter())
                .next()
                .and_then(|r| r.text_attrs.as_ref()?.get().cloned())
                .unwrap_or_default();
            let used = lay.faces.first().map_or("", |f| f.postscript.as_str());
            let size = a.size.unwrap_or(12.0);
            let metrics = lay
                .faces
                .first()
                .and_then(|f| f.face())
                .map_or(String::new(), |f| {
                    let (wa, _) = text::ascent_descent(&f, text::Platform::Windows);
                    let u = f64::from(f.units_per_em());
                    format!(
                        " win {:.3} hhea {:.3}",
                        wa * size / u,
                        f64::from(f.ascender()) * size / u
                    )
                });
            let label = format!(
                "{label} {shown:?} [{} as {used} {}px{}{}{metrics}]",
                a.face.as_deref().unwrap_or("?"),
                size,
                a.alignment
                    .as_deref()
                    .map_or(String::new(), |v| format!(" {v}")),
                a.line_spacing.map_or(String::new(), |v| format!(" ls {v}"))
            );
            out.push((label, chars, lines, missing));
        }
        PageElement::Group(g) => {
            for m in g.members.iter().flat_map(|l| l.iter()) {
                collect(m, fonts, platform, label, out);
            }
        }
        _ => {}
    }
}

/// Every DefineText in the SWF: its characters (spaces removed) and its lines (records
/// with an x or y start a line).
fn swf_texts(path: &Path) -> Vec<(String, Lines)> {
    let Ok(buf) = swfrec::read(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut fonts = std::collections::HashMap::new();
    walk(&swfrec::tags(&buf), &mut fonts, &mut out);
    out
}

fn walk(
    tags: &[swf::Tag<'_>],
    fonts: &mut std::collections::HashMap<u16, Vec<char>>,
    out: &mut Vec<(String, Lines)>,
) {
    for tag in tags {
        match tag {
            swf::Tag::DefineSprite(s) => walk(&s.tags, fonts, out),
            // The characters of a DefineFont2/3's glyphs (its code table).
            swf::Tag::DefineFont2(f) => {
                let codes = f
                    .glyphs
                    .iter()
                    .map(|g| char::from_u32(u32::from(g.code)).unwrap_or('?'))
                    .collect();
                fonts.insert(f.id, codes);
            }
            swf::Tag::DefineText(t) | swf::Tag::DefineText2(t) => {
                let mut lines: Lines = Vec::new();
                let mut chars = String::new();
                let mut font = 0u16;
                let (mut x, mut y) = (0i32, 0i32);
                for r in &t.records {
                    if let Some(f) = r.font_id {
                        font = f;
                    }
                    for g in &r.glyphs {
                        let c = fonts
                            .get(&font)
                            .and_then(|c| c.get(g.index as usize))
                            .copied()
                            .unwrap_or('?');
                        if !c.is_whitespace() {
                            chars.push(c);
                        }
                    }
                    let new_line = r.x_offset.is_some() || r.y_offset.is_some() || lines.is_empty();
                    if let Some(v) = r.x_offset {
                        x = v.get();
                    }
                    if let Some(v) = r.y_offset {
                        y = v.get();
                    }
                    let adv: Vec<i32> = r.glyphs.iter().map(|g| g.advance).collect();
                    if new_line {
                        lines.push((x, y, Vec::new()));
                    }
                    if let Some(l) = lines.last_mut() {
                        l.2.extend(&adv);
                    }
                    x += adv.iter().sum::<i32>();
                }
                // Text matrices place the records; fold the translation in.
                for l in &mut lines {
                    l.0 += t.matrix.tx.get();
                    l.1 += t.matrix.ty.get();
                }
                out.push((chars, lines));
            }
            _ => {}
        }
    }
}
