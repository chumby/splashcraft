//! Shared by `ide-command`'s and `ide-jsfl`'s timeline tests: legacy 5.5 cases in `data/frames.txt`
//! and what of a document is compared with legacy 5.5's.

#![allow(dead_code)]

use ide_model::{Document, Layer, List, PageElement, TimelineRef, XmlNode};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Files = BTreeMap<String, String>;

pub struct Case {
    pub ops: Vec<Value>,
    pub pre: Files,
    pub post: Files,
}

pub fn cases() -> BTreeMap<String, Case> {
    let mut out: BTreeMap<String, Case> = BTreeMap::new();
    for chunk in include_str!("../data/frames.txt").split("@@ ").skip(1) {
        let (head, body) = chunk.split_once('\n').unwrap();
        let mut w = head.splitn(3, ' ');
        let (name, tag, rest) = (w.next().unwrap(), w.next().unwrap(), w.next().unwrap());
        let e = out.entry(name.to_owned()).or_insert_with(|| Case {
            ops: Vec::new(),
            pre: Files::new(),
            post: Files::new(),
        });
        match tag {
            "ops" => e.ops = serde_json::from_str(rest).unwrap(),
            "pre" => drop(e.pre.insert(rest.to_owned(), body.trim_end().to_owned())),
            _ => drop(e.post.insert(rest.to_owned(), body.trim_end().to_owned())),
        }
    }
    out
}

pub fn load(files: &Files) -> Document {
    let x = ide_xfl::XflFiles::from_files(
        files
            .iter()
            .map(|(k, v)| (k.clone(), v.as_bytes().to_vec())),
    );
    Document::load(&x).unwrap()
}

pub fn layers(doc: &Document) -> Vec<Layer> {
    let tl = doc.timeline(&TimelineRef::Scene(0)).unwrap();
    tl.layers.iter().flat_map(List::iter).cloned().collect()
}

fn element(e: &PageElement) -> String {
    let (kind, m, extra) = match e {
        PageElement::Shape(s) => (
            if s.is_drawing_object == Some(true) {
                "object"
            } else if s.is_floating == Some(true) {
                "floating"
            } else {
                "shape"
            },
            &s.matrix,
            String::new(),
        ),
        PageElement::SymbolInstance(s) => (
            "instance",
            &s.matrix,
            format!(
                " {} {} {}",
                s.library_item_name.as_deref().unwrap_or(""),
                s.symbol_type.as_deref().unwrap_or(""),
                s.loop_mode.as_deref().unwrap_or("")
            ),
        ),
        _ => return "other".into(),
    };
    let m = m
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
    format!("{kind}{extra} {m:?}")
}

/// Everything compared, as text.
pub fn summary(doc: &Document) -> String {
    let mut s = String::new();
    for l in layers(doc) {
        let x = l.to_xml();
        let attrs: Vec<String> = x.attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
        s += &format!("layer {}\n", attrs.join(" "));
        for f in l.frames.iter().flat_map(List::iter) {
            let x = f.to_xml();
            let attrs: Vec<String> = x.attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
            s += &format!("  frame {} script={:?}\n", attrs.join(" "), f.script());
            for e in f.elements.iter().flat_map(List::iter) {
                s += &format!("    {}\n", element(e));
            }
        }
    }
    for (path, sym) in &doc.symbols {
        s += &format!("symbol {path} {:?}\n", sym.item.symbol_type);
        let tl = sym.item.timeline().unwrap();
        for l in tl.layers.iter().flat_map(List::iter) {
            for f in l.frames.iter().flat_map(List::iter) {
                for e in f.elements.iter().flat_map(List::iter) {
                    s += &format!("    {}\n", element(e));
                }
            }
        }
    }
    s
}
