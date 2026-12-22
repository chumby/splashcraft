//! A selection of raw shape while it stays selected. Legacy 5.5 lifts what is moved, aligned or
//! transformed out of its frame's shape and merges it back only once it is deselected: what it
//! passes over comes to no harm, and pieces put on top of each other can still be told apart. Here
//! the document is merged after every step; this keeps what the next step starts from.

use crate::{Command, Document, Error, FramePath};
use ide_geom::{Map, ops, select};

/// Pieces of one frame's merge shape, lifted out of it.
#[derive(Debug, Clone)]
pub struct Lifted {
    pub frame: FramePath,
    /// The frame's shape as it was: the maps' fills and strokes are numbered by its styles.
    base: ide_model::Shape,
    /// What lies under the pieces.
    rest: Map,
    /// The pieces where they are now, bottom first.
    pub pieces: Vec<Map>,
}

impl Lifted {
    /// `part` of the frame's shape, cut out of it.
    pub fn cut(doc: &Document, frame: &FramePath, part: &select::Part) -> Option<Self> {
        let (_, at, base, map) = crate::merge_state(doc, frame).ok()?;
        at?;
        let piece = select::piece(&map, part);
        (!piece.edges.is_empty()).then(|| Self {
            frame: frame.clone(),
            base,
            rest: select::delete(&map, part),
            pieces: vec![piece],
        })
    }

    /// The same pieces over the frame's shape as it is in `doc`: a copy of them.
    pub fn copy(doc: &Document, frame: &FramePath, part: &select::Part) -> Option<Self> {
        let (_, _, _, map) = crate::merge_state(doc, frame).ok()?;
        Some(Self {
            rest: map,
            ..Self::cut(doc, frame, part)?
        })
    }

    /// Cut into the pieces that hang together, as Align takes them.
    pub fn split(&mut self) {
        self.pieces = self.pieces.iter().flat_map(select::pieces).collect();
    }

    pub fn warp(&mut self, f: impl Fn(&Map) -> Map) {
        for p in &mut self.pieces {
            *p = f(p);
        }
    }

    /// The command that gives the frame in `doc` its shape with the pieces merged in.
    pub fn merge(&self, doc: &Document) -> Result<Command, Error> {
        let (list, at, _, _) = crate::merge_state(doc, &self.frame)?;
        let all = self
            .pieces
            .iter()
            .fold(self.rest.clone(), |m, p| ops::draw(&m, p));
        Ok(Command::SetElements {
            frame: self.frame.clone(),
            elements: crate::with_shape(list, at, self.base.clone(), &all),
        })
    }

    /// What the pieces are of the shape once [`Self::merge`] is done.
    pub fn part(&self, doc: &Document) -> Option<select::Part> {
        let m = crate::merge_map(doc, &self.frame)?;
        self.pieces
            .iter()
            .filter_map(|p| select::reselect(&m, p))
            .reduce(|a, b| a.union(&b))
    }
}

/// The floating shapes a script left in a frame, merged into its shape ([`land`]).
#[derive(Debug, Clone)]
pub struct Landed {
    pub frame: FramePath,
    /// The places they had in the frame's list.
    gone: Vec<usize>,
    /// Whether the frame had no merge shape: the new one is below the rest.
    new: bool,
    pieces: Vec<Map>,
}

impl Landed {
    /// What they are now of the frame's shape.
    pub fn part(&self, doc: &Document) -> Option<select::Part> {
        let m = crate::merge_map(doc, &self.frame)?;
        (self.pieces.iter())
            .filter_map(|p| select::reselect(&m, p))
            .reduce(|a, b| a.union(&b))
    }

    /// Where the frame's element `i` is now; `None` for a shape that merged.
    pub fn place(&self, i: usize) -> Option<usize> {
        (!self.gone.contains(&i)).then(|| {
            let below = self.gone.iter().filter(|&&g| g < i).count();
            i - below + usize::from(self.new)
        })
    }
}

/// Whether `c` puts a floating shape in a frame.
pub fn floats(c: &Command) -> bool {
    match c {
        Command::Batch(l) => l.iter().any(floats),
        Command::SetElements {
            elements: Some(l), ..
        } => l
            .iter()
            .any(|e| matches!(e, ide_model::PageElement::Shape(s) if s.is_floating == Some(true))),
        _ => false,
    }
}

/// Every floating shape of the document merged ([`crate::drop_all_floating`]), and where they
/// were: what a script moved and left selected, which stays apart only while it runs.
pub fn land(doc: &Document) -> Result<Option<(Command, Vec<Landed>)>, Error> {
    let Some(cmd) = crate::drop_all_floating(doc)? else {
        return Ok(None);
    };
    let cmds = match &cmd {
        Command::Batch(list) => &list[..],
        one => std::slice::from_ref(one),
    };
    let mut out = Vec::new();
    for c in cmds {
        let Command::SetElements { frame, .. } = c else {
            continue;
        };
        let Some(list) = crate::frame_elements(doc, frame) else {
            continue;
        };
        let (mut gone, mut pieces) = (Vec::new(), Vec::new());
        for (i, e) in list.items.iter().enumerate() {
            if let ide_model::Item::Typed(ide_model::PageElement::Shape(s)) = e
                && s.is_floating == Some(true)
            {
                let mut s = s.clone();
                if let Some(m) =
                    (s.matrix.take()).and_then(|w| w.get().map(ide_model::geom::Matrix::values))
                {
                    crate::transform_edges(&mut s, m);
                }
                gone.push(i);
                pieces.push(ide_geom::xfl::from_shape(&s));
            }
        }
        out.push(Landed {
            new: crate::merge_shape_path(doc, frame).is_none(),
            frame: frame.clone(),
            gone,
            pieces,
        });
    }
    Ok(Some((cmd, out)))
}

/// A floating shape ([`crate::float_part`]) split into the pieces that hang together, each
/// floating on its own: the command and the pieces' indices. `None` for a shape in one piece.
pub fn split_floating(
    doc: &Document,
    path: &crate::ElementPath,
) -> Result<Option<(Command, Vec<usize>)>, Error> {
    let Some(ide_model::PageElement::Shape(s)) = crate::element(doc, path) else {
        return Ok(None);
    };
    let frame = path.frame();
    let (Some(at), Some(true)) = (path.element.last().copied(), s.is_floating) else {
        return Ok(None);
    };
    let pieces = select::pieces(&ide_geom::xfl::from_shape(s));
    if pieces.len() < 2 {
        return Ok(None);
    }
    let mut list = crate::frame_elements(doc, &frame)
        .ok_or(Error::NoElement)?
        .clone();
    list.items.remove(at);
    for (k, p) in pieces.iter().enumerate() {
        let mut one = s.clone();
        ide_geom::xfl::store(&mut one, p);
        let item = ide_model::Item::Typed(ide_model::PageElement::Shape(one));
        list.items.insert(at + k, item);
    }
    Ok(Some((
        Command::SetElements {
            frame,
            elements: Some(list),
        },
        (at..at + pieces.len()).collect(),
    )))
}
