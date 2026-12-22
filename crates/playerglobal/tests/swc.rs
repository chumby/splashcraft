//! The prebuilt SWCs in `swc/` match what the inputs build. `PLAYERGLOBAL_REGEN=1` rewrites them
//! (as `playerglobal build` does).

use playerglobal::{InputFiles, Target, swc};
use std::path::Path;

#[test]
fn prebuilt_swcs_are_current() {
    let regen = std::env::var("PLAYERGLOBAL_REGEN").is_ok_and(|v| v == "1");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let inputs = InputFiles::load(dir).unwrap();
    let mut stale = Vec::new();
    for (t, built) in (Target::ALL.into_iter()).zip(inputs.build_all(&Target::ALL)) {
        let built = built.unwrap_or_else(|e| panic!("{e}"));
        assert!(
            built.unused_tags.is_empty(),
            "api-tags.tsv entries without a declaration: {:?}",
            built.unused_tags
        );
        if regen {
            std::fs::write(
                dir.join("swc").join(t.folder()).join(t.file_name()),
                &built.swc,
            )
            .unwrap();
        } else if built.swc != swc(t) {
            stale.push(t.folder());
        }
    }
    assert!(
        stale.is_empty(),
        "stale SWCs {stale:?}: run `cargo run -p playerglobal --release -- build`"
    );
}
