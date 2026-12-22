//! Fonts the FLAs under a folder use, and which font folders have them:
//! `cargo run --release -p ide-cli --example corpus_fonts -- FLA_DIR OUT.tsv NAME=FONT_DIR[:FONT_DIR…]…`
//! Writes one line per font: name, documents, styles used, then for each NAME its face and file.
//! A font found nowhere under a NAME has `-` there.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::print_stderr)]
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ide_model::{Document, List, PageElement};
use ide_render::fonts::FontDb;

/// Bold and italic, as the text asks for them.
type Styles = BTreeSet<(bool, bool)>;
type Uses = BTreeMap<String, Styles>;

fn files(d: &Path, out: &mut Vec<PathBuf>) {
    let mut v: Vec<_> = (std::fs::read_dir(d).into_iter().flatten().flatten())
        .map(|e| e.path())
        .collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            files(&p, out)
        } else {
            out.push(p)
        }
    }
}

fn walk(list: &List<PageElement>, out: &mut Uses) {
    for e in list.iter() {
        match e {
            PageElement::Text(t) => {
                for r in t.text_runs.iter().flat_map(List::iter) {
                    let a = r.text_attrs.as_ref().and_then(|w| w.get());
                    let face = a
                        .and_then(|a| a.face.clone())
                        .unwrap_or_else(|| "Times New Roman".into());
                    let s = a.map_or((false, false), |a| {
                        (a.bold == Some(true), a.italic == Some(true))
                    });
                    out.entry(face).or_default().insert(s);
                }
            }
            PageElement::Group(g) => {
                if let Some(m) = &g.members {
                    walk(m, out)
                }
            }
            _ => {}
        }
    }
}

fn uses(doc: &Document) -> Uses {
    let mut out = Uses::new();
    for f in doc.dom.fonts.iter().flat_map(List::iter) {
        if let Some(n) = &f.font {
            out.entry(n.clone()).or_default().insert((false, false));
        }
    }
    for tl in doc
        .scenes()
        .chain(doc.symbols.values().filter_map(|s| s.item.timeline()))
    {
        for f in tl
            .layers
            .iter()
            .flat_map(List::iter)
            .flat_map(|l| l.frames.iter().flat_map(List::iter))
        {
            if let Some(els) = &f.elements {
                walk(els, &mut out)
            }
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut all = Vec::new();
    files(Path::new(&args[0]), &mut all);
    all.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")));
    let found: Mutex<BTreeMap<String, (usize, Styles)>> = Mutex::default();
    let (next, ok, bad) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        Mutex::new(Vec::new()),
    );
    std::panic::set_hook(Box::new(|_| {}));
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some(p) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let r = std::panic::catch_unwind(|| -> Result<Uses, String> {
                        let b = std::fs::read(p).map_err(|e| e.to_string())?;
                        let x = if ide_flabin::is_ole(&b) {
                            ide_flabin::xfl::convert(&b, "doc.fla")
                                .map_err(|e| e.to_string())?
                                .files
                        } else if ide_xfl::is_zip(&b) {
                            ide_xfl::XflFiles::from_zip(&b).map_err(|e| e.to_string())?
                        } else {
                            return Err("not an FLA".into());
                        };
                        let doc = Document::load(&x).map_err(|e| e.to_string())?;
                        Ok(uses(&doc))
                    });
                    match r {
                        Ok(Ok(u)) => {
                            ok.fetch_add(1, Ordering::Relaxed);
                            let mut f = found.lock().unwrap();
                            for (n, st) in u {
                                let e = f.entry(n).or_default();
                                e.0 += 1;
                                e.1.extend(st);
                            }
                        }
                        Ok(Err(e)) => bad.lock().unwrap().push(format!("{}: {e}", p.display())),
                        Err(_) => bad.lock().unwrap().push(format!("{}: panic", p.display())),
                    }
                }
            });
        }
    });
    let places: Vec<_> = args[2..]
        .iter()
        .map(|a| {
            let (name, dirs) = a.split_once('=').unwrap();
            let (mut db, mut at) = (FontDb::new(), HashMap::new());
            for d in dirs.split(':') {
                let mut v = Vec::new();
                files(Path::new(d), &mut v);
                for p in v {
                    let ext = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if !matches!(
                        ext.as_str(),
                        "ttf" | "otf" | "ttc" | "otc" | "dfont" | "rsrc"
                    ) {
                        continue;
                    }
                    let Ok(b) = std::fs::read(&p) else { continue };
                    let mut one = FontDb::new();
                    one.add(b.clone());
                    for fam in one.families() {
                        for f in one.styles(&fam) {
                            at.entry(f.postscript.clone()).or_insert_with(|| p.clone());
                        }
                    }
                    let q = p.clone();
                    db.add_lazy(b, std::sync::Arc::new(move || std::fs::read(&q).ok()));
                }
            }
            (name, db, at)
        })
        .collect();
    let mut out = String::new();
    for (n, (docs, st)) in found.lock().unwrap().iter() {
        let style = |&(b, i): &(bool, bool)| match (b, i) {
            (false, false) => "plain",
            (true, false) => "bold",
            (false, true) => "italic",
            _ => "bold-italic",
        };
        out += &format!(
            "{n}\t{docs}\t{}",
            st.iter().map(style).collect::<Vec<_>>().join(",")
        );
        for (_, db, at) in &places {
            let mut v: Vec<String> = Vec::new();
            for &(b, i) in st {
                if let Some(f) = db.find(n, b, i) {
                    let path = at
                        .get(&f.postscript)
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    let e = format!("{}|{path}", f.postscript);
                    if !v.contains(&e) {
                        v.push(e)
                    }
                }
            }
            out += &format!(
                "\t{}",
                if v.is_empty() {
                    "-".into()
                } else {
                    v.join(";")
                }
            );
        }
        out.push('\n');
    }
    std::fs::write(&args[1], out).unwrap();
    let bad = bad.lock().unwrap();
    println!(
        "{} files, {} read, {} not",
        all.len(),
        ok.load(Ordering::Relaxed),
        bad.len()
    );
    for b in bad.iter() {
        println!("  {b}");
    }
}
