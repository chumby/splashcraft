//! Tabulates binary layer records' `mode` byte against names and parent references across
//! FLA files under the given folders (development aid).
use std::collections::BTreeMap;

use ide_flabin::pic::{self, Node};

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("fla")) {
            out.push(p);
        }
    }
}

fn main() {
    let mut files = Vec::new();
    for a in std::env::args().skip(1) {
        walk(std::path::Path::new(&a), &mut files);
    }
    let mut count: BTreeMap<(u8, &'static str), usize> = BTreeMap::new();
    let mut names: BTreeMap<u8, BTreeMap<String, usize>> = BTreeMap::new();
    for f in files {
        let Ok(b) = std::fs::read(&f) else { continue };
        let Ok(c) = ide_flabin::read_streams(&b) else {
            continue;
        };
        for s in &c.streams {
            let Ok(Node::Page(p)) = pic::read_stream(&s.data) else {
                continue;
            };
            for n in &p.obj.children {
                let Node::Layer(l) = n else { continue };
                let parent = match l.parent.as_deref() {
                    None => "no parent",
                    Some(Node::Ref(_)) => "parent ref",
                    Some(Node::Layer(_)) => "parent layer",
                    Some(_) => "parent other",
                };
                *count.entry((l.mode, parent)).or_default() += 1;
                let key = l.name.to_lowercase();
                let key = if key.contains("mask") {
                    "*mask*".to_string()
                } else if key.contains("guide") {
                    "*guide*".to_string()
                } else if key.contains("folder") {
                    "*folder*".to_string()
                } else {
                    "other".to_string()
                };
                *names.entry(l.mode).or_default().entry(key).or_default() += 1;
            }
        }
    }
    for ((m, p), n) in &count {
        println!("mode {m:3} {p:13} {n}");
    }
    for (m, ns) in &names {
        println!("mode {m}: {ns:?}");
    }
}
