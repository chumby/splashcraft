//! Export SWC File and the movie behind Convert to Compiled Clip: a symbol published alone (an
//! instance at the origin of a one-frame movie, the symbol exported under its linkage), its bounds,
//! and the SWC around it.
//!
//! - ActionScript 2.0 (`swccatalog/7`): `<stem>.swf`, `<stem>.png` (the icon), `catalog.xml`
//!   naming the component (its linkage identifier), its bounds and its classes as
//!   `__Packages.*` assets, and an intrinsic declaration (`.asi`) of each class found on the
//!   class path.
//! - ActionScript 3.0 (`swccatalog/9`): `library.swf` (one DoABC per script, named for it, as
//!   compilers read SWCs), `icon_0.png` and `catalog.xml` with each script's definitions and
//!   dependencies.
//!
//! Not legacy 5.5's bytes: its AS2 movie starts with its own live-preview script and wraps the
//! symbol in a `contents` clip, and its AS3 `library.swf` adds `fl.livepreview.LivePreviewParent`
//! as the main timeline's class, both its own code; SplashCraft's movies have the symbol alone
//! (published, a compiled clip uses only the symbol and its classes). The icon is SplashCraft's.
//! A script's dependencies are read from its bytecode (superclass and interfaces; the types in
//! its signatures; other package-qualified names; `AS3`), not from a compiler's.

use crate::Options;
use ide_model::Document;
use std::sync::Arc;

/// SplashCraft's component icon (18 × 18), for SWCs and compiled clips.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/component_icon.png");

/// A symbol published alone, for a SWC or a compiled clip.
#[derive(Clone, Debug)]
pub struct ClipMovie {
    pub as3: bool,
    /// The movie (the AS2 SWC's `<stem>.swf`, the AS3 SWC's `library.swf`).
    pub swf: Vec<u8>,
    /// The component's id: the AS2 linkage identifier or the AS3 class (the symbol's name
    /// without one).
    pub id: String,
    /// Twips: x min, y min, x max, y max (shapes by their edges).
    pub bounds: [i32; 4],
    /// AS2: the classes in the movie (`__Packages.a.B`), in its order.
    pub as2_assets: Vec<String>,
    /// AS2: intrinsic declarations of those classes found on the class path (file, text).
    pub asi: Vec<(String, String)>,
    /// AS3: the movie's scripts.
    pub scripts: Vec<Script>,
}

/// One compiled AS3 script: its name (`a/B`), what it defines (`a:B`) and what it uses, with
/// the dependency type (`i`, `n`, `s`, `e`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub name: String,
    pub defs: Vec<String>,
    pub deps: Vec<(String, &'static str)>,
    /// The script's classes' public methods and properties: (class, [(name, return type,
    /// is a property)]).
    pub members: Vec<(String, Vec<Member>)>,
}

/// A public method or property: its name, return type, and whether it is a property.
pub type Member = (String, String, bool);

/// Publishes symbol `symbol` of `doc` alone.
pub fn clip_movie(doc: &Document, symbol: &str, opts: &Options) -> Result<ClipMovie, String> {
    let settings = crate::Settings::of(doc);
    let as3 = settings.as_version >= 3;
    let item = ide_command::library::symbol_item(doc, symbol)
        .ok_or_else(|| format!("{symbol}: no such symbol"))?;
    let leaf = symbol.rsplit('/').next().unwrap_or(symbol).to_owned();
    let id = if as3 {
        item.linkage_class_name
            .clone()
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| leaf.replace(' ', "_"))
    } else {
        item.linkage_identifier
            .clone()
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| leaf.clone())
    };
    let mut d = doc.clone();
    // Only this symbol exported (the others still come along where it uses them).
    for f in d.symbols.values_mut() {
        if f.item.name.as_deref() == Some(symbol) {
            f.item.linkage_export_for_as = Some(true);
            f.item.linkage_export_in_first_frame = Some(true);
            if as3 {
                f.item.linkage_class_name = Some(id.clone());
            } else {
                f.item.linkage_identifier = Some(id.clone());
            }
        } else if f.item.linkage_export_for_as == Some(true) {
            f.item.linkage_export_for_as = None;
            f.item.linkage_identifier = None;
            f.item.linkage_class_name = None;
        }
    }
    // No document class: the main timeline is only the symbol's instance.
    if let Some(ps) = &mut d.publish_settings {
        fn clear(e: &mut ide_xfl::xml::Element) {
            if e.name == "DocumentClass" {
                e.children.clear();
            }
            for c in &mut e.children {
                if let ide_xfl::xml::Node::Element(x) = c {
                    clear(x);
                }
            }
        }
        clear(&mut ps.root);
    }
    let instance = ide_xfl::xml::parse(
        format!(
            "<DOMSymbolInstance libraryItemName=\"{}\"><matrix><Matrix/></matrix></DOMSymbolInstance>",
            xml_attr(symbol)
        )
        .as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    let tls = d.dom.timelines.as_mut().ok_or("no timeline")?;
    tls.items.retain(|i| matches!(i, ide_model::Item::Typed(_)));
    tls.items.truncate(1);
    let tl = tls.iter_mut().next().ok_or("no timeline")?;
    let mut layer = tl
        .layers
        .as_ref()
        .and_then(|l| l.iter().next())
        .cloned()
        .ok_or("no layer")?;
    let mut frame = layer
        .frames
        .as_ref()
        .and_then(|f| f.iter().next())
        .cloned()
        .ok_or("no frame")?;
    frame.index = Some(0);
    frame.duration = None;
    frame.set_script(None);
    let mut els = ide_model::List::new("elements");
    els.push(<ide_model::PageElement as ide_model::XmlNode>::from_xml(
        &instance,
    ));
    frame.elements = Some(els);
    let mut frames = ide_model::List::new("frames");
    frames.push(frame);
    layer.frames = Some(frames);
    layer.layer_type = None;
    layer.visible = None;
    let mut layers = ide_model::List::new("layers");
    layers.push(layer);
    tl.layers = Some(layers);
    let d = ide_command::component::all_brought_up(&d).unwrap_or(d);
    let p = crate::publish_with(Arc::new(d), opts, as3);
    if let Some(m) = p.messages.iter().find(|m| m.error) {
        return Err(format!("{}: {}", m.location, m.text));
    }
    let b = ide_command::swc_as3::symbol_bounds(&p.swf, &id, true).unwrap_or([0.0; 4]);
    let bounds = b.map(|v| v.round() as i32);
    let tags = crate::compiled_clip::read_tags(&p.swf).unwrap_or_default();
    let mut as2_assets = Vec::new();
    let mut scripts = Vec::new();
    for t in &tags {
        match t.code {
            56 => {
                for (_, n) in crate::compiled_clip::exported(&t.body) {
                    if n.starts_with("__Packages.") && !as2_assets.contains(&n) {
                        as2_assets.push(n);
                    }
                }
            }
            82 => {
                let Some(z) = t.body.get(4..).and_then(|b| b.iter().position(|&c| c == 0)) else {
                    continue;
                };
                let name = String::from_utf8_lossy(&t.body[4..4 + z]).into_owned();
                if let Ok(abc) = as3c_abc::read(&t.body[4 + z + 1..])
                    && let Some(s) = script_of(&abc, &name)
                {
                    scripts.push(s);
                }
            }
            _ => {}
        }
    }
    let asi = if as3 {
        Vec::new()
    } else {
        as2_assets
            .iter()
            .filter_map(|a| {
                let class = a.strip_prefix("__Packages.")?;
                let text = asi_of(class, doc, &settings, opts)?;
                Some((format!("{class}.asi"), text))
            })
            .collect()
    };
    Ok(ClipMovie {
        as3,
        swf: p.swf,
        id,
        bounds,
        as2_assets,
        asi,
        scripts,
    })
}

fn xml_attr(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The AS2 catalog (`swccatalog/7`) as legacy 5.5 writes it: with `icon` (a SWC's) its byte-order
/// mark and `iconFile`; without (a compiled clip's `classProperties`) neither. `modified`: seconds,
/// the component's then each asset's.
pub fn as2_catalog(
    m: &ClipMovie,
    implementation: &str,
    icon: Option<&str>,
    modified: u64,
) -> String {
    let mut s = String::new();
    if icon.is_some() {
        s.push('\u{feff}');
    }
    s.push_str("<?xml version=\"1.0\" encoding =\"utf-8\"?>\n");
    s.push_str("<componentPackage xmlns=\"http://www.macromedia.com/flash/swccatalog/7\">\n");
    s.push_str(&format!(
        "<component id=\"{}\" implementation=\"{}\"",
        xml_attr(&m.id),
        xml_attr(implementation)
    ));
    if let Some(i) = icon {
        s.push_str(&format!(" iconFile=\"{}\"", xml_attr(i)));
    }
    s.push_str(&format!(" modified=\"{modified}\">\n"));
    let [x0, y0, x1, y1] = m.bounds;
    s.push_str(&format!(
        "<movieBounds xmin=\"{x0}\" xmax=\"{x1}\" ymin=\"{y0}\" ymax=\"{y1}\" />\n"
    ));
    s.push_str("<class id=\"MovieClip\">\n</class>\n");
    for a in &m.as2_assets {
        let class = a.strip_prefix("__Packages.").unwrap_or(a);
        s.push_str(&format!(
            "<asset id=\"{}\" src=\"{}.asi\" modified=\"{}\">\n</asset>\n",
            xml_attr(a),
            xml_attr(class),
            modified.saturating_sub(1)
        ));
    }
    s.push_str("</component>\n</componentPackage>\n");
    s
}

/// The AS3 catalog (`swccatalog/9`) of a SWC with `library.swf` and `icon_0.png`; `mod_ms`:
/// milliseconds.
pub fn as3_catalog(m: &ClipMovie, mod_ms: u64) -> String {
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding =\"utf-8\"?>\n");
    s.push_str("<swc xmlns=\"http://www.adobe.com/flash/swccatalog/9\">\n");
    s.push_str("  <versions>\n    <swc version=\"1.2\" />\n");
    s.push_str("    <flash version=\"11.5\" build=\"d325\" platform=\"MAC\" />\n  </versions>\n");
    s.push_str("  <features>\n    <feature-script-deps />\n    <feature-components />\n");
    s.push_str("    <feature-files />\n  </features>\n");
    s.push_str("  <components>\n");
    let leaf = m.id.rsplit('.').next().unwrap_or(&m.id);
    s.push_str(&format!(
        "    <component className=\"{}\" name=\"{}\" icon=\"icon_0.png\"  />\n",
        xml_attr(&m.id),
        xml_attr(leaf)
    ));
    s.push_str("  </components>\n  <libraries>\n    <library path=\"library.swf\">\n");
    for sc in &m.scripts {
        s.push_str(&format!(
            "      <script name=\"{}\" mod=\"{mod_ms}\" >\n",
            xml_attr(&sc.name)
        ));
        for d in &sc.defs {
            s.push_str(&format!("        <def id=\"{}\" /> \n", xml_attr(d)));
        }
        for (d, t) in &sc.deps {
            s.push_str(&format!(
                "        <dep id=\"{}\" type=\"{t}\" /> \n",
                xml_attr(d)
            ));
        }
        s.push_str("      </script>\n");
    }
    s.push_str("    </library>\n  </libraries>\n  <files>\n");
    s.push_str(&format!(
        "    <file path=\"icon_0.png\" mod=\"{mod_ms}\" />\n"
    ));
    s.push_str("  </files>\n</swc>\n");
    s
}

/// An AS3 compiled clip's `classProperties`: its component, bounds, classes and the component
/// class's constructor and public members.
pub fn as3_class_properties(m: &ClipMovie, mod_ms: u64) -> String {
    let mut s = format!(
        "<component id=\"{0}\" class=\"{0}\" modified=\"{mod_ms}\">\n",
        xml_attr(&m.id)
    );
    let [x0, y0, x1, y1] = m.bounds;
    s.push_str(&format!(
        "<movieBounds xmin=\"{x0}\" xmax=\"{x1}\" ymin=\"{y0}\" ymax=\"{y1}\" />\n<classDefs>\n"
    ));
    for c in class_defs(m) {
        s.push_str(&format!("\t<classDef id=\"{}\"/>\n", xml_attr(&c)));
    }
    s.push_str("</classDefs>\n");
    let leaf = m.id.rsplit('.').next().unwrap_or(&m.id);
    s.push_str(&format!("<class id=\"{}\" >\n", xml_attr(&m.id)));
    let members = m
        .scripts
        .iter()
        .flat_map(|sc| &sc.members)
        .find(|(c, _)| *c == m.id)
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    for (n, ret, prop) in members {
        s.push_str(&format!(
            "\t<method id=\"{}\" returnType=\"{}\" isProperty=\"{prop}\">\n\t</method>\n",
            xml_attr(&n),
            xml_attr(&ret)
        ));
    }
    s.push_str(&format!(
        "\t<method id=\"{}\" isConstructor=\"true\" isProperty=\"false\">\n\t</method>\n",
        xml_attr(leaf)
    ));
    s.push_str("</class>\n</component>\n");
    s
}

/// The AS3 classes a movie defines (dotted), in its order.
pub fn class_defs(m: &ClipMovie) -> Vec<String> {
    m.scripts
        .iter()
        .flat_map(|s| &s.defs)
        .map(|d| d.replace(':', "."))
        .collect()
}

/// The SWC file for `m`: `stem` names an AS2 SWC's movie and icon (`<stem>.swf`); `now_ms`
/// stamps it.
pub fn swc_file(m: &ClipMovie, stem: &str, now_ms: u64) -> Vec<u8> {
    let mut files = std::collections::BTreeMap::new();
    let mut order = Vec::new();
    if m.as3 {
        order.extend(["icon_0.png", "catalog.xml", "library.swf"].map(String::from));
        files.insert("icon_0.png".to_owned(), ICON_PNG.to_vec());
        files.insert(
            "catalog.xml".to_owned(),
            as3_catalog(m, now_ms).into_bytes(),
        );
        files.insert("library.swf".to_owned(), m.swf.clone());
    } else {
        let (swf, png) = (format!("{stem}.swf"), format!("{stem}.png"));
        let cat = as2_catalog(m, &swf, Some(&png), now_ms / 1000);
        order.extend([swf.clone(), png.clone(), "catalog.xml".to_owned()]);
        files.insert(swf, m.swf.clone());
        files.insert(png, ICON_PNG.to_vec());
        files.insert("catalog.xml".to_owned(), cat.into_bytes());
        for (n, t) in &m.asi {
            order.push(n.clone());
            files.insert(n.clone(), t.clone().into_bytes());
        }
    }
    ide_xfl::zip::write(&order, &files, dos_time(now_ms))
}

/// The SWC File ▸ Publish writes beside the SWF when Formats ▸ SWC is ticked: the published SWF
/// itself as `library.swf` and a catalog listing each of its scripts (its DoABC tags, one per
/// script when publishing a SWC) with the definitions and dependencies the compiler recorded; no
/// icon, no components. `now_ms` stamps the scripts and the zip.
///
/// Not legacy 5.5's: a script compiled from a class file that no symbol is linked to is stamped
/// with the file's time there.
pub fn publish_swc(p: &crate::Published, now_ms: u64) -> Vec<u8> {
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding =\"utf-8\"?>\n");
    s.push_str("<swc xmlns=\"http://www.adobe.com/flash/swccatalog/9\">\n");
    s.push_str("  <versions>\n    <swc version=\"1.2\" />\n");
    s.push_str("    <flash version=\"11.5\" build=\"d325\" platform=\"MAC\" />\n  </versions>\n");
    s.push_str("  <features>\n    <feature-script-deps />\n    <feature-files />\n  </features>\n");
    s.push_str("  <libraries>\n    <library path=\"library.swf\">\n");
    let tags = crate::compiled_clip::read_tags(&p.swf).unwrap_or_default();
    for t in tags.iter().filter(|t| t.code == 82) {
        let Some(z) = t.body.get(4..).and_then(|b| b.iter().position(|&c| c == 0)) else {
            continue;
        };
        let name = String::from_utf8_lossy(&t.body[4..4 + z]).into_owned();
        let defs = as3c_abc::read(&t.body[4 + z + 1..])
            .ok()
            .and_then(|abc| script_of(&abc, &name))
            .map(|sc| sc.defs)
            .unwrap_or_default();
        let deps = p
            .catalog_deps
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, d)| d.as_slice())
            .unwrap_or_default();
        s.push_str(&format!(
            "      <script name=\"{}\" mod=\"{now_ms}\" >\n",
            xml_attr(&name)
        ));
        for d in &defs {
            s.push_str(&format!("        <def id=\"{}\" /> \n", xml_attr(d)));
        }
        for (d, ty) in deps {
            s.push_str(&format!(
                "        <dep id=\"{}\" type=\"{}\" /> \n",
                xml_attr(d),
                xml_attr(ty)
            ));
        }
        s.push_str("      </script>\n");
    }
    s.push_str("    </library>\n  </libraries>\n  <files>\n  </files>\n</swc>\n");
    let order = ["catalog.xml", "library.swf"].map(String::from);
    let mut files = std::collections::BTreeMap::new();
    files.insert("catalog.xml".to_owned(), s.into_bytes());
    files.insert("library.swf".to_owned(), p.swf.clone());
    ide_xfl::zip::write(&order, &files, dos_time(now_ms))
}

/// Milliseconds since 1970 as a zip entry's local date and time (UTC).
fn dos_time(ms: u64) -> ide_xfl::zip::DosTime {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    ide_xfl::zip::DosTime::new(
        year.clamp(1980, 2107) as u16,
        month as u16,
        day as u16,
        (rem / 3600) as u16,
        (rem % 3600 / 60) as u16,
        (rem % 60) as u16,
    )
}

/// A script's definitions and dependencies, read from its bytecode.
fn script_of(abc: &as3c_abc::model::AbcFile, name: &str) -> Option<Script> {
    use as3c_abc::model::{Multiname, TraitData};
    const PACKAGE: u8 = 0x16;
    let s = |i: u32| -> String {
        abc.cpool
            .string(i)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    };
    // A QName in a package namespace as `pkg:Name` (`Name` at top level).
    let qname = |m: u32| -> Option<String> {
        match *abc.cpool.multiname(m)? {
            Multiname::QName { ns, name, .. } => {
                let n = abc.cpool.namespace(ns)?;
                if n.kind != PACKAGE {
                    return None;
                }
                let pkg = s(n.name);
                let local = s(name);
                Some(if pkg.is_empty() {
                    local
                } else {
                    format!("{pkg}:{local}")
                })
            }
            _ => None,
        }
    };
    let script = abc.scripts.last()?;
    let defs: Vec<String> = script.traits.iter().filter_map(|t| qname(t.name)).collect();
    if defs.is_empty() {
        return None;
    }
    let mut deps: Vec<(String, &'static str)> = Vec::new();
    let add = |d: String, t: &'static str, deps: &mut Vec<(String, &'static str)>| {
        if !defs.contains(&d) && !deps.iter().any(|(x, y)| *x == d && *y == t) {
            deps.push((d, t));
        }
    };
    let mut members = Vec::new();
    for inst in &abc.instances {
        let Some(class) = qname(inst.name) else {
            continue;
        };
        if let Some(sup) = qname(inst.super_name) {
            add(sup, "i", &mut deps);
        }
        for &i in &inst.interfaces {
            if let Some(n) = qname(i) {
                add(n, "i", &mut deps);
            }
        }
        let mut list = Vec::new();
        for t in &inst.traits {
            let Some(Multiname::QName { ns, name, .. }) = abc.cpool.multiname(t.name).cloned()
            else {
                continue;
            };
            let public = abc
                .cpool
                .namespace(ns)
                .is_some_and(|n| n.kind == PACKAGE && s(n.name).is_empty());
            if let TraitData::Method { method, .. } = t.data
                && public
            {
                let kind = t.kind & 0x0f;
                let m = abc.methods.get(method as usize);
                let ret = m
                    .and_then(|mi| {
                        let ty = if kind == 3 {
                            *mi.params.first()?
                        } else {
                            mi.return_type
                        };
                        Some(if ty == 0 {
                            "*".to_owned()
                        } else {
                            qname(ty)
                                .map(|q| q.rsplit(':').next().unwrap_or(&q).to_owned())
                                .unwrap_or_else(|| "*".into())
                        })
                    })
                    .unwrap_or_else(|| "void".into());
                let ret = if ret == "*" && kind == 1 {
                    "void".into()
                } else {
                    ret
                };
                let n = s(name);
                if !list
                    .iter()
                    .any(|(x, _, _): &(String, String, bool)| *x == n)
                {
                    list.push((n, ret, kind == 2 || kind == 3));
                }
            }
        }
        members.push((class.replace(':', "."), list));
    }
    add("AS3".into(), "n", &mut deps);
    // Signatures: parameter and return types, slot types.
    for mi in &abc.methods {
        for &p in mi.params.iter().chain(std::iter::once(&mi.return_type)) {
            if p != 0
                && let Some(n) = qname(p)
            {
                add(n, "s", &mut deps);
            }
        }
    }
    let slots = abc
        .instances
        .iter()
        .flat_map(|i| &i.traits)
        .chain(abc.classes.iter().flat_map(|c| &c.traits))
        .chain(script.traits.iter());
    for t in slots {
        if let TraitData::Slot { type_name, .. } = t.data
            && type_name != 0
            && let Some(n) = qname(type_name)
        {
            add(n, "s", &mut deps);
        }
    }
    // What the methods' code names in a package (instructions taking a multiname), but the
    // script initialiser's: it names the superclass's ancestors to build the class's scope.
    const NAMED: &[u8] = &[
        0x04, 0x05, 0x45, 0x46, 0x4a, 0x4c, 0x4e, 0x4f, 0x59, 0x5d, 0x5e, 0x5f, 0x60, 0x61, 0x66,
        0x68, 0x6a, 0x80, 0x86, 0xb2,
    ];
    for body in abc.bodies.iter().filter(|b| b.method != script.init) {
        let Ok(code) = as3c_abc::op::decode(&body.code) else {
            continue;
        };
        for ins in code {
            if !NAMED.contains(&ins.op) {
                continue;
            }
            let m = match ins.args {
                as3c_abc::op::Args::U30(m) | as3c_abc::op::Args::U30U30(m, _) => m,
                _ => continue,
            };
            if let Some(n) = qname(m)
                && n.contains(':')
                && !deps.iter().any(|(d, _)| *d == n)
            {
                add(n, "e", &mut deps);
            }
        }
    }
    Some(Script {
        name: name.to_owned(),
        defs,
        deps,
        members,
    })
}

/// An intrinsic declaration of AS2 class `class` (legacy 5.5's `.asi` in a SWC), from its source on
/// the class path; `None` when it isn't found or doesn't parse.
fn asi_of(
    class: &str,
    doc: &Document,
    settings: &crate::Settings,
    opts: &Options,
) -> Option<String> {
    let rel = format!("{}.as", class.replace('.', "/"));
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Some(d) = &opts.fla_dir {
        dirs.push(d.clone());
        for p in &settings.package_paths {
            let p = std::path::Path::new(p);
            dirs.push(if p.is_absolute() {
                p.to_path_buf()
            } else {
                d.join(p)
            });
        }
    }
    dirs.extend(opts.class_paths.iter().cloned());
    let _ = doc;
    let src = read_first(&dirs, &rel)?;
    let src = String::from_utf8_lossy(&src).into_owned();
    let stmts =
        as2c::parser::parse(&src, 0, as2c::parser::Mode::ClassFile, false, true, None).ok()?;
    let c = stmts.iter().find_map(|s| match &s.kind {
        as2c::ast::StmtKind::Class(c) => Some(c),
        _ => None,
    })?;
    Some(asi_text(c))
}

/// The first of `dirs` that has file `rel` (none in the browser build: no class path there).
fn read_first(dirs: &[std::path::PathBuf], rel: &str) -> Option<Vec<u8>> {
    #[cfg(not(target_arch = "wasm32"))]
    return dirs.iter().find_map(|d| std::fs::read(d.join(rel)).ok());
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (dirs, rel);
        None
    }
}

/// The intrinsic declaration of a parsed class (`Box2.asi`): its members' signatures, public unless
/// private.
pub fn asi_text(c: &as2c::ast::ClassDef) -> String {
    use as2c::ast::MemberKind;
    let kind = if c.is_interface { "interface" } else { "class" };
    let mut s = format!(
        "\nintrinsic {}{kind} {}",
        if c.is_dynamic { "dynamic " } else { "" },
        c.name
    );
    if let Some(e) = &c.extends {
        s.push_str(&format!(" extends {}", e.name));
    }
    if !c.implements.is_empty() {
        let names: Vec<&str> = c.implements.iter().map(|t| t.name.as_str()).collect();
        s.push_str(&format!(" implements {}", names.join(", ")));
    }
    s.push_str("\n{\n");
    let ty = |t: &Option<as2c::ast::TypeRef>| {
        t.as_ref()
            .map(|t| format!(":{}", t.name))
            .unwrap_or_default()
    };
    for m in &c.members {
        let vis = if m.mods.is_private {
            "private"
        } else {
            "public"
        };
        let st = if m.mods.is_static { " static" } else { "" };
        let line = match &m.kind {
            MemberKind::Var(v) => format!("{vis}{st} var {}{};", v.name, ty(&v.ty)),
            MemberKind::Method(f) | MemberKind::Getter(f) | MemberKind::Setter(f) => {
                let acc = match &m.kind {
                    MemberKind::Getter(_) => "get ",
                    MemberKind::Setter(_) => "set ",
                    _ => "",
                };
                let params: Vec<String> = f
                    .params
                    .iter()
                    .map(|p| format!("{}{}", p.name, ty(&p.ty)))
                    .collect();
                format!(
                    "{vis}{st} function {acc}{}({}){};",
                    f.name.as_deref().unwrap_or(""),
                    params.join(", "),
                    ty(&f.ret)
                )
            }
        };
        s.push_str(&format!("   {line}\n"));
    }
    s.push_str("};\n");
    s
}

/// What Convert to Compiled Clip needs for symbol `symbol`: its movie and descriptions;
/// `now_ms` stamps them.
pub fn compiled_clip(
    doc: &Document,
    symbol: &str,
    opts: &Options,
    now_ms: u64,
) -> Result<ide_command::compiled_clip::Made, String> {
    let m = clip_movie(doc, symbol, opts)?;
    let leaf = symbol.rsplit('/').next().unwrap_or(symbol);
    Ok(if m.as3 {
        ide_command::compiled_clip::Made {
            as3: true,
            movie: m.swf.clone(),
            live_preview: Some(m.swf.clone()),
            swc: Some(swc_file(&m, leaf, now_ms)),
            class_properties: as3_class_properties(&m, now_ms),
            bounds: m.bounds,
            id: m.id.clone(),
            class_defs: class_defs(&m),
            as2_assets: Vec::new(),
            icon: Some(ICON_PNG.to_vec()),
        }
    } else {
        ide_command::compiled_clip::Made {
            as3: false,
            movie: m.swf.clone(),
            live_preview: None,
            swc: None,
            class_properties: as2_catalog(&m, &format!("{leaf}.swf"), None, now_ms / 1000),
            bounds: m.bounds,
            id: m.id.clone(),
            class_defs: Vec::new(),
            as2_assets: m.as2_assets.clone(),
            icon: None,
        }
    })
}
