//! Editing a drawing object (double-click it): it opens as a group holding its shape, so drawing
//! inside merges with it as group editing does, and closes back into one drawing object of
//! everything drawn in it. A rectangle or oval primitive opens the same way, as the drawing object
//! of its outline (warning "converting object to drawing object"). Something not a shape inside
//! (text, say) can't close into a drawing object: it stays a group (warning "converting from
//! drawing object to group").

use crate::{Command, Error, FramePath};
use ide_model::{Item, PageElement};

/// The drawing object or primitive at `index` of `frame`'s list as a group holding its
/// shape (a merge shape), in its place: the "Double Click" step.
pub fn open(doc: &ide_model::Document, frame: &FramePath, index: usize) -> Result<Command, Error> {
    let mut list = crate::list_ref(doc, frame)
        .flatten()
        .cloned()
        .ok_or(Error::NoElement)?;
    let shape = match list.items.get(index) {
        Some(Item::Typed(PageElement::Shape(s))) if s.is_drawing_object == Some(true) => {
            let mut s = s.clone();
            s.is_drawing_object = None;
            s.selected = None;
            s
        }
        Some(Item::Typed(PageElement::Primitive(p))) => {
            let mut s = ide_geom::primitive::shape(p);
            if let Some(m) = p.matrix.as_ref().and_then(|w| w.get()) {
                crate::transform_edges(&mut s, m.values());
            }
            s
        }
        _ => return Err(Error::Unsupported),
    };
    let mut members = ide_model::List::new("members");
    members.push(PageElement::Shape(shape));
    list.items[index] = Item::Typed(PageElement::Group(ide_model::element::Group {
        members: Some(members),
        ..Default::default()
    }));
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    })
}

/// Whether the group at `index` of `frame`'s list could close into a drawing object: it
/// holds shapes only.
pub fn closes(doc: &ide_model::Document, frame: &FramePath, index: usize) -> bool {
    match crate::list_ref(doc, frame)
        .flatten()
        .and_then(|l| l.items.get(index))
    {
        Some(Item::Typed(PageElement::Group(g))) => g
            .members
            .iter()
            .flat_map(|l| l.items.iter())
            .all(|it| matches!(it, Item::Typed(PageElement::Shape(_)))),
        _ => false,
    }
}

/// The group at `index` of `frame`'s list (shapes only, see [`closes`]) as one drawing
/// object in its place: its shapes drawn in stacking order, as Union draws them; nothing
/// when they're empty.
pub fn close(doc: &ide_model::Document, frame: &FramePath, index: usize) -> Result<Command, Error> {
    if !closes(doc, frame, index) {
        return Err(Error::Unsupported);
    }
    let mut list = crate::list_ref(doc, frame)
        .flatten()
        .cloned()
        .ok_or(Error::NoElement)?;
    let Some(Item::Typed(PageElement::Group(g))) = list.items.get(index).cloned() else {
        return Err(Error::NoElement);
    };
    let mut out = ide_model::Shape {
        is_drawing_object: Some(true),
        ..Default::default()
    };
    let mut map = ide_geom::Map::default();
    for it in g.members.iter().flat_map(|l| l.items.iter()) {
        let Item::Typed(PageElement::Shape(s)) = it else {
            continue;
        };
        let mut s = s.clone();
        let m = crate::baked_map(&mut s);
        let m = crate::restyled(&mut out, &s, &m);
        map = ide_geom::ops::draw(&map, &m);
    }
    if map.edges.is_empty() {
        list.items.remove(index);
    } else {
        ide_geom::xfl::store(&mut out, &map);
        list.items[index] = Item::Typed(PageElement::Shape(out));
    }
    Ok(Command::SetElements {
        frame: frame.clone(),
        elements: (!list.items.is_empty()).then_some(list),
    })
}
