//! File ▸ File Info…'s Description tab: the document's XMP fields as legacy 5.5's XMP panel reads
//! and writes them (every field filled in the dialog, then `document.getMetadata()`).
//!
//! | Field              | Property                         | Form                         |
//! |--------------------|----------------------------------|------------------------------|
//! | Document Title     | `dc:title`                       | `rdf:Alt`, `x-default`       |
//! | Author             | `dc:creator`                     | `rdf:Seq`                    |
//! | Author Title       | `photoshop:AuthorsPosition`      | text                         |
//! | Description        | `dc:description`                 | `rdf:Alt`, `x-default`       |
//! | Rating             | `xmp:Rating`                     | 1–5                          |
//! | Description Writer | `photoshop:CaptionWriter`        | text                         |
//! | Keywords           | `dc:subject`                     | `rdf:Bag`, split at `;` `,`  |
//! | Copyright Status   | `xmpRights:Marked`               | `True` / `False` / none      |
//! | Copyright Notice   | `dc:rights`                      | `rdf:Alt`, `x-default`       |
//! | Copyright Info URL | `xmpRights:WebStatement`         | text                         |
//!
//! A property goes into the `rdf:Description` that declares its namespace, after what is
//! there; a namespace without one gets a new `rdf:Description` at the end (photoshop, then
//! xmpRights, as the panel adds them). An emptied field removes its property, and a
//! description left without properties goes too. The packet is written back in the XMP
//! toolkit's layout (three-space indents, a description's namespaces on lines of their own);
//! what lies before `<x:xmpmeta>` and after `</x:xmpmeta>` (the header, the padding) stays.
//! The dialog's OK doesn't change the packet's dates, and isn't an undoable step.

use ide_xfl::xml::{self, Element, Node};

const RDF_DESC: &str = "rdf:Description";

/// Copyright Status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Copyright {
    #[default]
    Unknown,
    Copyrighted,
    PublicDomain,
}

/// The Description tab's fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    pub title: String,
    /// Authors, shown and typed separated by `;` or `,`.
    pub author: String,
    pub author_title: String,
    pub description: String,
    /// Stars, 0 (none) to 5.
    pub rating: u8,
    pub writer: String,
    /// Keywords, shown and typed separated by `;` or `,`.
    pub keywords: String,
    pub copyright: Copyright,
    pub notice: String,
    pub url: String,
}

/// The fields' namespaces.
const NS: &[(&str, &str)] = &[
    ("xmp", "http://ns.adobe.com/xap/1.0/"),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("photoshop", "http://ns.adobe.com/photoshop/1.0/"),
    ("xmpRights", "http://ns.adobe.com/xap/1.0/rights/"),
];

enum Form {
    Text,
    Alt,
    Seq,
    Bag,
}

/// The packet's `<x:xmpmeta>`: where it starts and ends in `packet`, and the tree.
fn meta(packet: &str) -> Option<(usize, usize, Element)> {
    let a = packet.find("<x:xmpmeta")?;
    let b = packet.find("</x:xmpmeta>")? + "</x:xmpmeta>".len();
    let e = xml::parse(&packet.as_bytes()[a..b]).ok()?;
    Some((a, b, e))
}

fn rdf(meta: &Element) -> Option<&Element> {
    meta.child("rdf:RDF")
}

fn rdf_mut(meta: &mut Element) -> Option<&mut Element> {
    meta.children.iter_mut().find_map(|n| match n {
        Node::Element(e) if e.name == "rdf:RDF" => Some(e),
        _ => None,
    })
}

/// The value of property `name` (text, or the items of its array), from a child element
/// or a description's attribute.
fn values(rdf: &Element, name: &str) -> Option<Vec<String>> {
    for d in rdf.children_named(RDF_DESC) {
        if let Some(v) = d.attr(name) {
            return Some(vec![v.to_owned()]);
        }
        if let Some(p) = d.child(name) {
            let arr = p.elements().next();
            return Some(match arr {
                Some(a) => a
                    .children_named("rdf:li")
                    .map(|li| li.text().trim().to_owned())
                    .collect(),
                None => vec![p.text().trim().to_owned()],
            });
        }
    }
    None
}

/// The Description tab's fields in `packet` (all empty when it can't be read).
pub fn read(packet: &str) -> Info {
    let Some((_, _, m)) = meta(packet) else {
        return Info::default();
    };
    let Some(r) = rdf(&m) else {
        return Info::default();
    };
    let one = |n: &str| {
        values(r, n)
            .and_then(|v| v.into_iter().next())
            .unwrap_or_default()
    };
    let list = |n: &str| values(r, n).unwrap_or_default().join("; ");
    Info {
        title: one("dc:title"),
        author: list("dc:creator"),
        author_title: one("photoshop:AuthorsPosition"),
        description: one("dc:description"),
        rating: one("xmp:Rating").trim().parse::<f64>().map_or(0, |r| {
            if r.is_finite() {
                r.round().clamp(0.0, 5.0) as u8
            } else {
                0
            }
        }),
        writer: one("photoshop:CaptionWriter"),
        keywords: list("dc:subject"),
        copyright: match values(r, "xmpRights:Marked")
            .and_then(|v| v.into_iter().next())
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("true") => Copyright::Copyrighted,
            Some("false") => Copyright::PublicDomain,
            _ => Copyright::Unknown,
        },
        notice: one("dc:rights"),
        url: one("xmpRights:WebStatement"),
    }
}

/// `s` split at `;` and `,`, trimmed, empty items dropped.
fn split(s: &str) -> Vec<String> {
    s.split([';', ','])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

fn el(name: &str, attrs: &[(&str, &str)], children: Vec<Node>) -> Element {
    let mut e = Element::new(name);
    e.attrs = attrs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    e.children = children;
    e
}

fn text_node(s: &str) -> Vec<Node> {
    vec![Node::Text(s.to_owned())]
}

/// Property `name` as the element to store, `None` when it should go.
fn property(name: &str, form: Form, items: &[String]) -> Option<Element> {
    if items.is_empty() || items.iter().all(|s| s.is_empty()) {
        return None;
    }
    let lis = |lang: bool| -> Vec<Node> {
        items
            .iter()
            .map(|s| {
                let attrs: &[(&str, &str)] = if lang {
                    &[("xml:lang", "x-default")]
                } else {
                    &[]
                };
                Node::Element(el("rdf:li", attrs, text_node(s)))
            })
            .collect()
    };
    let children = match form {
        Form::Text => text_node(&items[0]),
        Form::Alt => vec![Node::Element(el("rdf:Alt", &[], lis(true)[..1].to_vec()))],
        Form::Seq => vec![Node::Element(el("rdf:Seq", &[], lis(false)))],
        Form::Bag => vec![Node::Element(el("rdf:Bag", &[], lis(false)))],
    };
    Some(el(name, &[], children))
}

fn declares(d: &Element, prefix: &str) -> bool {
    let x = format!("xmlns:{prefix}");
    d.attrs.iter().any(|(k, _)| *k == x)
}

/// Sets (or, with `None`, removes) property `name` of `rdf`.
fn put(rdf: &mut Element, name: &str, value: Option<Element>) {
    let prefix = name.split(':').next().unwrap_or("");
    // Where it is now.
    let mut placed = false;
    for n in rdf.children.iter_mut() {
        let Node::Element(d) = n else { continue };
        if d.name != RDF_DESC {
            continue;
        }
        if let Some(i) = d.attrs.iter().position(|(k, _)| k == name) {
            d.attrs.remove(i);
            d.source_attrs.clear();
            if let Some(v) = value.clone() {
                d.children.push(Node::Element(v));
            }
            placed = true;
            break;
        }
        if let Some(i) = d
            .children
            .iter()
            .position(|c| matches!(c, Node::Element(e) if e.name == name))
        {
            match value.clone() {
                Some(v) => d.children[i] = Node::Element(v),
                None => {
                    d.children.remove(i);
                }
            }
            d.layout = None;
            placed = true;
            break;
        }
    }
    if !placed {
        let Some(v) = value else { return };
        let home = rdf.children.iter_mut().find_map(|n| match n {
            Node::Element(d) if d.name == RDF_DESC && declares(d, prefix) => Some(d),
            _ => None,
        });
        match home {
            Some(d) => {
                d.children.push(Node::Element(v));
                d.layout = None;
            }
            None => {
                let uri = NS
                    .iter()
                    .find(|(p, _)| *p == prefix)
                    .map_or("", |(_, u)| *u);
                let ns = format!("xmlns:{prefix}");
                rdf.children.push(Node::Element(el(
                    RDF_DESC,
                    &[("rdf:about", ""), (&ns, uri)],
                    vec![Node::Element(v)],
                )));
                rdf.layout = None;
            }
        }
    }
    // A description left without properties goes.
    rdf.children.retain(|n| match n {
        Node::Element(d) if d.name == RDF_DESC => {
            d.elements().next().is_some()
                || d.attrs
                    .iter()
                    .any(|(k, _)| k != "rdf:about" && !k.starts_with("xmlns:"))
        }
        _ => true,
    });
}

/// `packet` with the Description tab's fields set to `info`; `None` when it has no
/// `<x:xmpmeta>`/`<rdf:RDF>` to edit.
pub fn write(packet: &str, info: &Info) -> Option<String> {
    let (a, b, mut m) = meta(packet)?;
    let r = rdf_mut(&mut m)?;
    let one = |s: &str| vec![s.trim().to_owned()];
    put(
        r,
        "dc:title",
        property("dc:title", Form::Alt, &one(&info.title)),
    );
    put(
        r,
        "dc:creator",
        property("dc:creator", Form::Seq, &split(&info.author)),
    );
    put(
        r,
        "photoshop:AuthorsPosition",
        property(
            "photoshop:AuthorsPosition",
            Form::Text,
            &one(&info.author_title),
        ),
    );
    put(
        r,
        "dc:description",
        property("dc:description", Form::Alt, &one(&info.description)),
    );
    let rating = (info.rating > 0).then(|| info.rating.min(5).to_string());
    put(
        r,
        "xmp:Rating",
        property(
            "xmp:Rating",
            Form::Text,
            &rating.into_iter().collect::<Vec<_>>(),
        ),
    );
    put(
        r,
        "photoshop:CaptionWriter",
        property("photoshop:CaptionWriter", Form::Text, &one(&info.writer)),
    );
    put(
        r,
        "dc:subject",
        property("dc:subject", Form::Bag, &split(&info.keywords)),
    );
    let marked = match info.copyright {
        Copyright::Unknown => vec![],
        Copyright::Copyrighted => vec!["True".to_owned()],
        Copyright::PublicDomain => vec!["False".to_owned()],
    };
    put(
        r,
        "xmpRights:Marked",
        property("xmpRights:Marked", Form::Text, &marked),
    );
    put(
        r,
        "dc:rights",
        property("dc:rights", Form::Alt, &one(&info.notice)),
    );
    put(
        r,
        "xmpRights:WebStatement",
        property("xmpRights:WebStatement", Form::Text, &one(&info.url)),
    );
    let mut out = String::with_capacity(packet.len() + 512);
    out.push_str(&packet[..a]);
    serialize(&m, 0, &mut out);
    out.push_str(&packet[b..]);
    Some(out)
}

/// `e` in the XMP toolkit's layout at `depth` (three spaces a level).
fn serialize(e: &Element, depth: usize, out: &mut String) {
    let pad = "   ".repeat(depth);
    out.push('<');
    out.push_str(&e.name);
    for (i, (k, v)) in e.attrs.iter().enumerate() {
        if i > 0 && e.name == RDF_DESC {
            out.push('\n');
            out.push_str(&pad);
            out.push_str("      ");
        } else {
            out.push(' ');
        }
        out.push_str(k);
        out.push_str("=\"");
        xml::escape_attr(v, out);
        out.push('"');
    }
    let kids: Vec<&Element> = e.elements().collect();
    if kids.is_empty() {
        let t = e.text();
        if t.is_empty() {
            out.push_str("/>");
        } else {
            out.push('>');
            xml::escape_text(&t, out);
            out.push_str("</");
            out.push_str(&e.name);
            out.push('>');
        }
        return;
    }
    out.push('>');
    for k in kids {
        out.push('\n');
        out.push_str(&pad);
        out.push_str("   ");
        serialize(k, depth + 1, out);
    }
    out.push('\n');
    out.push_str(&pad);
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}
