//! The Accessibility panel (Window ▸ Other Panels ▸ Accessibility): accessibility settings of movie
//! clip and button instances and of the document, as legacy 5.5 saves them.
//!
//! What legacy 5.5 does:
//! - An instance keeps `accName`, `description`, `shortcut`, `tabIndex`, `silent` (not
//!   accessible) and `forceSimple` (children not accessible) after `selected`, with
//!   `hasAccessibleData="true"` once anything was set. A tab index of 0 isn't written.
//! - A graphic instance has none: setting them changes nothing.
//! - While an object is not accessible (`silent`), the panel's other fields are off: setting
//!   them changes nothing (ac_inst_order, ac_doc_flags).
//! - Input text has the same fields but Make Child Objects Accessible; dynamic text only
//!   the description, tab index and accessible; static text none. Each string is written once
//!   it was set; the tab index and
//!   `silent` too. Legacy 5.5 saves a text field's strings empty (`description="aa"` written
//!   `description=""`): SplashCraft saves them (user's choice, 2026-12-08).
//! - A change in the panel names an unnamed object `Text<n>` / `MovieClip<n>`, `n` counting
//!   up for each document from 1 + its library items + its symbol instances, with no check
//!   against other names. JSFL names nothing.
//! - The document keeps `accName`, `description`, `silent`, `forceSimple` and
//!   `autoLabeling="false"` (Auto label off), with `hasAccessibleData`.

use crate::{Command, ElementPath, Error};
use ide_model::{Document, PageElement};

/// One Accessibility panel field.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// Make Object (Movie) Accessible: the inverse of `silent`.
    Accessible(bool),
    /// Make Child Objects Accessible: the inverse of `forceSimple`.
    Children(bool),
    /// Auto Label (the document only).
    AutoLabel(bool),
    Name(String),
    Description(String),
    Shortcut(String),
    TabIndex(u32),
}

/// The panel's fields for an instance or the document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub accessible: bool,
    pub children: bool,
    pub auto_label: bool,
    pub name: String,
    pub description: String,
    pub shortcut: String,
    pub tab_index: u32,
}

/// Whether the element at `path` has accessibility settings (a movie clip, a button, an
/// input or dynamic text field).
pub fn applies(doc: &Document, path: &ElementPath) -> bool {
    match crate::element(doc, path) {
        Some(PageElement::SymbolInstance(i)) => {
            !matches!(i.symbol_type.as_deref(), Some("graphic"))
        }
        Some(PageElement::Text(t)) => matches!(t.kind.as_str(), "DOMInputText" | "DOMDynamicText"),
        _ => false,
    }
}

/// An instance's or a text field's settings.
pub fn of_element(doc: &Document, path: &ElementPath) -> Option<Settings> {
    if !applies(doc, path) {
        return None;
    }
    let i = match crate::element(doc, path) {
        Some(PageElement::SymbolInstance(i)) => i,
        Some(PageElement::Text(t)) => {
            return Some(Settings {
                accessible: t.silent != Some(true),
                children: false,
                auto_label: false,
                name: t.acc_name.clone().unwrap_or_default(),
                description: t.description.clone().unwrap_or_default(),
                shortcut: t.shortcut.clone().unwrap_or_default(),
                tab_index: t.tab_index.unwrap_or(0),
            });
        }
        _ => return None,
    };
    Some(Settings {
        accessible: i.silent != Some(true),
        children: i.force_simple != Some(true),
        auto_label: true,
        name: i.acc_name.clone().unwrap_or_default(),
        description: i.description.clone().unwrap_or_default(),
        shortcut: i.shortcut.clone().unwrap_or_default(),
        tab_index: i.tab_index.unwrap_or(0),
    })
}

/// The document's settings.
pub fn of_document(doc: &Document) -> Settings {
    let d = &doc.dom;
    Settings {
        accessible: d.silent != Some(true),
        children: d.force_simple != Some(true),
        auto_label: d.auto_labeling != Some(false),
        name: d.acc_name.clone().unwrap_or_default(),
        description: d.description.clone().unwrap_or_default(),
        shortcut: String::new(),
        tab_index: 0,
    }
}

fn text(v: &str) -> Option<String> {
    (!v.is_empty()).then(|| v.to_owned())
}

/// Sets a field on the instances and text fields at `paths` (others skipped), as JSFL does.
pub fn set_elements(doc: &Document, paths: &[ElementPath], f: &Field) -> Result<Command, Error> {
    set(doc, paths, f, None)
}

/// Sets a field as the Accessibility panel does: an unnamed object changed is named from the
/// document's counter `next` (see [`first_name`]).
pub fn set_from_panel(
    doc: &Document,
    paths: &[ElementPath],
    f: &Field,
    next: &mut u32,
) -> Result<Command, Error> {
    set(doc, paths, f, Some(next))
}

/// Where the panel's names start for `doc`: 1 + its library items + its symbol instances.
pub fn first_name(doc: &Document) -> u32 {
    fn instances(e: &ide_xfl::xml::Element) -> u32 {
        let own = u32::from(e.name == "DOMSymbolInstance");
        own + e
            .children
            .iter()
            .filter_map(|c| match c {
                ide_xfl::xml::Node::Element(c) => Some(instances(c)),
                _ => None,
            })
            .sum::<u32>()
    }
    let files = doc.save();
    let mut n = 1 + doc.symbols.len() as u32;
    if let Some(media) = doc.dom.media.as_ref() {
        n += media.items.len() as u32;
    }
    for p in files.paths() {
        if (p == "DOMDocument.xml" || p.starts_with("LIBRARY/"))
            && let Ok(x) = files.xml(p)
        {
            n += instances(&x);
        }
    }
    n
}

/// A name the panel gives: `Text<n>`, `MovieClip<n>` or `Button<n>`, the counter moved on.
fn panel_name(prefix: &str, next: &mut Option<&mut u32>) -> Option<String> {
    let n = next.as_deref_mut()?;
    let name = format!("{prefix}{n}");
    *n += 1;
    Some(name)
}

fn set(
    doc: &Document,
    paths: &[ElementPath],
    f: &Field,
    mut next: Option<&mut u32>,
) -> Result<Command, Error> {
    let mut cmds = Vec::new();
    for p in paths {
        let i = match crate::element(doc, p) {
            Some(PageElement::SymbolInstance(i)) if applies(doc, p) => i,
            Some(PageElement::Text(t)) => {
                if let Some(mut t) = set_text(t, f) {
                    if t.name.as_deref().unwrap_or("").is_empty()
                        && let Some(n) = panel_name("Text", &mut next)
                    {
                        t.name = Some(n);
                    }
                    cmds.push(Command::Replace {
                        path: p.clone(),
                        element: Box::new(PageElement::Text(t)),
                    });
                }
                continue;
            }
            _ => continue,
        };
        let mut i = i.clone();
        let silent = i.silent == Some(true);
        match f {
            Field::Accessible(b) => i.silent = (!b).then_some(true),
            _ if silent => continue,
            Field::Children(b) => i.force_simple = (!b).then_some(true),
            Field::AutoLabel(_) => continue,
            Field::Name(v) => i.acc_name = text(v),
            Field::Description(v) => i.description = text(v),
            Field::Shortcut(v) => i.shortcut = text(v),
            Field::TabIndex(n) => i.tab_index = (*n != 0).then_some(*n),
        }
        i.has_accessible_data = Some(true);
        if i.name.as_deref().unwrap_or("").is_empty() {
            let prefix = if i.symbol_type.as_deref() == Some("button") {
                "Button"
            } else {
                "MovieClip"
            };
            if let Some(n) = panel_name(prefix, &mut next) {
                i.name = Some(n);
            }
        }
        cmds.push(Command::Replace {
            path: p.clone(),
            element: Box::new(PageElement::SymbolInstance(i)),
        });
    }
    Ok(Command::Batch(cmds))
}

/// Which fields a text field has: input text all but Children, dynamic text Accessible,
/// Description and TabIndex.
pub fn text_has(t: &ide_model::Text, f: &Field) -> bool {
    match t.kind.as_str() {
        "DOMInputText" => !matches!(f, Field::Children(_) | Field::AutoLabel(_)),
        "DOMDynamicText" => matches!(
            f,
            Field::Accessible(_) | Field::Description(_) | Field::TabIndex(_)
        ),
        _ => false,
    }
}

/// `t` with field `f` set; `None` when the field doesn't apply.
fn set_text(t: &ide_model::Text, f: &Field) -> Option<ide_model::Text> {
    if !text_has(t, f) {
        return None;
    }
    let mut t = t.clone();
    match f {
        Field::Accessible(b) => t.silent = (!b).then_some(true),
        _ if t.silent == Some(true) => return None,
        Field::Name(v) => t.acc_name = Some(v.clone()),
        Field::Description(v) => t.description = Some(v.clone()),
        Field::Shortcut(v) => t.shortcut = Some(v.clone()),
        Field::TabIndex(n) => t.tab_index = (*n != 0).then_some(*n),
        Field::Children(_) | Field::AutoLabel(_) => return None,
    }
    t.has_accessible_data = Some(true);
    Some(t)
}

/// Sets a field on the document (nothing selected); `None` when it changes nothing.
pub fn set_document(doc: &Document, f: &Field) -> Option<Command> {
    let mut d = doc.dom.clone();
    let silent = d.silent == Some(true);
    match f {
        Field::Accessible(b) => d.silent = (!b).then_some(true),
        _ if silent => return None,
        Field::Children(b) => d.force_simple = (!b).then_some(true),
        Field::AutoLabel(b) => d.auto_labeling = (!b).then_some(false),
        Field::Name(v) => d.acc_name = text(v),
        Field::Description(v) => d.description = text(v),
        Field::Shortcut(_) | Field::TabIndex(_) => return None,
    }
    d.has_accessible_data = Some(true);
    Some(Command::SetAccessibility(Box::new(DocAccess::of(&d))))
}

/// The document's accessibility attributes, as one undoable value.
#[derive(Debug, Clone, PartialEq)]
pub struct DocAccess {
    pub acc_name: Option<String>,
    pub description: Option<String>,
    pub silent: Option<bool>,
    pub force_simple: Option<bool>,
    pub auto_labeling: Option<bool>,
    pub has_accessible_data: Option<bool>,
}

impl DocAccess {
    fn of(d: &ide_model::DomDocument) -> Self {
        Self {
            acc_name: d.acc_name.clone(),
            description: d.description.clone(),
            silent: d.silent,
            force_simple: d.force_simple,
            auto_labeling: d.auto_labeling,
            has_accessible_data: d.has_accessible_data,
        }
    }

    pub(crate) fn put(&self, doc: &mut Document) -> Self {
        let old = Self::of(&doc.dom);
        let d = &mut doc.dom;
        d.acc_name = self.acc_name.clone();
        d.description = self.description.clone();
        d.silent = self.silent;
        d.force_simple = self.force_simple;
        d.auto_labeling = self.auto_labeling;
        d.has_accessible_data = self.has_accessible_data;
        old
    }
}
