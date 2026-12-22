//! Intrinsic class declarations built into the library (used when they are not found on the
//! class path, e.g. in a browser build with no `std/` folders).

use crate::classes::Builtin;

/// The built-in folders for a SWF version, in search order.
pub fn folders(version: u8) -> Vec<&'static [Builtin]> {
    let mut v: Vec<&'static [Builtin]> = vec![STDEXT];
    if version >= 10 {
        v.push(STD10);
    }
    if version >= 9 {
        v.push(STD9);
    }
    if version >= 8 {
        v.push(STD8);
    }
    v.push(STD);
    // Legacy 5.5's own mx classes, as names only: searched after everything else, so real mx
    // sources on the class path are compiled instead.
    v.push(STDMX);
    v
}

pub use crate::intrinsics_data::{STD, STD8, STD9, STD10, STDEXT, STDMX};
