//! SplashCraft's document model (PLAN §5): XFL-format documents as typed structs.
//!
//! Loading and saving an unedited document gives back the same bytes: every typed node keeps
//! the source order and formatting of its element, and whatever the model doesn't type yet
//! (attributes, child elements, whole element kinds) is kept in place as XML. M1 types the
//! structure (document, library, timelines, layers, frames, page elements, fills, strokes);
//! later milestones type more as features need it.
//!
//! Library code takes bytes, never paths, so it builds and runs on wasm32 (PLAN §3a).

pub mod document;
pub mod element;
pub mod file_info;
pub mod geom;
pub mod library;
pub mod nest;
pub mod node;
pub mod style;
pub mod three_d;
pub mod timeline;
pub mod xmlmap;
pub mod xmp;

pub use document::{Document, DomDocument, Error, SymbolFile, TimelineRef};
pub use element::{
    BitmapInstance, Edge, Group, PageElement, Primitive, Shape, SymbolInstance, Text, TextRun,
    VideoInstance,
};
pub use ide_xfl::Shared;
pub use library::{Include, LibItem, SymbolItem};
pub use node::{Item, List, XmlNode};
pub use timeline::{Frame, Guide, Layer, Timeline, guides_attr};
