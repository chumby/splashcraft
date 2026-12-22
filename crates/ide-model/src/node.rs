//! The [`XmlNode`] trait and [`List`], a typed container element (`<layers>`, `<elements>`).

use crate::xmlmap::{Extra, Meta, R, W};
use ide_xfl::xml::{Element, Node};

/// A typed XML element. Reading never fails: what isn't understood is kept in `Extra`.
pub trait XmlNode: Sized {
    /// Whether an element with this name is read as `Self`.
    fn accepts(name: &str) -> bool;
    fn from_xml(e: &Element) -> Self;
    fn to_xml(&self) -> Element;
}

/// An item of a [`List`]: typed, or kept as-is (unknown element types, comments).
#[derive(Debug, Clone, PartialEq)]
pub enum Item<T> {
    Typed(T),
    Other(Node),
}

/// A container element whose children are items of one kind, e.g. `<layers>` of `DOMLayer`.
#[derive(Debug, Clone, PartialEq)]
pub struct List<T> {
    pub name: String,
    pub items: Vec<Item<T>>,
    pub meta: Meta,
    pub extra: Extra,
}

impl<T: XmlNode> List<T> {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            items: Vec::new(),
            meta: Meta::default(),
            extra: Extra::default(),
        }
    }

    pub fn read(e: &Element) -> Self {
        let mut r = R::new(e);
        let items = r
            .all_children()
            .into_iter()
            .map(|n| match n {
                Node::Element(c) if T::accepts(&c.name) => Item::Typed(T::from_xml(c)),
                n => {
                    if let Node::Element(c) = n {
                        crate::xmlmap::coverage::other_item(&e.name, &c.name);
                    }
                    Item::Other(n.clone())
                }
            })
            .collect();
        let (meta, extra) = r.finish();
        Self {
            name: e.name.clone(),
            items,
            meta,
            extra,
        }
    }

    pub fn write(&self) -> Element {
        let mut w = W::new(&self.name, &self.meta);
        for it in &self.items {
            match it {
                Item::Typed(t) => w.node(Node::Element(t.to_xml())),
                Item::Other(n) => w.node(n.clone()),
            }
        }
        w.finish(&self.extra)
    }

    /// The typed items.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter().filter_map(|i| match i {
            Item::Typed(t) => Some(t),
            Item::Other(_) => None,
        })
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.items.iter_mut().filter_map(|i| match i {
            Item::Typed(t) => Some(t),
            Item::Other(_) => None,
        })
    }

    pub fn push(&mut self, t: T) {
        self.items.push(Item::Typed(t));
    }

    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Reads an optional typed child.
pub fn opt<T: XmlNode>(r: &mut R<'_>, name: &str) -> Option<T> {
    r.child(name).map(T::from_xml)
}

/// Reads an optional list child.
pub fn opt_list<T: XmlNode>(r: &mut R<'_>, name: &str) -> Option<List<T>> {
    r.child(name).map(List::read)
}

/// A wrapper element holding exactly one typed child, e.g. `<matrix><Matrix …/></matrix>`.
#[derive(Debug, Clone, PartialEq)]
pub struct Wrapped<T> {
    pub name: String,
    pub value: List<T>,
}

impl<T: XmlNode> Wrapped<T> {
    pub fn read(e: &Element) -> Self {
        Self {
            name: e.name.clone(),
            value: List::read(e),
        }
    }
    pub fn write(&self) -> Element {
        self.value.write()
    }
    /// The wrapped value (the first typed child).
    pub fn get(&self) -> Option<&T> {
        self.value.iter().next()
    }
    pub fn get_mut(&mut self) -> Option<&mut T> {
        self.value.iter_mut().next()
    }
    pub fn new(name: &str, v: T) -> Self {
        let mut value = List::new(name);
        value.push(v);
        Self {
            name: name.to_owned(),
            value,
        }
    }
}

/// Reads an optional wrapped child (`<matrix><Matrix/></matrix>`).
pub fn opt_wrapped<T: XmlNode>(r: &mut R<'_>, name: &str) -> Option<Wrapped<T>> {
    r.child(name).map(Wrapped::read)
}
