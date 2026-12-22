//! `cargo run -p ide-cff --example subset FONT OUT.otf CHARACTERS`: write the OpenType CFF
//! subset of FONT for CHARACTERS (and the space).
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [font, out, chars] = a.as_slice() else {
        eprintln!("usage: subset FONT OUT.otf CHARACTERS");
        std::process::exit(2);
    };
    let data = std::fs::read(font).expect("font");
    let codes: Vec<u32> = chars.chars().map(u32::from).collect();
    let (otf, kept) = ide_cff::subset(&data, &codes).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(out, &otf).expect("write");
    println!("{} bytes, {} characters", otf.len(), kept.len());
}
