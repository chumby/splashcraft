//! Gathers the Actions panel's ActionScript 3.0 declarations (`actions/as3/*.as`, by name)
//! into one text for `as_api`, and gives the Windows executable its icon.
//!
//! Turns packaging/windows/splashcraft.ico into a compiled resource (.res) file in
//! plain Rust, with no rc.exe or windres needed. MSVC's link.exe, lld-link and zig's linker
//! (windows-gnu with cargo-zigbuild: packaging/windows/build.sh) take a .res file directly.
//! GNU ld does not, so other windows-gnu builds go without the icon.

use std::{env, fs, path::PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const LANG_EN_US: u16 = 0x0409;

fn main() {
    as3_api();
    manuals();
    let ico = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../packaging/windows/splashcraft.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let zig = env::var("RUSTC_LINKER").is_ok_and(|l| l.contains("zig"));
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") && !zig {
        println!("cargo:warning=windows-gnu build: the .exe gets no icon");
        return;
    }
    let bytes = fs::read(&ico).unwrap_or_else(|e| panic!("{}: {e}", ico.display()));
    let res = ico_to_res(&bytes).unwrap_or_else(|e| panic!("{}: {e}", ico.display()));
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("splashcraft.res");
    fs::write(&out, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// `actions/as3/*.as` joined, sorted by file name, into `$OUT_DIR/as3_api.txt`.
fn as3_api() {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("actions/as3");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "as"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut text = String::new();
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        text.push_str(&fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display())));
        text.push('\n');
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("as3_api.txt");
    fs::write(out, text).unwrap();
}

/// The manuals (`manuals/<folder>/*.md`) as a table of their pages' texts, into
/// `$OUT_DIR/manuals.rs`: the manuals and pages in the order of `crates/manuals`.
fn manuals() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../manuals");
    let root = fs::canonicalize(&root).unwrap_or(root);
    println!("cargo:rerun-if-changed={}", root.display());
    let mut out = String::from("&[\n");
    for m in manuals::read(&root).unwrap_or_else(|e| panic!("{e}")) {
        out += &format!("({:?}, &[\n", m.folder);
        for p in m.pages {
            let file = p.file.display().to_string();
            out += &format!("({:?}, include_str!({file:?})),\n", p.name);
        }
        out += "]),\n";
    }
    out += "]\n";
    let to = PathBuf::from(env::var("OUT_DIR").unwrap()).join("manuals.rs");
    fs::write(to, out).unwrap();
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "truncated .ico".to_owned())
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "truncated .ico".to_owned())
}

/// One resource entry: header with ordinal type and name, then data, padded to 4 bytes.
fn push_resource(res: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes()); // header size
    res.extend([0xFF, 0xFF]);
    res.extend(kind.to_le_bytes());
    res.extend([0xFF, 0xFF]);
    res.extend(id.to_le_bytes());
    res.extend(0u32.to_le_bytes()); // data version
    res.extend(flags.to_le_bytes());
    res.extend(LANG_EN_US.to_le_bytes());
    res.extend(0u32.to_le_bytes()); // version
    res.extend(0u32.to_le_bytes()); // characteristics
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}

/// An .ico file becomes one RT_ICON per image plus an RT_GROUP_ICON (id 1) listing them.
fn ico_to_res(ico: &[u8]) -> Result<Vec<u8>, String> {
    if u16_at(ico, 0)? != 0 || u16_at(ico, 2)? != 1 {
        return Err("not an .ico file".to_owned());
    }
    let count = u16_at(ico, 4)?;
    // The empty entry every .res file starts with.
    let mut res = vec![0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0];
    res.resize(32, 0);
    let mut group = Vec::new();
    group.extend(0u16.to_le_bytes());
    group.extend(1u16.to_le_bytes());
    group.extend(count.to_le_bytes());
    for i in 0..count {
        let entry = 6 + 16 * usize::from(i);
        let size = u32_at(ico, entry + 8)? as usize;
        let offset = u32_at(ico, entry + 12)? as usize;
        let image = ico
            .get(offset..offset + size)
            .ok_or("truncated .ico image")?;
        let id = i + 1;
        push_resource(&mut res, RT_ICON, id, 0x1010, image);
        group.extend(&ico[entry..entry + 12]); // size, colours, planes, bits, bytes
        group.extend(id.to_le_bytes());
    }
    push_resource(&mut res, RT_GROUP_ICON, 1, 0x1030, &group);
    Ok(res)
}
