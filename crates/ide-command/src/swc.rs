//! ActionScript 2.0 V2 components from their SWC files (legacy 5.5's
//! `Configuration/Components/<group>/<Name>.swc`, copied to SplashCraft's settings folder): the
//! Components panel's add in an AS2 document makes a `DOMCompiledClipItem` from the SWC and places
//! a `DOMCompiledClipInstance` of it (legacy 5.5's own items in `c1`…`c5`).
//!
//! A V2 SWC is a zip: `catalog.xml` (a `componentPackage`: the component, its class chain with
//! their Inspectables, and every asset with what it includes and is exported after), the
//! component's movie (`<Name>.swf`), its icon (`<Name>.png`) and an intrinsic declaration (`*.asi`)
//! per class. The item, as legacy 5.5 writes it:
//! - its movie as `bin/…swf`, the catalog as `classProperties` (without its byte order mark,
//!   LF line ends), its icon as raw 32-bit pixels in `bin/…dat` (`customIcon`);
//! - `parametersAsXML`: an Inspectable per parameter of the component's classes, sorted by
//!   category ("" first) then name; its type the Inspectable's own, else List for an
//!   enumeration, else the property's or method's type, else Default; a Number whose
//!   default isn't a number defaults to 0;
//! - a `SwcItem` per asset (sorted by id), the class assets with their `.asi` text, and the
//!   include and export-after lists from the catalog;
//! - `sourceLastImported` the catalog's latest `modified`, `playerVersion` the movie's SWF
//!   version, `swcPath` `<id>.xml`.
//!
//! The instance's `dataBindingXML` is its data-binding schema, from the catalog
//! ([`crate::databinding::from_catalog`]). Not as legacy 5.5 yet: the icon keeps the PNG's colours
//! where legacy 5.5 lowers some by one.

use crate::{Command, Error, FramePath};
use ide_model::{Document, Item, PageElement};
use ide_xfl::xml::{Element, Node};

/// A V2 component's SWC, read.
#[derive(Debug, Clone)]
pub struct V2Swc {
    /// The component's id (`Button`).
    pub id: String,
    /// `catalog.xml` as `classProperties` holds it.
    pub catalog: String,
    /// The catalog, parsed.
    root: Element,
    /// The component's movie.
    pub swf: Vec<u8>,
    /// Its icon: width, height and pixels as `bin/*.dat` holds them.
    pub icon: Option<(u32, u32, Vec<u8>)>,
    /// Its live preview movie, when the component names one (DataBindingClasses).
    pub live_preview: Option<Vec<u8>>,
    /// The SWC's files (for the `.asi` declarations).
    files: ide_xfl::XflFiles,
}

fn tag(e: &Element) -> &str {
    e.name.rsplit(':').next().unwrap_or(&e.name)
}

impl V2Swc {
    /// Reads a V2 component SWC (`None`: not one, such as an AS3 SWC).
    pub fn read(bytes: &[u8]) -> Option<V2Swc> {
        let files = ide_xfl::XflFiles::from_zip(bytes).ok()?;
        let raw = files.get("catalog.xml")?;
        let text = String::from_utf8_lossy(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw))
            .replace("\r\n", "\n");
        let body = match text.find("?>") {
            Some(i) if text.starts_with("<?xml") => &text[i + 2..],
            _ => &text[..],
        };
        let root = ide_xfl::xml::parse(body.as_bytes()).ok()?;
        if tag(&root) != "componentPackage" {
            return None;
        }
        let comp = root.elements().find(|e| tag(e) == "component")?;
        let id = comp.attr("id")?.to_owned();
        let swf = files.get(comp.attr("implementation")?)?.to_vec();
        let icon = comp
            .attr("iconFile")
            .and_then(|f| files.get(f))
            .and_then(icon_dat);
        let live_preview = comp
            .attr("livePreview")
            .and_then(|f| files.get(f))
            .map(<[u8]>::to_vec);
        Some(V2Swc {
            id,
            catalog: text,
            root,
            swf,
            icon,
            live_preview,
            files,
        })
    }

    fn component(&self) -> &Element {
        self.root
            .elements()
            .find(|e| tag(e) == "component")
            .expect("checked in read")
    }

    /// An instance's `dataBindingXML` (its data-binding schema) on scene `scene` with
    /// `uniqueID` `id`.
    pub fn binding_schema(&self, scene: &str, id: u64) -> String {
        crate::databinding::from_catalog(self.component(), scene, id).write()
    }

    /// The component's parameters as `parametersAsXML` holds them.
    pub fn parameters_xml(&self) -> String {
        let mut ps: Vec<(String, String, String, String, Option<String>, String)> = Vec::new();
        for class in self.component().elements().filter(|e| tag(e) == "class") {
            for m in class.elements() {
                let Some(ins) = m.elements().find(|e| tag(e) == "Inspectable") else {
                    continue;
                };
                let Some(name) = m.attr("id") else { continue };
                if ps.iter().any(|p| p.0 == name) {
                    continue;
                }
                let enumeration = ins.attr("enumeration").map(str::to_owned);
                let kind = ins
                    .attr("type")
                    .map(str::to_owned)
                    .or_else(|| enumeration.as_ref().map(|_| "List".to_owned()))
                    .or_else(|| m.attr("type").or(m.attr("returnType")).map(str::to_owned))
                    .unwrap_or_else(|| "Default".to_owned());
                // A Number whose default isn't one is 0 (TextArea's maxChars: "null").
                let mut default = ins.attr("defaultValue").unwrap_or("").to_owned();
                if kind == "Number" && default.trim().parse::<f64>().is_err() {
                    default = "0".into();
                }
                ps.push((
                    name.to_owned(),
                    ins.attr("category").unwrap_or("").to_owned(),
                    ins.attr("verbose").unwrap_or("0").to_owned(),
                    default,
                    enumeration,
                    kind,
                ));
            }
        }
        // The component's own class may name the ones it shows (CheckBox:
        // `InspectableList("labelPlacement", "label", "selected")`).
        let shown: Option<Vec<&str>> = self
            .component()
            .elements()
            .find(|e| tag(e) == "class")
            .and_then(|c| c.elements().find(|e| tag(e) == "InspectableList"))
            .map(|l| l.attrs.iter().map(|(_, v)| v.as_str()).collect());
        if let Some(shown) = shown {
            ps.retain(|p| shown.contains(&p.0.as_str()));
        }
        ps.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        let esc = |v: &str| {
            v.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };
        let mut out = String::new();
        for (name, category, verbose, default, enumeration, kind) in ps {
            let e = enumeration.map_or(String::new(), |e| format!(" enumeration=\"{}\"", esc(&e)));
            out.push_str(&format!(
                "   <property id=\"{n}\">\n      <Inspectable name=\"{n}\" variable=\"{n}\" \
                 category=\"{}\" verbose=\"{}\" defaultValue=\"{}\"{e} type=\"{}\"/>\n   </property>\n",
                esc(&category),
                esc(&verbose),
                esc(&default),
                esc(&kind),
                n = esc(&name),
            ));
        }
        out
    }

    /// The catalog's latest `modified` time.
    fn latest(&self) -> u64 {
        let mut t = 0;
        self.root.walk(&mut |e| {
            if let Some(v) = e.attr("modified").and_then(|v| v.parse::<u64>().ok()) {
                t = t.max(v);
            }
        });
        t
    }

    /// A `SwcItem` for catalog element `e` (the component, or an asset).
    fn swc_item(&self, e: &Element, version: u64, assets: Option<Vec<Element>>) -> Element {
        let comp = self.component();
        let mut x = Element::new("SwcItem");
        x.set_attr("name", e.attr("id").unwrap_or(""));
        x.set_attr("implementation", comp.attr("implementation").unwrap_or(""));
        x.set_attr("version", version.to_string());
        x.set_attr("isTopLevel", "true");
        let class = if tag(e) == "component" {
            e.attr("class")
        } else {
            e.attr("id").and_then(|i| i.strip_prefix("__Packages."))
        };
        if let (Some(class), Some(src)) = (class, e.attr("src"))
            && let Some(asi) = self.files.get(src)
        {
            x.set_attr("intrinsicClass", class);
            x.set_attr("intrinsicScript", String::from_utf8_lossy(asi).into_owned());
        }
        if let Some(assets) = assets {
            let mut map = Element::new("assetMap");
            for a in assets {
                map.children.push(Node::Element(a));
            }
            x.children.push(Node::Element(map));
        }
        for (list, item, kind) in [
            ("includesList", "IncludesItem", "include"),
            ("exportAfterList", "ExportAfterItem", "exportAfter"),
        ] {
            let ids: Vec<&str> = e
                .elements()
                .filter(|c| tag(c) == kind)
                .filter_map(|c| c.attr("id"))
                .collect();
            if ids.is_empty() {
                continue;
            }
            let mut l = Element::new(list);
            for id in ids {
                let mut i = Element::new(item);
                i.set_attr("name", id);
                i.set_attr("implementation", comp.attr("implementation").unwrap_or(""));
                l.children.push(Node::Element(i));
            }
            x.children.push(Node::Element(l));
        }
        x
    }

    /// The component's `SwcItem`: it, then every asset by id.
    pub fn swc_items(&self) -> Element {
        let comp = self.component();
        let mut assets: Vec<&Element> = comp.elements().filter(|e| tag(e) == "asset").collect();
        assets.sort_by(|a, b| a.attr("id").cmp(&b.attr("id")));
        let map = assets
            .into_iter()
            .map(|a| {
                let v = a.attr("modified").and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut m = Element::new("AssetMapItem");
                m.set_attr("key", a.attr("id").unwrap_or(""));
                m.children.push(Node::Element(self.swc_item(a, v, None)));
                m
            })
            .collect();
        self.swc_item(comp, self.latest(), Some(map))
    }

    /// Where the item made with its movie at `swf_href` keeps its live preview movie.
    pub fn live_preview_href(swf_href: &str) -> String {
        format!("{} preview.swf", swf_href.trim_end_matches(".swf"))
    }

    /// Whether the component has parameters (Inspectables).
    fn has_parameters(&self) -> bool {
        self.parameters_xml().contains("<Inspectable")
    }

    /// The `DOMCompiledClipItem` for this component, named `name`, its movie at `swf_href` and its
    /// icon at `icon_href` (in `bin/`); its live preview movie, if any, at
    /// [`Self::live_preview_href`]. A component without parameters isn't shown as one and has no
    /// `parametersAsXML` (legacy 5.5's DataBindingClasses).
    pub fn item(&self, name: &str, item_id: &str, swf_href: &str, icon_href: &str) -> Element {
        let comp = self.component();
        let mut x = Element::new("DOMCompiledClipItem");
        let bounds = comp.elements().find(|e| tag(e) == "movieBounds");
        let b = |k: &str| bounds.and_then(|e| e.attr(k)).unwrap_or("0").to_owned();
        let version = self.swf.get(3).copied().unwrap_or(6);
        let mut attrs: Vec<(&str, String)> = vec![
            ("name", name.to_owned()),
            ("itemID", item_id.to_owned()),
            ("linkageExportForAS", "true".into()),
            ("linkageIdentifier", self.id.clone()),
            ("linkageClassName", self.id.clone()),
            ("sourceLastImported", self.latest().to_string()),
        ];
        let params = self.has_parameters();
        if !params {
            attrs.push(("displayAsComponent", "false".into()));
        }
        if let Some(t) = comp.attr("tooltip") {
            attrs.push(("tooltip", t.to_owned()));
        }
        attrs.extend([
            ("customIconID", "0".to_owned()),
            (
                "actionscriptClass",
                comp.attr("class").unwrap_or("").to_owned(),
            ),
            ("swfScmHRef", swf_href.to_owned()),
        ]);
        if self.live_preview.is_some() {
            attrs.push(("livePreviewScmHRef", Self::live_preview_href(swf_href)));
        }
        attrs.extend([
            ("persistLivePreview11", "true".into()),
            ("editFrameIndex", "1".into()),
            ("requiredMinimumPlayerVersion", "0".into()),
            ("requiredMinimumASVersion", "0".into()),
            ("parametersAreLocked", "true".into()),
            ("swcPath", format!("{}.xml", self.id)),
            ("rootSymbolLinkageID", self.id.clone()),
        ]);
        for (k, v) in [
            ("movieRectLeft", b("xmin")),
            ("movieRectTop", b("ymin")),
            ("movieRectRight", b("xmax")),
            ("movieRectBottom", b("ymax")),
        ] {
            if v != "0" {
                attrs.push((k, v));
            }
        }
        attrs.push(("playerVersion", version.to_string()));
        attrs.push(("actionscriptVersion", "2".into()));
        for (k, v) in attrs {
            x.set_attr(k, &v);
        }
        let cdata = |name: &str, text: String| {
            let mut e = Element::new(name);
            e.children.push(Node::CData(text));
            Node::Element(e)
        };
        if params {
            x.children
                .push(cdata("parametersAsXML", self.parameters_xml()));
        }
        x.children
            .push(cdata("classProperties", self.catalog.clone()));
        if let Some((w, h, px)) = &self.icon {
            let mut c = Element::new("CustomIcon");
            for (k, v) in [
                ("rowByteCount", (w * 4).to_string()),
                ("colorDepth", "32".into()),
                ("width", w.to_string()),
                ("height", h.to_string()),
                ("frameRight", (w * 20).to_string()),
                ("frameBottom", (h * 20).to_string()),
                ("isTransparent", "true".into()),
                ("href", icon_href.to_owned()),
            ] {
                // Only an icon with see-through pixels is marked transparent (TextArea's isn't).
                if k == "isTransparent" && px.chunks(4).all(|p| p[3] == 255) {
                    continue;
                }
                c.set_attr(k, &v);
            }
            let mut ci = Element::new("customIcon");
            ci.children.push(Node::Element(c));
            x.children.push(Node::Element(ci));
        }
        x.children.push(Node::Element(self.swc_items()));
        x
    }
}

/// An icon PNG as `bin/*.dat` holds a compiled clip's icon: width, height and its pixels,
/// premultiplied, each as B, G, R, A.
pub(crate) fn icon_dat(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, rgba) = crate::png_rgba(png).ok()?;
    let mut out = Vec::with_capacity(rgba.len());
    for p in rgba.as_chunks::<4>().0 {
        let a = u32::from(p[3]);
        let pm = |c: u8| ((u32::from(c) * a + 127) / 255) as u8;
        out.extend([pm(p[2]), pm(p[1]), pm(p[0]), p[3]]);
    }
    Some((w, h, out))
}

/// The Components panel's add in an AS2 document (`fl.componentsPanel.addItemToDocument`):
/// the component's item made from `swc` (unless the library has it) and an instance at `at`
/// in `frame`. `now` names the new files. Returns the command and the instance's index.
pub fn add_v2_component(
    doc: &Document,
    swc: &V2Swc,
    frame: &FramePath,
    scene_name: &str,
    at: (f64, f64),
    now: u64,
) -> Result<(Command, usize), Error> {
    add_v2_component_with(doc, swc, frame, scene_name, at, &[], now)
}

/// `parametersAsXML` text with `values` (an Inspectable's `name`, the value) in place of
/// their `defaultValue`s.
pub fn with_values(params: &str, values: &[(String, String)]) -> String {
    let esc = |v: &str| {
        v.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let mut out = params.to_owned();
    for (name, value) in values {
        let key = format!("<Inspectable name=\"{name}\"");
        let Some(i) = out.find(&key) else { continue };
        let Some(end) = out[i..].find('>').map(|e| e + i) else {
            continue;
        };
        let Some(d) = out[i..end]
            .find(" defaultValue=\"")
            .map(|d| d + i + " defaultValue=\"".len())
        else {
            continue;
        };
        let Some(q) = out[d..].find('"').map(|q| q + d) else {
            continue;
        };
        out.replace_range(d..q, &esc(value));
    }
    out
}

/// The compiled clip item of `swc` added to the library, with its movie and icon (`None`: the
/// library has it): the command and the item's element.
pub fn add_v2_item(doc: &Document, swc: &V2Swc, now: u64) -> Option<(Command, Element)> {
    let have = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .any(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(&swc.id));
    if have {
        return None;
    }
    let mut media = doc
        .dom
        .media
        .clone()
        .unwrap_or_else(|| ide_model::List::new("media"));
    let n = media.iter().count() + 1;
    let swf_href = format!("M {n} {now}.swf");
    let icon_href = format!("M {} {now}.dat", n + 1);
    let item_id = format!("{now:08x}-{n:08x}");
    let el = swc.item(&swc.id, &item_id, &swf_href, &icon_href);
    media.push(<ide_model::LibItem as ide_model::XmlNode>::from_xml(&el));
    let mut files = vec![(format!("bin/{swf_href}"), Some(swc.swf.clone().into()))];
    if let Some((_, _, px)) = &swc.icon {
        files.push((format!("bin/{icon_href}"), Some(px.clone().into())));
    }
    if let Some(lp) = &swc.live_preview {
        files.push((
            format!("bin/{}", V2Swc::live_preview_href(&swf_href)),
            Some(lp.clone().into()),
        ));
    }
    Some((
        Command::SetLibrary {
            media: Some(media),
            files,
        },
        el,
    ))
}

/// [`add_v2_component`] with `values` (parameter name, value) in place of the instance's defaults
/// (Import Video's FLVPlayback: `contentPath`, `skin`).
pub fn add_v2_component_with(
    doc: &Document,
    swc: &V2Swc,
    frame: &FramePath,
    scene_name: &str,
    at: (f64, f64),
    values: &[(String, String)],
    now: u64,
) -> Result<(Command, usize), Error> {
    let mut cmds = Vec::new();
    let mut new = doc.clone();
    let item_el = match add_v2_item(doc, swc, now) {
        Some((c, el)) => {
            crate::apply(&mut new, &c)?;
            cmds.push(c);
            Some(el)
        }
        None => None,
    };
    let params = match &item_el {
        Some(_) => swc.parameters_xml(),
        None => doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(&swc.id))
            .and_then(|m| {
                m.extra.children.iter().find_map(|(_, n)| match n {
                    Node::Element(e) if e.name == "parametersAsXML" => Some(e.text()),
                    _ => None,
                })
            })
            .unwrap_or_else(|| swc.parameters_xml()),
    };
    let params = with_values(&params, values);
    let comp = swc.component().clone();
    let (cmd, index) = place_clip(&new, frame, &swc.id, &params, Some(&comp), scene_name, at)?;
    cmds.push(cmd);
    Ok((Command::Batch(cmds), index))
}

/// A compiled clip of the library dragged to the stage (or `library.addItemToDocument`): an
/// instance as the Components panel places it — centred on `at` by its movie rectangle, a
/// `uniqueID`, the item's parameters and, from the catalog its `classProperties` keeps, the
/// data-binding schema. Returns the command and the index.
pub fn add_clip_from_library(
    doc: &Document,
    name: &str,
    frame: &FramePath,
    scene_name: &str,
    at: (f64, f64),
) -> Result<(Command, usize), Error> {
    let item = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))
        .ok_or(Error::NoSymbol)?;
    let child = |n: &str| {
        item.extra.children.iter().find_map(|(_, c)| match c {
            Node::Element(e) if e.name == n => Some(e.text()),
            _ => None,
        })
    };
    let params = child("parametersAsXML").unwrap_or_default();
    let comp = child("classProperties").and_then(|text| {
        let body = match text.find("?>") {
            Some(i) if text.trim_start().starts_with("<?xml") => text[i + 2..].to_owned(),
            _ => text.clone(),
        };
        let root = ide_xfl::xml::parse(body.trim().as_bytes()).ok()?;
        root.elements().find(|e| tag(e) == "component").cloned()
    });
    place_clip(doc, frame, name, &params, comp.as_ref(), scene_name, at)
}

/// A `DOMCompiledClipInstance` of item `name` added to `frame` of `doc` (see
/// [`add_v2_component`]); `comp`: the catalog's component, for the binding schema.
fn place_clip(
    new: &Document,
    frame: &FramePath,
    name: &str,
    params: &str,
    comp: Option<&Element>,
    scene_name: &str,
    at: (f64, f64),
) -> Result<(Command, usize), Error> {
    let doc = new;
    // uniqueID: two past the highest component instance's in the document (as components).
    fn ids(e: &Element, top: &mut u64) {
        if matches!(
            e.name.as_str(),
            "DOMComponentInstance" | "DOMCompiledClipInstance"
        ) && let Some(v) = e.attr("uniqueID").and_then(|v| v.parse().ok())
        {
            *top = (*top).max(v);
        }
        for c in &e.children {
            if let Node::Element(x) = c {
                ids(x, top);
            }
        }
    }
    let mut top = crate::databinding::top_bound_id(doc);
    ids(&ide_model::XmlNode::to_xml(&doc.dom), &mut top);
    for f in doc.symbols.values() {
        ids(&ide_model::XmlNode::to_xml(&f.item), &mut top);
    }
    let id = top + 2;
    // Centred on `at`, by its movie rectangle.
    let (x0, y0, x1, y1) = new
        .compiled_clip_rect(name)
        .unwrap_or((0.0, 0.0, 100.0, 22.0));
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    let (tx, ty) = (tw(at.0 - (x0 + x1) / 2.0), tw(at.1 - (y0 + y1) / 2.0));
    let fmt = |v: f64| {
        let s = format!("{v}");
        s.strip_suffix(".0").map_or(s.clone(), str::to_owned)
    };
    let m = if tx == 0.0 && ty == 0.0 {
        "<Matrix/>".to_owned()
    } else {
        format!("<Matrix tx=\"{}\" ty=\"{}\"/>", fmt(tx), fmt(ty))
    };
    let schema = comp.map_or(String::new(), |c| {
        format!(
            "<dataBindingXML><![CDATA[{}]]></dataBindingXML>",
            crate::databinding::from_catalog(c, scene_name, id).write()
        )
    });
    let esc = |v: &str| {
        v.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
    };
    let xml = format!(
        "<DOMCompiledClipInstance libraryItemName=\"{name}\" uniqueID=\"{id}\"><matrix>{m}</matrix>\
         {schema}<parametersAsXML><![CDATA[{params}]]></parametersAsXML></DOMCompiledClipInstance>",
        name = esc(name),
    );
    let el = ide_xfl::xml::parse(xml.as_bytes()).map_err(|_| Error::Unsupported)?;
    let mut list = crate::frame_elements(new, frame).ok_or(Error::NoElement)?;
    let index = list.items.len();
    list.items
        .push(Item::Typed(<PageElement as ide_model::XmlNode>::from_xml(
            &el,
        )));
    Ok((
        Command::SetElements {
            frame: frame.clone(),
            elements: Some(list),
        },
        index,
    ))
}
