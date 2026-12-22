//! Convert to Compiled Clip: a symbol's movie (published alone, see `ide_publish::swc_export`) as a
//! new `DOMCompiledClipItem` named `<symbol> SWF`, and every instance of the symbol made an
//! instance of it. The symbol stays in the library.
//!
//! - ActionScript 2.0: the movie in `bin/`, the AS2 catalog as `classProperties`, the classes
//!   as the `SwcItem`'s asset map; `playerVersion` and `actionscriptVersion` 0, as legacy 5.5
//!   writes them.
//! - ActionScript 3.0: the movie, a live preview movie and the SWC in `bin/`, the icon, the
//!   SWC in the document's `swcCache` with the classes it defines (publishing links them from
//!   it), the class description as `classProperties`.

use crate::{Command, Error};
use ide_model::Document;
use ide_xfl::xml::{Element, Node};

/// A symbol's movie and what describes it (made by `ide_publish::swc_export`).
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub as3: bool,
    /// The movie (`swfScmHRef`).
    pub movie: Vec<u8>,
    /// AS3: the live preview movie (`livePreview11ScmHRef`) and the SWC.
    pub live_preview: Option<Vec<u8>>,
    pub swc: Option<Vec<u8>>,
    pub class_properties: String,
    /// Twips: x min, y min, x max, y max.
    pub bounds: [i32; 4],
    /// The AS2 linkage identifier or AS3 class (`rootSymbolLinkageID`).
    pub id: String,
    /// AS3: the classes the SWC defines (dotted).
    pub class_defs: Vec<String>,
    /// AS2: the classes in the movie (`__Packages.a.B`).
    pub as2_assets: Vec<String>,
    /// The icon (PNG; AS3 items carry it).
    pub icon: Option<Vec<u8>>,
}

/// The compiled clip item's name for symbol `symbol`: `<symbol> SWF`, numbered when taken.
pub fn item_name(doc: &Document, symbol: &str) -> String {
    let taken = |n: &str| {
        doc.dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .any(|m| m.name.as_deref() == Some(n))
            || crate::library::symbol_item(doc, n).is_some()
    };
    let base = format!("{symbol} SWF");
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !taken(n))
        .unwrap_or(base)
}

/// Converts symbol `symbol` to a compiled clip made from `made`; `now` (seconds) stamps it.
/// Returns the command and the new item's name.
pub fn convert(
    doc: &Document,
    symbol: &str,
    made: &Made,
    now: u64,
) -> Result<(Command, String), Error> {
    let sym = crate::library::symbol_item(doc, symbol).ok_or(Error::NoSymbol)?;
    let name = item_name(doc, symbol);
    let class = sym.linkage_class_name.clone().filter(|c| !c.is_empty());
    let (mut cmds, new) = add_item(doc, &name, made, class.as_deref(), now)?;
    // Every instance of the symbol, an instance of the compiled clip.
    // Numbered after the largest instance id, one skipped (as legacy 5.5 numbers them).
    let mut next = top_unique_id(doc) + 1;
    let scene = new
        .dom
        .timelines
        .iter()
        .flat_map(|l| l.iter())
        .next()
        .and_then(|t| t.name.clone())
        .unwrap_or_else(|| "Scene 1".into());
    let mut after = new.clone();
    crate::library::to_compiled_clip_instances(&mut after, symbol, &name, &scene, &mut next);
    cmds.push(crate::library::diff(&new, &after));
    Ok((Command::Batch(cmds), name))
}

/// `library.importEmbeddedSWF(linkageName, swfData, libName)`: a compiled clip item named
/// `lib_name` (numbered when taken) holding movie `swf`, its root movie clip exported as
/// `linkage`. Returns the command and the item's name.
pub fn embed(
    doc: &Document,
    linkage: &str,
    swf: &[u8],
    lib_name: &str,
    now: u64,
) -> Result<(Command, String), Error> {
    let data = swf::decompress_swf(swf).map_err(|_| Error::Unsupported)?;
    let movie = swf::parse_swf(&data).map_err(|_| Error::Unsupported)?;
    let r = &movie.header.stage_size();
    let as3 = movie.tags.iter().any(|t| {
        matches!(t, swf::Tag::FileAttributes(a) if a.contains(swf::FileAttributes::IS_ACTION_SCRIPT_3))
    });
    let made = Made {
        as3,
        movie: swf.to_vec(),
        bounds: [r.x_min.get(), r.y_min.get(), r.x_max.get(), r.y_max.get()],
        id: linkage.to_owned(),
        ..Default::default()
    };
    let taken = |n: &str| {
        doc.dom
            .media
            .iter()
            .chain(doc.dom.folders.iter())
            .flat_map(|l| l.iter())
            .any(|m| m.name.as_deref() == Some(n))
            || crate::library::symbol_item(doc, n).is_some()
    };
    let name = if taken(lib_name) {
        (2..)
            .map(|i| format!("{lib_name} {i}"))
            .find(|n| !taken(n))
            .unwrap_or_else(|| lib_name.to_owned())
    } else {
        lib_name.to_owned()
    };
    let (cmds, _) = add_item(doc, &name, &made, None, now)?;
    Ok((Command::Batch(cmds), name))
}

/// The compiled clip item `name` made from `made` (with the symbol's AS2 class `class`) and
/// its files: the commands and the document after them.
fn add_item(
    doc: &Document,
    name: &str,
    made: &Made,
    class: Option<&str>,
    now: u64,
) -> Result<(Vec<Command>, Document), Error> {
    let name = name.to_owned();
    let mut media = doc
        .dom
        .media
        .clone()
        .unwrap_or_else(|| ide_model::List::new("media"));
    let n = media.iter().count() + 1;
    let swf_href = format!("M {n} {now}.swf");
    let preview_href = format!("M {} {now}.swf", n + 1);
    let swc_href = format!("M {} {now}.swc", n + 2);
    let icon_href = format!("M {} {now}.dat", n + 3);
    let key = made
        .swc
        .as_ref()
        .map(|s| crate::swc_as3::new_hash_key(&[s.as_slice(), &now.to_le_bytes()[..]].concat()));
    let [x0, y0, x1, y1] = made.bounds;
    let mut x = Element::new("DOMCompiledClipItem");
    let mut attrs: Vec<(&str, String)> = vec![
        ("name", name.clone()),
        ("itemID", format!("{now:08x}-{n:08x}")),
        ("linkageExportForAS", "true".into()),
    ];
    if made.as3 {
        attrs.push(("linkageClassName", made.id.clone()));
    } else {
        attrs.push(("linkageExportInFirstFrame", "false".into()));
        attrs.push(("linkageIdentifier", made.id.clone()));
        if let Some(c) = class {
            attrs.push(("linkageClassName", c.to_owned()));
        }
    }
    attrs.extend([
        ("sourceLastImported", now.to_string()),
        ("displayAsComponent", "false".into()),
        ("customIconID", "0".into()),
    ]);
    if made.as3 {
        attrs.push(("actionscriptClass", made.id.clone()));
    }
    attrs.push(("swfScmHRef", swf_href.clone()));
    attrs.push(("persistLivePreview11", "true".into()));
    if made.live_preview.is_some() {
        attrs.push(("livePreview11ScmHRef", preview_href.clone()));
    }
    attrs.extend([
        ("editFrameIndex", "1".to_owned()),
        ("requiredMinimumPlayerVersion", "0".into()),
        ("requiredMinimumASVersion", "0".into()),
        ("parametersAreLocked", "true".into()),
        ("swcPath", format!("{name}.xml")),
        ("rootSymbolLinkageID", made.id.clone()),
    ]);
    if x0 != 0 {
        attrs.push(("movieRectLeft", x0.to_string()));
    }
    if y0 != 0 {
        attrs.push(("movieRectTop", y0.to_string()));
    }
    attrs.push(("movieRectRight", x1.to_string()));
    attrs.push(("movieRectBottom", y1.to_string()));
    if made.as3 {
        attrs.push(("playerVersion", "9".into()));
        attrs.push(("actionscriptVersion", "3".into()));
    } else {
        attrs.push(("playerVersion", "0".into()));
        attrs.push(("actionscriptVersion", "0".into()));
    }
    if let Some(k) = &key {
        attrs.push(("hashKey", k.clone()));
    }
    for (k, v) in attrs {
        x.set_attr(k, &v);
    }
    let mut cp = Element::new("classProperties");
    cp.children.push(Node::CData(made.class_properties.clone()));
    x.children.push(Node::Element(cp));
    let mut files = vec![(format!("bin/{swf_href}"), Some(made.movie.clone().into()))];
    let icon = if made.as3 {
        made.icon.as_deref().and_then(crate::swc::icon_dat)
    } else {
        None
    };
    if let Some((w, h, px)) = &icon {
        let mut c = Element::new("CustomIcon");
        for (k, v) in [
            ("rowByteCount", (w * 4).to_string()),
            ("colorDepth", "32".into()),
            ("width", w.to_string()),
            ("height", h.to_string()),
            ("frameRight", (w * 20).to_string()),
            ("frameBottom", (h * 20).to_string()),
            ("isTransparent", "true".into()),
            ("href", icon_href.clone()),
        ] {
            c.set_attr(k, &v);
        }
        let mut ci = Element::new("customIcon");
        ci.children.push(Node::Element(c));
        x.children.push(Node::Element(ci));
        files.push((format!("bin/{icon_href}"), Some(px.clone().into())));
    }
    let mut si = Element::new("SwcItem");
    si.set_attr("name", &made.id);
    si.set_attr("version", now.to_string());
    si.set_attr("isTopLevel", "true");
    if !made.as2_assets.is_empty() {
        let mut map = Element::new("assetMap");
        for a in &made.as2_assets {
            let mut item = Element::new("AssetMapItem");
            item.set_attr("key", a);
            let mut s = Element::new("SwcItem");
            s.set_attr("name", a);
            s.set_attr("version", now.saturating_sub(1).to_string());
            s.set_attr("isTopLevel", "true");
            item.children.push(Node::Element(s));
            map.children.push(Node::Element(item));
        }
        si.children.push(Node::Element(map));
    }
    x.children.push(Node::Element(si));
    media.push(<ide_model::LibItem as ide_model::XmlNode>::from_xml(&x));
    if let Some(pv) = &made.live_preview {
        files.push((format!("bin/{preview_href}"), Some(pv.clone().into())));
    }
    if let Some(swc) = &made.swc {
        files.push((format!("bin/{swc_href}"), Some(swc.clone().into())));
    }
    let mut cmds = Vec::new();
    let mut new = doc.clone();
    let c = Command::SetLibrary {
        media: Some(media),
        files,
    };
    crate::apply(&mut new, &c)?;
    cmds.push(c);
    if let (Some(k), true) = (&key, made.swc.is_some()) {
        // The SWC in the document's swcCache, with the classes it defines.
        let mut entry = Element::new("Swc");
        entry.set_attr("hashKey", k);
        entry.set_attr("href", &swc_href);
        let mut defs = Element::new("classDefinitions");
        for cl in &made.class_defs {
            let mut d = Element::new("ClassDefinition");
            d.set_attr("value", cl);
            defs.children.push(Node::Element(d));
        }
        entry.children.push(Node::Element(defs));
        let (at, mut cache) = new
            .dom
            .extra
            .children
            .iter()
            .find_map(|(i, n)| match n {
                Node::Element(e) if e.name == "swcCache" => Some((*i, e.clone())),
                _ => None,
            })
            .unwrap_or((usize::MAX / 2, Element::new("swcCache")));
        cache.children.push(Node::Element(entry));
        let c = Command::SetDocumentChild {
            name: "swcCache".into(),
            child: Some((at, cache)),
        };
        crate::apply(&mut new, &c)?;
        cmds.push(c);
    }
    Ok((cmds, new))
}

/// The largest component instance `uniqueID` in the document.
fn top_unique_id(doc: &Document) -> u64 {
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
    top
}
