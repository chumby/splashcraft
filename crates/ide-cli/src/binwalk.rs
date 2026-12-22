//! `splashcraft-cli binwalk`: read every scene and symbol stream of the binary FLAs strictly
//! (`ide_flabin::pic`) and count the streams read to their last byte, with the reasons the
//! others stop (as `tools/flabin/corpus.py` does for the prototype).

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::corpus;

pub fn run(paths: Vec<PathBuf>, examples: usize) -> Result<(), String> {
    let docs = corpus::find_docs(&corpus::roots_or_default(paths));
    let (mut files, mut whole, mut ok, mut failed) = (0usize, 0usize, 0usize, 0usize);
    let (mut contents_ok, mut ready, mut loaded, mut clean) = (0usize, 0usize, 0usize, 0usize);
    let mut contents_reasons: BTreeMap<String, usize> = BTreeMap::new();
    let mut reasons: BTreeMap<String, (usize, String)> = BTreeMap::new();
    // (class, schema) → (instances, library number names a symbol, names its own symbol).
    let mut libs: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for d in docs {
        let corpus::Doc::File(p) = d else { continue };
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        if !ide_flabin::is_ole(&bytes) {
            continue;
        }
        let Ok(c) = ide_flabin::read_streams(&bytes) else {
            continue;
        };
        files += 1;
        let mut all = true;
        let contents = c
            .streams
            .iter()
            .find(|s| s.path == "Contents")
            .map(|s| ide_flabin::contents::read(&s.data));
        let c_ok = match &contents {
            Some(Ok(_)) => {
                contents_ok += 1;
                true
            }
            Some(Err(e)) => {
                *contents_reasons.entry(normalize(&e.reason)).or_default() += 1;
                false
            }
            None => false,
        };
        for s in &c.streams {
            if !is_timeline_stream(&s.path) {
                continue;
            }
            match ide_flabin::pic::read_stream(&s.data) {
                Ok(node) => {
                    ok += 1;
                    // Only the timelines the library lists (files keep deleted symbols'
                    // streams, whose instances name symbols long gone).
                    if let Some(Ok(ct)) = &contents
                        && ct
                            .scenes
                            .iter()
                            .chain(&ct.symbols)
                            .any(|y| y.stream == s.path)
                    {
                        let own = ct.symbols.iter().find(|y| y.stream == s.path).map(|y| y.id);
                        let mut out = Vec::new();
                        instances(&node, &mut out);
                        for i in out {
                            let e = libs
                                .entry(format!("{:?} schema {}", i.class, i.symbol_schema))
                                .or_default();
                            e.0 += 1;
                            if i.library
                                .is_some_and(|l| ct.symbols.iter().any(|y| y.id == l))
                            {
                                e.1 += 1;
                            }
                            if i.library.is_some() && i.library == own {
                                e.2 += 1;
                            }
                        }
                    }
                }
                Err(e) => {
                    failed += 1;
                    all = false;
                    let key = format!(
                        "{} in {}",
                        normalize(&e.reason),
                        e.inside
                            .iter()
                            .rev()
                            .take(3)
                            .rev()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("/")
                    );
                    let ent = reasons.entry(key).or_insert((0, String::new()));
                    ent.0 += 1;
                    if ent.1.is_empty() {
                        ent.1 = format!("{} | {}", p.display(), s.path);
                    }
                }
            }
        }
        let name = p
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        if let Ok(cv) = ide_flabin::xfl::convert(&bytes, &name)
            && ide_model::Document::load(&cv.files).is_ok()
        {
            loaded += 1;
            if cv.notes.is_empty() {
                clean += 1;
            }
        }
        if all {
            whole += 1;
            if c_ok {
                ready += 1;
            }
        }
    }
    println!(
        "{files} binary FLAs, {whole} read whole; streams: {ok} read exactly, {failed} stopped"
    );
    println!("Contents read: {contents_ok}; files with Contents and every stream read: {ready}");
    println!("converted and loaded: {loaded} ({clean} with nothing left out)");
    for (k, (n, found, own)) in &libs {
        println!("{n:7} instances, {k}: library names a symbol {found}, its own symbol {own}");
    }
    let mut cl: Vec<_> = contents_reasons.into_iter().collect();
    cl.sort_by_key(|e| std::cmp::Reverse(e.1));
    for (k, n) in cl.into_iter().take(6) {
        println!("{n:7} Contents: {k}");
    }
    let mut list: Vec<_> = reasons.into_iter().collect();
    list.sort_by_key(|e| std::cmp::Reverse(e.1.0));
    for (k, (n, ex)) in list.into_iter().take(examples) {
        println!("{n:7} {k}\n        e.g. {ex}");
    }
    Ok(())
}

/// `P 1 …`, `S 2 …`, `Page 1`, `Symbol 2`.
fn is_timeline_stream(path: &str) -> bool {
    ["P ", "S ", "Page ", "Symbol "]
        .iter()
        .any(|p| path.starts_with(p))
}

/// Numbers in a reason replaced by N, so reasons group.
fn normalize(s: &str) -> String {
    let mut out = String::new();
    let mut in_num = false;
    for c in s.chars() {
        if c.is_ascii_hexdigit() && (in_num || c.is_ascii_digit()) {
            if !in_num {
                out.push('N');
            }
            in_num = true;
        } else {
            in_num = false;
            out.push(c);
        }
    }
    out
}

fn instances<'a>(n: &'a ide_flabin::pic::Node, out: &mut Vec<&'a ide_flabin::pic::Instance>) {
    use ide_flabin::pic::Node;
    let children = match n {
        Node::Page(p) => &p.obj.children,
        Node::Layer(l) => &l.obj.children,
        Node::Frame(f) => &f.shape.obj.children,
        Node::Shape(s) => &s.obj.children,
        Node::Instance(i) => {
            out.push(i);
            return;
        }
        _ => return,
    };
    for c in children {
        instances(c, out);
    }
}
