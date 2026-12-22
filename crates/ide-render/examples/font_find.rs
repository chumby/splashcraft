//! Which face a name finds (`cargo run -p ide-render --example font_find -- NAME DIR...`).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut fonts = ide_render::fonts::FontDb::new();
    fn walk(d: &std::path::Path, f: &mut ide_render::fonts::FontDb) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        v.sort();
        for p in v {
            if p.is_dir() {
                walk(&p, f);
            } else if let Ok(b) = std::fs::read(&p) {
                let path = p.clone();
                f.add_lazy(b, std::sync::Arc::new(move || std::fs::read(&path).ok()));
            }
        }
    }
    for d in &args[1..] {
        walk(std::path::Path::new(d), &mut fonts);
    }
    for fam in fonts
        .families()
        .iter()
        .filter(|f| f.to_lowercase().contains(&args[0].to_lowercase()))
    {
        for st in fonts.styles(fam) {
            println!("family {fam:?}: {} ({})", st.postscript, st.style);
        }
    }
    for (b, i) in [(false, false), (true, false)] {
        match fonts.find(&args[0], b, i) {
            Some(f) => println!(
                "{} bold={b}: {} / {} / {}",
                args[0], f.postscript, f.family, f.style
            ),
            None => println!("{}: not found", args[0]),
        }
    }
}
