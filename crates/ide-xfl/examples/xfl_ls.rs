fn main() {
    for p in std::env::args().skip(1) {
        let b = std::fs::read(&p).unwrap();
        match ide_xfl::XflFiles::from_zip(&b) {
            Ok(x) => {
                println!("== {p} warnings={:?}", x.warnings);
                for (k, v) in &x.files {
                    println!("{:>9} {k}", v.len());
                }
                if let Ok(d) = x.document() {
                    println!("{:?}", d.attrs);
                }
            }
            Err(e) => println!("== {p} ERROR {e}"),
        }
    }
}
