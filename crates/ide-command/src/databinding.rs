//! Data binding between ActionScript 2.0 (v2) component instances, as legacy 5.5 keeps and
//! publishes it (the definitions are legacy 5.5's `DataTypes`, `Formatters`, `Encoders` and `Kinds`
//! files):
//!
//! - each component instance's `dataBindingXML` is its schema ([`Component`]): the fields
//!   (properties) other components can bind to, with their data types, and the events that say
//!   when one changed. Placing a component fills it from the component's catalog
//!   ([`from_catalog`]); the Schema tab edits it (`metaDataEdited`).
//! - a scene's bindings ([`Binding`]) are a `bin/` file its `DOMTimeline` names
//!   (`hrefDataBindingsFile`); an end is an instance (its `uniqueID`) and property, or a
//!   constant.
//! - published ([`frame_source`], [`init_source`]): ActionScript that sets the bound components'
//!   schemas and makes an `mx.data.binding.Binding` per binding, in the movie's first frame,
//!   with the classes from the `DataBindingClasses` compiled clip.

use ide_xfl::xml::{Element, Node};

/// One setting of a definition.
#[derive(Debug)]
pub struct Prop {
    pub id: &'static str,
    pub default: &'static str,
    /// Its label in the settings dialog.
    pub label: &'static str,
    /// Also published as a reference to the class it names (`<id>_class`).
    pub class_ref: bool,
    /// A check box (else a text field).
    pub check: bool,
}

const fn p(id: &'static str, default: &'static str, label: &'static str) -> Prop {
    Prop {
        id,
        default,
        label,
        class_ref: false,
        check: false,
    }
}

const fn class_p(id: &'static str, label: &'static str) -> Prop {
    Prop {
        id,
        default: "",
        label,
        class_ref: true,
        check: false,
    }
}

/// A data type, formatter, encoder or kind.
#[derive(Debug)]
pub struct Def {
    pub name: &'static str,
    /// Its ActionScript class (none: Array, DeltaPacket).
    pub class: Option<&'static str>,
    /// A data type's base type and storage category ("" for simple).
    pub base: &'static str,
    pub category: &'static str,
    /// Its settings (a data type's validation options), in its dialog's order.
    pub props: &'static [Prop],
    /// Its settings dialog's title.
    pub title: Option<&'static str>,
}

const fn def(
    name: &'static str,
    class: &'static str,
    props: &'static [Prop],
    title: &'static str,
) -> Def {
    Def {
        name,
        class: Some(class),
        base: "",
        category: "",
        props,
        title: if title.is_empty() { None } else { Some(title) },
    }
}

const fn dtype(
    name: &'static str,
    class: Option<&'static str>,
    base: &'static str,
    category: &'static str,
    props: &'static [Prop],
    title: Option<&'static str>,
) -> Def {
    Def {
        name,
        class,
        base,
        category,
        props,
        title,
    }
}

const MIN_MAX_VALUE: &[Prop] = &[
    p("minValue", "", "Min Value"),
    p("maxValue", "", "Max Value"),
];

/// The data types, as the Schema tab's data type menu lists them.
pub static DATA_TYPES: &[Def] = &[
    dtype("Array", None, "Array", "array", &[], None),
    dtype(
        "Boolean",
        Some("mx.data.types.Bool"),
        "Boolean",
        "",
        &[],
        None,
    ),
    dtype(
        "Custom",
        Some("mx.data.types.Custom"),
        "",
        "",
        &[class_p("classname", "ActionScript class")],
        Some("Custom Validation Settings"),
    ),
    dtype(
        "DataProvider",
        Some("mx.data.types.DataProvider"),
        "Array",
        "array",
        &[],
        None,
    ),
    dtype("Date", Some("mx.data.types.Dte"), "", "", &[], None),
    dtype("DeltaPacket", None, "Object", "complex", &[], None),
    dtype(
        "Integer",
        Some("mx.data.types.Int"),
        "Integer",
        "",
        MIN_MAX_VALUE,
        Some("Integer Validation Settings"),
    ),
    dtype(
        "Number",
        Some("mx.data.types.Num"),
        "Number",
        "",
        MIN_MAX_VALUE,
        Some("Number Validation Settings"),
    ),
    dtype(
        "Object",
        Some("mx.data.types.Obj"),
        "Object",
        "complex",
        &[],
        None,
    ),
    dtype(
        "PhoneNumber",
        Some("mx.data.types.PhoneNumber"),
        "string",
        "",
        &[],
        None,
    ),
    dtype(
        "SocialSecurity",
        Some("mx.data.types.SocialSecurity"),
        "string",
        "",
        &[],
        None,
    ),
    dtype(
        "String",
        Some("mx.data.types.Str"),
        "String",
        "",
        &[
            p("minLength", "", "Min Length"),
            p("maxLength", "", "Max Length"),
        ],
        Some("String Validation Settings"),
    ),
    dtype(
        "XML",
        Some("mx.data.types.Xm"),
        "",
        "complex",
        &[Prop {
            id: "ignoreWhite",
            default: "true",
            label: "Ignore whitespace when converting from String",
            class_ref: false,
            check: true,
        }],
        Some("XML DataType Settings"),
    ),
    dtype(
        "ZipCode",
        Some("mx.data.types.ZipCode"),
        "string",
        "",
        &[],
        None,
    ),
];

/// The formatters, in the formatter menus' order (after "none").
pub static FORMATTERS: &[Def] = &[
    def(
        "Boolean",
        "mx.data.formatters.Bool",
        &[
            p("trueString", "TRUE", "String that means true:"),
            p("falseString", "FALSE", "String that means false:"),
        ],
        "Boolean Formatter Settings",
    ),
    def(
        "Compose String",
        "mx.data.formatters.ComposeString",
        &[p("template", "", "String template:")],
        "Compose String",
    ),
    def(
        "Custom Formatter",
        "mx.data.formatters.Custom",
        &[class_p("classname", "ActionScript class")],
        "Custom Formatter Settings",
    ),
    def(
        "Date",
        "mx.data.formatters.Dte",
        &[p("format", "MM/DD/YYYY HH:NN:SS", "Format:")],
        "Date Formatter Settings",
    ),
    def(
        "Rearrange Fields",
        "mx.data.formatters.RearrangeFields",
        &[p("fields", "", "Fields definitions:")],
        "Rearrange Fields",
    ),
    def(
        "Number Formatter",
        "mx.data.formatters.NumberFormatter",
        &[p("precision", "2", "Precision")],
        "Number Format Settings",
    ),
];

/// The encoders, in the Schema tab's encoder menu's order (after "=none").
pub static ENCODERS: &[Def] = &[
    def(
        "Boolean",
        "mx.data.encoders.Bool",
        &[
            p(
                "trueStrings",
                "yes,YES,Yes,y,T,t,true,True,TRUE",
                "Strings that mean true:",
            ),
            p(
                "falseStrings",
                "no,NO,No,n,F,f,false,False,FALSE",
                "Strings that mean false:",
            ),
        ],
        "Boolean encoder",
    ),
    def(
        "DatasetDeltaToXUpdateDelta",
        "mx.data.encoders.DatasetDeltaToXUpdateDelta",
        &[p("rowNodeKey", "", "rowNodeKey")],
        "DatasetDeltaToXUpdateDelta encoder",
    ),
    def(
        "Date",
        "mx.data.encoders.Dte",
        &[p("format", "MM/DD/YYYY HH:MM:SS", "Format:")],
        "Date Encoder Settings",
    ),
    def("DateToNumber", "mx.data.encoders.DateToNumber", &[], ""),
    def("Number", "mx.data.encoders.Num", &[], ""),
];

/// The kinds, in the Schema tab's kind menu's order (after "=none").
pub static KINDS: &[Def] = &[
    def("AutoTrigger", "mx.data.kinds.AutoTrigger", &[], ""),
    def("Calculated", "mx.data.kinds.Calculated", &[], ""),
    def("Data", "mx.data.kinds.Data", &[], ""),
];

/// The definition named `name` in `defs`.
pub fn find(defs: &'static [Def], name: &str) -> Option<&'static Def> {
    defs.iter().find(|d| d.name == name)
}

/// A formatter, encoder or kind chosen, with its settings (sorted by name, as saved).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Filter {
    pub name: String,
    pub props: Vec<(String, String)>,
}

impl Filter {
    /// Definition `d` with its default settings.
    pub fn of(d: &Def) -> Self {
        let mut props: Vec<(String, String)> = d
            .props
            .iter()
            .map(|p| (p.id.to_owned(), p.default.to_owned()))
            .collect();
        props.sort();
        Self {
            name: d.name.to_owned(),
            props,
        }
    }

    /// Setting `id`'s value ("" if not set).
    pub fn get(&self, id: &str) -> &str {
        get(&self.props, id)
    }

    /// The settings as the Inspector shows them: `{falseString: "FALSE",trueString: "TRUE"}`.
    pub fn summary(&self) -> String {
        summary(&self.props)
    }
}

fn get<'a>(props: &'a [(String, String)], id: &str) -> &'a str {
    props
        .iter()
        .find(|(k, _)| k == id)
        .map_or("", |(_, v)| v.as_str())
}

/// Settings as the Inspector's option rows show them.
pub fn summary(props: &[(String, String)]) -> String {
    let parts: Vec<String> = props.iter().map(|(k, v)| format!("{k}: \"{v}\"")).collect();
    format!("{{{}}}", parts.join(","))
}

/// Sets `id` to `value` in `props`, kept sorted.
pub fn set_prop(props: &mut Vec<(String, String)>, id: &str, value: &str) {
    match props.iter_mut().find(|(k, _)| k == id) {
        Some(p) => p.1 = value.to_owned(),
        None => {
            props.push((id.to_owned(), value.to_owned()));
            props.sort();
        }
    }
}

/// A field's data type and settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    /// The data type's name (`Number`; empty for an imported element without a type).
    pub type_name: String,
    /// `None`: no `base` attribute (imported Object and XML schemas have none).
    pub base: Option<String>,
    /// The data type's class (none for Array).
    pub class: Option<String>,
    pub required: bool,
    pub readonly: bool,
    pub writeonly: bool,
    /// Storage type: simple, attribute, array or complex.
    pub category: String,
    /// From the component's class (not added in the Schema tab).
    pub original: bool,
    /// The default value.
    pub default: Option<String>,
    pub encoder: Option<Filter>,
    pub formatter: Option<Filter>,
    pub kind: Option<Filter>,
    /// The data type's settings with `defaultLabel` and `defaultUIControl`, sorted by name
    /// (imported Object, XML and typeless schemas have none).
    pub props: Vec<(String, String)>,
    /// The fields under this one (Add Field, Import XML Schema).
    pub fields: Vec<Field>,
    /// The `path` row: an XPath-like location, saved as the schema's `path` attribute.
    pub path: Option<String>,
}

impl Schema {
    /// A field of data type `d`, with its defaults.
    pub fn of(d: &Def, original: bool) -> Self {
        let mut props = vec![
            ("defaultLabel".to_owned(), String::new()),
            ("defaultUIControl".to_owned(), String::new()),
        ];
        props.extend(
            d.props
                .iter()
                .map(|p| (p.id.to_owned(), p.default.to_owned())),
        );
        props.sort();
        Self {
            type_name: d.name.to_owned(),
            base: Some(d.base.to_owned()),
            class: d.class.map(str::to_owned),
            required: true,
            readonly: false,
            writeonly: false,
            category: if d.category.is_empty() {
                "simple".to_owned()
            } else {
                d.category.to_owned()
            },
            original,
            default: None,
            encoder: None,
            formatter: None,
            kind: None,
            props,
            fields: Vec::new(),
            path: None,
        }
    }

    /// The data type's validation settings (its properties other than `defaultLabel` and
    /// `defaultUIControl`); with none saved (an imported XML or Object field), the data type's
    /// defaults, as legacy 5.5 shows and publishes them.
    pub fn validation(&self) -> Vec<(String, String)> {
        if self.props.is_empty() {
            return find(DATA_TYPES, &self.type_name)
                .map(|d| {
                    d.props
                        .iter()
                        .map(|p| (p.id.to_owned(), p.default.to_owned()))
                        .collect()
                })
                .unwrap_or_default();
        }
        self.props
            .iter()
            .filter(|(k, _)| k != "defaultLabel" && k != "defaultUIControl")
            .cloned()
            .collect()
    }

    /// Changes the data type to `d`: its base, class, storage type and settings.
    pub fn set_type(&mut self, d: &Def) {
        let fresh = Schema::of(d, self.original);
        self.type_name = fresh.type_name;
        self.base = fresh.base;
        self.class = fresh.class;
        self.category = fresh.category;
        let keep = |k: &str| get(&self.props, k).to_owned();
        let mut props = fresh.props;
        for (k, v) in &mut props {
            if k == "defaultLabel" || k == "defaultUIControl" {
                *v = keep(k);
            }
        }
        self.props = props;
    }

    /// The arrow the Inspector shows: in/out, in only (write only) or out only (read only).
    pub fn arrow(&self) -> &'static str {
        match (self.readonly, self.writeonly) {
            (true, false) => "←",
            (false, true) => "→",
            _ => "↔",
        }
    }
}

/// One field of a component's schema.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub schema: Schema,
}

/// A component instance's `dataBindingXML`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Component {
    /// The `<component>` element's attributes, in order.
    pub attrs: Vec<(String, String)>,
    /// `<dataBindingInfo>`: published as `instance.__<name> = <value>`.
    pub info: Vec<(String, String)>,
    /// `<eventMap>`: the events (comma-separated) that say a field changed.
    pub events: Vec<(String, String)>,
    pub fields: Vec<Field>,
}

impl Component {
    /// A component's schema as placing it writes it, before its fields.
    pub fn placed(scene: &str, id: u64) -> Self {
        Self {
            attrs: [
                ("metaDataFetched", "true"),
                ("schemaUrl", ""),
                ("schemaOperation", ""),
                ("sceneRootLabel", scene),
                ("oldCopiedComponentPath", &id.to_string()),
            ]
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
            ..Self::default()
        }
    }

    /// Whether the schema was edited in the Schema tab.
    pub fn edited(&self) -> bool {
        self.attrs
            .iter()
            .any(|(k, v)| k == "metaDataEdited" && v == "true")
    }

    /// Marks the schema edited (legacy 5.5's first attribute).
    pub fn set_edited(&mut self) {
        if !self.edited() {
            self.attrs.retain(|(k, _)| k != "metaDataEdited");
            self.attrs
                .insert(0, ("metaDataEdited".to_owned(), "true".to_owned()));
        }
    }

    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The events that say field `name` changed (its eventMap entry).
    pub fn event(&self, name: &str) -> Option<&str> {
        self.events
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Reads a `dataBindingXML` text (`None`: not one).
    pub fn parse(text: &str) -> Option<Self> {
        let root = ide_xfl::xml::parse(text.trim().as_bytes()).ok()?;
        if root.name != "component" {
            return None;
        }
        let mut c = Component {
            attrs: root.attrs.clone(),
            ..Self::default()
        };
        for e in root.elements() {
            match e.name.as_str() {
                "dataBindingInfo" => c.info = pairs(e),
                "eventMap" => c.events = pairs(e),
                "property" => {
                    let Some(s) = e.child("schema") else { continue };
                    c.fields.push(Field {
                        name: e.attr("name").unwrap_or("").to_owned(),
                        schema: parse_schema(s),
                    });
                }
                _ => {}
            }
        }
        Some(c)
    }

    /// The `dataBindingXML` text, as legacy 5.5 writes it.
    pub fn write(&self) -> String {
        let mut o = String::from("<component");
        for (k, v) in &self.attrs {
            o.push_str(&format!(" {k}='{}'", attr_sq(v)));
        }
        o.push_str(">\n");
        let props = write_props;
        if !self.info.is_empty() {
            o.push_str("\t<dataBindingInfo>\n");
            props(&mut o, "\t\t", &self.info);
            o.push_str("\t</dataBindingInfo>\n");
        }
        if !self.events.is_empty() {
            o.push_str("\t<eventMap>\n");
            props(&mut o, "\t\t", &self.events);
            o.push_str("\t</eventMap>\n");
        }
        for f in &self.fields {
            o.push_str(&format!("\t<property name=\"{}\">\n", attr(&f.name)));
            write_schema(&mut o, &f.schema, 3);
            o.push_str("\t</property>\n");
        }
        o.push_str("</component>\n");
        o
    }
}

/// `<property name=".." value=".." />` lines at indent `ind`.
fn write_props(o: &mut String, ind: &str, list: &[(String, String)]) {
    for (k, v) in list {
        o.push_str(&format!(
            "{ind}<property name=\"{}\" value=\"{}\" />\n",
            attr(k),
            attr(v)
        ));
    }
}

/// A `<schema>` element as legacy 5.5 writes it: its children `k` tabs in, nested fields' `<field>`
/// one more and their children three more.
fn write_schema(o: &mut String, s: &Schema, k: usize) {
    let t = |n: usize| "\t".repeat(n);
    o.push_str("<schema");
    if !s.type_name.is_empty() {
        o.push_str(&format!(" name=\"{}\"", attr(&s.type_name)));
    }
    if let Some(b) = &s.base {
        o.push_str(&format!(" base=\"{}\"", attr(b)));
    }
    if let Some(c) = &s.class {
        o.push_str(&format!(" class=\"{}\"", attr(c)));
    }
    o.push_str(&format!(
        " required=\"{}\" readonly=\"{}\" writeonly=\"{}\"",
        s.required, s.readonly, s.writeonly
    ));
    if let Some(p) = &s.path {
        o.push_str(&format!(" path=\"{}\"", attr(p)));
    }
    o.push_str(&format!(" category=\"{}\"", attr(&s.category)));
    if s.original {
        o.push_str(" original=\"true\"");
    }
    o.push_str(">\n");
    if let Some(d) = &s.default {
        o.push_str(&format!(
            "{}<default>\n{}<value>{}</value>\n{}</default>\n",
            t(k),
            t(k + 1),
            text(d),
            t(k)
        ));
    }
    if s.encoder.is_some() || s.formatter.is_some() || s.kind.is_some() {
        o.push_str(&format!("{}<filters>\n", t(k)));
        for (tag, f) in [
            ("encoder", &s.encoder),
            ("formatter", &s.formatter),
            ("kind", &s.kind),
        ] {
            let Some(f) = f else { continue };
            o.push_str(&format!(
                "{}<{tag}>\n{}<name>{}</name>\n",
                t(k + 1),
                t(k + 2),
                text(&f.name)
            ));
            if !f.props.is_empty() {
                o.push_str(&format!("{}<properties>\n", t(k + 2)));
                write_props(o, &t(k + 3), &f.props);
                o.push_str(&format!("{}</properties>\n", t(k + 2)));
            }
            o.push_str(&format!("{}</{tag}>\n", t(k + 1)));
        }
        o.push_str(&format!("{}</filters>\n", t(k)));
    }
    if !s.fields.is_empty() {
        o.push_str(&format!("{}<fields>\n", t(k)));
        for f in &s.fields {
            o.push_str(&format!("{}<field name=\"{}\">\n", t(k + 1), attr(&f.name)));
            write_schema(o, &f.schema, k + 3);
            o.push_str(&format!("{}</field>\n", t(k + 1)));
        }
        o.push_str(&format!("{}</fields>\n", t(k)));
    }
    if !s.props.is_empty() {
        o.push_str(&format!("{}<properties>\n", t(k)));
        write_props(o, &t(k + 1), &s.props);
        o.push_str(&format!("{}</properties>\n", t(k)));
    }
    o.push_str(&format!("{}</schema>\n", t(k - 1)));
}

/// The `<property name=".." value=".." />` children of `e`, in order.
fn pairs(e: &Element) -> Vec<(String, String)> {
    e.elements()
        .filter(|p| p.name == "property")
        .map(|p| {
            (
                p.attr("name").unwrap_or("").to_owned(),
                p.attr("value").unwrap_or("").to_owned(),
            )
        })
        .collect()
}

/// A `<schema>` element, its nested `<fields>` included.
fn parse_schema(s: &Element) -> Schema {
    let filter = |f: &Element| Filter {
        name: f.child("name").map(|n| n.text()).unwrap_or_default(),
        props: f.child("properties").map(pairs).unwrap_or_default(),
    };
    let filters = s.child("filters");
    let flag = |k: &str| s.attr(k) == Some("true");
    Schema {
        type_name: s.attr("name").unwrap_or("").to_owned(),
        base: s.attr("base").map(str::to_owned),
        class: s.attr("class").map(str::to_owned),
        required: s.attr("required") != Some("false"),
        readonly: flag("readonly"),
        writeonly: flag("writeonly"),
        category: s.attr("category").unwrap_or("simple").to_owned(),
        original: flag("original"),
        default: s
            .child("default")
            .and_then(|d| d.child("value"))
            .map(|v| v.text()),
        encoder: filters.and_then(|f| f.child("encoder")).map(filter),
        formatter: filters.and_then(|f| f.child("formatter")).map(filter),
        kind: filters.and_then(|f| f.child("kind")).map(filter),
        props: s.child("properties").map(pairs).unwrap_or_default(),
        fields: s
            .child("fields")
            .map(|fs| {
                fs.elements()
                    .filter(|f| f.name == "field")
                    .filter_map(|f| {
                        Some(Field {
                            name: f.attr("name").unwrap_or("").to_owned(),
                            schema: parse_schema(f.child("schema")?),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        path: s.attr("path").map(str::to_owned),
    }
}

fn attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn attr_sq(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('\'', "&apos;")
}

fn text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn tag(e: &Element) -> &str {
    e.name.rsplit(':').next().unwrap_or(&e.name)
}

/// A placed component's schema, from its catalog's `<component>` (legacy 5.5: the component's own
/// class, its `[Bindable]` members in order, `_inherited_` taken off; the type is the `[Bindable]`
/// type, else the member's, else Object; `[ChangeEvent]`s give the event map, sorted, and
/// `[DataBindingInfo]`s the binding info).
pub fn from_catalog(component: &Element, scene: &str, id: u64) -> Component {
    let mut c = Component::placed(scene, id);
    let Some(class) = component.elements().find(|e| tag(e) == "class") else {
        return c;
    };
    for m in class.elements() {
        match tag(m) {
            "DataBindingInfo" => c.info.push((
                m.attr("param1").unwrap_or("").to_owned(),
                m.attr("param2").unwrap_or("").to_owned(),
            )),
            "method" | "property" => {
                let Some(b) = m.elements().find(|e| tag(e) == "Bindable") else {
                    continue;
                };
                let id = m.attr("id").unwrap_or("");
                let name = id.strip_prefix("_inherited_").unwrap_or(id);
                if name.is_empty() || c.fields.iter().any(|f| f.name == name) {
                    continue;
                }
                let member = m
                    .attr("type")
                    .or(m.attr("returnType"))
                    .filter(|t| *t != "Void");
                let d = b
                    .attr("type")
                    .and_then(|t| find(DATA_TYPES, t))
                    .or_else(|| member.and_then(|t| find(DATA_TYPES, t)))
                    .or_else(|| find(DATA_TYPES, "Object"))
                    .expect("Object is defined");
                let mut s = Schema::of(d, true);
                match b.attr("param1") {
                    Some("readonly") => s.readonly = true,
                    Some("writeonly") => s.writeonly = true,
                    _ => {}
                }
                if let Some(e) = m.elements().find(|e| tag(e) == "ChangeEvent") {
                    let evs: Vec<&str> = e
                        .attrs
                        .iter()
                        .filter(|(k, _)| k.starts_with("param"))
                        .map(|(_, v)| v.as_str())
                        .collect();
                    c.events.push((name.to_owned(), evs.join(",")));
                }
                c.fields.push(Field {
                    name: name.to_owned(),
                    schema: s,
                });
            }
            _ => {}
        }
    }
    c.events.sort();
    c
}

/// Where a binding's end is: a component instance's field, or a constant.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    Field {
        /// The instance's `uniqueID`.
        path: String,
        property: String,
        /// A path expression into the field (`<locationString>`); else the segmented location: the
        /// nested field's names below `property`, comma-separated (`root,dec`; empty for the
        /// property itself).
        location: Location,
    },
    Constant(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Location {
    Segmented(String),
    Path(String),
}

impl End {
    /// A field end with no location.
    pub fn field(path: &str, property: &str) -> Self {
        End::Field {
            path: path.to_owned(),
            property: property.to_owned(),
            location: Location::Segmented(String::new()),
        }
    }

    /// Its instance's `uniqueID` (none for a constant).
    pub fn path(&self) -> Option<&str> {
        match self {
            End::Field { path, .. } => Some(path),
            End::Constant(_) => None,
        }
    }

    pub fn property(&self) -> Option<&str> {
        match self {
            End::Field { property, .. } => Some(property),
            End::Constant(_) => None,
        }
    }

    /// The nested field's names below the property (none: the property itself).
    pub fn segments(&self) -> Vec<&str> {
        match self {
            End::Field {
                location: Location::Segmented(s),
                ..
            } if !s.is_empty() => s.split(',').collect(),
            _ => Vec::new(),
        }
    }

    /// The end at nested field `names` (the property first) of instance `path`.
    pub fn nested(path: &str, names: &[String]) -> Self {
        End::Field {
            path: path.to_owned(),
            property: names.first().cloned().unwrap_or_default(),
            location: Location::Segmented(names.get(1..).unwrap_or_default().join(",")),
        }
    }

    /// The property and nested names, dotted (`value.root.dec`), as the Bindings list and
    /// "bound to" show them.
    pub fn dotted(&self) -> String {
        let mut o = self.property().unwrap_or("").to_owned();
        for s in self.segments() {
            o.push('.');
            o.push_str(s);
        }
        o
    }

    /// The path expression, if any.
    pub fn location(&self) -> Option<&str> {
        match self {
            End::Field {
                location: Location::Path(p),
                ..
            } => Some(p),
            _ => None,
        }
    }
}

/// One binding of a scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub source: End,
    pub dest: End,
    pub formatter: Option<Filter>,
    pub twoway: bool,
}

/// A binding's direction as the Bindings tab shows it for the instance with `uniqueID` `id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    In,
    Out,
    InOut,
}

impl Direction {
    pub const ALL: [Direction; 3] = [Direction::In, Direction::Out, Direction::InOut];

    pub fn label(self) -> &'static str {
        match self {
            Direction::In => "in",
            Direction::Out => "out",
            Direction::InOut => "in/out",
        }
    }
}

impl Binding {
    /// Its end at the instance with `uniqueID` `id` and the other end (`None`: neither end is
    /// that instance). The source when it is both.
    pub fn ends_at(&self, id: &str) -> Option<(&End, &End)> {
        if self.source.path() == Some(id) {
            Some((&self.source, &self.dest))
        } else if self.dest.path() == Some(id) {
            Some((&self.dest, &self.source))
        } else {
            None
        }
    }

    /// Its direction seen from the instance with `uniqueID` `id`.
    pub fn direction(&self, id: &str) -> Direction {
        if self.twoway {
            Direction::InOut
        } else if self.source.path() == Some(id) {
            Direction::Out
        } else {
            Direction::In
        }
    }

    /// Sets its direction seen from the instance with `uniqueID` `id`: out makes that end the
    /// source, in and in/out the destination (legacy 5.5's saved roles).
    pub fn set_direction(&mut self, id: &str, d: Direction) {
        let mine_is_source = self.source.path() == Some(id);
        let want_source = d == Direction::Out;
        if mine_is_source != want_source && !matches!(self.dest, End::Constant(_)) {
            std::mem::swap(&mut self.source, &mut self.dest);
        }
        self.twoway = d == Direction::InOut;
    }
}

/// A scene's bindings file (`bin/<hrefDataBindingsFile>`), read.
pub fn parse_bindings(bytes: &[u8]) -> Vec<Binding> {
    let Ok(root) = ide_xfl::xml::parse(bytes) else {
        return Vec::new();
    };
    let end = |e: &Element| -> End {
        if let Some(v) = e.child("value") {
            return End::Constant(v.text());
        }
        End::Field {
            path: e.child("path").map(|p| p.text()).unwrap_or_default(),
            property: e.child("property").map(|p| p.text()).unwrap_or_default(),
            location: match e.child("locationString") {
                Some(l) => Location::Path(l.text()),
                None => Location::Segmented(
                    e.child("locationSegmented")
                        .map(|l| l.text())
                        .unwrap_or_default(),
                ),
            },
        }
    };
    root.elements()
        .filter(|b| b.name == "binding")
        .filter_map(|b| {
            Some(Binding {
                source: end(b.child("source")?),
                dest: end(b.child("dest")?),
                formatter: b.child("formatter").map(|f| Filter {
                    name: f.child("name").map(|n| n.text()).unwrap_or_default(),
                    props: f
                        .child("properties")
                        .map(|p| {
                            p.elements()
                                .filter(|x| x.name == "property")
                                .map(|x| {
                                    (
                                        x.attr("name").unwrap_or("").to_owned(),
                                        x.attr("value").unwrap_or("").to_owned(),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                }),
                twoway: b
                    .child("twoway")
                    .is_some_and(|t| t.text().eq_ignore_ascii_case("true")),
            })
        })
        .collect()
}

/// A scene's bindings file, as legacy 5.5 writes it.
pub fn write_bindings(bindings: &[Binding]) -> String {
    let mut o = String::from("<?xml version=\"1.0\" ?>\n<add>\n");
    let end = |o: &mut String, tag: &str, e: &End| {
        o.push_str(&format!("\t\t<{tag}>\n"));
        match e {
            End::Constant(v) => o.push_str(&format!("\t\t\t<value>{}</value>\n", text(v))),
            End::Field {
                path,
                property,
                location,
            } => {
                o.push_str(&format!(
                    "\t\t\t<path>{}</path>\n\t\t\t<property>{}</property>\n",
                    text(path),
                    text(property)
                ));
                match location {
                    Location::Path(p) => o.push_str(&format!(
                        "\t\t\t<locationString>{}</locationString>\n",
                        text(p)
                    )),
                    Location::Segmented(s) => o.push_str(&format!(
                        "\t\t\t<locationSegmented>{}</locationSegmented>\n",
                        text(s)
                    )),
                }
            }
        }
        o.push_str(&format!("\t\t</{tag}>\n"));
    };
    for b in bindings {
        o.push_str("\t<binding>\n");
        end(&mut o, "source", &b.source);
        end(&mut o, "dest", &b.dest);
        if let Some(f) = &b.formatter {
            o.push_str(&format!(
                "\t\t<formatter>\n\t\t\t<name>{}</name>\n\t\t\t<properties>\n",
                text(&f.name)
            ));
            for (k, v) in &f.props {
                o.push_str(&format!(
                    "\t\t\t\t<property name=\"{}\" value=\"{}\" />\n",
                    attr(k),
                    attr(v)
                ));
            }
            o.push_str("\t\t\t</properties>\n\t\t</formatter>\n");
        }
        o.push_str(&format!(
            "\t\t<twoway>{}</twoway>\n\t</binding>\n",
            if b.twoway { "TRUE" } else { "FALSE" }
        ));
    }
    o.push_str("</add>\n");
    o
}

// ---- Published code ----

/// An ActionScript string literal.
fn string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A dotted class name usable as an expression.
fn is_class_path(s: &str) -> bool {
    !s.is_empty()
        && s.split('.').all(|p| {
            let mut c = p.chars();
            c.next()
                .is_some_and(|f| f.is_ascii_alphabetic() || f == '_' || f == '$')
                && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '$')
        })
}

/// `{cls: C, className: "C"[, settings: {...}]}` for a class and its settings (`settings`:
/// `None` leaves the key out).
/// A definition's settings: their values and the definition's properties.
type Settings<'a> = (&'a [(String, String)], &'a [Prop]);

fn class_object(class: &str, settings: Option<Settings<'_>>) -> String {
    let mut o = format!("{{cls: {class}, className: {}", string(class));
    if let Some((props, defs)) = settings {
        let mut parts = Vec::new();
        for (k, v) in props.iter().filter(|(_, v)| !v.is_empty()) {
            parts.push(format!("{k}: {}", string(v)));
            if defs.iter().any(|p| p.id == k && p.class_ref) && is_class_path(v) {
                parts.push(format!("{k}_class: {v}"));
            }
        }
        o.push_str(&format!(", settings: {{{}}}", parts.join(", ")));
    }
    o.push('}');
    o
}

/// A formatter, encoder or kind as published (`None`: unknown or classless).
fn filter_object(f: &Filter, defs: &'static [Def]) -> Option<String> {
    let d = find(defs, &f.name)?;
    let class = d.class?;
    Some(class_object(
        class,
        (!d.props.is_empty()).then_some((f.props.as_slice(), d.props)),
    ))
}

/// The class that validates a field: its own, else its data type's (an imported Object schema saves
/// none but publishes `mx.data.types.Obj`).
fn validation_class(s: &Schema) -> Option<&str> {
    s.class
        .as_deref()
        .or_else(|| find(DATA_TYPES, &s.type_name).and_then(|d| d.class))
}

/// `{name: "f", type: {...}}` for each field.
fn elements_of(fields: &[Field]) -> String {
    let e: Vec<String> = fields
        .iter()
        .map(|f| {
            format!(
                "{{name: {}, type: {}}}",
                string(&f.name),
                type_object(&f.schema)
            )
        })
        .collect();
    format!("[{}]", e.join(", "))
}

/// A field's type as published.
fn type_object(s: &Schema) -> String {
    let mut parts = vec![format!("name: {}", string(&s.type_name))];
    if !s.fields.is_empty() {
        parts.push(format!("elements: {}", elements_of(&s.fields)));
    }
    if !s.required {
        parts.push("required: false".into());
    }
    if s.readonly {
        parts.push("readonly: true".into());
    }
    if s.writeonly {
        parts.push("writeonly: true".into());
    }
    for (key, f, defs) in [
        ("encoder", &s.encoder, ENCODERS),
        ("formatter", &s.formatter, FORMATTERS),
        ("kind", &s.kind, KINDS),
    ] {
        if let Some(o) = f.as_ref().and_then(|f| filter_object(f, defs)) {
            parts.push(format!("{key}: {o}"));
        }
    }
    let def = find(DATA_TYPES, &s.type_name);
    if let Some(class) = validation_class(s) {
        let defs = def.map_or(&[][..], |d| d.props);
        parts.push(format!(
            "validation: {}",
            class_object(class, Some((&s.validation(), defs)))
        ));
    }
    if let Some(p) = &s.path {
        parts.push(format!("path: {}", string(p)));
    }
    // Only a storage type other than the data type's own (none: simple) is published: an Object's
    // "complex" or an Array's "array" is left out.
    let own = def.map_or("simple", |d| {
        if d.category.is_empty() {
            "simple"
        } else {
            d.category
        }
    });
    if s.category != own && !s.category.is_empty() {
        parts.push(format!("category: {}", string(&s.category)));
    }
    if let Some(d) = &s.default {
        parts.push(format!("value: {}", string(d)));
    }
    if !s.original {
        parts.push("original: false".into());
    }
    format!("{{{}}}", parts.join(", "))
}

/// A component's schema as published: `{name: "Object", elements: [...], …}`.
pub fn schema_object(c: &Component) -> String {
    format!(
        "{{name: \"Object\", elements: {}, validation: {{cls: mx.data.types.Obj, className: \
         \"mx.data.types.Obj\"}}, original: false}}",
        elements_of(&c.fields)
    )
}

/// The `onClipEvent (initialize)` handler legacy 5.5 gives an edited component (with
/// `DataBindingClasses` in the library): its schema and binding info.
pub fn init_source(c: &Component) -> String {
    let mut s = format!(
        "onClipEvent (initialize) {{\n__schema = {};\n",
        schema_object(c)
    );
    for (k, v) in &c.info {
        s.push_str(&format!("__{k} = {v};\n"));
    }
    s.push('}');
    s
}

/// A component instance of the scene whose bindings are published.
#[derive(Debug, Clone)]
pub struct Instance {
    /// Its `uniqueID`.
    pub id: String,
    /// Its instance name.
    pub name: String,
    pub component: Component,
}

/// The code legacy 5.5 publishes for a scene's `bindings` (in the movie's first frame, before its
/// scripts): each bound component's schema and binding info (in instance-name order; an edited
/// one's goes in its own handler instead when `edited_in_clip`, which legacy 5.5 does with
/// `DataBindingClasses` in the library), then a `Binding` per binding. `None`: nothing to publish.
pub fn frame_source(
    bindings: &[Binding],
    instances: &[Instance],
    edited_in_clip: bool,
) -> Option<String> {
    let named = |id: &str| instances.iter().find(|i| i.id == id && !i.name.is_empty());
    if bindings.is_empty() {
        return None;
    }
    let mut s = String::new();
    for i in in_frame(bindings, instances, edited_in_clip) {
        s.push_str(&format!(
            "{}.__schema = {};\n",
            i.name,
            schema_object(&i.component)
        ));
        for (k, v) in &i.component.info {
            s.push_str(&format!("{}.__{k} = {v};\n", i.name));
        }
    }
    let end = |e: &End, event: bool| -> Option<String> {
        match e {
            End::Constant(v) => Some(format!("{{constant: {}}}", string(v))),
            End::Field { path, property, .. } => {
                let i = named(path)?;
                let mut o = format!("{{component: {}, property: {}", i.name, string(property));
                if let Some(l) = e.location() {
                    o.push_str(&format!(", location: {}", string(l)));
                }
                // A nested field: its names as an array.
                let segs = e.segments();
                if !segs.is_empty() {
                    let a: Vec<String> = segs.iter().map(|x| string(x)).collect();
                    o.push_str(&format!(", location: [{}]", a.join(", ")));
                }
                if event {
                    let ev = match i.component.event(property) {
                        Some(list) => format!(
                            "[{}]",
                            list.split(',').map(string).collect::<Vec<_>>().join(", ")
                        ),
                        None => string(property),
                    };
                    o.push_str(&format!(", event: {ev}"));
                }
                o.push('}');
                Some(o)
            }
        }
    };
    for b in bindings {
        let (Some(src), Some(dst)) = (end(&b.source, true), end(&b.dest, b.twoway)) else {
            continue;
        };
        let fmt = b
            .formatter
            .as_ref()
            .and_then(|f| filter_object(f, FORMATTERS))
            .unwrap_or_else(|| "null".to_owned());
        s.push_str(&format!(
            "__junk = new mx.data.binding.Binding({src}, {dst}, {fmt}, {});\n",
            b.twoway
        ));
    }
    Some(s)
}

/// The bound components whose schemas [`frame_source`] sets, in its order.
fn in_frame<'i>(
    bindings: &[Binding],
    instances: &'i [Instance],
    edited_in_clip: bool,
) -> Vec<&'i Instance> {
    let mut bound: Vec<&Instance> = Vec::new();
    for b in bindings {
        for e in [&b.source, &b.dest] {
            if let Some(i) = e
                .path()
                .and_then(|id| instances.iter().find(|i| i.id == id && !i.name.is_empty()))
                // (Copies not given names of their own yet: the name once, as legacy 5.5.)
                && !bound.iter().any(|x| x.id == i.id || x.name == i.name)
            {
                bound.push(i);
            }
        }
    }
    bound.sort_by(|a, b| a.name.cmp(&b.name));
    bound.retain(|i| !(edited_in_clip && i.component.edited()));
    bound
}

/// The classes the published binding code uses ([`frame_source`]'s, then the initialize handlers'
/// of `in_clip`, the edited components [`init_source`] serves), as statements naming them in the
/// order legacy 5.5 brings them into the movie (b1, b4, x2, x6, x8): each binding's formatter
/// (`Binding` comes through `DataType`); then each schema, its components in document order, as
/// `Obj` and each field's validation, formatter, kind and encoder classes, that list in the order
/// of legacy 5.5's name hash (`name_bucket`). Compiled first (and not published), it makes the
/// compiler order the classes as legacy 5.5 does.
pub fn class_order_source(
    bindings: &[Binding],
    instances: &[Instance],
    edited_in_clip: bool,
    in_clip: &[&Component],
) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut add = |n: &str| {
        if is_class_path(n) && !names.iter().any(|x| x == n) {
            names.push(n.to_owned());
        }
    };
    let filter_class = |f: &Filter, defs: &'static [Def]| find(defs, &f.name).and_then(|d| d.class);
    for b in bindings {
        if let Some(c) = b
            .formatter
            .as_ref()
            .and_then(|f| filter_class(f, FORMATTERS))
        {
            add(c);
        }
    }
    let framed = if bindings.is_empty() {
        Vec::new()
    } else {
        in_frame(bindings, instances, edited_in_clip)
    };
    let in_document = instances
        .iter()
        .filter(|i| framed.iter().any(|f| f.id == i.id))
        .map(|i| &i.component);
    // Per field its validation, formatter, kind and encoder classes, then its nested
    // fields' (the order among nested fields is a guess: the documents probed with them
    // publish their classes in an order not compared).
    fn field_classes(fields: &[Field], add: &mut dyn FnMut(&str)) {
        let filter_class =
            |f: &Filter, defs: &'static [Def]| find(defs, &f.name).and_then(|d| d.class);
        for f in fields {
            let s = &f.schema;
            if let Some(c) = validation_class(s) {
                add(c);
            }
            for (f, defs) in [
                (&s.formatter, FORMATTERS),
                (&s.kind, KINDS),
                (&s.encoder, ENCODERS),
            ] {
                if let Some(c) = f.as_ref().and_then(|f| filter_class(f, defs)) {
                    add(c);
                }
            }
            field_classes(&s.fields, add);
        }
    }
    for c in in_document.chain(in_clip.iter().copied()) {
        add("mx.data.types.Obj");
        field_classes(&c.fields, &mut add);
    }
    // Legacy 5.5 keeps them in a 17-bucket hash table of the full class names and brings them in
    // bucket by bucket, in insertion order within a bucket (Bool, ComposeString, Obj, Custom, Num,
    // Str, Dte, RearrangeFields are buckets 2, 3, 3, 4, 5, 8, 10, 11).
    let mut keyed: Vec<(u32, usize, &String)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (name_bucket(n), i, n))
        .collect();
    keyed.sort();
    keyed.iter().map(|(_, _, n)| format!("{n};\n")).collect()
}

/// Legacy 5.5's name hash, modulo its 17 buckets (as2c's `scope::bucket`).
fn name_bucket(name: &str) -> u32 {
    let mut h: i32 = 0;
    for &c in name.as_bytes() {
        h = (h.wrapping_shl(4)) ^ (h >> 28) ^ (c as i32);
    }
    (h as u32) % 17
}

// ---- Editing ----

/// The component instance at `path`: its schema and `uniqueID` (`None`: not a component
/// instance with a `dataBindingXML`).
pub fn instance(
    doc: &ide_model::Document,
    path: &crate::ElementPath,
) -> Option<(Component, String)> {
    let Some(ide_model::PageElement::SymbolInstance(i)) = crate::element(doc, path) else {
        return None;
    };
    let id = i
        .extra
        .attrs
        .iter()
        .find(|(k, _)| k == "uniqueID")?
        .1
        .clone();
    Some((of_extra(&i.extra.children)?, id))
}

/// Sets the schema of the component instance at `path` (its `dataBindingXML`).
pub fn set_instance(
    doc: &ide_model::Document,
    path: &crate::ElementPath,
    c: &Component,
) -> Result<crate::Command, crate::Error> {
    let Some(ide_model::PageElement::SymbolInstance(i)) = crate::element(doc, path) else {
        return Err(crate::Error::NoElement);
    };
    let mut i = i.clone();
    let mut found = false;
    for (_, n) in i.extra.children.iter_mut() {
        if let Node::Element(e) = n
            && e.name == "dataBindingXML"
        {
            e.children = vec![Node::CData(c.write())];
            found = true;
        }
    }
    if !found {
        return Err(crate::Error::Unsupported);
    }
    Ok(crate::Command::Replace {
        path: path.clone(),
        element: Box::new(ide_model::PageElement::SymbolInstance(i)),
    })
}

/// Scene `scene`'s bindings.
pub fn scene_bindings(doc: &ide_model::Document, scene: usize) -> Vec<Binding> {
    doc.scenes()
        .nth(scene)
        .and_then(|t| t.href_data_bindings_file.as_deref())
        .and_then(|h| doc.other.get(&format!("bin/{h}")))
        .map(parse_bindings)
        .unwrap_or_default()
}

/// A new bindings file's name: ten capitals and digits, as legacy 5.5 names them
/// (`VS3CGPHT2G.xml`), from `now`.
pub fn file_name(now: u64) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut n = now;
    let mut out = Vec::new();
    for _ in 0..10 {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    format!("{}.xml", String::from_utf8(out).unwrap_or_default())
}

/// Sets scene `scene`'s bindings (none: its bindings file goes), keeping its file's name.
pub fn set_scene_bindings(
    doc: &ide_model::Document,
    scene: usize,
    bindings: &[Binding],
    now: u64,
) -> crate::Command {
    // A file two scenes name (Duplicate Scene in an earlier SplashCraft) stays the other's.
    let shared = |h: &String| {
        let uses = |t: &ide_model::Timeline| t.href_data_bindings_file.as_ref() == Some(h);
        doc.scenes().filter(|t| uses(t)).count() > 1
    };
    let free = || {
        (now..)
            .map(file_name)
            .find(|n| doc.other.get(&format!("bin/{n}")).is_none())
            .unwrap_or_default()
    };
    let href = doc
        .scenes()
        .nth(scene)
        .and_then(|t| t.href_data_bindings_file.clone())
        .filter(|h| !shared(h))
        .unwrap_or_else(free);
    crate::Command::SetBindings {
        timeline: ide_model::TimelineRef::Scene(scene),
        file: (!bindings.is_empty()).then(|| (href, write_bindings(bindings).into_bytes().into())),
    }
}

/// Runs `f` on the symbol instances among `e` and its groups' members.
fn each_instance<'a>(
    e: &'a ide_model::PageElement,
    f: &mut impl FnMut(&'a ide_model::SymbolInstance),
) {
    match e {
        ide_model::PageElement::SymbolInstance(i) => f(i),
        ide_model::PageElement::Group(g) => {
            for e in g.members.iter().flat_map(|l| l.iter()) {
                each_instance(e, f);
            }
        }
        _ => {}
    }
}

fn unique_id(i: &ide_model::SymbolInstance) -> Option<&str> {
    let (_, v) = i.extra.attrs.iter().find(|(k, _)| k == "uniqueID")?;
    Some(v)
}

/// The component instances' `uniqueID`s on timeline `t`.
fn timeline_ids(t: &ide_model::Timeline) -> Vec<&str> {
    let mut out = Vec::new();
    for l in t.layers.iter().flat_map(|l| l.iter()) {
        for f in l.frames.iter().flat_map(|l| l.iter()) {
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                each_instance(e, &mut |i| out.extend(unique_id(i)));
            }
        }
    }
    out
}

/// The bindings of timeline `t` (a scene's; a symbol has none).
fn bindings_of(doc: &ide_model::Document, t: &ide_model::Timeline) -> Vec<Binding> {
    (t.href_data_bindings_file.as_deref())
        .and_then(|h| doc.other.get(&format!("bin/{h}")))
        .map(parse_bindings)
        .unwrap_or_default()
}

/// The largest number the scenes' bindings name an instance by: one of a component deleted
/// since isn't given again, or the new component would take its bindings.
pub(crate) fn top_bound_id(doc: &ide_model::Document) -> u64 {
    doc.scenes()
        .flat_map(|t| bindings_of(doc, t))
        .flat_map(|b| [own_id(&b.source), own_id(&b.dest)])
        .flatten()
        .max()
        .unwrap_or(0)
}

/// The number of end `e`'s instance on the scene (the first of a nested path, `1.2`).
fn own_id(e: &End) -> Option<u64> {
    e.path()?.split('.').next()?.parse().ok()
}

/// Prepares `elements`, copies about to go onto `timeline`, as legacy 5.5 does it: each component
/// instance gets a number of its own, the next after the timeline's highest. With `here` (they were
/// copied, or cut, from this very timeline) each binding with an end at a copied component is
/// copied too: an end at one of the copies follows it, another end stays; the command that adds
/// them. Copies in another scene or document have none.
///
/// Legacy 5.5 counts from 1 again once a file is opened, so that its copies can get numbers in use
/// (and their bindings go astray); it doesn't renumber a group's members. Neither is followed.
pub fn renumber_copies(
    doc: &ide_model::Document,
    timeline: &ide_model::TimelineRef,
    elements: &mut [ide_model::PageElement],
    here: bool,
) -> Option<crate::Command> {
    let mut any = false;
    for e in elements.iter() {
        each_instance(e, &mut |i| any |= unique_id(i).is_some());
    }
    if !any {
        return None;
    }
    let t = doc.timeline(timeline)?;
    let mut bindings = bindings_of(doc, t);
    let top = (timeline_ids(t).into_iter())
        .filter_map(|v| v.parse::<u64>().ok())
        .chain(
            bindings
                .iter()
                .flat_map(|b| [own_id(&b.source), own_id(&b.dest)])
                .flatten(),
        )
        .max()
        .unwrap_or(0);
    let scene = match timeline {
        ide_model::TimelineRef::Scene(_) => t.name.as_deref(),
        ide_model::TimelineRef::Symbol(_) => None,
    };
    let mut next = top;
    let mut map: Vec<(String, String)> = Vec::new();
    for e in elements.iter_mut() {
        number(e, scene, &mut next, &mut map);
    }
    let ide_model::TimelineRef::Scene(at) = timeline else {
        return None;
    };
    if !here {
        return None;
    }
    let to = |e: &End| -> Option<End> {
        let (_, new) = map.iter().find(|(old, _)| Some(old.as_str()) == e.path())?;
        let mut e = e.clone();
        if let End::Field { path, .. } = &mut e {
            path.clone_from(new);
        }
        Some(e)
    };
    let copies: Vec<Binding> = bindings
        .iter()
        .filter_map(|b| {
            let (s, d) = (to(&b.source), to(&b.dest));
            (s.is_some() || d.is_some()).then(|| Binding {
                source: s.unwrap_or_else(|| b.source.clone()),
                dest: d.unwrap_or_else(|| b.dest.clone()),
                ..b.clone()
            })
        })
        .collect();
    if copies.is_empty() {
        return None;
    }
    bindings.extend(copies);
    Some(set_scene_bindings(doc, *at, &bindings, 0))
}

/// Gives the component instances in `e` the numbers after `next`; `map` gets (old, new).
fn number(
    e: &mut ide_model::PageElement,
    scene: Option<&str>,
    next: &mut u64,
    map: &mut Vec<(String, String)>,
) {
    match e {
        ide_model::PageElement::SymbolInstance(i) => {
            let Some((_, v)) = i.extra.attrs.iter_mut().find(|(k, _)| k == "uniqueID") else {
                return;
            };
            *next += 1;
            let new = next.to_string();
            let old = std::mem::replace(v, new.clone());
            for (_, n) in i.extra.children.iter_mut() {
                let Node::Element(e) = n else { continue };
                if e.name != "dataBindingXML" {
                    continue;
                }
                let mut t = e.text();
                set_quoted(&mut t, "oldCopiedComponentPath", &new);
                if let Some(s) = scene {
                    let s = s
                        .replace('&', "&amp;")
                        .replace('\'', "&apos;")
                        .replace('<', "&lt;");
                    set_quoted(&mut t, "sceneRootLabel", &s);
                }
                e.children = vec![Node::CData(t)];
            }
            map.push((old, new));
        }
        ide_model::PageElement::Group(g) => {
            for e in g.members.iter_mut().flat_map(|l| l.iter_mut()) {
                number(e, scene, next, map);
            }
        }
        _ => {}
    }
}

/// Sets attribute `name='…'` of the `<component>` tag `text` starts with, if it has it.
fn set_quoted(text: &mut String, name: &str, value: &str) {
    let tag = text.find('>').unwrap_or(text.len());
    let key = format!(" {name}='");
    if let Some(at) = text[..tag].find(&key).map(|i| i + key.len())
        && let Some(n) = text[at..].find('\'')
    {
        text.replace_range(at..at + n, value);
    }
}

/// Takes the bindings of components that are gone out of `doc`, as legacy 5.5 saves it; whether
/// there were any. (A document being edited keeps them, for Undo and for Paste after Cut.)
pub fn drop_dead_bindings(doc: &mut ide_model::Document) -> bool {
    let mut cmds = Vec::new();
    for (i, t) in doc.scenes().enumerate() {
        let had = bindings_of(doc, t);
        if had.is_empty() {
            continue;
        }
        let here = timeline_ids(t);
        // Moved into a symbol: not gone.
        let moved: Vec<&str> = (doc.symbols.values())
            .filter_map(|s| s.item.timeline.as_ref())
            .flat_map(|l| l.iter())
            .flat_map(timeline_ids)
            .collect();
        let lives = |e: &End| {
            e.path()
                .is_none_or(|p| p.contains('.') || here.contains(&p) || moved.contains(&p))
        };
        let kept: Vec<Binding> = (had.iter())
            .filter(|b| lives(&b.source) && lives(&b.dest))
            .cloned()
            .collect();
        if kept.len() != had.len() {
            cmds.push(set_scene_bindings(doc, i, &kept, 0));
        }
    }
    for c in &cmds {
        let _ = crate::apply(doc, c);
    }
    !cmds.is_empty()
}

/// A component instance on a scene, for the Bound To dialog.
#[derive(Debug, Clone)]
pub struct SceneComponent {
    /// Its `uniqueID`.
    pub id: String,
    pub name: String,
    /// Its library item (`Label`).
    pub item: String,
    pub component: Component,
}

/// The component instances on scene `scene` (each once, in document order).
pub fn scene_components(doc: &ide_model::Document, scene: usize) -> Vec<SceneComponent> {
    fn walk(e: &ide_model::PageElement, out: &mut Vec<SceneComponent>) {
        match e {
            ide_model::PageElement::SymbolInstance(i) => {
                let Some(id) = i.extra.attrs.iter().find(|(k, _)| k == "uniqueID") else {
                    return;
                };
                let Some(c) = of_extra(&i.extra.children) else {
                    return;
                };
                if !out.iter().any(|x| x.id == id.1) {
                    out.push(SceneComponent {
                        id: id.1.clone(),
                        name: i.name.clone().unwrap_or_default(),
                        item: i.library_item_name.clone().unwrap_or_default(),
                        component: c,
                    });
                }
            }
            ide_model::PageElement::Group(g) => {
                for e in g.members.iter().flat_map(|l| l.iter()) {
                    walk(e, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let Some(t) = doc.scenes().nth(scene) else {
        return out;
    };
    for l in t.layers.iter().flat_map(|l| l.iter()) {
        for f in l.frames.iter().flat_map(|l| l.iter()) {
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                walk(e, &mut out);
            }
        }
    }
    out
}

/// How the Bindings tab shows an end: `lbl:text`, `ns:value.value.x` with a path expression,
/// or a constant's value.
pub fn end_label(e: &End, components: &[SceneComponent]) -> String {
    match e {
        End::Constant(v) => v.clone(),
        End::Field { path, property, .. } => {
            let name = components
                .iter()
                .find(|c| c.id == *path)
                .map_or("", |c| c.name.as_str());
            match e.location() {
                Some(l) => format!("{name}:{property}.{l}"),
                None => format!("{name}:{}", e.dotted()),
            }
        }
    }
}

/// A field typed from a sample value, as Import XML Schema types it: whole numbers (negative,
/// leading zeros) Integer and decimals Number, each with the Number encoder; the Boolean encoder's
/// words (yes, false, …; not its single letters: `y` stays String) Boolean, with it; else String
/// (dates and `1e3` too).
fn typed_schema(value: &str, category: &str) -> Schema {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let v = value.trim();
    let n = v.strip_prefix('-').unwrap_or(v);
    let boolean = find(ENCODERS, "Boolean").expect("Boolean is defined");
    let in_list = |id: &str| {
        boolean
            .props
            .iter()
            .find(|p| p.id == id)
            .is_some_and(|p| p.default.split(',').any(|x| x == v && x.len() > 1))
    };
    let (ty, encoder) = if digits(n) {
        ("Integer", Some("Number"))
    } else if n
        .split_once('.')
        .is_some_and(|(a, b)| digits(a) && digits(b))
    {
        ("Number", Some("Number"))
    } else if in_list("trueStrings") || in_list("falseStrings") {
        ("Boolean", Some("Boolean"))
    } else {
        ("String", None)
    };
    let mut s = Schema::of(find(DATA_TYPES, ty).expect("defined"), false);
    s.category = category.to_owned();
    s.encoder = encoder.and_then(|e| find(ENCODERS, e)).map(|d| {
        let mut f = Filter::of(d);
        f.props.sort();
        f
    });
    s
}

/// A schema with no data type (an element with no value, or only attributes), or an
/// imported Object, XML or Array one: no base, class or settings.
fn bare_schema(type_name: &str, base: Option<&str>, category: &str) -> Schema {
    Schema {
        type_name: type_name.to_owned(),
        base: base.map(str::to_owned),
        class: None,
        required: true,
        readonly: false,
        writeonly: false,
        category: category.to_owned(),
        original: false,
        default: None,
        encoder: None,
        formatter: None,
        kind: None,
        props: Vec::new(),
        fields: Vec::new(),
        path: None,
    }
}

/// An element's schema: with child elements an Object of its attributes (sorted by name)
/// and children (in document order; a name repeated is an Array of `[n]`, typed from its
/// first); with attributes only, untyped with them; else typed from its text (untyped when
/// empty).
fn element_schema(e: &Element) -> Schema {
    let mut attrs: Vec<&(String, String)> = e.attrs.iter().collect();
    attrs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut fields: Vec<Field> = attrs
        .iter()
        .map(|(k, v)| Field {
            name: k.clone(),
            schema: typed_schema(v, "attribute"),
        })
        .collect();
    let children: Vec<&Element> = e.elements().collect();
    let mut seen: Vec<&str> = Vec::new();
    for c in &children {
        if seen.contains(&c.name.as_str()) {
            continue;
        }
        seen.push(&c.name);
        let count = children.iter().filter(|x| x.name == c.name).count();
        let schema = if count > 1 {
            let mut a = bare_schema("", Some("Array"), "array");
            a.fields.push(Field {
                name: "[n]".to_owned(),
                schema: element_schema(c),
            });
            a
        } else {
            element_schema(c)
        };
        fields.push(Field {
            name: c.name.clone(),
            schema,
        });
    }
    if !children.is_empty() {
        let mut o = bare_schema("Object", None, "complex");
        o.fields = fields;
        o
    } else if !fields.is_empty() || e.text().trim().is_empty() {
        let mut o = bare_schema("", None, "simple");
        o.fields = fields;
        o
    } else {
        typed_schema(&e.text(), "simple")
    }
}

/// Import XML Schema: the fields a sample XML document gives, its root element the one field
/// (`Err`: not XML).
pub fn import_xml(text: &[u8]) -> Result<Vec<Field>, String> {
    let root = ide_xfl::xml::parse(text).map_err(|e| e.to_string())?;
    Ok(vec![Field {
        name: root.name.clone(),
        schema: element_schema(&root),
    }])
}

impl Component {
    /// Import XML Schema on top-level field `i`: it becomes an XML field (stored complex) with
    /// `fields` under it in place of what it had, its own settings dropped.
    pub fn import_schema(&mut self, i: usize, fields: Vec<Field>) {
        let Some(f) = self.fields.get_mut(i) else {
            return;
        };
        let mut s = bare_schema("XML", None, "complex");
        s.required = f.schema.required;
        s.readonly = f.schema.readonly;
        s.writeonly = f.schema.writeonly;
        s.fields = fields;
        f.schema = s;
        self.set_edited();
    }

    /// The field at `path` (indices from the top level down through nested fields).
    pub fn field_at(&self, path: &[usize]) -> Option<&Field> {
        let (first, rest) = path.split_first()?;
        let mut f = self.fields.get(*first)?;
        for &i in rest {
            f = f.schema.fields.get(i)?;
        }
        Some(f)
    }

    pub fn field_at_mut(&mut self, path: &[usize]) -> Option<&mut Field> {
        let (first, rest) = path.split_first()?;
        let mut f = self.fields.get_mut(*first)?;
        for &i in rest {
            f = f.schema.fields.get_mut(i)?;
        }
        Some(f)
    }

    /// The names from the top-level field down to the one at `path` (`None`: no such field).
    pub fn names_at(&self, path: &[usize]) -> Option<Vec<String>> {
        let (first, rest) = path.split_first()?;
        let mut f = self.fields.get(*first)?;
        let mut names = vec![f.name.clone()];
        for &i in rest {
            f = f.schema.fields.get(i)?;
            names.push(f.name.clone());
        }
        Some(names)
    }

    /// The path of the field named `names` from the top level down.
    pub fn path_of(&self, names: &[&str]) -> Option<Vec<usize>> {
        let (first, rest) = names.split_first()?;
        let mut path = vec![self.fields.iter().position(|f| f.name == *first)?];
        let mut fields = &self.fields[path[0]].schema.fields;
        for n in rest {
            let i = fields.iter().position(|f| f.name == *n)?;
            path.push(i);
            fields = &fields[i].schema.fields;
        }
        Some(path)
    }

    /// The fields beside the one at `path` (its parent's, or the top level).
    pub fn siblings(&self, path: &[usize]) -> &[Field] {
        match path.split_last() {
            Some((_, [])) | None => &self.fields,
            Some((_, parent)) => self
                .field_at(parent)
                .map_or(&[][..], |f| f.schema.fields.as_slice()),
        }
    }
}

/// Add Field under `parent`: "new field", a String stored as an attribute.
pub fn new_nested_field(parent: &Field) -> Field {
    let mut name = "new field".to_owned();
    let mut n = 1;
    while parent.schema.fields.iter().any(|f| f.name == name) {
        n += 1;
        name = format!("new field {n}");
    }
    let mut schema = Schema::of(
        find(DATA_TYPES, "String").expect("String is defined"),
        false,
    );
    schema.category = "attribute".to_owned();
    Field { name, schema }
}

/// A field added in the Schema tab: "new field", a String, not from the class.
pub fn new_field(c: &Component) -> Field {
    let mut name = "new field".to_owned();
    let mut n = 1;
    while c.field(&name).is_some() {
        n += 1;
        name = format!("new field {n}");
    }
    Field {
        name,
        schema: Schema::of(
            find(DATA_TYPES, "String").expect("String is defined"),
            false,
        ),
    }
}

/// Reads instance `e`'s `dataBindingXML` (an instance element's children).
pub fn of_extra(children: &[(usize, Node)]) -> Option<Component> {
    children.iter().find_map(|(_, n)| match n {
        Node::Element(e) if e.name == "dataBindingXML" => Component::parse(&e.text()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS_B4: &str = "<component metaDataEdited='true' metaDataFetched='true' schemaUrl='' schemaOperation='' sceneRootLabel='Scene 1' oldCopiedComponentPath='2'>
\t<eventMap>
\t\t<property name=\"value\" value=\"change\" />
\t</eventMap>
\t<property name=\"value\">
<schema name=\"Number\" base=\"Number\" class=\"mx.data.types.Num\" required=\"true\" readonly=\"true\" writeonly=\"false\" category=\"simple\" original=\"true\">
\t\t\t<default>
\t\t\t\t<value>5</value>
\t\t\t</default>
\t\t\t<filters>
\t\t\t\t<encoder>
\t\t\t\t\t<name>Number</name>
\t\t\t\t</encoder>
\t\t\t\t<formatter>
\t\t\t\t\t<name>Boolean</name>
\t\t\t\t\t<properties>
\t\t\t\t\t\t<property name=\"falseString\" value=\"FALSE\" />
\t\t\t\t\t\t<property name=\"trueString\" value=\"TRUE\" />
\t\t\t\t\t</properties>
\t\t\t\t</formatter>
\t\t\t\t<kind>
\t\t\t\t\t<name>Calculated</name>
\t\t\t\t</kind>
\t\t\t</filters>
\t\t\t<properties>
\t\t\t\t<property name=\"defaultLabel\" value=\"\" />
\t\t\t\t<property name=\"defaultUIControl\" value=\"\" />
\t\t\t\t<property name=\"maxValue\" value=\"10\" />
\t\t\t\t<property name=\"minValue\" value=\"0\" />
\t\t\t</properties>
\t\t</schema>
\t</property>
\t<property name=\"caption\">
<schema name=\"String\" base=\"String\" class=\"mx.data.types.Str\" required=\"true\" readonly=\"false\" writeonly=\"false\" category=\"simple\">
\t\t\t<properties>
\t\t\t\t<property name=\"defaultLabel\" value=\"\" />
\t\t\t\t<property name=\"defaultUIControl\" value=\"\" />
\t\t\t\t<property name=\"maxLength\" value=\"\" />
\t\t\t\t<property name=\"minLength\" value=\"\" />
\t\t\t</properties>
\t\t</schema>
\t</property>
</component>
";

    /// Legacy 5.5's b4 schema reads and writes back byte for byte.
    #[test]
    fn schema_round_trips() {
        let c = Component::parse(NS_B4).unwrap();
        assert!(c.edited());
        assert_eq!(c.fields.len(), 2);
        let v = &c.fields[0].schema;
        assert!(v.readonly && v.original && !c.fields[1].schema.original);
        assert_eq!(v.default.as_deref(), Some("5"));
        assert_eq!(
            v.formatter.as_ref().unwrap().summary(),
            "{falseString: \"FALSE\",trueString: \"TRUE\"}"
        );
        assert_eq!(c.write(), NS_B4);
    }

    const B2: &str = "<?xml version=\"1.0\" ?>
<add>
\t<binding>
\t\t<source>
\t\t\t<path>2</path>
\t\t\t<property>value</property>
\t\t\t<locationSegmented></locationSegmented>
\t\t</source>
\t\t<dest>
\t\t\t<path>4</path>
\t\t\t<property>text</property>
\t\t\t<locationSegmented></locationSegmented>
\t\t</dest>
\t\t<formatter>
\t\t\t<name>Number Formatter</name>
\t\t\t<properties>
\t\t\t\t<property name=\"precision\" value=\"1\" />
\t\t\t</properties>
\t\t</formatter>
\t\t<twoway>FALSE</twoway>
\t</binding>
\t<binding>
\t\t<source>
\t\t\t<value>Hi</value>
\t\t</source>
\t\t<dest>
\t\t\t<path>2</path>
\t\t\t<property>caption</property>
\t\t\t<locationSegmented></locationSegmented>
\t\t</dest>
\t\t<twoway>TRUE</twoway>
\t</binding>
\t<binding>
\t\t<source>
\t\t\t<path>2</path>
\t\t\t<property>value</property>
\t\t\t<locationString>value.x</locationString>
\t\t</source>
\t\t<dest>
\t\t\t<path>4</path>
\t\t\t<property>text</property>
\t\t\t<locationSegmented></locationSegmented>
\t\t</dest>
\t\t<twoway>FALSE</twoway>
\t</binding>
</add>
";

    #[test]
    fn file_names() {
        let n = file_name(1_764_800_000_123);
        assert_eq!(n.len(), 14);
        assert!(
            n.ends_with(".xml")
                && n[..10]
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        );
    }

    /// Legacy 5.5's b2 bindings file reads and writes back byte for byte; directions as the
    /// Bindings tab shows them.
    #[test]
    fn bindings_round_trip() {
        let b = parse_bindings(B2.as_bytes());
        assert_eq!(b.len(), 3);
        assert_eq!(b[1].source, End::Constant("Hi".into()));
        assert_eq!(b[2].source.location(), Some("value.x"));
        assert_eq!(write_bindings(&b), B2);
        assert_eq!(b[0].direction("2"), Direction::Out);
        assert_eq!(b[0].direction("4"), Direction::In);
        assert_eq!(b[1].direction("2"), Direction::InOut);
        let mut x = b[0].clone();
        x.set_direction("2", Direction::In);
        assert_eq!(x.source.path(), Some("4"));
        assert_eq!(x.direction("2"), Direction::In);
    }

    /// NumericStepper's and Label's catalog give the schemas legacy 5.5 placed (b0).
    #[test]
    fn catalog_schema() {
        let cat = ide_xfl::xml::parse(
            br#"<component id="X"><class id="mx.controls.ComboBox">
<DataBindingInfo param1="acceptedTypes" param2="{dataProvider: {label: &quot;String&quot;}}" />
<property id="_inherited_value" type="String"><Bindable param1="readonly" /><ChangeEvent param1="change" /></property>
<property id="dataProvider" type="Array"><Bindable param1="writeonly" type="DataProvider" /></property>
<method id="restrict" returnType="String"><ChangeEvent param1="restrictChanged" /></method>
<property id="selectedIndex" type="Number"><Bindable /><ChangeEvent param1="change" /></property>
<method id="contentPath"><param id="s" type="String" /><Bindable param1="writeonly" /></method>
<method id="text" returnType="String"><Bindable /><ChangeEvent param1="focusOut" param2="enter" /></method>
</class><class id="mx.controls.Button"><property id="selected" type="Boolean"><Bindable /></property></class></component>"#,
        )
        .unwrap();
        let c = from_catalog(&cat, "Scene 1", 6);
        let names: Vec<&str> = c.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "value",
                "dataProvider",
                "selectedIndex",
                "contentPath",
                "text"
            ]
        );
        assert_eq!(
            c.events,
            [
                ("selectedIndex".to_owned(), "change".to_owned()),
                ("text".to_owned(), "focusOut,enter".to_owned()),
                ("value".to_owned(), "change".to_owned()),
            ]
        );
        assert_eq!(c.fields[1].schema.type_name, "DataProvider");
        assert_eq!(c.fields[1].schema.category, "array");
        assert_eq!(c.fields[3].schema.type_name, "Object");
        let x = c.write();
        assert!(x.starts_with(
            "<component metaDataFetched='true' schemaUrl='' schemaOperation='' sceneRootLabel='Scene 1' oldCopiedComponentPath='6'>\n\t<dataBindingInfo>\n\t\t<property name=\"acceptedTypes\" value=\"{dataProvider: {label: &quot;String&quot;}}\" />"
        ), "{x}");
        assert!(x.contains("<schema name=\"DataProvider\" base=\"Array\" class=\"mx.data.types.DataProvider\" required=\"true\" readonly=\"false\" writeonly=\"true\" category=\"array\" original=\"true\">\n\t\t\t<properties>\n\t\t\t\t<property name=\"defaultLabel\" value=\"\" />\n\t\t\t\t<property name=\"defaultUIControl\" value=\"\" />\n\t\t\t</properties>"));
        // No Bindable in the component's own class: an empty schema (RadioButton).
        let rb = ide_xfl::xml::parse(br#"<component id="R"><class id="mx.controls.RadioButton"/><class id="mx.controls.Button"><property id="_inherited_selected" type="Boolean"><Bindable /></property></class></component>"#).unwrap();
        assert_eq!(
            from_catalog(&rb, "Scene 1", 12).write(),
            "<component metaDataFetched='true' schemaUrl='' schemaOperation='' sceneRootLabel='Scene 1' oldCopiedComponentPath='12'>\n</component>\n"
        );
    }

    /// The published code for b2's bindings, as legacy 5.5 compiled it (the as2c test in
    /// ide-publish checks the bytes).
    #[test]
    fn frame_code() {
        let lbl = Component::parse("<component metaDataFetched='true'>\n\t<property name=\"text\">\n<schema name=\"String\" base=\"String\" class=\"mx.data.types.Str\" required=\"true\" readonly=\"false\" writeonly=\"true\" category=\"simple\" original=\"true\">\n\t\t\t<properties>\n\t\t\t\t<property name=\"defaultLabel\" value=\"\" />\n\t\t\t\t<property name=\"defaultUIControl\" value=\"\" />\n\t\t\t\t<property name=\"maxLength\" value=\"\" />\n\t\t\t\t<property name=\"minLength\" value=\"\" />\n\t\t\t</properties>\n\t\t</schema>\n\t</property>\n</component>\n").unwrap();
        let ns = Component::parse(NS_B4).unwrap();
        let inst = [
            Instance {
                id: "2".into(),
                name: "ns".into(),
                component: ns,
            },
            Instance {
                id: "4".into(),
                name: "lbl".into(),
                component: lbl,
            },
        ];
        let s = frame_source(&parse_bindings(B2.as_bytes()), &inst, true).unwrap();
        assert_eq!(
            s,
            "lbl.__schema = {name: \"Object\", elements: [{name: \"text\", type: {name: \"String\", writeonly: true, validation: {cls: mx.data.types.Str, className: \"mx.data.types.Str\", settings: {}}}}], validation: {cls: mx.data.types.Obj, className: \"mx.data.types.Obj\"}, original: false};\n\
             __junk = new mx.data.binding.Binding({component: ns, property: \"value\", event: [\"change\"]}, {component: lbl, property: \"text\"}, {cls: mx.data.formatters.NumberFormatter, className: \"mx.data.formatters.NumberFormatter\", settings: {precision: \"1\"}}, false);\n\
             __junk = new mx.data.binding.Binding({constant: \"Hi\"}, {component: ns, property: \"caption\", event: \"caption\"}, null, true);\n\
             __junk = new mx.data.binding.Binding({component: ns, property: \"value\", location: \"value.x\", event: [\"change\"]}, {component: lbl, property: \"text\"}, null, false);\n"
        );
        let init = init_source(&inst[0].component);
        assert!(init.starts_with("onClipEvent (initialize) {\n__schema = {name: \"Object\", elements: [{name: \"value\", type: {name: \"Number\", readonly: true, encoder: {cls: mx.data.encoders.Num, className: \"mx.data.encoders.Num\"}, formatter: {cls: mx.data.formatters.Bool, className: \"mx.data.formatters.Bool\", settings: {falseString: \"FALSE\", trueString: \"TRUE\"}}, kind: {cls: mx.data.kinds.Calculated, className: \"mx.data.kinds.Calculated\"}, validation: {cls: mx.data.types.Num, className: \"mx.data.types.Num\", settings: {maxValue: \"10\", minValue: \"0\"}}, value: \"5\"}}, {name: \"caption\", type: {name: \"String\", validation: {cls: mx.data.types.Str, className: \"mx.data.types.Str\", settings: {}}, original: false}}]"), "{init}");
    }
}
