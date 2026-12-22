//! Data scripts keep in a document (`document.addDataToDocument`, `getDataFromDocument`,
//! `removeDataFromDocument`, `documentHasData`), as legacy 5.5 saves it: `<persistentData>` before
//! `<PrinterSettings>`, a `<PD n="name" t="i|d" v="…"/>` per value (integers `t="i"`, doubles
//! `t="d"` with six decimals, strings without `t`). Legacy 5.5's own order of the entries is a hash
//! order; new ones go last here.
//!
//! Symbol and bitmap instances and library items keep data the same way, as a `<persistentData>`
//! child (`document.addDataToSelection`, `element.setPersistentData`, `item.addData`): arrays as
//! `t="I"` / `t="D"` with comma-separated values, byte arrays as `t="B"` with two hex digits a
//! byte.

use crate::{Command, ElementPath, Error};
use ide_model::xmlmap::Extra;
use ide_model::{Document, PageElement};
use ide_xfl::xml::{Element, Node};

/// A stored value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Integer(i64),
    Double(f64),
    Text(String),
    Integers(Vec<i64>),
    Doubles(Vec<f64>),
    Bytes(Vec<u8>),
}

impl Value {
    /// A `<PD>` element for it.
    fn pd(&self, name: &str) -> Element {
        let mut pd = Element::new("PD");
        pd.attrs.push(("n".into(), name.to_owned()));
        let (t, v) = match self {
            Value::Integer(n) => (Some("i"), n.to_string()),
            Value::Double(d) => (Some("d"), format!("{d:.6}")),
            Value::Text(t) => (None, t.clone()),
            Value::Integers(v) => (
                Some("I"),
                v.iter().map(i64::to_string).collect::<Vec<_>>().join(","),
            ),
            Value::Doubles(v) => (
                Some("D"),
                v.iter()
                    .map(|d| format!("{d:.6}"))
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            Value::Bytes(v) => (Some("B"), v.iter().map(|b| format!("{b:02X}")).collect()),
        };
        if let Some(t) = t {
            pd.attrs.push(("t".into(), t.into()));
        }
        pd.attrs.push(("v".into(), v));
        pd
    }

    /// The value of a `<PD>` element.
    fn of(pd: &Element) -> Value {
        let v = pd.attr("v").unwrap_or("");
        let list = || v.split(',').filter(|x| !x.is_empty());
        match pd.attr("t") {
            Some("i") => Value::Integer(v.parse().unwrap_or(0)),
            Some("d") => Value::Double(v.parse().unwrap_or(0.0)),
            Some("I") => Value::Integers(list().map(|x| x.trim().parse().unwrap_or(0)).collect()),
            Some("D") => Value::Doubles(list().map(|x| x.trim().parse().unwrap_or(0.0)).collect()),
            Some("B") => Value::Bytes(
                (0..v.len() / 2)
                    .map(|i| {
                        let hex = v.get(2 * i..2 * i + 2).unwrap_or_default();
                        u8::from_str_radix(hex, 16).unwrap_or(0)
                    })
                    .collect(),
            ),
            _ => Value::Text(v.to_owned()),
        }
    }
}

/// The `<persistentData>` child among `extra`'s.
fn list_in(extra: &Extra) -> Option<&Element> {
    extra.children.iter().find_map(|(_, n)| match n {
        Node::Element(e) if e.name == "persistentData" => Some(e),
        _ => None,
    })
}

/// The value stored as `name` in an element's or item's own data.
pub fn get_in(extra: &Extra, name: &str) -> Option<Value> {
    list_in(extra)?
        .elements()
        .find(|e| e.attr("n") == Some(name))
        .map(Value::of)
}

/// Stores `v` as `name` in an element's or item's own data (a new `<persistentData>` goes
/// after its other children).
pub fn set_in(extra: &mut Extra, name: &str, v: &Value) {
    let pd = v.pd(name);
    let at = extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "persistentData"));
    let list = match at {
        Some(i) => match &mut extra.children[i].1 {
            Node::Element(e) => e,
            _ => unreachable!("matched an element"),
        },
        None => {
            let pos = extra
                .children
                .iter()
                .map(|(i, _)| *i + 1)
                .max()
                .unwrap_or(0)
                .max(1000);
            extra
                .children
                .push((pos, Node::Element(Element::new("persistentData"))));
            match &mut extra.children.last_mut().expect("pushed").1 {
                Node::Element(e) => e,
                _ => unreachable!("pushed an element"),
            }
        }
    };
    match list
        .children
        .iter_mut()
        .find(|n| matches!(n, Node::Element(e) if e.attr("n") == Some(name)))
    {
        Some(n) => *n = Node::Element(pd),
        None => list.children.push(Node::Element(pd)),
    }
}

/// Removes `name` from an element's or item's own data; whether it was there. An empty
/// `<persistentData>` goes too.
pub fn remove_in(extra: &mut Extra, name: &str) -> bool {
    let Some(i) = extra
        .children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "persistentData"))
    else {
        return false;
    };
    let Node::Element(list) = &mut extra.children[i].1 else {
        return false;
    };
    let before = list.children.len();
    list.children
        .retain(|n| !matches!(n, Node::Element(e) if e.attr("n") == Some(name)));
    let removed = list.children.len() != before;
    if list.elements().next().is_none() {
        extra.children.remove(i);
    }
    removed
}

/// The data of the element at `path`: symbol and bitmap instances keep data, other
/// elements none.
pub fn element_extra(e: &PageElement) -> Option<&Extra> {
    match e {
        PageElement::SymbolInstance(i) => Some(&i.extra),
        PageElement::BitmapInstance(i) => Some(&i.extra),
        _ => None,
    }
}

/// Stores (`Some`) or removes (`None`) `name` on the elements at `paths` that keep data
/// (symbol and bitmap instances); `None` when nothing changes.
pub fn set_on_elements(
    doc: &Document,
    paths: &[ElementPath],
    name: &str,
    v: Option<&Value>,
) -> Result<Option<Command>, Error> {
    let mut cmds = Vec::new();
    for p in paths {
        let mut e = crate::element(doc, p).ok_or(Error::NoElement)?.clone();
        let extra = match &mut e {
            PageElement::SymbolInstance(i) => &mut i.extra,
            PageElement::BitmapInstance(i) => &mut i.extra,
            _ => continue,
        };
        let changed = match v {
            Some(v) => {
                set_in(extra, name, v);
                true
            }
            None => remove_in(extra, name),
        };
        if changed {
            cmds.push(Command::Replace {
                path: p.clone(),
                element: Box::new(e),
            });
        }
    }
    Ok((!cmds.is_empty()).then_some(Command::Batch(cmds)))
}

/// A library item's own data, by its name (with folders).
pub fn item_extra<'a>(doc: &'a Document, item: &str) -> Option<&'a Extra> {
    if let Some(s) = doc
        .symbols
        .values()
        .find(|s| s.item.name.as_deref() == Some(item))
    {
        return Some(&s.item.extra);
    }
    let lists = [&doc.dom.media, &doc.dom.fonts, &doc.dom.folders];
    lists
        .into_iter()
        .flat_map(|l| l.iter().flat_map(|l| l.iter()))
        .find(|m| m.name.as_deref() == Some(item))
        .map(|m| &m.extra)
}

/// Stores (`Some`) or removes (`None`) `name` on library item `item`; `None` when nothing
/// changes.
pub fn set_on_item(
    doc: &Document,
    item: &str,
    name: &str,
    v: Option<&Value>,
) -> Result<Option<Command>, Error> {
    let mut new = doc.clone();
    let extra = if let Some(s) = new
        .symbols
        .values_mut()
        .find(|s| s.item.name.as_deref() == Some(item))
    {
        &mut s.item.extra
    } else {
        let d = &mut new.dom;
        [&mut d.media, &mut d.fonts, &mut d.folders]
            .into_iter()
            .flat_map(|l| l.iter_mut().flat_map(|l| l.iter_mut()))
            .find(|m| m.name.as_deref() == Some(item))
            .map(|m| &mut m.extra)
            .ok_or(Error::NoSymbol)?
    };
    let changed = match v {
        Some(v) => {
            set_in(extra, name, v);
            true
        }
        None => remove_in(extra, name),
    };
    Ok(changed.then(|| crate::library::diff(doc, &new)))
}

fn list(doc: &Document) -> Option<(usize, Element)> {
    doc.dom.extra.children.iter().find_map(|(i, n)| match n {
        Node::Element(e) if e.name == "persistentData" => Some((*i, e.clone())),
        _ => None,
    })
}

/// The value stored as `name`.
pub fn get(doc: &Document, name: &str) -> Option<Value> {
    let (_, l) = list(doc)?;
    l.elements()
        .find(|e| e.attr("n") == Some(name))
        .map(Value::of)
}

/// Where a new `<persistentData>` goes: before `<PrinterSettings>`, else last.
fn position(doc: &Document) -> usize {
    let c = &doc.dom.extra.children;
    c.iter()
        .find_map(|(i, n)| {
            matches!(n, Node::Element(e) if e.name == "PrinterSettings").then_some(*i)
        })
        .unwrap_or_else(|| c.iter().map(|(i, _)| *i + 1).max().unwrap_or(100).max(100))
}

/// Stores `v` as `name` (replacing any value by that name).
pub fn set(doc: &Document, name: &str, v: &Value) -> Command {
    let (at, mut l) = list(doc).unwrap_or_else(|| (position(doc), Element::new("persistentData")));
    let pd = v.pd(name);
    match l
        .children
        .iter_mut()
        .find(|n| matches!(n, Node::Element(e) if e.attr("n") == Some(name)))
    {
        Some(n) => *n = Node::Element(pd),
        None => l.children.push(Node::Element(pd)),
    }
    Command::SetDocumentChild {
        name: "persistentData".into(),
        child: Some((at, l)),
    }
}

/// Stores several integers at once (each `name` replaced, new ones last in this order).
pub fn set_integers(doc: &Document, values: &[(&str, i64)]) -> Command {
    let (at, mut l) = list(doc).unwrap_or_else(|| (position(doc), Element::new("persistentData")));
    for (name, v) in values {
        let mut pd = Element::new("PD");
        pd.attrs.push(("n".into(), (*name).to_owned()));
        pd.attrs.push(("t".into(), "i".into()));
        pd.attrs.push(("v".into(), v.to_string()));
        match l
            .children
            .iter_mut()
            .find(|n| matches!(n, Node::Element(e) if e.attr("n") == Some(name)))
        {
            Some(n) => *n = Node::Element(pd),
            None => l.children.push(Node::Element(pd)),
        }
    }
    Command::SetDocumentChild {
        name: "persistentData".into(),
        child: Some((at, l)),
    }
}

/// Removes the value stored as `name` (`None`: there is none).
pub fn remove(doc: &Document, name: &str) -> Option<Command> {
    let (at, mut l) = list(doc)?;
    let before = l.children.len();
    l.children
        .retain(|n| !matches!(n, Node::Element(e) if e.attr("n") == Some(name)));
    if l.children.len() == before {
        return None;
    }
    let empty = l.elements().next().is_none();
    Some(Command::SetDocumentChild {
        name: "persistentData".into(),
        child: (!empty).then_some((at, l)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_read() {
        let mut d = Document::new_blank("t");
        assert_eq!(get(&d, "n"), None);
        for (k, v) in [
            ("n", Value::Integer(2)),
            ("s", Value::Text("hi".into())),
            ("d", Value::Double(1.5)),
            ("n", Value::Integer(3)),
        ] {
            let c = set(&d, k, &v);
            crate::apply(&mut d, &c).unwrap();
        }
        assert_eq!(get(&d, "n"), Some(Value::Integer(3)));
        assert_eq!(get(&d, "d"), Some(Value::Double(1.5)));
        let xml = String::from_utf8(d.save().get("DOMDocument.xml").unwrap().to_vec()).unwrap();
        assert!(xml.contains(r#"<PD n="n" t="i" v="3"/>"#), "{xml}");
        assert!(xml.contains(r#"<PD n="s" v="hi"/>"#));
        assert!(xml.contains(r#"<PD n="d" t="d" v="1.500000"/>"#));
        let c = remove(&d, "s").unwrap();
        crate::apply(&mut d, &c).unwrap();
        assert_eq!(get(&d, "s"), None);
    }
}
