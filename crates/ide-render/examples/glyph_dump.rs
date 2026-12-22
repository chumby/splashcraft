//! A glyph's outline in DefineFont3 units (EM square 1024 × 20), absolute, one segment per
//! line (`cargo run -p ide-render --example glyph_dump -- NAME CHARS DIR...`).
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
    for d in &args[2..] {
        walk(std::path::Path::new(d), &mut fonts);
    }
    let info = fonts.find(&args[0], false, false).expect("font");
    let face = info.face().expect("face");
    let k = 20480.0 / f64::from(face.units_per_em());
    println!("face {} upem {}", info.postscript, face.units_per_em());
    struct P(f64);
    impl ttf_parser::OutlineBuilder for P {
        fn move_to(&mut self, x: f32, y: f32) {
            println!(
                "M {:.2},{:.2}",
                f64::from(x) * self.0,
                -f64::from(y) * self.0
            );
        }
        fn line_to(&mut self, x: f32, y: f32) {
            println!(
                "L {:.2},{:.2}",
                f64::from(x) * self.0,
                -f64::from(y) * self.0
            );
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            println!(
                "C {:.2},{:.2} {:.2},{:.2}",
                f64::from(x1) * self.0,
                -f64::from(y1) * self.0,
                f64::from(x) * self.0,
                -f64::from(y) * self.0
            );
        }
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
            println!(
                "CUBIC to {:.2},{:.2}",
                f64::from(x) * self.0,
                -f64::from(y) * self.0
            );
        }
        fn close(&mut self) {
            println!("Z");
        }
    }
    for ch in args[1].chars() {
        let g = face.glyph_index(ch).expect("glyph");
        println!(
            "== {ch} gid {} adv {:?}",
            g.0,
            face.glyph_hor_advance(g).map(|a| f64::from(a) * k)
        );
        face.outline_glyph(g, &mut P(k));
    }
}
