//! `splashcraft-cli tree`: print what a frame of a document holds (layers, elements, nested symbols).

use ide_model::{Document, PageElement, Timeline};
use std::collections::HashMap;
use std::path::Path;

pub fn run(path: &Path, frame: u32, depth: usize, records: bool) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    let doc = Document::load(&x).map_err(|e| e.to_string())?;
    let syms: HashMap<&str, _> = doc
        .symbols
        .values()
        .filter_map(|s| Some((s.item.name.as_deref()?, &s.item)))
        .collect();
    for scene in doc.scenes() {
        println!(
            "scene {:?} ({} frames)",
            scene.name.as_deref().unwrap_or(""),
            scene.frame_count()
        );
        timeline(scene, frame, 1, depth, records, &syms);
    }
    Ok(())
}

fn timeline(
    tl: &Timeline,
    frame: u32,
    ind: usize,
    depth: usize,
    records: bool,
    syms: &HashMap<&str, &ide_model::SymbolItem>,
) {
    let pad = "  ".repeat(ind);
    for layer in tl.layers.iter().flat_map(|l| l.iter()) {
        let f = layer.frames.iter().flat_map(|l| l.iter()).find(|f| {
            let i = f.index.unwrap_or(0);
            i <= frame && frame < i + f.duration()
        });
        println!(
            "{pad}layer {:?} type={} visible={} {}",
            layer.name.as_deref().unwrap_or(""),
            layer.layer_type.as_deref().unwrap_or("normal"),
            layer.visible.unwrap_or(true),
            match f {
                Some(f) => format!("keyframe {} +{}", f.index.unwrap_or(0), f.duration()),
                None => "(no frame)".into(),
            }
        );
        let Some(f) = f else { continue };
        for e in f.elements.iter().flat_map(|l| l.iter()) {
            element(e, ind + 1, depth, records, syms);
        }
    }
}

fn element(
    e: &PageElement,
    ind: usize,
    depth: usize,
    records: bool,
    syms: &HashMap<&str, &ide_model::SymbolItem>,
) {
    let pad = "  ".repeat(ind);
    match e {
        PageElement::Shape(s) => {
            println!(
                "{pad}shape: {} fills, {} strokes, {} edges{}",
                s.fills.iter().flat_map(|l| l.iter()).count(),
                s.strokes.iter().flat_map(|l| l.iter()).count(),
                s.edges.iter().flat_map(|l| l.iter()).count(),
                if s.is_drawing_object == Some(true) {
                    " (object)"
                } else {
                    ""
                }
            );
            if records {
                let d = ide_render::shape::define_shape(s, &mut |_| None);
                crate::swfdump::print_shape(&d, &format!("{pad}  "), true);
            }
        }
        PageElement::Group(g) => {
            println!("{pad}group");
            for m in g.members.iter().flat_map(|l| l.iter()) {
                element(m, ind + 1, depth, records, syms);
            }
        }
        PageElement::SymbolInstance(i) => {
            let name = i.library_item_name.as_deref().unwrap_or("");
            let sym = syms.get(name);
            println!(
                "{pad}instance {:?} of {name:?} ({}){}",
                i.name.as_deref().unwrap_or(""),
                i.symbol_type
                    .as_deref()
                    .or(sym.map(|s| s.symbol_type()))
                    .unwrap_or("?"),
                if sym.is_none() { " MISSING" } else { "" }
            );
            if ind < depth
                && let Some(tl) = sym.and_then(|s| s.timeline())
            {
                timeline(tl, 0, ind + 1, depth, records, syms);
            }
        }
        PageElement::BitmapInstance(b) => {
            println!(
                "{pad}bitmap {:?}",
                b.library_item_name.as_deref().unwrap_or("")
            )
        }
        PageElement::Video(v) => println!(
            "{pad}video {:?}",
            v.library_item_name.as_deref().unwrap_or("")
        ),
        PageElement::Text(_) => println!("{pad}text"),
        PageElement::Primitive(_) => println!("{pad}primitive"),
    }
}
