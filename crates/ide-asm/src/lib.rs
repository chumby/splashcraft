//! ActionScript bytecode as text, and back.
//!
//! - [`avm1`]: ActionScript 1.0 and 2.0 actions as `.avm1` text, and its assembler.
//! - [`avm2`]: ActionScript 3.0 ABC blocks as `.avm2` text, and its assembler.
//! - [`swf`]: a movie's scripts (or a SWC's, or a bare ABC file) as one or the other.
//! - [`movie`]: such text back into the movie it came from, or into a new one.
//! - [`source`]: `.avm1` text as ActionScript 1.0 source (decompiled).
//!
//! Text the disassemblers write assembles back to the same bytes (AVM2 when the constant pool
//! is listed, [`avm2::Options::pool`]; without it the pool is rebuilt in the order constants
//! are used). Source lines, where a movie's debug information gives them, are comments.
//!
//! Pure Rust; it builds for the browser too.

pub mod avm1;
pub mod avm2;
pub mod macros;
pub mod movie;
pub mod source;
pub mod swd;
pub mod swf;
pub mod text;

pub use movie::{Movie, assemble, movie_of};
pub use swf::{Disassembly, Kind, disassemble};
pub use text::Error;
