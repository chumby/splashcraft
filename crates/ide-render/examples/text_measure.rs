//! Prints our measure of the text fields in an FLA's first frame beside their stored size
//! (`cargo run -p ide-render --example text_measure -- FILE.fla FONTDIR...`).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read(&args[0]).unwrap();
    let x = ide_xfl::XflFiles::from_zip(&bytes).unwrap();
    let doc = ide_model::Document::load(&x).unwrap();
    let mut fonts = ide_render::fonts::FontDb::new();
    for d in &args[1..] {
        for e in walk(std::path::Path::new(d)) {
            if let Ok(b) = std::fs::read(&e) {
                fonts.add(b);
            }
        }
    }
    let tl = doc.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
    for l in tl.layers.iter().flat_map(|l| l.iter()) {
        for f in l.frames.iter().flat_map(|l| l.iter()) {
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                if let ide_model::PageElement::Text(t) = e {
                    for p in [
                        ide_render::text::Platform::Mac,
                        ide_render::text::Platform::Windows,
                    ] {
                        let (w, h) = ide_render::text::measure(t, &fonts, p);
                        println!(
                            "{:?}: stored {:?} x {:?}, ours ({p:?}) {w:.2} x {h:.2}",
                            t.plain_text(),
                            t.width,
                            t.height
                        );
                    }
                }
            }
        }
    }
}

fn walk(d: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}
