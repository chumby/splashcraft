//! XMLUI dialogs (J3, PLAN §12a): the subset of XUL that `document.xmlPanel`,
//! `fl.xmlPanel` and `fl.xmlPanelFromString` show, as a model a host draws (SplashCraft:
//! egui) and the engine keeps the state of: control values (strings, as XMLUI returns
//! them), enabled and visible flags, list items. The host answers each showing with the
//! user's next [`Event`]; the engine runs the controls' `oncommand`/`onchange` handlers
//! (with `fl.xmlui`) between events, until the dialog is accepted or cancelled.
//!
//! Supported: `dialog` (title, buttons), `vbox`, `hbox`, `grid`/`columns`/`rows`/`row`,
//! `label`, `textbox`, `checkbox`, `radiogroup`/`radio`, `menulist`/`menupop`/`menuitem`,
//! `listbox`/`listitem`, `colorchip`, `popupslider`, `choosefile`, `button`, `separator`,
//! `spacer`, `property` (a hidden value) and `script` (run before the dialog shows).
//! `flash` (SWF panels) and other tags show as a note.

use std::collections::BTreeMap;

use ide_xfl::xml::{Element, Node};

/// A control or layout box.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    VBox(Vec<Control>),
    HBox(Vec<Control>),
    /// Rows of cells.
    Grid(Vec<Vec<Control>>),
    Label {
        text: String,
        id: Option<String>,
    },
    TextBox {
        id: String,
        /// Width in characters.
        size: Option<usize>,
        multiline: bool,
        max_length: Option<usize>,
    },
    CheckBox {
        id: String,
        label: String,
    },
    /// Radio buttons (label, value); the group's value is the selected one's.
    RadioGroup {
        id: String,
        radios: Vec<(String, String)>,
    },
    /// A drop-down list (its items are the dialog's `items[id]`).
    MenuList {
        id: String,
        editable: bool,
    },
    ListBox {
        id: String,
        rows: usize,
    },
    ColorChip {
        id: String,
    },
    PopupSlider {
        id: String,
        min: f64,
        max: f64,
    },
    ChooseFile {
        id: String,
        save: bool,
    },
    Button {
        id: Option<String>,
        label: String,
    },
    Separator,
    Spacer,
    /// A movie clip picker (Behaviors' dialogs): a path field over the instances' tree, with
    /// Relative / Absolute paths; `class`: the kinds of instance it lists.
    TargetList {
        id: String,
        class: Option<String>,
    },
    /// A tag we don't draw (such as `flash`).
    Unsupported(String),
}

/// A dialog and its live state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dialog {
    pub title: String,
    /// `accept`, `cancel` (from the `buttons` attribute), in order.
    pub buttons: Vec<String>,
    pub body: Vec<Control>,
    /// Every control's value by id (strings: `"true"`/`"false"` for check boxes).
    pub values: BTreeMap<String, String>,
    /// Controls disabled or hidden (`xmlui.setEnabled`, `setVisible`; `disabled="true"`).
    pub disabled: BTreeMap<String, bool>,
    pub hidden: BTreeMap<String, bool>,
    /// List items (label, value) of menu lists and list boxes, by id.
    pub items: BTreeMap<String, Vec<(String, String)>>,
    /// Event handlers' code by (control id, event: `command`, `change`; the dialog's own
    /// under id `""`: `load`, `accept`, `cancel`).
    pub handlers: BTreeMap<(String, String), String>,
    /// `<script>` code, run before the dialog shows.
    pub scripts: Vec<String>,
    /// Set by `xmlui.accept()` / `cancel()` (`Some(true)` accept).
    pub dismissed: Option<bool>,
}

/// What the user did, as the host reports it, with the controls' values as they now are.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Accept(BTreeMap<String, String>),
    Cancel,
    /// A button (by id) was pressed.
    Command(String, BTreeMap<String, String>),
    /// A control's value changed.
    Change(String, BTreeMap<String, String>),
}

fn attr<'a>(e: &'a Element, k: &str) -> Option<&'a str> {
    e.attrs
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(k))
        .map(|(_, v)| v.as_str())
}

fn yes(v: Option<&str>) -> bool {
    v.is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

fn elements(e: &Element) -> impl Iterator<Item = &Element> {
    e.children.iter().filter_map(|n| match n {
        Node::Element(c) => Some(c),
        _ => None,
    })
}

fn text_of(e: &Element) -> String {
    e.children
        .iter()
        .filter_map(|n| match n {
            Node::Text(t) | Node::CData(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

/// Parses dialog XML (its root, or the first `dialog` inside it).
pub fn parse(xml: &str) -> Result<Dialog, String> {
    let root = ide_xfl::xml::parse(xml.trim_start_matches('\u{feff}').as_bytes())
        .map_err(|e| format!("XMLUI: {e}"))?;
    let dlg = if root.name.eq_ignore_ascii_case("dialog") {
        &root
    } else {
        elements(&root)
            .find(|c| c.name.eq_ignore_ascii_case("dialog"))
            .ok_or("XMLUI: no <dialog> element")?
    };
    let mut d = Dialog {
        title: attr(dlg, "title").unwrap_or_default().to_owned(),
        buttons: attr(dlg, "buttons")
            .unwrap_or("accept, cancel")
            .split(',')
            .map(|b| b.trim().to_ascii_lowercase())
            .filter(|b| !b.is_empty())
            .collect(),
        ..Default::default()
    };
    for (event, a) in [
        ("load", "onload"),
        ("accept", "onaccept"),
        ("cancel", "oncancel"),
    ] {
        if let Some(code) = attr(dlg, a) {
            d.handlers
                .insert((String::new(), event.into()), code.to_owned());
        }
    }
    let body = controls(dlg, &mut d);
    d.body = body;
    Ok(d)
}

fn controls(parent: &Element, d: &mut Dialog) -> Vec<Control> {
    elements(parent).filter_map(|e| control(e, d)).collect()
}

fn handlers(e: &Element, id: &str, d: &mut Dialog) {
    for (event, a) in [("command", "oncommand"), ("change", "onchange")] {
        if let Some(code) = attr(e, a) {
            d.handlers
                .insert((id.to_owned(), event.into()), code.to_owned());
        }
    }
    if yes(attr(e, "disabled")) {
        d.disabled.insert(id.to_owned(), true);
    }
    if yes(attr(e, "hidden")) {
        d.hidden.insert(id.to_owned(), true);
    }
}

fn control(e: &Element, d: &mut Dialog) -> Option<Control> {
    let tag = e.name.to_ascii_lowercase();
    let id = attr(e, "id").map(str::to_owned);
    let key = || id.clone().unwrap_or_default();
    if let Some(i) = &id {
        handlers(e, i, d);
    }
    let value = |d: &mut Dialog, v: String| {
        if let Some(i) = &id {
            d.values.insert(i.clone(), v);
        }
    };
    Some(match tag.as_str() {
        "vbox" | "box" | "groupbox" => Control::VBox(controls(e, d)),
        "hbox" => Control::HBox(controls(e, d)),
        "grid" => {
            let mut rows = Vec::new();
            for r in elements(e).filter(|c| c.name.eq_ignore_ascii_case("rows")) {
                for row in elements(r).filter(|c| c.name.eq_ignore_ascii_case("row")) {
                    rows.push(controls(row, d));
                }
            }
            if rows.is_empty() {
                // Rows inside columns (as Behaviors' dialogs nest them): one after another.
                Control::VBox(controls(e, d))
            } else {
                Control::Grid(rows)
            }
        }
        "targetlist" => {
            value(d, attr(e, "value").unwrap_or_default().to_owned());
            Control::TargetList {
                id: key(),
                class: attr(e, "class").map(str::to_owned),
            }
        }
        "columns" | "column" | "rows" | "row" => Control::VBox(controls(e, d)),
        "label" | "description" => {
            // Labels aren't returned, even with an id (legacy 5.5).
            let text = attr(e, "value")
                .map(str::to_owned)
                .unwrap_or_else(|| text_of(e));
            Control::Label { text, id }
        }
        "textbox" => {
            value(d, attr(e, "value").unwrap_or_default().to_owned());
            Control::TextBox {
                id: key(),
                size: attr(e, "size").and_then(|v| v.parse().ok()),
                multiline: yes(attr(e, "multiline")),
                max_length: attr(e, "maxlength").and_then(|v| v.parse().ok()),
            }
        }
        "checkbox" => {
            value(d, yes(attr(e, "checked")).to_string());
            Control::CheckBox {
                id: key(),
                label: attr(e, "label").unwrap_or_default().to_owned(),
            }
        }
        "radiogroup" => {
            // The group's value, else its first radio: legacy 5.5 ignores a radio's `selected`.
            let radios: Vec<(String, String)> = elements(e)
                .filter(|c| c.name.eq_ignore_ascii_case("radio"))
                .map(|r| {
                    let label = attr(r, "label").unwrap_or_default().to_owned();
                    let v = attr(r, "value").map_or_else(|| label.clone(), str::to_owned);
                    (label, v)
                })
                .collect();
            let v = attr(e, "value")
                .map(str::to_owned)
                .or_else(|| radios.first().map(|r| r.1.clone()))
                .unwrap_or_default();
            value(d, v);
            Control::RadioGroup { id: key(), radios }
        }
        "menulist" | "listbox" => {
            let item_tag = if tag == "menulist" {
                "menuitem"
            } else {
                "listitem"
            };
            let mut items = Vec::new();
            let mut selected = None;
            fn walk<'a>(e: &'a Element, tag: &str, out: &mut Vec<&'a Element>) {
                for c in elements(e) {
                    if c.name.eq_ignore_ascii_case(tag) {
                        out.push(c);
                    } else {
                        walk(c, tag, out);
                    }
                }
            }
            let mut found = Vec::new();
            walk(e, item_tag, &mut found);
            for m in found {
                let label = attr(m, "label").unwrap_or_default().to_owned();
                let v = attr(m, "value").map_or_else(|| label.clone(), str::to_owned);
                if yes(attr(m, "selected")) {
                    selected = Some(v.clone());
                }
                items.push((label, v));
            }
            // A menu list shows (and returns) its first item unless another is selected; a list box
            // returns nothing until one is.
            let first = (tag == "menulist")
                .then(|| items.first().map(|i| i.1.clone()))
                .flatten();
            let v = attr(e, "value")
                .map(str::to_owned)
                .or(selected)
                .or(first)
                .unwrap_or_default();
            value(d, v);
            d.items.insert(key(), items);
            if tag == "menulist" {
                Control::MenuList {
                    id: key(),
                    editable: yes(attr(e, "editable")),
                }
            } else {
                Control::ListBox {
                    id: key(),
                    rows: attr(e, "rows").and_then(|v| v.parse().ok()).unwrap_or(4),
                }
            }
        }
        // Legacy 5.5 returns a colour chip's and a slider's value empty until changed (their
        // `color`/`value` attributes didn't set them).
        "colorchip" => {
            value(d, attr(e, "value").unwrap_or_default().to_owned());
            Control::ColorChip { id: key() }
        }
        "popupslider" => {
            value(d, String::new());
            Control::PopupSlider {
                id: key(),
                min: attr(e, "minvalue")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0),
                max: attr(e, "maxvalue")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(100.0),
            }
        }
        "choosefile" => {
            value(d, attr(e, "value").unwrap_or_default().to_owned());
            Control::ChooseFile {
                id: key(),
                save: attr(e, "type").is_some_and(|t| t.eq_ignore_ascii_case("save")),
            }
        }
        // A button with an id comes back as an empty value.
        "button" => {
            value(d, String::new());
            Control::Button {
                id,
                label: attr(e, "label").unwrap_or_default().to_owned(),
            }
        }
        "separator" => Control::Separator,
        "spacer" => Control::Spacer,
        "property" => {
            value(d, attr(e, "value").unwrap_or_default().to_owned());
            return None;
        }
        "script" => {
            d.scripts.push(text_of(e));
            return None;
        }
        "menupop" | "menupopup" | "radio" | "menuitem" | "listitem" => return None,
        other => Control::Unsupported(other.to_owned()),
    })
}

impl Dialog {
    /// The result object's properties: every value, and `dismiss`.
    pub fn result(&self, accepted: bool) -> BTreeMap<String, String> {
        let mut out = self.values.clone();
        out.insert(
            "dismiss".into(),
            if accepted { "accept" } else { "cancel" }.into(),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_dialog() {
        let d = parse(
            r##"<?xml version="1.0"?>
<dialog title="Make Grid" buttons="accept, cancel" onload="init()">
  <script>function init() { fl.xmlui.set("rows", "3"); }</script>
  <grid><columns><column/><column/></columns>
    <rows>
      <row><label value="Rows:" control="rows"/><textbox id="rows" value="2" size="4"/></row>
      <row><label value="Color:"/><colorchip id="color" color="#FF0000"/></row>
    </rows>
  </grid>
  <checkbox id="snap" label="Snap" checked="true"/>
  <radiogroup id="shape"><radio label="Square" value="sq"/><radio label="Circle" value="ci" selected="true"/></radiogroup>
  <menulist id="kind" oncommand="changed()"><menupop>
    <menuitem label="One" value="1"/><menuitem label="Two" value="2" selected="true"/>
  </menupop></menulist>
  <property id="hidden" value="x"/>
  <button id="go" label="Go" oncommand="go()"/>
  <flash src="x.swf"/>
</dialog>"##,
        )
        .unwrap();
        assert_eq!(d.title, "Make Grid");
        assert_eq!(d.buttons, ["accept", "cancel"]);
        let v = |k: &str| d.values.get(k).map(String::as_str);
        assert_eq!(v("rows"), Some("2"));
        assert_eq!(v("color"), Some(""));
        assert_eq!(v("snap"), Some("true"));
        assert_eq!(v("shape"), Some("sq"));
        assert_eq!(v("kind"), Some("2"));
        assert_eq!(v("hidden"), Some("x"));
        assert_eq!(
            d.items["kind"],
            [("One".into(), "1".into()), ("Two".into(), "2".into())]
        );
        assert_eq!(d.handlers[&("go".into(), "command".into())], "go()");
        assert_eq!(d.handlers[&(String::new(), "load".into())], "init()");
        assert_eq!(d.scripts.len(), 1);
        assert!(d.body.contains(&Control::Unsupported("flash".into())));
        assert_eq!(d.result(false)["dismiss"], "cancel");
    }

    /// What legacy 5.5 returned for a dialog accepted untouched: every control's value as a string,
    /// labels left out, buttons empty.
    #[test]
    fn returns_what_legacy_returns() {
        let d = parse(include_str!("../tests/data/xmlui-probe.xml")).unwrap();
        let got: String = d
            .result(true)
            .iter()
            .map(|(k, v)| format!("{k}=[{v}] string\n"))
            .collect();
        assert_eq!(got, include_str!("../tests/data/xmlui-probe.legacy.txt"));
    }
}
