//! Shared by `ide-command`'s and `ide-jsfl`'s text tests: legacy 5.5 cases in `data/text.txt` and
//! the runs compared with legacy 5.5's.

#![allow(dead_code)]

use ide_model::{Document, List, PageElement, TimelineRef, XmlNode};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn cases() -> BTreeMap<String, (Vec<Value>, String, String)> {
    let mut out: BTreeMap<String, (Vec<Value>, String, String)> = BTreeMap::new();
    for chunk in include_str!("../data/text.txt").split("@@ ").skip(1) {
        let (head, body) = chunk.split_once('\n').unwrap();
        let mut w = head.splitn(3, ' ');
        let (name, tag, rest) = (w.next().unwrap(), w.next().unwrap(), w.next().unwrap());
        let e = out.entry(name.to_owned()).or_default();
        match tag {
            "ops" => e.0 = serde_json::from_str(rest).unwrap(),
            "pre" => e.1 = body.trim_end().to_owned(),
            _ => e.2 = body.trim_end().to_owned(),
        }
    }
    out
}

pub fn field(xml: &str) -> ide_model::Text {
    let x =
        ide_xfl::XflFiles::from_files([("DOMDocument.xml".to_owned(), xml.as_bytes().to_vec())]);
    let doc = Document::load(&x).unwrap();
    let tl = doc.timeline(&TimelineRef::Scene(0)).unwrap();
    for l in tl.layers.iter().flat_map(List::iter) {
        for f in l.frames.iter().flat_map(List::iter) {
            for e in f.elements.iter().flat_map(List::iter) {
                if let PageElement::Text(t) = e {
                    return t.clone();
                }
            }
        }
    }
    panic!("no text")
}

/// The runs as written: characters and the attributes element.
pub fn runs(t: &ide_model::Text) -> Vec<String> {
    t.text_runs
        .iter()
        .flat_map(List::iter)
        .map(|r| {
            let a = r
                .text_attrs
                .as_ref()
                .and_then(|w| w.get())
                .unwrap()
                .to_xml();
            let attrs: Vec<String> = a.attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!(
                "{:?} {}",
                r.characters.as_ref().map_or("", |c| c.text.as_str()),
                attrs.join(" ")
            )
        })
        .collect()
}
