//! The prebuilt SWCs in `swc/` match what the sources build. `ASLIBS_REGEN=1` rewrites them (as
//! `aslibs build` does).

use std::path::Path;

#[test]
fn prebuilt_swcs_are_current() {
    let regen = std::env::var("ASLIBS_REGEN").is_ok_and(|v| v == "1");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let libs = aslibs::parse_libs(&std::fs::read_to_string(dir.join("libs.txt")).unwrap()).unwrap();
    let deps = std::fs::read_to_string(dir.join("deps.tsv")).unwrap();
    let mut stale = Vec::new();
    for lib in &libs {
        let sources = aslibs::read_sources(&dir.join(&lib.name)).unwrap();
        let swc = aslibs::build(lib, &sources, &deps).unwrap_or_else(|e| panic!("{e}"));
        if regen {
            std::fs::write(dir.join("swc").join(&lib.swc), &swc).unwrap();
        } else if Some(swc.as_slice()) != aslibs::swc(&lib.swc) {
            stale.push(lib.swc.clone());
        }
    }
    assert!(
        stale.is_empty(),
        "stale SWCs {stale:?}: run `cargo run -p aslibs --release -- build`"
    );
}
