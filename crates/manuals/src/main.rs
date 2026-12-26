//! `manuals-site OUT_DIR [ADDRESS]`: the manuals as web pages in OUT_DIR, which will be at
//! ADDRESS (for the pages' canonical links and `sitemap.xml`).

use std::path::{Path, PathBuf};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, address) = match &args[..] {
        [out] => (out, "https://chumby.github.io/splashcraft/manuals/"),
        [out, address] => (out, address.as_str()),
        _ => {
            eprintln!("usage: manuals-site OUT_DIR [ADDRESS]");
            std::process::exit(2);
        }
    };
    if let Err(e) = write(Path::new(out), address) {
        eprintln!("manuals-site: {e}");
        std::process::exit(1);
    }
}

fn write(out: &Path, address: &str) -> std::io::Result<()> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../manuals");
    let files = manuals::site::files(&manuals::read(&root)?, address);
    for (name, bytes) in &files {
        let to = out.join(name);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(to, bytes)?;
    }
    println!("{} files in {}", files.len(), out.display());
    Ok(())
}
