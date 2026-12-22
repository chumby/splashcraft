//! J2 conformance: legacy 5.5's own `draw.jsfl` step interpreter, run on our JSFL, must reproduce
//! what legacy 5.5 saved for each scenario (PLAN §12a "Differential testing"). Each case starts
//! from legacy 5.5's document just before the scenario's last steps (`pre`), runs those steps
//! (`ops`) through `drawScenario`, and compares the saved document with legacy 5.5's (`post`) as
//! the `ide-command` tests do.

#[path = "../../ide-command/tests/common/frames.rs"]
mod frames;
#[path = "../../ide-command/tests/common/library.rs"]
mod library;
#[path = "../../ide-command/tests/common/text.rs"]
mod text;
