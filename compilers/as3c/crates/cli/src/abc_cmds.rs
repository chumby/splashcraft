//! ABC commands: dumps, the decode dump compared with ASC's, the round-trip check.

use std::io::{BufRead, Write};

/// Every ABC block in a file: an `.abc` is one block, a SWF has its DoABC tags, a SWC the
/// blocks of each library SWF. (name, bytes).
pub fn abc_blocks(path: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if path.ends_with(".abc") {
        return Ok(vec![(String::new(), data)]);
    }
    if path.ends_with(".swc") {
        let swc = as3c::swc::read_swc(&data).map_err(|e| e.to_string())?;
        return Ok(swc.libraries.into_iter().flat_map(|l| l.abc).map(|b| (b.name, b.abc)).collect());
    }
    let swf = as3c::swf::parse(&data).map_err(|e| e.to_string())?;
    Ok(swf.abc_blocks().into_iter().map(|b| (b.name, b.abc)).collect())
}

fn esc_name(s: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    as3c_abc::java::esc(&u)
}

/// Same output as the Java harness's ABC dump (ASC's `Decoder`).
pub fn abc_legacy() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let f = line.trim();
        if f.is_empty() {
            continue;
        }
        let blocks = match abc_blocks(f) {
            Ok(b) => b,
            Err(e) => {
                let _ = writeln!(out, "F\t{f}\t{e}");
                continue;
            }
        };
        for (n, (name, bytes)) in blocks.iter().enumerate() {
            let _ = writeln!(out, "B\t{f}#{n}\t{}", esc_name(name));
            match as3c_abc::read(bytes) {
                Ok(abc) => {
                    let _ = out.write_all(as3c_abc::dump::dump(&abc).as_bytes());
                }
                Err(e) => {
                    let _ = writeln!(out, "X {e}");
                }
            }
            let _ = writeln!(out, "D");
        }
    }
}

/// Same output as the Java harness's `Printer` dump (identity hashes as `@#`).
pub fn printer_legacy() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let f = line.trim();
        if f.is_empty() {
            continue;
        }
        let Ok(blocks) = abc_blocks(f) else { continue };
        for (n, (_, bytes)) in blocks.iter().enumerate() {
            let _ = writeln!(out, "B\t{f}#{n}");
            match as3c_abc::read(bytes) {
                Ok(abc) => {
                    let (text, err) = as3c_abc::printer::print(&abc);
                    let _ = out.write_all(text.as_bytes());
                    if let Some(e) = err {
                        let _ = writeln!(out, "X {e}");
                    }
                }
                Err(e) => {
                    let _ = writeln!(out, "X {e}");
                }
            }
            let _ = writeln!(out, "D");
        }
    }
}

/// Read and write back every ABC block; print one line per block that does not round-trip.
pub fn abc_roundtrip() {
    let stdin = std::io::stdin();
    let (mut blocks_ok, mut bad, mut unreadable) = (0usize, 0usize, 0usize);
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let f = line.trim();
        if f.is_empty() {
            continue;
        }
        let Ok(blocks) = abc_blocks(f) else { continue };
        for (n, (_, bytes)) in blocks.iter().enumerate() {
            match as3c_abc::read(bytes) {
                Ok(abc) => {
                    let back = as3c_abc::write(&abc);
                    if back == *bytes {
                        blocks_ok += 1;
                    } else {
                        bad += 1;
                        let at = back.iter().zip(bytes.iter()).position(|(a, b)| a != b).unwrap_or(back.len().min(bytes.len()));
                        println!("DIFF\t{f}#{n}\tlen {} -> {}\tfirst difference at {at}", bytes.len(), back.len());
                    }
                }
                Err(e) => {
                    unreadable += 1;
                    println!("READ\t{f}#{n}\t{e}");
                }
            }
        }
    }
    println!("blocks: {blocks_ok} identical, {bad} different, {unreadable} unreadable");
}

/// Same output as the Java harness's merge (legacy 5.5's compiler): each stdin line is one
/// merge (ABC file paths separated by tabs); prints `OK 1 <base64>` or `UNCHANGED`.
/// AS3C_DEBUG=true keeps
/// debug information.
pub fn merge_legacy() {
    let debug = std::env::var("AS3C_DEBUG").is_ok_and(|v| v == "true");
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.is_empty() {
            continue;
        }
        let files: Vec<Vec<u8>> = line.split('\t').map(|f| std::fs::read(f).unwrap_or_default()).collect();
        let blocks: Vec<&[u8]> = files.iter().map(|b| b.as_slice()).collect();
        match as3c_abc::merge::merge(&blocks, debug) {
            Some(abc) => println!("OK 1 {}", crate::batch_cmds::base64(&abc)),
            None => println!("UNCHANGED"),
        }
    }
}

/// Same output as the Java harness's number formatting.
pub fn java_fmt_legacy() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if let Some(h) = line.strip_prefix("u ") {
            let h = h.trim();
            let bytes: Vec<u8> = (0..h.len() / 2).filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()).collect();
            let s: String = as3c_abc::java::decode_utf8(&bytes).iter().map(|u| format!("{u:04x}")).collect();
            let _ = writeln!(out, "{s}");
        } else if let Some(h) = line.strip_prefix("d ") {
            let bits = u64::from_str_radix(h.trim(), 16).unwrap_or(0);
            let _ = writeln!(out, "{}", as3c_abc::java::double_to_string(f64::from_bits(bits)));
        }
    }
}

pub fn dump_abc(args: &[String]) {
    let mut mode = "printer";
    let mut files = Vec::new();
    for a in args {
        match a.as_str() {
            "--printer" => mode = "printer",
            "--decoder" => mode = "decoder",
            _ => files.push(a.clone()),
        }
    }
    let mut status = 0;
    for f in &files {
        let blocks = match abc_blocks(f) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{f}: {e}");
                status = 1;
                continue;
            }
        };
        for (_, bytes) in &blocks {
            let abc = match as3c_abc::read(bytes) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("{f}: {e}");
                    status = 1;
                    continue;
                }
            };
            if mode == "printer" {
                let (text, err) = as3c_abc::printer::print(&abc);
                print!("{text}");
                if let Some(e) = err {
                    eprintln!("{f}: {e}");
                    status = 1;
                }
            } else {
                print!("{}", as3c_abc::dump::dump(&abc));
            }
        }
    }
    std::process::exit(status);
}

/// `api-dump [--all] FILE...`: the public API of the files' ABC blocks together
/// (`as3c_abc::api`); `--all` adds internal and private names.
pub fn api_dump(args: &[String]) {
    let mut files = Vec::new();
    let all = args.iter().any(|a| a == "--all");
    for f in args.iter().filter(|a| *a != "--all") {
        match abc_blocks(f) {
            Ok(blocks) => {
                for (_, bytes) in &blocks {
                    match as3c_abc::read(bytes) {
                        Ok(a) => files.push(a),
                        Err(e) => eprintln!("{f}: {e}"),
                    }
                }
            }
            Err(e) => {
                eprintln!("{f}: {e}");
                std::process::exit(1);
            }
        }
    }
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for l in as3c_abc::api::api_lines_with(&files, all) {
        let _ = writeln!(out, "{l}");
    }
}
