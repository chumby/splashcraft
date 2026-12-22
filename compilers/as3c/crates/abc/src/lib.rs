//! ABC (ActionScript Byte Code) data model, reader and writer.
//!
//! Modelled on ASC's `macromedia.abc` package. [`read()`] and [`write()`] convert between bytes
//! and [`AbcFile`] losslessly. [`dump::dump`] and [`printer::print`] produce text that is
//! compared against ASC's own `Decoder` (through a Java harness, not in this repository)
//! and `Printer`. [`java`] holds the bits of Java behaviour that ABC strings and numbers go
//! through in ASC.

pub mod api;
pub mod dump;
pub mod java;
pub mod jpool;
pub mod merge;
pub mod model;
pub mod op;
pub mod printer;
pub mod read;
pub mod split;
pub mod write;

pub use model::*;
pub use read::{ReadError, read};
pub use write::write;

/// ABC minor/major version that ASC writes for SWF Player 9/10 (46.16).
pub const ABC_MINOR: u16 = 16;
pub const ABC_MAJOR: u16 = 46;
