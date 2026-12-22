# Flash Player API sources

ActionScript 3 definitions of the Flash Player API (`Object`, `flash.display.Sprite`, …),
compiled by `crates/playerglobal` into SplashCraft's own `playerglobal.swc` files: what the AS3
compiler checks scripts against when Flash's "ActionScript 3.0" folder is not installed.

These are Ruffle's `core/src/avm2/globals` (`.as` files only), **unchanged**: refresh them with
`cargo run -p playerglobal --release -- import RUFFLE_CHECKOUT`. SplashCraft's changes are
applied when the SWCs are built, from `../edits.txt` (text edits), `../api-tags.tsv` (version
tags) and `../scripts.txt` (script grouping); see the crate documentation in `../src/lib.rs`.

Copied at commit `482366643` of the local `cflide-mmexecute` branch (upstream `efe5dc609` plus
`adobe.utils.MMExecute`). Ruffle is licensed under MIT or Apache-2.0: see `LICENSE-RUFFLE.md`.
