//! Round trip over movies: every action block disassembled and assembled again must give its
//! bytes back; every ABC block too with the pool listed, and without it the same text again.
//!
//! cargo run --release -p ide-asm --example roundtrip -- DIR_OR_FILE...

use ide_asm::{avm1, avm2};
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Count {
    files: usize,
    bad_files: usize,
    a1: usize,
    a1_bad: usize,
    a2: usize,
    a2_bad: usize,
    a2_text_bad: usize,
    parts: usize,
    parts_bad: usize,
    movies: usize,
    movies_bad: usize,
    shown: usize,
}

fn walk(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        let Ok(rd) = std::fs::read_dir(p) else { return };
        let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        v.sort();
        for e in v {
            walk(&e, out);
        }
    } else if let Some(e) = p.extension().and_then(|e| e.to_str())
        && ["swf", "swc", "abc"].contains(&e.to_ascii_lowercase().as_str())
    {
        out.push(p.to_path_buf());
    }
}

fn blocks<'a>(tags: &[swf::Tag<'a>], a1: &mut Vec<&'a [u8]>, a2: &mut Vec<&'a [u8]>) {
    for t in tags {
        match t {
            swf::Tag::DefineSprite(s) => blocks(&s.tags, a1, a2),
            swf::Tag::DoAction(d) => a1.push(d),
            swf::Tag::DoInitAction { action_data, .. } => a1.push(action_data),
            swf::Tag::DefineButton(b) | swf::Tag::DefineButton2(b) => {
                a1.extend(b.actions.iter().map(|a| a.action_data));
            }
            swf::Tag::PlaceObject(p) => {
                if let Some(c) = &p.clip_actions {
                    a1.extend(c.records.iter().map(|r| r.action_data));
                }
            }
            swf::Tag::DoAbc(d) => a2.push(d),
            swf::Tag::DoAbc2(d) => a2.push(d.data),
            _ => {}
        }
    }
}

fn check_abc(data: &[u8], c: &mut Count, path: &Path) {
    let Ok(f) = as3c_abc::read(data) else { return };
    c.a2 += 1;
    let pool = avm2::Options {
        pool: true,
        strip_debug: false,
    };
    let t = avm2::disassemble(&f, "", pool, None);
    let ok = match avm2::assemble(&t) {
        Ok(b) => b.len() == 1 && as3c_abc::write(&b[0].abc) == data,
        Err(e) => {
            if c.shown < 10 {
                c.shown += 1;
                eprintln!("{}: avm2 assemble: {e}", path.display());
            }
            false
        }
    };
    if !ok {
        c.a2_bad += 1;
        if c.shown < 10 {
            c.shown += 1;
            eprintln!("{}: avm2 bytes differ", path.display());
            let _ = std::fs::write("/tmp/claude-1000/s/741280818271/scratchpad/bad.avm2", &t);
        }
    }
    // Each of the first scripts as a part, assembled onto the block: the same block.
    for k in 0..f.scripts.len().min(3) {
        c.parts += 1;
        let t = avm2::disassemble_scripts(&f, "", Default::default(), None, &[k]);
        let back = avm2::assemble_onto(&t, &mut |_, _| Some(f.clone()));
        if !matches!(&back, Ok(b) if b.len() == 1 && as3c_abc::write(&b[0].abc) == data) {
            c.parts_bad += 1;
            if c.shown < 10 {
                c.shown += 1;
                eprintln!(
                    "{}: script {k} as a part differs ({:?})",
                    path.display(),
                    back.err()
                );
                let _ = std::fs::write(
                    "/tmp/claude-1000/s/741280818271/scratchpad/badpart.avm2",
                    &t,
                );
            }
        }
    }
    let plain = avm2::Options::default();
    let t = avm2::disassemble(&f, "", plain, None);
    let again = avm2::assemble(&t).map(|b| avm2::disassemble(&b[0].abc, "", plain, None));
    if again.as_deref() != Ok(t.as_str()) {
        c.a2_text_bad += 1;
        if c.shown < 10 {
            c.shown += 1;
            eprintln!("{}: avm2 text differs without the pool", path.display());
            let _ = std::fs::write("/tmp/claude-1000/s/741280818271/scratchpad/bad1.avm2", &t);
            if let Ok(a) = again {
                let _ = std::fs::write("/tmp/claude-1000/s/741280818271/scratchpad/bad2.avm2", a);
            }
        }
    }
}

fn file(p: &Path, c: &mut Count) {
    let Ok(mut bytes) = std::fs::read(p) else {
        return;
    };
    c.files += 1;
    if bytes.starts_with(b"PK") {
        match as3c::swc::Zip::open(&bytes).and_then(|z| z.read("library.swf")) {
            Ok(s) => bytes = s,
            Err(_) => return,
        }
    }
    if !matches!(bytes.get(..3), Some(b"FWS" | b"CWS" | b"ZWS")) {
        check_abc(&bytes, c, p);
        return;
    }
    let Ok(buf) = swf::decompress_swf(&bytes[..]) else {
        c.bad_files += 1;
        return;
    };
    let Ok(m) = swf::parse_swf(&buf) else {
        c.bad_files += 1;
        return;
    };
    let (mut a1, mut a2) = (Vec::new(), Vec::new());
    blocks(&m.tags, &mut a1, &mut a2);
    for d in a1 {
        c.a1 += 1;
        let t = format!(
            ".actions\n{}.end\n",
            avm1::disassemble(d, &Default::default())
        );
        let ok = match avm1::assemble(&t) {
            Ok(b) => b.len() == 1 && b[0].bytes == d,
            Err(e) => {
                if c.shown < 10 {
                    eprintln!("{}: avm1 assemble: {e}", p.display());
                }
                false
            }
        };
        if !ok {
            c.a1_bad += 1;
            if c.shown < 10 {
                c.shown += 1;
                eprintln!("{}: avm1 bytes differ", p.display());
                let _ = std::fs::write("/tmp/claude-1000/s/741280818271/scratchpad/bad.avm1", &t);
            }
        }
    }
    for d in a2 {
        check_abc(d, c, p);
    }
    // The whole movie too: disassembled (pools listed) and assembled into itself, the same
    // movie (uncompressed: compression may differ).
    let opts = ide_asm::swf::Options {
        abc: avm2::Options {
            pool: true,
            strip_debug: false,
        },
        ..Default::default()
    };
    match ide_asm::disassemble(&bytes, &opts) {
        Err(e) => eprintln!("{}: {e}", p.display()),
        Ok(d) => {
            c.movies += 1;
            let back = ide_asm::assemble(d.kind, &d.text, Some(&bytes));
            let plain = |b: &[u8]| swf::decompress_swf(b).ok().map(|s| s.data);
            let same = match &back {
                Ok(m) => plain(m).is_some() && plain(m) == plain(&bytes),
                Err(_) => false,
            };
            if !same {
                c.movies_bad += 1;
                if c.shown < 10 {
                    c.shown += 1;
                    eprintln!(
                        "{}: the movie assembled into itself differs ({:?})",
                        p.display(),
                        back.err()
                    );
                    let _ = std::fs::write(
                        format!(
                            "/tmp/claude-1000/s/741280818271/scratchpad/badmovie.{}",
                            d.kind.extension()
                        ),
                        &d.text,
                    );
                }
            }
        }
    }
}

fn main() {
    let mut paths = Vec::new();
    for a in std::env::args().skip(1) {
        walk(Path::new(&a), &mut paths);
    }
    let mut c = Count::default();
    for p in &paths {
        file(p, &mut c);
    }
    println!(
        "{} files ({} unreadable); AVM1 blocks {} ({} differ); ABC blocks {} ({} differ byte-wise, {} differ as text without the pool); scripts as parts {} ({} differ); movies into themselves {} ({} differ)",
        c.files,
        c.bad_files,
        c.a1,
        c.a1_bad,
        c.a2,
        c.a2_bad,
        c.a2_text_bad,
        c.parts,
        c.parts_bad,
        c.movies,
        c.movies_bad
    );
}
