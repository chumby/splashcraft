//! Writes a blank document with a swatch and a gradient swatch added (for checking that legacy 5.5
//! opens documents with our swatch lists): `swatch_doc OUT.fla`.
fn main() {
    let out = std::env::args().nth(1).expect("output path");
    let mut d = ide_model::Document::new_blank("swatches");
    let mut h = ide_command::History::default();
    let c = ide_command::swatches::add_solid(&d, "#123456", 0.5);
    h.run(&mut d, "Add Swatch", c).unwrap();
    let g = ide_geom::xfl::GradientPaint::two(true, "#FF8800", "#0088FF");
    let c = ide_command::swatches::add_gradient(&d, &g);
    h.run(&mut d, "Add Swatch", c).unwrap();
    let bytes = d.save().to_zip(ide_xfl::zip::DosTime::default());
    std::fs::write(&out, bytes).unwrap();
}
