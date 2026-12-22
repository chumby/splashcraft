//! What happens in the application as JSFL's events (`fl.addEventListener`), in the order legacy
//! 5.5 tells of it: the app is looked at once a frame, and [`between`] says what changed.

use ide_jsfl::events::{
    DOCUMENT_CHANGED, DOCUMENT_CLOSED, DOCUMENT_NEW, DOCUMENT_OPENED, FRAME_CHANGED, LAYER_CHANGED,
    MOUSE_MOVE,
};
use ide_model::TimelineRef;

/// Where the active document is being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct At {
    pub timeline: TimelineRef,
    pub layer: usize,
    /// How many layers there are: a new one above takes the same place.
    pub layers: usize,
    pub frame: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    /// The open documents and whether they have a file.
    pub docs: Vec<(u64, bool)>,
    pub current: Option<u64>,
    pub place: Option<At>,
    /// The pointer over the stage.
    pub pen: Option<(f64, f64)>,
}

pub fn between(was: &Seen, now: &Seen) -> Vec<&'static str> {
    let mut out = Vec::new();
    let has = |s: &Seen, id: u64| s.docs.iter().any(|d| d.0 == id);
    if was.current != now.current {
        out.extend([DOCUMENT_CHANGED, LAYER_CHANGED, FRAME_CHANGED]);
    } else if let (Some(a), Some(b)) = (&was.place, &now.place) {
        // Going into a symbol and out, or to another scene, isn't told.
        if a.timeline != b.timeline {
        } else if (a.layer, a.layers) != (b.layer, b.layers) {
            out.extend([LAYER_CHANGED, FRAME_CHANGED]);
        } else if a.frame != b.frame {
            out.push(FRAME_CHANGED);
        }
    }
    for d in &was.docs {
        if !has(now, d.0) {
            out.push(DOCUMENT_CLOSED);
        }
    }
    for &(id, file) in &now.docs {
        if !has(was, id) {
            out.push(if file { DOCUMENT_OPENED } else { DOCUMENT_NEW });
        }
    }
    if now.pen.is_some() && was.pen != now.pen {
        out.push(MOUSE_MOVE);
    }
    out
}
