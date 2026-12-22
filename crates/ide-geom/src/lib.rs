//! Shape geometry for the CFL IDE (PLAN §8): legacy 5.5's merge-drawing planar map.
//!
//! A shape (as FLA documents store it) is a set of edges (straight lines and quadratic curves), each with a fill on
//! either side and a stroke. Drawing on a merge-drawing layer edits that set: new edges split
//! the ones they cross, faces take fills, covered geometry goes. This crate holds the map
//! ([`map::Map`]), traces its faces, checks its rules, and (to come) performs the edits.

pub mod cubic;
pub mod fit;
pub mod grid;
pub mod isect;
pub mod map;
pub mod ops;
pub mod outline;
pub mod pen;
pub mod primitive;
pub mod seg;
pub mod select;
pub mod simplify;
pub mod trace;
pub mod wand;
pub mod xfl;

pub use map::{Edge, Map, Problem};
pub use seg::{Pt, Seg};
