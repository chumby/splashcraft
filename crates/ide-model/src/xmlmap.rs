//! Mapping between XML elements and typed structs, without losing anything.
//!
//! [`R`] reads an element: typed attributes and children are taken by name, and whatever is
//! left becomes [`Extra`]. [`Meta`] remembers the source order of attributes and children and
//! the source formatting. [`W`] writes the element back: typed values (reusing the source
//! spelling while a value is unchanged), then the extras, all in source order. New attributes
//! and children go where the type's writer emits them.

use ide_xfl::xml::{Element, Node};

/// What a typed struct didn't recognise: kept and written back in place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extra {
    pub attrs: Vec<(String, String)>,
    /// Unknown children with their index among the source children.
    pub children: Vec<(usize, Node)>,
}

/// Source order and formatting of one element.
#[derive(Debug, Clone, Default)]
pub struct Meta {
    attr_order: Vec<String>,
    /// Source children: element name, or "" for text/CDATA/comment nodes.
    child_order: Vec<String>,
    /// The source element without its children: carries attribute spelling and layout.
    fmt: Option<Box<Element>>,
    /// Typed attribute values whose source text differs from how the type formats them
    /// (`"1.0"` for 1): (name, source text). Reused while the value is unchanged.
    verbatim: Vec<(String, String)>,
    /// The source element's name (a type read from more than one, such as a component's
    /// instance or item, writes it back).
    name: Option<String>,
}

impl Meta {
    /// The source element's name (`None` for a new element).
    pub fn element_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// A new element to be written as `name` (where its type reads more than one).
    pub fn named(name: &str) -> Self {
        Self {
            name: Some(name.to_owned()),
            ..Default::default()
        }
    }

    /// Writes the element as `name` from now on (a symbol made a component).
    pub fn set_element_name(&mut self, name: &str) {
        self.name = Some(name.to_owned());
    }

    /// The attributes in the order they are written (as read, or as placed).
    pub fn attr_names(&self) -> Vec<String> {
        self.attr_order.clone()
    }

    /// Whether the source order (or one set with [`Meta::with_attr_order`]) names `attr`.
    pub fn orders(&self, attr: &str) -> bool {
        self.attr_order.iter().any(|o| o == attr)
    }

    /// Attributes `names` the element doesn't have yet are to be written just before `before` (or
    /// after its others when it has no `before`), in the order given: where legacy 5.5 writes
    /// attributes it adds to an element it read.
    pub fn place_before(&mut self, names: &[&str], before: &str) {
        let missing: Vec<String> = names
            .iter()
            .filter(|n| !self.attr_order.iter().any(|o| o == *n))
            .map(|n| (*n).to_owned())
            .collect();
        let at = self
            .attr_order
            .iter()
            .position(|o| o == before)
            .unwrap_or(self.attr_order.len());
        self.attr_order.splice(at..at, missing);
    }

    /// For a new element whose attributes legacy 5.5 writes in an order other than the type's: they
    /// are written in `order` (others after them).
    pub fn with_attr_order(order: &[&str]) -> Self {
        Self {
            attr_order: order.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        }
    }
}

impl PartialEq for Meta {
    /// Formatting is not content.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A value stored in an attribute.
pub trait AttrValue: Sized + PartialEq {
    fn parse_attr(s: &str) -> Option<Self>;
    fn format_attr(&self) -> String;
}

impl AttrValue for String {
    fn parse_attr(s: &str) -> Option<Self> {
        Some(s.to_owned())
    }
    fn format_attr(&self) -> String {
        self.clone()
    }
}

impl AttrValue for bool {
    fn parse_attr(s: &str) -> Option<Self> {
        match s {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
    fn format_attr(&self) -> String {
        if *self { "true" } else { "false" }.into()
    }
}

impl AttrValue for f64 {
    fn parse_attr(s: &str) -> Option<Self> {
        s.trim().parse().ok().filter(|v: &f64| v.is_finite())
    }
    fn format_attr(&self) -> String {
        format_number(*self)
    }
}

macro_rules! int_attr {
    ($($t:ty),*) => {$(
        impl AttrValue for $t {
            fn parse_attr(s: &str) -> Option<Self> {
                s.trim().parse().ok()
            }
            fn format_attr(&self) -> String {
                self.to_string()
            }
        }
    )*};
}
int_attr!(u8, u16, u32, u64, i32, i64);

/// Numbers as legacy 5.5 writes them: shortest form, no trailing `.0`.
pub fn format_number(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// Reads an element into a typed struct.
#[derive(Debug)]
pub struct R<'a> {
    pub el: &'a Element,
    used_attrs: Vec<bool>,
    used_children: Vec<bool>,
    errors: Vec<String>,
    verbatim: Vec<(String, String)>,
}

impl<'a> R<'a> {
    pub fn new(el: &'a Element) -> Self {
        Self {
            el,
            used_attrs: vec![false; el.attrs.len()],
            used_children: vec![false; el.children.len()],
            errors: Vec::new(),
            verbatim: Vec::new(),
        }
    }

    /// Takes an attribute. A value that doesn't parse stays in `Extra`, so nothing is lost.
    pub fn attr<T: AttrValue>(&mut self, name: &str) -> Option<T> {
        let i = self.el.attrs.iter().position(|(k, _)| k == name)?;
        let src = &self.el.attrs[i].1;
        let v = T::parse_attr(src);
        if let Some(v) = &v {
            self.used_attrs[i] = true;
            if v.format_attr() != *src {
                self.verbatim.push((name.to_owned(), src.clone()));
            }
        } else {
            self.errors.push(format!(
                "<{} {name}=\"{}\"> not understood",
                self.el.name, self.el.attrs[i].1
            ));
        }
        v
    }

    /// Takes the first child element named `name`.
    pub fn child(&mut self, name: &str) -> Option<&'a Element> {
        let el = self.el;
        for (i, n) in el.children.iter().enumerate() {
            if let Node::Element(e) = n
                && e.name == name
                && !self.used_children[i]
            {
                self.used_children[i] = true;
                return Some(e);
            }
        }
        None
    }

    /// Takes every remaining child element accepted by `f`, in order.
    pub fn take_children(&mut self, mut f: impl FnMut(&Element) -> bool) -> Vec<&'a Element> {
        let el = self.el;
        let mut out = Vec::new();
        for (i, n) in el.children.iter().enumerate() {
            if let Node::Element(e) = n
                && !self.used_children[i]
                && f(e)
            {
                self.used_children[i] = true;
                out.push(e);
            }
        }
        out
    }

    /// Takes all children, of any kind (for list containers whose items are typed one by one).
    pub fn all_children(&mut self) -> Vec<&'a Node> {
        self.used_children.iter_mut().for_each(|u| *u = true);
        self.el.children.iter().collect()
    }

    /// Problems seen while reading (values that didn't parse); they are kept in `Extra`.
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    pub fn finish(self) -> (Meta, Extra) {
        let el = self.el;
        coverage::record(el, &self.used_attrs, &self.used_children);
        let extra = Extra {
            attrs: el
                .attrs
                .iter()
                .zip(&self.used_attrs)
                .filter(|(_, u)| !**u)
                .map(|(a, _)| a.clone())
                .collect(),
            children: el
                .children
                .iter()
                .enumerate()
                .zip(&self.used_children)
                .filter(|(_, u)| !**u)
                .map(|((i, n), _)| (i, n.clone()))
                .collect(),
        };
        let mut fmt = Element {
            name: el.name.clone(),
            attrs: Vec::new(),
            children: Vec::new(),
            source_attrs: el.source_attrs.clone(),
            open_close: el.open_close,
            slash_space: el.slash_space,
            layout: el.layout.clone(),
            source_text: el.source_text.clone(),
        };
        // Only keep what changes the output.
        if fmt
            .source_attrs
            .iter()
            .all(|(_, v, raw)| plain_spelling(v, raw))
        {
            fmt.source_attrs.clear();
        }
        let keep_fmt = !fmt.source_attrs.is_empty()
            || fmt.open_close
            || fmt.slash_space == Some(true)
            || fmt.layout.is_some()
            || !fmt.source_text.is_empty();
        let meta = Meta {
            attr_order: el.attrs.iter().map(|(k, _)| k.clone()).collect(),
            child_order: el
                .children
                .iter()
                .map(|n| match n {
                    Node::Element(e) => e.name.clone(),
                    _ => String::new(),
                })
                .collect(),
            name: Some(fmt.name.clone()),
            fmt: keep_fmt.then(|| Box::new(fmt)),
            verbatim: self.verbatim,
        };
        (meta, extra)
    }
}

/// True if `raw` is what the writer would produce for `value` anyway.
fn plain_spelling(value: &str, raw: &str) -> bool {
    let mut s = String::from("\"");
    ide_xfl::xml::escape_attr(value, &mut s);
    s.push('"');
    s == raw
}

/// Writes a typed struct back to an element.
#[derive(Debug)]
pub struct W<'m> {
    meta: &'m Meta,
    attrs: Vec<(String, String)>,
    /// (source position or None for new, node)
    children: Vec<(Option<usize>, Node)>,
    /// Next source position per child name, for typed children written in order.
    claimed: Vec<bool>,
    name: String,
}

impl<'m> W<'m> {
    pub fn new(name: &str, meta: &'m Meta) -> Self {
        Self {
            meta,
            attrs: Vec::new(),
            children: Vec::new(),
            claimed: vec![false; meta.child_order.len()],
            name: name.to_owned(),
        }
    }

    pub fn attr<T: AttrValue>(&mut self, name: &str, v: &Option<T>) {
        let Some(v) = v else { return };
        // Reuse the source text while the value is unchanged ("1.0" stays "1.0").
        let src = self.meta.verbatim.iter().find(|(k, _)| k == name);
        let text = match src {
            Some((_, s)) if T::parse_attr(s).as_ref() == Some(v) => s.clone(),
            _ => v.format_attr(),
        };
        self.attrs.push((name.to_owned(), text));
    }

    /// Writes an attribute whose source text must be reused verbatim when unchanged
    /// (already-formatted strings).
    pub fn attr_str(&mut self, name: &str, v: &Option<String>) {
        if let Some(v) = v {
            self.attrs.push((name.to_owned(), v.clone()));
        }
    }

    /// Adds a typed child. It takes the source position of the next source child with the same
    /// name, so children keep their source order.
    pub fn child(&mut self, e: Element) {
        let pos = self
            .meta
            .child_order
            .iter()
            .enumerate()
            .position(|(i, n)| *n == e.name && !self.claimed[i]);
        if let Some(p) = pos {
            self.claimed[p] = true;
        }
        self.children.push((pos, Node::Element(e)));
    }

    /// Adds a non-element child (text, CDATA) for list containers.
    pub fn node(&mut self, n: Node) {
        match n {
            Node::Element(e) => self.child(e),
            n => {
                let pos = self
                    .meta
                    .child_order
                    .iter()
                    .enumerate()
                    .position(|(i, nm)| nm.is_empty() && !self.claimed[i]);
                if let Some(p) = pos {
                    self.claimed[p] = true;
                }
                self.children.push((pos, n));
            }
        }
    }

    pub fn finish(mut self, extra: &Extra) -> Element {
        // Attributes: typed + extra, in source order; new ones after, in emission order.
        self.attrs.extend(extra.attrs.iter().cloned());
        // A new attribute goes just after the previous attribute (in the type's order) that the
        // source has, else just before the next one, so it lands where legacy 5.5 would write it
        // (and never before the `xmlns` declarations, kept as extras after the typed ones).
        let order = &self.meta.attr_order;
        let src: Vec<Option<usize>> = self
            .attrs
            .iter()
            .map(|(k, _)| order.iter().position(|o| o == k))
            .collect();
        let typed = src.len() - extra.attrs.len();
        let mut keys = vec![0.0f64; src.len()];
        for i in 0..src.len() {
            keys[i] = match src[i] {
                Some(p) => p as f64,
                None => match (
                    src[..i.min(typed)].iter().flatten().max(),
                    src[i + 1..].iter().flatten().next(),
                ) {
                    (Some(&prev), _) => prev as f64 + 0.5 + i as f64 * 1e-6,
                    (None, Some(&next)) => next as f64 - 0.5 + i as f64 * 1e-6,
                    (None, None) => order.len() as f64 + i as f64,
                },
            };
        }
        let mut attrs: Vec<(f64, usize, (String, String))> = self
            .attrs
            .into_iter()
            .enumerate()
            .map(|(i, a)| (keys[i], i, a))
            .collect();
        attrs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Children: typed + extra by source position. A new child follows the child emitted
        // just before it.
        for (i, n) in &extra.children {
            self.children.push((Some(*i), n.clone()));
        }
        let mut keyed: Vec<(f64, usize, Node)> = Vec::with_capacity(self.children.len());
        let mut last = -1.0f64;
        for (i, (pos, n)) in self.children.into_iter().enumerate() {
            let k = match pos {
                Some(p) => {
                    last = p as f64;
                    last
                }
                None => {
                    last += 1e-6;
                    last
                }
            };
            keyed.push((k, i, n));
        }
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut el = Element::new(self.name);
        el.attrs = attrs.into_iter().map(|(_, _, a)| a).collect();
        el.children = keyed.into_iter().map(|(_, _, n)| n).collect();
        if let Some(f) = &self.meta.fmt {
            el.source_attrs = f.source_attrs.clone();
            el.open_close = f.open_close;
            el.slash_space = f.slash_space;
            el.layout = f.layout.clone();
            el.source_text = f.source_text.clone();
        }
        el
    }
}

/// Declares a struct whose listed fields are optional attributes, plus `meta` and `extra`,
/// with `read_attrs` / `write_attrs`.
#[macro_export]
macro_rules! attrs {
    (
        $(#[$m:meta])*
        pub struct $name:ident {
            $( $(#[$fm:meta])* $field:ident : $ty:ty = $xml:literal ),* $(,)?
        }
        $( children { $( $(#[$cm:meta])* $cfield:ident : $cty:ty ),* $(,)? } )?
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            $( $(#[$fm])* pub $field: Option<$ty>, )*
            $( $( $(#[$cm])* pub $cfield: $cty, )* )?
            /// Source order and formatting.
            pub meta: $crate::xmlmap::Meta,
            /// Attributes and children this type doesn't model, kept in place.
            pub extra: $crate::xmlmap::Extra,
        }

        impl $name {
            #[allow(dead_code, unused_variables)]
            fn read_attrs(&mut self, r: &mut $crate::xmlmap::R<'_>) {
                $( self.$field = r.attr($xml); )*
            }
            #[allow(dead_code, unused_variables)]
            fn write_attrs(&self, w: &mut $crate::xmlmap::W<'_>) {
                $( w.attr($xml, &self.$field); )*
            }
        }
    };
}

/// Counts of what the model leaves untyped, for `splashcraft-cli roundtrip` (per thread).
pub mod coverage {
    use ide_xfl::xml::{Element, Node};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    #[derive(Debug, Default, Clone)]
    pub struct Coverage {
        /// Element name → (times read, attributes typed, attributes kept as extra).
        pub elements: BTreeMap<String, (usize, usize, usize)>,
        /// "parent/child" → count of child elements kept as extra.
        pub extra_children: BTreeMap<String, usize>,
        /// Extra attributes by "element@attr".
        pub extra_attrs: BTreeMap<String, usize>,
    }

    thread_local! {
        static COV: RefCell<Option<Coverage>> = const { RefCell::new(None) };
    }

    /// Starts collecting on this thread.
    pub fn start() {
        COV.with(|c| *c.borrow_mut() = Some(Coverage::default()));
    }

    /// Stops collecting and returns what was counted.
    pub fn take() -> Coverage {
        COV.with(|c| c.borrow_mut().take()).unwrap_or_default()
    }

    pub(crate) fn other_item(list: &str, item: &str) {
        COV.with(|c| {
            if let Some(c) = c.borrow_mut().as_mut() {
                *c.extra_children
                    .entry(format!("{list}/{item}"))
                    .or_default() += 1;
            }
        });
    }

    pub(super) fn record(el: &Element, used_attrs: &[bool], used_children: &[bool]) {
        COV.with(|c| {
            let mut c = c.borrow_mut();
            let Some(c) = c.as_mut() else { return };
            let e = c.elements.entry(el.name.clone()).or_default();
            e.0 += 1;
            for ((k, _), u) in el.attrs.iter().zip(used_attrs) {
                if *u {
                    e.1 += 1;
                } else {
                    e.2 += 1;
                    *c.extra_attrs.entry(format!("{}@{k}", el.name)).or_default() += 1;
                }
            }
            for (n, u) in el.children.iter().zip(used_children) {
                if let (Node::Element(ch), false) = (n, u) {
                    *c.extra_children
                        .entry(format!("{}/{}", el.name, ch.name))
                        .or_default() += 1;
                }
            }
        });
    }
}
