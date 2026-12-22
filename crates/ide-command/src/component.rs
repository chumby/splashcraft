//! Component parameters (the Component Inspector and Properties ▸ Component Parameters), as legacy
//! 5.5 keeps them: a component instance carries its component's `parametersAsXML` (one `<property>`
//! with an `<Inspectable>` per parameter) and a parameter's value is that Inspectable's
//! `defaultValue`, rewritten in place.

use crate::{Command, ElementPath, Error};
use ide_model::{Document, PageElement};

/// One parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub value: String,
    /// `Boolean`, `String`, `Number`, `List`, `Array`, `Color`, …
    pub kind: String,
    /// A List's choices.
    pub choices: Vec<String>,
    /// Shown only in the Component Inspector (legacy 5.5's `verbose="1"`).
    pub verbose: bool,
    /// The Component Inspector's group ("", "Other", "Size", …).
    pub category: String,
}

/// An Array parameter's values, as legacy 5.5's Values dialog writes them: joined by commas, a
/// comma inside a value written `&#2C` (`a&#2Cb,defaultValue` is `a,b` and `defaultValue`). Empty
/// is no values.
pub fn array_items(v: &str) -> Vec<String> {
    if v.is_empty() {
        return Vec::new();
    }
    v.split(',').map(|x| x.replace("&#2C", ",")).collect()
}

/// [`array_items`]' inverse.
pub fn write_array(items: &[String]) -> String {
    items
        .iter()
        .map(|x| x.replace(',', "&#2C"))
        .collect::<Vec<_>>()
        .join(",")
}

/// What the Properties row shows for an Array: `[a,b,defaultValue]`, `[]` when empty.
pub fn array_summary(v: &str) -> String {
    format!("[{}]", array_items(v).join(","))
}

/// The value the Values dialog's + gives a new Array item.
pub const ARRAY_NEW_ITEM: &str = "defaultValue";

/// An Object parameter's members, as legacy 5.5's Values dialog writes them: `name:value` pairs
/// joined by commas, a comma inside a value written `&#2C` (`a:x&#2Cy:z,varName:q` is `a` = `x,y:z`
/// and `varName` = `q`). Empty is no members.
pub fn object_items(v: &str) -> Vec<(String, String)> {
    array_items(v)
        .into_iter()
        .map(|m| match m.split_once(':') {
            Some((k, x)) => (k.to_owned(), x.to_owned()),
            None => (m, String::new()),
        })
        .collect()
}

/// [`object_items`]' inverse.
pub fn write_object(items: &[(String, String)]) -> String {
    let joined: Vec<String> = items.iter().map(|(k, x)| format!("{k}:{x}")).collect();
    write_array(&joined)
}

/// What the Properties row and Component Definition show for an Object: `{a: x,y:z,varName: q}`,
/// `{}` when empty.
pub fn object_summary(v: &str) -> String {
    let m: Vec<String> = object_items(v)
        .iter()
        .map(|(k, x)| format!("{k}: {x}"))
        .collect();
    format!("{{{}}}", m.join(","))
}

/// The member the Values dialog's + gives a new Object (Component Definition only; an
/// instance's Object has no + or −).
pub const OBJECT_NEW_ITEM: (&str, &str) = ("varName", "defaultValue");

/// Component Definition's Type menu, in legacy 5.5's order.
pub const PARAM_TYPES: [&str; 19] = [
    "Default",
    "Array",
    "Object",
    "List",
    "String",
    "Number",
    "Boolean",
    "Font Name",
    "Color",
    "Web Service Url",
    "Web Service Operation",
    "Collection Item",
    "Collection",
    "Category",
    "Class",
    "Video Cue Points",
    "Video Skin",
    "Video Content Path",
    "Video Preview",
];

/// The value a parameter gets when Component Definition's Type menu changes it to `kind`: `0`,
/// `false`, `Times`, `#000000`; nothing for an Array, Object, List, the cue points and the video's
/// skin and path; `defaultValue` else.
pub fn type_default(kind: &str) -> &'static str {
    match kind {
        "Number" => "0",
        "Boolean" => "false",
        "Font Name" => "Times",
        "Color" => "#000000",
        "Array" | "Object" | "List" | "Video Cue Points" | "Video Skin" | "Video Content Path" => {
            ""
        }
        _ => "defaultValue",
    }
}

/// A Collection parameter's value, as legacy 5.5 writes it: `<collection class>, <item class>,
/// <identifier>, <field count>`, then for each field its name, a type code and two empty values,
/// then `<item count>` and each item's field values, all joined by ", " (`fl.data.DataProvider,
/// fl.data.SimpleCollectionItem, item, 2, label, 5, , , data, 5, , , 1, a, b, `). An empty one has
/// no fields yet (`…, item, 0, 0`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Collection {
    pub class: String,
    pub item_class: String,
    pub identifier: String,
    /// Name, type code and the two values legacy 5.5 leaves empty.
    pub fields: Vec<[String; 4]>,
    /// Each item's values, one per field.
    pub items: Vec<Vec<String>>,
}

impl Collection {
    pub fn parse(v: &str) -> Option<Self> {
        let mut t = v.split(", ");
        let mut c = Self {
            class: t.next()?.to_owned(),
            item_class: t.next()?.to_owned(),
            identifier: t.next()?.to_owned(),
            ..Self::default()
        };
        let nf: usize = t.next()?.trim().parse().ok()?;
        for _ in 0..nf {
            let mut f: [String; 4] = Default::default();
            for x in &mut f {
                *x = t.next()?.to_owned();
            }
            c.fields.push(f);
        }
        let ni: usize = t.next()?.trim().parse().ok()?;
        for _ in 0..ni {
            let mut it = Vec::new();
            for _ in 0..nf {
                it.push(t.next().unwrap_or("").to_owned());
            }
            c.items.push(it);
        }
        Some(c)
    }

    /// The value text, as [`Self::parse`] reads it.
    pub fn write(&self) -> String {
        let mut t = vec![
            self.class.clone(),
            self.item_class.clone(),
            self.identifier.clone(),
            self.fields.len().to_string(),
        ];
        for f in &self.fields {
            t.extend(f.iter().cloned());
        }
        t.push(self.items.len().to_string());
        if self.items.is_empty() && self.fields.is_empty() {
            return t.join(", ");
        }
        for it in &self.items {
            t.extend(it.iter().cloned());
        }
        t.join(", ")
    }

    /// The fields new items get: the collection's own, else the item class's (legacy 5.5's
    /// `fl.data.SimpleCollectionItem`: label and data, type code 5; TileList's
    /// `fl.data.TileListCollectionItem`: label and source, type code 5).
    pub fn item_fields(&self) -> Vec<[String; 4]> {
        if !self.fields.is_empty() {
            return self.fields.clone();
        }
        let names: &[&str] = match self.item_class.as_str() {
            "fl.data.SimpleCollectionItem" => &["label", "data"],
            "fl.data.TileListCollectionItem" => &["label", "source"],
            _ => &[],
        };
        names
            .iter()
            .map(|n| [(*n).to_owned(), "5".into(), String::new(), String::new()])
            .collect()
    }

    /// The Values dialog's +: an item whose first field is `<field><k>` (`label0`, `label1`, …; k
    /// the item count), the others empty. False when the item class's fields aren't known.
    pub fn add_item(&mut self) -> bool {
        if self.fields.is_empty() {
            self.fields = self.item_fields();
        }
        let Some(first) = self.fields.first() else {
            return false;
        };
        let mut it = vec![String::new(); self.fields.len()];
        it[0] = format!("{}{}", first[0], self.items.len());
        self.items.push(it);
        true
    }

    /// The Properties row's text: `[{label:a,data:b},{…}]`.
    pub fn summary(&self) -> String {
        let items: Vec<String> = self
            .items
            .iter()
            .map(|it| {
                let kv: Vec<String> = self
                    .fields
                    .iter()
                    .zip(it)
                    .map(|(f, v)| format!("{}:{v}", f[0]))
                    .collect();
                format!("{{{}}}", kv.join(","))
            })
            .collect();
        format!("[{}]", items.join(","))
    }
}

/// The `parametersAsXML` text of an instance (or a component item).
fn params_text(extra: &ide_model::xmlmap::Extra) -> Option<String> {
    extra.children.iter().find_map(|(_, n)| match n {
        ide_xfl::xml::Node::Element(e) if e.name == "parametersAsXML" => Some(e.text()),
        _ => None,
    })
}

/// The parameters of a parametersAsXML text, in order.
pub fn parse(text: &str) -> Vec<Param> {
    let Ok(x) = ide_xfl::xml::parse(format!("<p>{text}</p>").as_bytes()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    x.walk(&mut |e| {
        if e.name == "Inspectable" {
            out.push(Param {
                name: e.attr("name").unwrap_or("").to_owned(),
                value: e.attr("defaultValue").unwrap_or("").to_owned(),
                kind: e.attr("type").unwrap_or("String").to_owned(),
                choices: e.attr("enumeration").map(list_choices).unwrap_or_default(),
                verbose: e.attr("verbose") == Some("1"),
                category: e.attr("category").unwrap_or("").to_owned(),
            });
        }
    });
    out
}

/// A component instance's parameters (`None`: not a component instance).
pub fn params(doc: &Document, path: &ElementPath) -> Option<Vec<Param>> {
    let e = crate::element(doc, path)?;
    if let PageElement::SymbolInstance(i) = e
        && let Some(t) = brought_up(doc, i)
    {
        return Some(parse(&t));
    }
    params_of(e)
}

/// A List's choices as its `enumeration` holds them: a comma in one is `&#2C`, as in an Array.
fn list_choices(v: &str) -> Vec<String> {
    v.split(',').map(|x| x.replace("&#2C", ",")).collect()
}

/// A `parametersAsXML` text cut after each `</property>`: each parameter's part with its
/// name and type. `None` unless each part has one parameter.
fn blocks(text: &str) -> Option<Vec<(&str, Param)>> {
    const END: &str = "</property>";
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(END) {
        let mut end = i + END.len();
        end += rest[end..].len() - rest[end..].trim_start_matches(['\r', '\n']).len();
        let [p] = &parse(&rest[..end])[..] else {
            return None;
        };
        out.push((&rest[..end], p.clone()));
        rest = &rest[end..];
    }
    rest.trim().is_empty().then_some(out)
}

/// The parameters of instance `i` as its component's definition has them now, when they aren't so
/// already: those of the definition, in its order, each with the instance's own value (and a List's
/// choices) if it had one of that name and type. Legacy 5.5 brings an instance up to its component
/// so when it is selected, read by a script or published.
pub fn brought_up(doc: &Document, i: &ide_model::SymbolInstance) -> Option<String> {
    if !i.is_component() {
        return None;
    }
    let item = crate::library::symbol_item(doc, i.library_item_name.as_deref()?)?;
    bring_up(&params_text(&item.extra)?, &params_text(&i.extra)?)
}

fn bring_up(definition: &str, own: &str) -> Option<String> {
    if definition == own {
        return None;
    }
    let (def, own_blocks) = (blocks(definition)?, blocks(own)?);
    let mut left: Vec<&Param> = own_blocks.iter().map(|b| &b.1).collect();
    let mut out = String::new();
    for (text, d) in &def {
        let mine = (left.iter())
            .position(|p| p.name == d.name && p.kind == d.kind)
            .map(|k| left.remove(k));
        let Some(mine) = mine else {
            out += text;
            continue;
        };
        let mut t = (*text).to_owned();
        if mine.value != d.value {
            t = set_attr_in(&t, &d.name, "defaultValue", &mine.value)?;
        }
        if mine.choices != d.choices {
            t = set_attr_in(&t, &d.name, "enumeration", &write_array(&mine.choices)).unwrap_or(t);
        }
        out += &t;
    }
    (parse(&out) != own_blocks.iter().map(|b| b.1.clone()).collect::<Vec<_>>()).then_some(out)
}

/// `doc` with every component instance brought up to its definition ([`brought_up`]), for
/// publishing. `None` when all of them are.
pub fn all_brought_up(doc: &Document) -> Option<Document> {
    use ide_model::{Item, List, Timeline};
    let definitions: std::collections::HashMap<&str, String> = (doc.symbols.values())
        .filter(|s| s.item.is_component())
        .filter_map(|s| Some((s.item.name.as_deref()?, params_text(&s.item.extra)?)))
        .collect();
    if definitions.is_empty() {
        return None;
    }
    fn elements(
        l: &mut List<PageElement>,
        definitions: &std::collections::HashMap<&str, String>,
    ) -> bool {
        let mut changed = false;
        for e in l.items.iter_mut() {
            match e {
                Item::Typed(PageElement::Group(g)) => {
                    if let Some(m) = &mut g.members {
                        changed |= elements(m, definitions);
                    }
                }
                Item::Typed(PageElement::SymbolInstance(i)) if i.is_component() => {
                    let new = (i.library_item_name.as_deref())
                        .and_then(|n| definitions.get(n))
                        .and_then(|d| bring_up(d, &params_text(&i.extra)?));
                    if let Some(t) = new {
                        set_params_text(i, t);
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        changed
    }
    let timelines = |l: &mut Option<List<Timeline>>| {
        let mut changed = false;
        for f in (l.iter_mut().flat_map(|l| l.iter_mut()))
            .flat_map(|t| t.layers.iter_mut())
            .flat_map(|l| l.iter_mut())
            .flat_map(|l| l.frames.iter_mut())
            .flat_map(|l| l.iter_mut())
        {
            if let Some(e) = &mut f.elements {
                changed |= elements(e, &definitions);
            }
        }
        changed
    };
    let mut new = doc.clone();
    let mut changed = timelines(&mut new.dom.timelines);
    for (k, s) in &doc.symbols {
        let mut file = s.clone().into_inner();
        if timelines(&mut file.item.timeline) {
            new.symbols.insert(k.clone(), file.into());
            changed = true;
        }
    }
    changed.then_some(new)
}

fn set_params_text(i: &mut ide_model::SymbolInstance, text: String) {
    for (_, n) in i.extra.children.iter_mut() {
        if let ide_xfl::xml::Node::Element(e) = n
            && e.name == "parametersAsXML"
        {
            e.children = vec![ide_xfl::xml::Node::CData(text)];
            return;
        }
    }
}

/// [`params`] of the element itself.
pub fn params_of(e: &PageElement) -> Option<Vec<Param>> {
    match e {
        PageElement::SymbolInstance(i) if i.is_component() || i.is_compiled_clip() => {
            Some(params_text(&i.extra).map(|t| parse(&t)).unwrap_or_default())
        }
        _ => None,
    }
}

fn escape(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `text` with parameter `name`'s `defaultValue` set to `value` (the rest unchanged).
pub fn set_in(text: &str, name: &str, value: &str) -> Option<String> {
    set_attr_in(text, name, "defaultValue", value)
}

/// `text` with attribute `attr` of parameter `name` set to `value` (it must be there).
fn set_attr_in(text: &str, name: &str, attr: &str, value: &str) -> Option<String> {
    let tag = format!("<Inspectable name=\"{}\"", escape(name));
    let at = text.find(&tag)?;
    let end = at + text[at..].find('>')?;
    let head = &text[at..end];
    let key = format!(" {attr}=\"");
    let v = head.find(&key)? + key.len();
    let close = v + head[v..].find('"')?;
    Some(format!(
        "{}{}{}",
        &text[..at + v],
        escape(value),
        &text[at + close..]
    ))
}

/// Sets parameter `name` of the component instances at `paths` (others skipped).
pub fn set(
    doc: &Document,
    paths: &[ElementPath],
    name: &str,
    value: &str,
) -> Result<Command, Error> {
    set_attrs(doc, paths, name, &[("defaultValue", value)])
}

/// Sets List parameter `name`'s choices and chosen value (JSFL `parameter.insertItem`,
/// `removeItem`, `listIndex`).
pub fn set_list(
    doc: &Document,
    paths: &[ElementPath],
    name: &str,
    choices: &[String],
    value: &str,
) -> Result<Command, Error> {
    let list = write_array(choices);
    set_attrs(
        doc,
        paths,
        name,
        &[("enumeration", &list), ("defaultValue", value)],
    )
}

/// Sets several parameters of the component instances at `paths` at once (one step: a
/// video's source with the cue points it brings).
pub fn set_values(
    doc: &Document,
    paths: &[ElementPath],
    values: &[(&str, &str)],
) -> Result<Command, Error> {
    let edits: Vec<(&str, &str, &str)> = values
        .iter()
        .map(|(n, v)| (*n, "defaultValue", *v))
        .collect();
    set_many(doc, paths, &edits)
}

fn set_attrs(
    doc: &Document,
    paths: &[ElementPath],
    name: &str,
    attrs: &[(&str, &str)],
) -> Result<Command, Error> {
    let edits: Vec<(&str, &str, &str)> = attrs.iter().map(|(k, v)| (name, *k, *v)).collect();
    set_many(doc, paths, &edits)
}

/// Sets `(parameter, attribute, value)` edits on the instances at `paths`.
fn set_many(
    doc: &Document,
    paths: &[ElementPath],
    edits: &[(&str, &str, &str)],
) -> Result<Command, Error> {
    let mut cmds = Vec::new();
    for p in paths {
        let Some(PageElement::SymbolInstance(i)) = crate::element(doc, p) else {
            continue;
        };
        if !i.is_component() && !i.is_compiled_clip() {
            continue;
        }
        let up = brought_up(doc, i);
        let mut i = i.clone();
        if let Some(t) = up {
            set_params_text(&mut i, t);
        }
        let mut changed = false;
        for (_, n) in i.extra.children.iter_mut() {
            if let ide_xfl::xml::Node::Element(e) = n
                && e.name == "parametersAsXML"
                && let Some(t) = edits
                    .iter()
                    .try_fold(e.text(), |t, (n, k, v)| set_attr_in(&t, n, k, v))
                && t != e.text()
            {
                e.children = vec![ide_xfl::xml::Node::CData(t)];
                changed = true;
            }
        }
        if changed {
            cmds.push(Command::Replace {
                path: p.clone(),
                element: Box::new(PageElement::SymbolInstance(i)),
            });
        }
    }
    if cmds.is_empty() {
        return Err(Error::Unsupported);
    }
    Ok(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_rewrites_the_default() {
        let t = "   <property id=\"label\">\n      <Inspectable name=\"label\" variable=\"label\" category=\"\" verbose=\"0\" defaultValue=\"Label\" type=\"String\"/>\n   </property>\n   <property id=\"p\">\n      <Inspectable name=\"p\" defaultValue=\"right\" enumeration=\"left,right\" type=\"List\"/>\n   </property>\n";
        let p = parse(t);
        assert_eq!(
            (p[0].name.as_str(), p[0].value.as_str()),
            ("label", "Label")
        );
        assert_eq!(p[1].choices, ["left", "right"]);
        let u = set_in(t, "label", "Go & \"run\"").unwrap();
        assert!(u.contains("defaultValue=\"Go &amp; &quot;run&quot;\" type=\"String\""));
        assert_eq!(parse(&u)[0].value, "Go & \"run\"");
        assert_eq!(u.len(), t.len() - 5 + 24);
        assert!(set_in(t, "nope", "x").is_none());
    }
}

/// A parameter in Component Definition's table.
#[derive(Debug, Clone, PartialEq)]
pub struct DefParam {
    pub name: String,
    /// The variable it sets (legacy 5.5 writes the name when it is left empty).
    pub variable: String,
    pub value: String,
    /// `Default`, `String`, `Number`, `Boolean`, `List`, `Array`, `Object`, `Color`, …
    pub kind: String,
    /// A List's choices (`value` is the one ticked).
    pub choices: Vec<String>,
    /// Its part of the saved text: what the dialog doesn't show (its category, whether only the
    /// Component Inspector lists it) is kept.
    source: Option<String>,
}

impl DefParam {
    /// The parameter saved as `text`.
    fn read(text: &str) -> Option<Self> {
        let x = ide_xfl::xml::parse(format!("<p>{text}</p>").as_bytes()).ok()?;
        let mut p = None;
        x.walk(&mut |e| {
            if e.name == "Inspectable" {
                let of = |k: &str| e.attr(k).unwrap_or("").to_owned();
                p = Some(DefParam {
                    name: of("name"),
                    variable: of("variable"),
                    value: of("defaultValue"),
                    kind: e.attr("type").unwrap_or("Default").to_owned(),
                    choices: e.attr("enumeration").map(list_choices).unwrap_or_default(),
                    source: Some(text.to_owned()),
                });
            }
        });
        p
    }

    /// Its text: as it was if it wasn't edited.
    fn write(&self) -> String {
        let was = self.source.as_deref().and_then(DefParam::read);
        if let (Some(t), true) = (&self.source, was.as_ref() == Some(self)) {
            return t.clone();
        }
        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut id = self.name.clone();
        if let (Some(t), Some(was)) = (&self.source, &was)
            && let Ok(x) = ide_xfl::xml::parse(format!("<p>{t}</p>").as_bytes())
        {
            x.walk(&mut |e| {
                if e.name == "Inspectable" {
                    attrs = e.attrs.clone();
                } else if e.name == "property" && was.name == self.name {
                    id = e.attr("id").unwrap_or(&self.name).to_owned();
                }
            });
        }
        if attrs.is_empty() {
            attrs = [
                "name",
                "variable",
                "category",
                "verbose",
                "defaultValue",
                "type",
            ]
            .map(|k| (k.to_owned(), String::new()))
            .to_vec();
            attrs[3].1 = "0".into();
        }
        let mut set = |k: &str, v: &str| match attrs.iter_mut().find(|a| a.0 == k) {
            Some(a) => a.1 = v.to_owned(),
            None => attrs.push((k.to_owned(), v.to_owned())),
        };
        set("name", &self.name);
        let var = if self.variable.is_empty() {
            &self.name
        } else {
            &self.variable
        };
        set("variable", var);
        set("defaultValue", &self.value);
        set("type", &self.kind);
        // A List's choices, between its value and its type.
        attrs.retain(|a| a.0 != "enumeration");
        if self.kind == "List" && !self.choices.is_empty() {
            let at = (attrs.iter().position(|a| a.0 == "defaultValue")).map_or(0, |i| i + 1);
            attrs.insert(at, ("enumeration".into(), write_array(&self.choices)));
        }
        let attrs: String = (attrs.iter())
            .map(|(k, v)| format!(" {k}=\"{}\"", escape(v)))
            .collect();
        format!(
            "   <property id=\"{}\">\n      <Inspectable{attrs}/>\n   </property>\n",
            escape(&id)
        )
    }

    /// The row the dialog's + adds (varName, defaultValue, Default).
    pub fn new_row() -> Self {
        DefParam {
            name: "varName".into(),
            variable: String::new(),
            value: "defaultValue".into(),
            kind: "Default".into(),
            choices: Vec::new(),
            source: None,
        }
    }
}

/// Where a Custom UI or Live Preview SWF is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SwfKind {
    #[default]
    None,
    /// Read from its file (`…ScmSourceFilename`).
    External,
    /// Copied into the document (`…ScmHRef`, a file in `bin/`).
    Embedded,
}

/// A component's Custom UI or Live Preview SWF.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SwfSetting {
    pub kind: SwfKind,
    /// The SWF's file (its full path).
    pub path: String,
    /// Embedded: its file in `bin/` already.
    pub href: Option<String>,
    /// Embedded: the SWF read from `path` (Browse…, Update), to store on OK.
    pub data: Option<Vec<u8>>,
}

impl SwfSetting {
    /// The main dialog's row: "(none)", else "ui.swf (external)" / "(embedded)".
    pub fn summary(&self) -> String {
        let file = self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path);
        match self.kind {
            SwfKind::None => "(none)".into(),
            SwfKind::External => format!("{file} (external)"),
            SwfKind::Embedded => format!("{file} (embedded)"),
        }
    }
}

/// Component Description.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Description {
    #[default]
    None,
    /// A Help panel item, by its path (`Top Level/Array`): `descriptionType="reference"`.
    Reference(String),
    /// Plain text: `descriptionType="text"`.
    Text(String),
}

/// A custom icon: 18 × 18 pixels, B G R A, top row first (`<CustomIcon>`'s `.dat` in `bin/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomIcon {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    /// Its file in `bin/` already.
    pub href: Option<String>,
}

/// The icon menu's named icons, `customIconID` 0, 1, … (legacy 5.5's words, "Heirarchical"
/// included), then Custom….
pub const ICONS: [&str; 25] = [
    "Default Icon",
    "Button Icon",
    "Checkbox Icon",
    "Radio Button Icon",
    "Select Text Icon",
    "Scroll Bar Icon",
    "Scrolling Text Icon",
    "Scrolling Image Icon",
    "Menu Icon",
    "Combo Box Icon",
    "Record Set Icon",
    "Data Grid Icon",
    "ActionScript Component Icon",
    "Server Connectivity Icon",
    "Heirarchical Menu Icon",
    "Play Control Icon",
    "Pause Control Icon",
    "Play/Pause Control Icon",
    "Stop Control Icon",
    "Back Control Icon",
    "Forward Control Icon",
    "Mute Control Icon",
    "Volume Control Icon",
    "Seek Bar Control Icon",
    "Buffering Control Icon",
];

/// Require minimum player version's menu: the players of `publish_settings::PLAYERS` up to 10.2
/// (their indices); the SWF version is saved (Player 8: "8"; 10 & 10.1 as 10 and 10.2 as 11
/// assumed).
pub const MIN_PLAYERS: std::ops::Range<usize> = 0..7;

/// Component Definition…'s settings of a symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub params: Vec<DefParam>,
    /// Its ActionScript class (`actionscriptClass`).
    pub class: String,
    pub custom_ui: SwfSetting,
    pub live_preview: SwfSetting,
    pub description: Description,
    /// The icon menu's choice (`ICONS`), unless `custom_icon`.
    pub icon: u32,
    pub custom_icon: Option<CustomIcon>,
    pub locked: bool,
    pub display: bool,
    pub tooltip: String,
    /// Edit frame, from 1.
    pub edit_frame: u32,
    /// Require minimum player version: a SWF version (`MIN_PLAYERS`).
    pub min_player: Option<u32>,
    /// Require minimum ActionScript version: 1, 2 or 3.
    pub min_as: Option<u32>,
}

impl Default for Definition {
    /// A symbol not yet a component, as the dialog opens on it.
    fn default() -> Self {
        Definition {
            params: Vec::new(),
            class: String::new(),
            custom_ui: SwfSetting::default(),
            live_preview: SwfSetting::default(),
            description: Description::None,
            icon: 0,
            custom_icon: None,
            locked: true,
            display: false,
            tooltip: String::new(),
            edit_frame: 1,
            min_player: None,
            min_as: None,
        }
    }
}

/// The parameters' `parametersAsXML` text, as legacy 5.5 writes it (three-space indents, one
/// `<property>` per parameter).
pub fn params_xml(params: &[DefParam]) -> String {
    params.iter().map(DefParam::write).collect()
}

/// Symbol `name`'s Component Definition (the defaults for a symbol that isn't a component).
pub fn definition(doc: &Document, name: &str) -> Option<Definition> {
    let it = crate::library::symbol_item(doc, name)?;
    if !it.is_component() {
        return Some(Definition::default());
    }
    let text = params_text(&it.extra).unwrap_or_default();
    let params: Vec<DefParam> = match blocks(&text) {
        Some(b) => b.iter().filter_map(|(t, _)| DefParam::read(t)).collect(),
        // Not written as legacy 5.5 writes them: without what the dialog doesn't show.
        None => (parse(&text).into_iter())
            .map(|p| DefParam {
                variable: p.name.clone(),
                name: p.name,
                value: p.value,
                kind: p.kind,
                choices: p.choices,
                source: None,
            })
            .collect(),
    };
    let swf = |href: &Option<String>, path: &Option<String>| SwfSetting {
        kind: match (href, path) {
            (Some(_), _) => SwfKind::Embedded,
            (None, Some(_)) => SwfKind::External,
            _ => SwfKind::None,
        },
        path: path.clone().unwrap_or_default(),
        href: href.clone(),
        data: None,
    };
    let text = it.symbol_description.clone().unwrap_or_default();
    let custom_icon = it.extra.children.iter().find_map(|(_, n)| match n {
        ide_xfl::xml::Node::Element(e) if e.name == "customIcon" => e
            .children
            .iter()
            .find_map(|c| match c {
                ide_xfl::xml::Node::Element(c) if c.name == "CustomIcon" => Some(c),
                _ => None,
            })
            .map(|c| {
                let num = |k: &str| c.attr(k).and_then(|v| v.parse().ok()).unwrap_or(18);
                let href = c.attr("href").map(str::to_owned);
                CustomIcon {
                    width: num("width"),
                    height: num("height"),
                    bgra: href
                        .as_deref()
                        .and_then(|h| doc.other.get(&format!("bin/{h}")))
                        .map(<[u8]>::to_vec)
                        .unwrap_or_default(),
                    href,
                }
            }),
        _ => None,
    });
    Some(Definition {
        params,
        class: it.actionscript_class.clone().unwrap_or_default(),
        custom_ui: swf(&it.custom_ui_scm_href, &it.custom_ui_scm_source_filename),
        live_preview: swf(
            &it.live_preview_scm_href,
            &it.live_preview_scm_source_filename,
        ),
        description: match it.description_type.as_deref() {
            Some("reference") => Description::Reference(text),
            Some("text") => Description::Text(text),
            _ => Description::None,
        },
        icon: it.custom_icon_id.unwrap_or(0),
        custom_icon,
        locked: it.parameters_are_locked != Some(false),
        display: it.display_as_component != Some(false),
        tooltip: it.tooltip.clone().unwrap_or_default(),
        edit_frame: it.edit_frame_index.unwrap_or(1).max(1),
        min_player: it.required_minimum_player_version.filter(|v| *v > 0),
        min_as: it.required_minimum_as_version.filter(|v| *v > 0),
    })
}

/// Component Definition…'s OK: symbol `name` made a component (`DOMComponentItem`) with `def`, as
/// legacy 5.5 saves one: `tooltip` when set, `customIconID="0"`, `actionscriptClass`,
/// `persistLivePreview11="true"`, `editFrameIndex`, `requiredMinimumPlayerVersion="0"`,
/// `requiredMinimumASVersion="0"`, `parametersAreLocked`, a `linkageIdentifier` of its name, and
/// the parameters as a `parametersAsXML` CDATA section. (`displayAsComponent="false"` when Display
/// in Components panel is off is assumed from compiled clips; the probe only saw it on.)
pub fn define(doc: &Document, name: &str, def: &Definition, now: u64) -> Result<Command, Error> {
    let mut new = doc.clone();
    // The files embedded SWFs and a custom icon go to (`bin/`), new ones named as legacy 5.5 names
    // them (`V` and letters and digits); the item's old ones no longer used go.
    let mut files: Vec<(String, Option<ide_model::Shared<Vec<u8>>>)> = Vec::new();
    let mut taken: Vec<String> = doc
        .other
        .paths()
        .filter_map(|p| p.strip_prefix("bin/").map(str::to_owned))
        .collect();
    let mut fresh = |ext: &str| {
        let mut k = now;
        loop {
            let h = format!("V{}.{ext}", base36(k).to_uppercase());
            if !taken.contains(&h) {
                taken.push(h.clone());
                return h;
            }
            k += 1;
        }
    };
    let old = crate::library::symbol_item(doc, name).ok_or(Error::NoElement)?;
    let was_component = old.is_component();
    let was = definition(doc, name).unwrap_or_default();
    // The preview legacy 5.5 made itself of the live preview (ActionScript 3.0) goes with it.
    let new_preview = was.live_preview != def.live_preview;
    let old_hrefs: Vec<String> = (named_files(old).into_iter())
        .filter(|(k, _)| new_preview || k != PREVIEW_11)
        .map(|(_, h)| h)
        .collect();
    // Those of other items (a duplicate's) stay.
    let others: Vec<String> = (doc.symbols.values())
        .filter(|s| s.item.name.as_deref() != Some(name))
        .flat_map(|s| named_files(&s.item))
        .map(|(_, h)| h)
        .collect();
    let mut store =
        |s: &SwfSetting, files: &mut Vec<(String, Option<ide_model::Shared<Vec<u8>>>)>| {
            if s.kind != SwfKind::Embedded {
                return None;
            }
            match (&s.data, &s.href) {
                (Some(d), _) => {
                    let h = fresh("swf");
                    files.push((format!("bin/{h}"), Some(d.clone().into())));
                    Some(h)
                }
                (None, h) => h.clone(),
            }
        };
    let ui_href = store(&def.custom_ui, &mut files);
    let lp_href = store(&def.live_preview, &mut files);
    let icon_href = def.custom_icon.as_ref().map(|c| match &c.href {
        Some(h) if doc.other.get(&format!("bin/{h}")) == Some(&c.bgra[..]) => h.clone(),
        _ => {
            let h = fresh("dat");
            files.push((format!("bin/{h}"), Some(c.bgra.clone().into())));
            h
        }
    });
    let kept: Vec<&String> = [&ui_href, &lp_href, &icon_href]
        .into_iter()
        .flatten()
        .collect();
    for h in old_hrefs {
        if !kept.contains(&&h) && !others.contains(&h) {
            files.push((format!("bin/{h}"), None));
        }
    }
    let it = crate::library::symbol_item_mut(&mut new, name).ok_or(Error::NoElement)?;
    it.meta.set_element_name("DOMComponentItem");
    it.tooltip = (!def.tooltip.is_empty()).then(|| def.tooltip.clone());
    it.display_as_component = (!def.display).then_some(false);
    it.custom_icon_id = Some(if def.custom_icon.is_some() {
        0
    } else {
        def.icon
    });
    let (kind, text) = match &def.description {
        Description::None => (None, None),
        Description::Reference(t) => (Some("reference"), Some(t.clone())),
        Description::Text(t) => (Some("text"), Some(t.clone())),
    };
    it.description_type = kind.map(str::to_owned);
    it.symbol_description = text;
    // Left out with no class.
    it.actionscript_class = (!def.class.is_empty()).then(|| def.class.clone());
    let path = |s: &SwfSetting| (s.kind != SwfKind::None).then(|| s.path.clone());
    it.live_preview_scm_href = lp_href;
    it.live_preview_scm_source_filename = path(&def.live_preview);
    it.persist_live_preview11 = Some(true);
    it.custom_ui_scm_href = ui_href;
    it.custom_ui_scm_source_filename = path(&def.custom_ui);
    it.edit_frame_index = Some(def.edit_frame.max(1));
    it.required_minimum_player_version = Some(def.min_player.unwrap_or(0));
    it.required_minimum_as_version = Some(def.min_as.unwrap_or(0));
    it.parameters_are_locked = Some(def.locked);
    if new_preview {
        (it.extra.attrs).retain(|(k, _)| k != PREVIEW_11 && k != "livePreview11ScmSourceFilename");
    }
    // The custom icon: `<customIcon><CustomIcon …/></customIcon>` last.
    let new_icon = was.custom_icon != def.custom_icon;
    if new_icon {
        it.extra.children.retain(
            |(_, n)| !matches!(n, ide_xfl::xml::Node::Element(e) if e.name == "customIcon"),
        );
    }
    if let (Some(c), Some(h), true) = (&def.custom_icon, &icon_href, new_icon) {
        let mut ci = ide_xfl::xml::Element::new("CustomIcon");
        ci.set_attr("rowByteCount", (c.width * 4).to_string());
        ci.set_attr("colorDepth", "32");
        ci.set_attr("width", c.width.to_string());
        ci.set_attr("height", c.height.to_string());
        ci.set_attr("frameRight", (c.width * 20).to_string());
        ci.set_attr("frameBottom", (c.height * 20).to_string());
        ci.set_attr("isTransparent", "true");
        ci.set_attr("href", h);
        let mut wrap = ide_xfl::xml::Element::new("customIcon");
        wrap.children.push(ide_xfl::xml::Node::Element(ci));
        it.extra
            .children
            .push((1, ide_xfl::xml::Node::Element(wrap)));
    }
    if !was_component && it.linkage_identifier.is_none() && it.linkage_export_for_as == Some(true) {
        it.linkage_identifier = Some(name.rsplit('/').next().unwrap_or(name).to_owned());
    }
    it.last_modified = Some(now);
    // The parameters (none: no `parametersAsXML`), before a custom icon.
    let kids = &mut it.extra.children;
    let is = |n: &ide_xfl::xml::Node, name: &str| matches!(n, ide_xfl::xml::Node::Element(e) if e.name == name);
    let at = kids.iter().position(|(_, n)| is(n, "parametersAsXML"));
    if def.params.is_empty() {
        if let Some(i) = at {
            kids.remove(i);
        }
    } else {
        let mut x = ide_xfl::xml::Element::new("parametersAsXML");
        x.children
            .push(ide_xfl::xml::Node::CData(params_xml(&def.params)));
        match at {
            Some(i) => kids[i].1 = ide_xfl::xml::Node::Element(x),
            None => {
                let i = kids
                    .iter()
                    .position(|(_, n)| is(n, "customIcon"))
                    .unwrap_or(kids.len());
                kids.insert(i, (1, ide_xfl::xml::Node::Element(x)));
            }
        }
    }
    let mut c = crate::library::symbols_diff(doc, &new);
    if !files.is_empty() {
        let set = Command::SetLibrary {
            media: doc.dom.media.clone(),
            files,
        };
        c = match c {
            Command::Batch(mut v) => {
                v.push(set);
                Command::Batch(v)
            }
            c => Command::Batch(vec![c, set]),
        };
    }
    Ok(c)
}

const PREVIEW_11: &str = "livePreview11ScmHRef";

/// The files in `bin/` a component names, each with the attribute that does.
fn named_files(it: &ide_model::SymbolItem) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for h in [&it.custom_ui_scm_href, &it.live_preview_scm_href] {
        out.extend(h.iter().map(|h| (String::new(), h.clone())));
    }
    out.extend(
        (it.extra.attrs.iter())
            .filter(|(k, _)| k == PREVIEW_11)
            .cloned(),
    );
    for (_, n) in &it.extra.children {
        if let ide_xfl::xml::Node::Element(e) = n
            && e.name == "customIcon"
        {
            for c in e.elements() {
                out.extend(
                    c.attr("href")
                        .map(|h| ("customIcon".to_owned(), h.to_owned())),
                );
            }
        }
    }
    out
}

/// `n` in base 36 (digits, then a–z).
fn base36(mut n: u64) -> String {
    let mut s = Vec::new();
    loop {
        let d = (n % 36) as u8;
        s.push(if d < 10 { b'0' + d } else { b'a' + d - 10 });
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

#[cfg(test)]
mod collection_tests {
    #[test]
    fn arrays_as_legacy_writes_them() {
        use super::{array_items, array_summary, write_array};
        // Fla: the List's labels after the Values dialog.
        let v = "a&#2Cb,defaultValue";
        assert_eq!(array_items(v), ["a,b", "defaultValue"]);
        assert_eq!(write_array(&array_items(v)), v);
        assert_eq!(array_summary(v), "[a,b,defaultValue]");
        assert_eq!(array_summary(""), "[]");
        assert!(array_items("").is_empty());
    }

    #[test]
    fn objects_as_legacy_writes_them() {
        use super::{object_items, object_summary, type_default, write_object};
        // `a` = `x,y:z`, then `varName` = `q`.
        let v = "a:x&#2Cy:z,varName:q";
        let m = object_items(v);
        assert_eq!(
            m,
            [("a".into(), "x,y:z".into()), ("varName".into(), "q".into())]
        );
        assert_eq!(write_object(&m), v);
        assert_eq!(object_summary(v), "{a: x,y:z,varName: q}");
        assert_eq!(object_summary(""), "{}");
        assert!(object_items("").is_empty());
        assert_eq!(type_default("Font Name"), "Times");
        assert_eq!(type_default("Object"), "");
        assert_eq!(type_default("Class"), "defaultValue");
    }

    use super::Collection;

    /// Legacy 5.5's values: empty, then two items added with +.
    #[test]
    fn collections_as_legacy_writes_them() {
        let empty = "fl.data.DataProvider, fl.data.SimpleCollectionItem, item, 0, 0";
        let mut c = Collection::parse(empty).unwrap();
        assert_eq!(c.write(), empty);
        assert_eq!(c.summary(), "[]");
        assert!(c.add_item());
        assert!(c.add_item());
        assert_eq!(
            c.write(),
            "fl.data.DataProvider, fl.data.SimpleCollectionItem, item, 2, label, 5, , , data, 5, , , 2, label0, , label1, "
        );
        let one = "fl.data.DataProvider, fl.data.SimpleCollectionItem, item, 2, label, 5, , , data, 5, , , 1, a, b, ";
        let c = Collection::parse(one).unwrap();
        assert_eq!(c.items, [["a", "b"]]);
        assert_eq!(c.summary(), "[{label:a,data:b}]");
        // (`one` was made by hand; legacy 5.5 read it. Its writes join the values.)
        assert_eq!(c.write(), one.trim_end_matches(", "));
    }
}
