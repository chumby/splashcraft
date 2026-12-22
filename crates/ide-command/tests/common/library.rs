//! Shared by `ide-command`'s and `ide-jsfl`'s library tests: legacy 5.5 cases in `data/library.txt`
//! and what of a document is compared with legacy 5.5's.

#![allow(dead_code)]

use ide_model::{Document, List, PageElement, TimelineRef, XmlNode};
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
    for chunk in include_str!("../data/library.txt").split("@@ ").skip(1) {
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

pub fn attrs(x: &ide_xfl::xml::Element) -> String {
    x.attrs
        .iter()
        .filter(|(k, _)| {
            // Times and IDs; selection; and the 3D centre legacy 5.5 adds to a movie clip instance
            // the second time it saves the document.
            !matches!(
                k.as_str(),
                "itemID" | "lastModified" | "selected" | "centerPoint3DX" | "centerPoint3DY"
            ) && !k.starts_with("xmlns")
        })
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn summary(doc: &Document) -> String {
    let mut s = String::new();
    for f in doc.dom.folders.iter().flat_map(List::iter) {
        s += &format!("folder {}\n", attrs(&f.to_xml()));
    }
    for i in doc.dom.symbols.iter().flat_map(List::iter) {
        s += &format!("include {}\n", attrs(&i.to_xml()));
    }
    for (path, f) in &doc.symbols {
        let tl = f
            .item
            .timeline()
            .and_then(|t| t.name.clone())
            .unwrap_or_default();
        s += &format!("file {path}: {} timeline={tl}\n", attrs(&f.item.to_xml()));
    }
    let tl = doc.timeline(&TimelineRef::Scene(0)).unwrap();
    for l in tl.layers.iter().flat_map(List::iter) {
        for fr in l.frames.iter().flat_map(List::iter) {
            for e in fr.elements.iter().flat_map(List::iter) {
                match e {
                    PageElement::SymbolInstance(i) => {
                        s += &format!("instance {}\n", attrs(&i.to_xml()));
                        let m = i.matrix.as_ref().and_then(|w| w.get()).map(|m| m.values());
                        let tp = i
                            .transformation_point
                            .as_ref()
                            .and_then(|w| w.get())
                            .map(|p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
                        s += &format!("  {m:?} {tp:?}\n");
                    }
                    other => s += &format!("element {}\n", other.to_xml().name),
                }
            }
        }
    }
    s
}
