//! `splashcraft-cli text-metrics`: one JSON line per text element (where it is, its font, size,
//! line spacing, line count, the font's vertical metrics and its stored height), for working out
//! how legacy 5.5 computes text heights.

use ide_model::{Document, PageElement, Timeline};
use ide_render::fonts::FontDb;
use ide_render::text;
use serde_json::json;
use std::path::Path;

pub fn run(path: &Path) -> Result<(), String> {
    let fonts = crate::render::load_fonts(&crate::render::default_font_dirs());
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    let doc = Document::load(&x).map_err(|e| e.to_string())?;
    for s in doc.scenes() {
        visit(&doc, s, s.name.as_deref().unwrap_or(""), &fonts);
    }
    for s in doc.symbols.values() {
        if let Some(tl) = s.item.timeline() {
            visit(&doc, tl, s.item.name.as_deref().unwrap_or(""), &fonts);
        }
    }
    Ok(())
}

fn visit(_doc: &Document, tl: &Timeline, name: &str, fonts: &FontDb) {
    for (li, l) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
        for (ki, f) in l.frames.iter().flat_map(|f| f.iter()).enumerate() {
            for (ei, e) in f.elements.iter().flat_map(|e| e.iter()).enumerate() {
                let PageElement::Text(t) = e else { continue };
                let lay = text::layout(t, fonts, text::Platform::Windows);
                let a = t
                    .text_runs
                    .iter()
                    .flat_map(|r| r.iter())
                    .next()
                    .and_then(|r| r.text_attrs.as_ref()?.get().cloned())
                    .unwrap_or_default();
                let face = lay.faces.first();
                let m = face.and_then(|f| f.face()).map(|f| {
                    let u = f64::from(f.units_per_em());
                    let os2 = f.tables().os2;
                    json!({
                        "upem": u,
                        "hhea": [f.ascender(), f.descender(), f.line_gap()],
                        "win": os2.map(|o| [o.windows_ascender(), o.windows_descender()]),
                        "typo": os2.map(|o| [o.typographic_ascender(), o.typographic_descender(), o.typographic_line_gap()]),
                    })
                });
                println!(
                    "{}",
                    json!({
                        "timeline": name, "layer": li, "keyframe": ki, "element": ei,
                        "kind": t.kind, "face": a.face, "found": face.map(|f| f.postscript.clone()),
                        "missing": lay.missing, "size": a.size.unwrap_or(12.0),
                        "lineSpacing": a.line_spacing.unwrap_or(2.0),
                        "lines": lay.lines.len(), "autoExpand": t.auto_expand, "lineType": t.line_type,
                        "height": t.height, "width": t.width, "metrics": m,
                        "chars": t.text_runs.iter().flat_map(|r| r.iter()).map(|r| r.characters.as_ref().map(|c| c.text.clone()).unwrap_or_default()).collect::<String>(),
                    })
                );
            }
        }
    }
}
