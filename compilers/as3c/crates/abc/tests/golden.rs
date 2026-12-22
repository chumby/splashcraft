//! Golden tests: every `tests/golden/*.abc` must round-trip byte for byte, and its decode dump
//! and Printer output must equal what ASC produced (`tools/regen_abc_golden.py`).

use std::path::Path;

fn exception_class(line: &str) -> String {
    match line.strip_prefix("X ") {
        Some(_) => line.split(':').next().unwrap_or(line).to_string(),
        None => line.to_string(),
    }
}

fn normalize(text: &str) -> String {
    text.lines().map(|l| exception_class(l) + "\n").collect()
}

#[test]
fn golden() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).collect();
    files.retain(|p| p.extension().is_some_and(|x| x == "abc"));
    files.sort();
    assert!(files.len() > 10);
    let mut failures = Vec::new();
    for f in &files {
        let bytes = std::fs::read(f).unwrap();
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let abc = match as3c_abc::read(&bytes) {
            Ok(a) => a,
            Err(e) => {
                failures.push(format!("{name}: read: {e}"));
                continue;
            }
        };
        if as3c_abc::write(&abc) != bytes {
            failures.push(format!("{name}: does not round-trip"));
        }
        for b in &abc.bodies {
            if let Ok(instrs) = as3c_abc::op::decode(&b.code)
                && as3c_abc::op::encode(&instrs) != b.code
            {
                failures.push(format!("{name}: code of method {} does not re-encode", b.method));
            }
        }
        let expect = std::fs::read_to_string(f.with_extension("decoder")).unwrap();
        if normalize(&as3c_abc::dump::dump(&abc)) != expect {
            failures.push(format!("{name}: decoder dump differs"));
        }
        let (mut text, err) = as3c_abc::printer::print(&abc);
        if let Some(e) = err {
            text.push_str(&format!("X {e}\n"));
        }
        let expect = std::fs::read_to_string(f.with_extension("printer")).unwrap();
        if normalize(&text) != expect {
            failures.push(format!("{name}: printer output differs"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn unpaired_surrogates_encode_as_question_marks() {
    // ASC writes strings with String.getBytes("UTF8"): see golden/src/strings.as, whose
    // "x\uD800y" and "x?y" share one constant pool entry in asc_strings.abc.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let abc = as3c_abc::read(&std::fs::read(dir.join("asc_strings.abc")).unwrap()).unwrap();
    let n = abc.cpool.strings.iter().filter(|s| s.as_slice() == b"x?y").count();
    assert_eq!(n, 1);
    assert!(abc.cpool.strings.iter().any(|s| s.as_slice() == "?\u{1F600}".as_bytes()));
    let units: Vec<u16> = "x\u{0}y".encode_utf16().map(|u| if u == 0 { 0xD800 } else { u }).collect();
    assert_eq!(as3c_abc::java::encode_utf8(&units), b"x?y");
}
