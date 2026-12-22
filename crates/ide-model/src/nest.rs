//! Symbols inside symbols: none may hold itself, and walks through a document that has one
//! doing so anyway (a damaged file) must end.

use crate::element::PageElement;
use crate::timeline::{Layer, Timeline};
use crate::{Document, List, TimelineRef};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};

/// The library items an element's instances show, also in groups.
pub fn items_in(e: &PageElement, out: &mut BTreeSet<String>) {
    match e {
        PageElement::SymbolInstance(i) => out.extend(i.library_item_name.clone()),
        PageElement::Group(g) => {
            for x in g.members.iter().flat_map(List::iter) {
                items_in(x, out);
            }
        }
        _ => {}
    }
}

/// The library items the instances on `layers` show.
pub fn items_on(layers: Option<&List<Layer>>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let frames = layers.into_iter().flat_map(List::iter);
    for f in frames.flat_map(|l| l.frames.iter().flat_map(List::iter)) {
        for e in f.elements.iter().flat_map(List::iter) {
            items_in(e, &mut out);
        }
    }
    out
}

/// Whether any of `items` is symbol `into`, or holds it at any depth.
pub fn holds(doc: &Document, items: impl IntoIterator<Item = String>, into: &str) -> bool {
    let mut seen = HashSet::new();
    let mut todo: Vec<String> = items.into_iter().collect();
    while let Some(n) = todo.pop() {
        if n == into {
            return true;
        }
        if let Some(tl) = doc.timeline(&TimelineRef::Symbol(n.clone()))
            && seen.insert(n)
        {
            todo.extend(items_on(tl.layers.as_ref()));
        }
    }
    false
}

thread_local! {
    static WALKS: RefCell<Vec<(&'static str, usize)>> = const { RefCell::new(Vec::new()) };
}

/// A walk being in a timeline, until dropped.
#[derive(Debug)]
pub struct Inside(());

impl Inside {
    /// Enters `tl` in the walk named `walk`; `None` if that walk is in it already: the symbol
    /// is inside itself, and two such instances in a frame would double the work at every
    /// level.
    pub fn enter(walk: &'static str, tl: &Timeline) -> Option<Inside> {
        let key = (walk, std::ptr::from_ref(tl) as usize);
        WALKS.with_borrow_mut(|w| {
            if w.contains(&key) {
                return None;
            }
            w.push(key);
            Some(Inside(()))
        })
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        WALKS.with_borrow_mut(|w| {
            w.pop();
        });
    }
}
