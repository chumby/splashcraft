//! An ActionScript 3.0 component SWC (legacy 5.5's `Components/Video/FLVPlaybackAS3.swc`): what
//! placing it needs, read from the SWC itself (the FLVPlayback item legacy 5.5 made from it).
//!
//! - `catalog.xml`'s `<component>`: the class (`fl.video:FLVPlayback`), its name, icon and
//!   live-preview SWF; `library.swf`'s SymbolClass gives the class's symbol.
//! - The class's `[Inspectable]` metadata (on its getters, setters and variables) are the
//!   parameters, in name order: `name` and `variable` the property's, `type` the metadata's,
//!   else `List` with an `enumeration`, else the property's own type (Boolean, Number, String,
//!   Array, Object), `defaultValue` the metadata's (`""` without).

use as3c_abc::model::{AbcFile, Multiname, TraitData};
use ide_model::{Document, PageElement};

use crate::{Command, Error, FramePath};

/// One `[Inspectable]` parameter.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inspectable {
    pub name: String,
    pub variable: String,
    pub category: String,
    pub verbose: bool,
    pub default: String,
    pub enumeration: Option<String>,
    pub kind: String,
}

/// An AS3 component SWC, read.
#[derive(Debug, Clone, Default)]
pub struct Component {
    /// Dotted (`fl.video.FLVPlayback`).
    pub class: String,
    /// The component's name in the catalog (`FLVPlayback`).
    pub name: String,
    pub tooltip: String,
    /// The catalog's icon (PNG) and live-preview SWF.
    pub icon: Option<Vec<u8>>,
    pub preview: Option<Vec<u8>>,
    pub parameters: Vec<Inspectable>,
    /// The classes the SWC defines (its scripts' `<def>`s), dotted, in catalog order.
    pub classes: Vec<String>,
    /// The root symbol's bounds in twips (from library.swf's sprite, if found).
    pub movie_rect: Option<(i32, i32)>,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = tag.find(&key)? + key.len();
    let j = tag[i..].find('"')? + i;
    Some(&tag[i..j])
}

/// The tags of a SWF (uncompressed or zlib), as (code, body).
/// An FLVPlayback skin SWF's minimum size, as its frame script sets it (`minWidth = 304; minHeight
/// = 0;`): what legacy 5.5's Select Skin dialog reports ("Minimum width: 304", "No minimum height"
/// for 0). `None` for a value it doesn't set.
pub fn skin_min_size(swf: &[u8]) -> (Option<u32>, Option<u32>) {
    use as3c_abc::op::{self, Args};
    let (mut w, mut h) = (None, None);
    for (code, body) in swf_tags(swf).unwrap_or_default() {
        if code != 82 && code != 72 {
            continue;
        }
        let at = if code == 82 {
            match body.get(4..).and_then(|b| b.iter().position(|&x| x == 0)) {
                Some(z) => 4 + z + 1,
                None => continue,
            }
        } else {
            0
        };
        let Ok(abc) = as3c_abc::read::read(&body[at..]) else {
            continue;
        };
        let name = |i: u32| match abc.cpool.multiname(i) {
            Some(Multiname::QName { name, .. } | Multiname::Multiname { name, .. }) => {
                abc.cpool.string(*name)
            }
            _ => None,
        };
        for b in &abc.bodies {
            let Ok(ins) = op::decode(&b.code) else {
                continue;
            };
            // `push… n; setproperty minWidth`.
            for pair in ins.windows(2) {
                let v = match (op::info(pair[0].op).map(|o| o.name), &pair[0].args) {
                    (Some("pushbyte"), Args::U8(x)) => Some(u32::from(*x)),
                    (Some("pushshort"), Args::U30(x)) => Some(*x),
                    (Some("pushint"), Args::U30(x)) => abc
                        .cpool
                        .ints
                        .get((*x as usize).wrapping_sub(1))
                        .and_then(|&v| u32::try_from(v).ok()),
                    _ => None,
                };
                let (Some(v), Some("setproperty"), Args::U30(m)) =
                    (v, op::info(pair[1].op).map(|o| o.name), &pair[1].args)
                else {
                    continue;
                };
                match name(*m) {
                    Some(b"minWidth") => w = Some(v),
                    Some(b"minHeight") => h = Some(v),
                    _ => {}
                }
            }
        }
    }
    (w, h)
}

/// The clips an FLVPlayback skin marks for the skin colour: its frame script's
/// `border_mc.colorMe = true;` (`getproperty border_mc; pushtrue; setproperty colorMe`), in
/// script order.
pub fn skin_color_clips(swf: &[u8]) -> Vec<String> {
    use as3c_abc::op::{self, Args};
    let mut out: Vec<String> = Vec::new();
    for (code, body) in swf_tags(swf).unwrap_or_default() {
        let at = match code {
            82 => match body.get(4..).and_then(|b| b.iter().position(|&x| x == 0)) {
                Some(z) => 4 + z + 1,
                None => continue,
            },
            72 => 0,
            _ => continue,
        };
        let Ok(abc) = as3c_abc::read::read(&body[at..]) else {
            continue;
        };
        let name = |a: &Args| match a {
            Args::U30(i) => match abc.cpool.multiname(*i) {
                Some(Multiname::QName { name, .. } | Multiname::Multiname { name, .. }) => {
                    abc.cpool.string(*name)
                }
                _ => None,
            },
            _ => None,
        };
        let op_name = |c: u8| op::info(c).map(|o| o.name);
        for b in &abc.bodies {
            let Ok(ins) = op::decode(&b.code) else {
                continue;
            };
            for w in ins.windows(3) {
                if op_name(w[0].op) == Some("getproperty")
                    && op_name(w[1].op) == Some("pushtrue")
                    && op_name(w[2].op) == Some("setproperty")
                    && name(&w[2].args) == Some(b"colorMe")
                    && let Some(clip) = name(&w[0].args)
                {
                    let clip = String::from_utf8_lossy(clip).into_owned();
                    if !out.contains(&clip) {
                        out.push(clip);
                    }
                }
            }
        }
    }
    out
}

/// Skin `swf` as legacy 5.5's Select Skin previews it: its [`skin_color_clips`] in `rgb` at `alpha`
/// (the instance's `skinBackgroundColor` and `skinBackgroundAlpha`: #CC0000 at 0.85 over the video
/// area gives (187, 15, 15), at 0.5 (153, 51, 51)), and its video placeholder (`video_mc`) the
/// fixed grey
/// #666666 whatever the colour. Each placement of those clips gets a colour transform that
/// makes its colour that one. `None` when the SWF can't be read or written.
pub fn skin_preview_movie(swf: &[u8], rgb: Option<[u8; 3]>, alpha: f64) -> Option<Vec<u8>> {
    let flat = |c: [u8; 3], a: f64| swf::ColorTransform {
        r_multiply: swf::Fixed8::ZERO,
        g_multiply: swf::Fixed8::ZERO,
        b_multiply: swf::Fixed8::ZERO,
        // The alpha is set, not multiplied: SkinOverAll's bar is #47ABCB at 0.85 of its own,
        // and #CC0000 at 0.5 shows (153, 51, 51) over the grey (select-skin-red-half.png).
        a_multiply: swf::Fixed8::ZERO,
        r_add: i16::from(c[0]),
        g_add: i16::from(c[1]),
        b_add: i16::from(c[2]),
        a_add: (a.clamp(0.0, 1.0) * 255.0).round() as i16,
    };
    let mut map: Vec<(String, swf::ColorTransform)> =
        vec![("video_mc".to_owned(), flat([0x66, 0x66, 0x66], 1.0))];
    if let Some(c) = rgb {
        map.extend(
            skin_color_clips(swf)
                .into_iter()
                .map(|n| (n, flat(c, alpha))),
        );
    }
    let buf = swf::decompress_swf(swf).ok()?;
    let parsed = swf::parse_swf(&buf).ok()?;
    let mut tags = parsed.tags;
    fn walk(tags: &mut [swf::Tag<'_>], map: &[(String, swf::ColorTransform)]) {
        for t in tags {
            match t {
                swf::Tag::PlaceObject(p) => {
                    let Some(n) = p.name else { continue };
                    if let Some((_, cx)) = map.iter().find(|(m, _)| m.as_bytes() == n.as_bytes()) {
                        p.color_transform = Some(*cx);
                        // A PlaceObject (version 1) has no alpha in its transform; 2 does.
                        p.version = p.version.max(2);
                    }
                }
                swf::Tag::DefineSprite(s) => walk(&mut s.tags, map),
                _ => {}
            }
        }
    }
    walk(&mut tags, &map);
    let mut out = Vec::new();
    swf::write::write_swf(parsed.header.swf_header(), &tags, &mut out).ok()?;
    Some(out)
}

/// Select Skin's line for a skin's minimum size, as legacy 5.5 words it.
pub fn skin_min_line(size: (Option<u32>, Option<u32>)) -> String {
    let part = |v: Option<u32>, what: &str| match v.filter(|&v| v > 0) {
        Some(v) => format!("Minimum {what}: {v}"),
        None => format!("No minimum {what}"),
    };
    format!("{}   {}", part(size.0, "width"), part(size.1, "height"))
}

fn swf_tags(swf: &[u8]) -> Option<Vec<(u16, Vec<u8>)>> {
    let body = match swf.get(..3)? {
        b"CWS" => miniz_oxide::inflate::decompress_to_vec_zlib(swf.get(8..)?).ok()?,
        b"FWS" => swf.get(8..)?.to_vec(),
        _ => return None,
    };
    let nbits = (body.first()? >> 3) as usize;
    let mut i = (5 + 4 * nbits).div_ceil(8) + 4;
    let mut out = Vec::new();
    while i + 2 <= body.len() {
        let cl = u16::from_le_bytes([body[i], body[i + 1]]);
        let (code, mut len, mut h) = (cl >> 6, (cl & 63) as usize, 2);
        if len == 63 {
            len = u32::from_le_bytes(body.get(i + 2..i + 6)?.try_into().ok()?) as usize;
            h = 6;
        }
        out.push((code, body.get(i + h..i + h + len)?.to_vec()));
        i += h + len;
        if code == 0 {
            break;
        }
    }
    Some(out)
}

fn s(abc: &AbcFile, i: u32) -> String {
    abc.cpool
        .string(i)
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default()
}

/// A QName multiname's (namespace, local name).
fn qname(abc: &AbcFile, m: u32) -> Option<(String, String)> {
    match *abc.cpool.multiname(m)? {
        Multiname::QName { ns, name, .. } => {
            let ns = abc
                .cpool
                .namespace(ns)
                .map(|n| s(abc, n.name))
                .unwrap_or_default();
            Some((ns, s(abc, name)))
        }
        _ => None,
    }
}

/// Reads an AS3 component SWC.
pub fn read(swc: &[u8]) -> Option<Component> {
    let files = ide_xfl::XflFiles::from_zip(swc).ok()?;
    let catalog = String::from_utf8_lossy(files.get("catalog.xml")?).into_owned();
    let ci = catalog.find("<component ")?;
    let comp = &catalog[ci..ci + catalog[ci..].find('>')?];
    let class_colon = attr(comp, "className")?.to_owned();
    let (pkg, local) = class_colon.rsplit_once(':').unwrap_or(("", &class_colon));
    let class = if pkg.is_empty() {
        local.to_owned()
    } else {
        format!("{pkg}.{local}")
    };
    let mut c = Component {
        class: class.clone(),
        name: attr(comp, "name").unwrap_or(local).to_owned(),
        tooltip: attr(comp, "tooltip").unwrap_or_default().to_owned(),
        icon: attr(comp, "icon")
            .and_then(|f| files.get(f))
            .map(<[u8]>::to_vec),
        preview: attr(comp, "preview")
            .and_then(|f| files.get(f))
            .map(<[u8]>::to_vec),
        ..Default::default()
    };
    let mut at = 0;
    while let Some(i) = catalog[at..].find("<def id=\"") {
        let start = at + i + 9;
        let Some(end) = catalog[start..].find('"') else {
            break;
        };
        let id = catalog[start..start + end].replace(':', ".");
        if !c.classes.contains(&id) {
            c.classes.push(id);
        }
        at = start + end;
    }
    let tags = swf_tags(files.get("library.swf")?)?;
    for (code, body) in &tags {
        if *code != 82 {
            continue;
        }
        // DoABC: flags, name, the block.
        let Some(z) = body.get(4..).and_then(|b| b.iter().position(|&x| x == 0)) else {
            continue;
        };
        let Ok(abc) = as3c_abc::read::read(&body[4 + z + 1..]) else {
            continue;
        };
        for inst in &abc.instances {
            if qname(&abc, inst.name) != Some((pkg.to_owned(), local.to_owned())) {
                continue;
            }
            let mut params: Vec<Inspectable> = Vec::new();
            for t in &inst.traits {
                let Some((_, prop)) = qname(&abc, t.name) else {
                    continue;
                };
                for &m in &t.metadata {
                    let Some(md) = abc.metadata.get(m as usize) else {
                        continue;
                    };
                    if s(&abc, md.name) != "Inspectable" {
                        continue;
                    }
                    let get = |k: &str| {
                        md.items
                            .iter()
                            .find(|(key, _)| s(&abc, *key) == k)
                            .map(|(_, v)| s(&abc, *v))
                    };
                    // The property's own type: a getter's return, a setter's parameter, a slot's.
                    let own = match &t.data {
                        TraitData::Method { method, .. } => {
                            abc.methods.get(*method as usize).and_then(|mi| {
                                let ty = if mi.return_type != 0 {
                                    mi.return_type
                                } else {
                                    *mi.params.first()?
                                };
                                qname(&abc, ty).map(|(_, n)| n)
                            })
                        }
                        TraitData::Slot { type_name, .. } => {
                            qname(&abc, *type_name).map(|(_, n)| n)
                        }
                        _ => None,
                    }
                    .filter(|n| n != "void");
                    let enumeration = get("enumeration");
                    let kind =
                        get("type").unwrap_or_else(|| match (&enumeration, own.as_deref()) {
                            (Some(_), _) => "List".into(),
                            (None, Some("Boolean")) => "Boolean".into(),
                            (None, Some("Number" | "int" | "uint")) => "Number".into(),
                            (None, Some("Array")) => "Array".into(),
                            (None, Some("Object")) => "Object".into(),
                            _ => "String".into(),
                        });
                    let name = get("name").unwrap_or_else(|| prop.clone());
                    if params.iter().any(|p| p.name == name) {
                        continue;
                    }
                    params.push(Inspectable {
                        name: name.clone(),
                        variable: get("variable").unwrap_or_else(|| prop.clone()),
                        category: get("category").unwrap_or_default(),
                        verbose: get("verbose").is_some_and(|v| v == "1" || v == "true"),
                        default: get("defaultValue").unwrap_or_default(),
                        enumeration,
                        kind,
                    });
                }
            }
            params.sort_by(|a, b| a.name.cmp(&b.name));
            c.parameters = params;
        }
    }
    Some(c)
}

/// `parametersAsXML` for these parameters (values as given), as legacy 5.5 writes it.
pub fn parameters_xml(params: &[Inspectable]) -> String {
    let esc = |v: &str| {
        v.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let mut out = String::new();
    for p in params {
        out.push_str(&format!("   <property id=\"{}\">\n", esc(&p.variable)));
        out.push_str(&format!(
            "      <Inspectable name=\"{}\" variable=\"{}\" category=\"{}\" verbose=\"{}\" defaultValue=\"{}\"",
            esc(&p.name),
            esc(&p.variable),
            esc(&p.category),
            u8::from(p.verbose),
            esc(&p.default)
        ));
        if let Some(e) = &p.enumeration {
            out.push_str(&format!(" enumeration=\"{}\"", esc(e)));
        }
        out.push_str(&format!(" type=\"{}\"/>\n", esc(&p.kind)));
        out.push_str("   </property>\n");
    }
    out
}

/// The bounds (twips: width, height from 0) of `library.swf`'s symbol for `class`: its
/// first frame's placements of shapes and sprites, through their matrices.
fn root_bounds(swf: &[u8], class: &str) -> Option<(i32, i32)> {
    let b = symbol_bounds(swf, class, false)?;
    Some((
        (b[2] - b[0].min(0.0)).round() as i32,
        (b[3] - b[1].min(0.0)).round() as i32,
    ))
}

/// The bounds (twips: x min, y min, x max, y max) of the symbol a SWF names `name` (by SymbolClass
/// or ExportAssets): its first frame's shapes and sprites through their matrices; with `edges`,
/// DefineShape4's edge bounds (strokes left out, as legacy 5.5 measures a symbol it exports as a
/// SWC).
pub fn symbol_bounds(swf: &[u8], name: &str, edges: bool) -> Option<[f64; 4]> {
    let tags = swf_tags(swf)?;
    let mut root = None;
    for (code, body) in &tags {
        if matches!(*code, 76 | 56) {
            let n = u16::from_le_bytes([*body.first()?, *body.get(1)?]);
            let mut q = 2;
            for _ in 0..n {
                let id = u16::from_le_bytes([*body.get(q)?, *body.get(q + 1)?]);
                let end = body[q + 2..].iter().position(|&c| c == 0)? + q + 2;
                if String::from_utf8_lossy(&body[q + 2..end]) == name {
                    root = Some(id);
                }
                q = end + 1;
            }
        }
    }
    let root = root?;
    let mut defs: std::collections::HashMap<u16, (u16, Vec<u8>)> = std::collections::HashMap::new();
    for (code, body) in &tags {
        if matches!(code, 2 | 22 | 32 | 83 | 39) && body.len() >= 2 {
            defs.insert(
                u16::from_le_bytes([body[0], body[1]]),
                (*code, body.clone()),
            );
        }
    }
    fn bounds(
        defs: &std::collections::HashMap<u16, (u16, Vec<u8>)>,
        id: u16,
        depth: u32,
        edges: bool,
    ) -> Option<[f64; 4]> {
        if depth > 16 {
            return None;
        }
        let (code, body) = defs.get(&id)?;
        let mut buf = Vec::with_capacity(body.len() + 6);
        buf.extend_from_slice(&((code << 6) | 0x3f).to_le_bytes());
        buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
        buf.extend_from_slice(body);
        match swf::read::Reader::new(&buf, 10).read_tag().ok()? {
            swf::Tag::DefineShape(s) => {
                let r = if edges && s.version == 4 {
                    &s.edge_bounds
                } else {
                    &s.shape_bounds
                };
                Some([
                    r.x_min.get() as f64,
                    r.y_min.get() as f64,
                    r.x_max.get() as f64,
                    r.y_max.get() as f64,
                ])
            }
            swf::Tag::DefineSprite(sp) => {
                let mut out: Option<[f64; 4]> = None;
                for t in &sp.tags {
                    match t {
                        swf::Tag::ShowFrame => break,
                        swf::Tag::PlaceObject(po) => {
                            let swf::PlaceObjectAction::Place(c) = po.action else {
                                continue;
                            };
                            let Some(b) = bounds(defs, c, depth + 1, edges) else {
                                continue;
                            };
                            let m = po.matrix.unwrap_or_default();
                            let (a, bb, cc, d) =
                                (m.a.to_f64(), m.b.to_f64(), m.c.to_f64(), m.d.to_f64());
                            let (tx, ty) = (m.tx.get() as f64, m.ty.get() as f64);
                            for (x, y) in [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])] {
                                let (px, py) = (a * x + cc * y + tx, bb * x + d * y + ty);
                                out = Some(match out {
                                    None => [px, py, px, py],
                                    Some(o) => {
                                        [o[0].min(px), o[1].min(py), o[2].max(px), o[3].max(py)]
                                    }
                                });
                            }
                        }
                        _ => {}
                    }
                }
                out
            }
            _ => None,
        }
    }
    bounds(&defs, root, 0, edges)
}

/// A new SWC hash key (22 characters of legacy 5.5's alphabet), from `seed`.
pub fn new_hash_key(seed: &[u8]) -> String {
    hash_key(seed)
}

fn hash_key(seed: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.";
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut out = String::new();
    for i in 0..22u64 {
        for &b in seed.iter().chain(&i.to_le_bytes()) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        out.push(A[(h % A.len() as u64) as usize] as char);
    }
    out
}

/// Places an AS3 component from its SWC (`swc`, read as `comp`): its `DOMCompiledClipItem`
/// unless the library has it (the SWC and live preview in `bin/`, its icon, the SWC in the
/// document's `swcCache` with its classes), and an instance centred on `at` in `frame`, its
/// parameters the item's with `values` (parameter name, value) in place of their defaults.
/// `now` names the new files. Returns the command and the instance's index.
#[allow(clippy::too_many_arguments)]
pub fn add_component(
    doc: &Document,
    comp: &Component,
    swc: &[u8],
    frame: &FramePath,
    scene_name: &str,
    at: (f64, f64),
    values: &[(String, String)],
    now: u64,
) -> Result<(Command, usize), Error> {
    use ide_xfl::xml::{Element, Node};
    let mut cmds = Vec::new();
    let mut new = doc.clone();
    let have = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .any(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(&comp.name));
    if !have {
        let mut media = doc
            .dom
            .media
            .clone()
            .unwrap_or_else(|| ide_model::List::new("media"));
        let n = media.iter().count() + 1;
        let swc_href = format!("M {n} {now}.swc");
        let preview_href = format!("M {} {now}.swf", n + 1);
        let icon_href = format!("M {} {now}.dat", n + 2);
        let key = hash_key(&[swc, &now.to_le_bytes()[..]].concat());
        let rect = ide_xfl::XflFiles::from_zip(swc).ok().and_then(|f| {
            f.get("library.swf")
                .and_then(|l| root_bounds(l, &comp.class))
        });
        let mut x = Element::new("DOMCompiledClipItem");
        let mut attrs: Vec<(&str, String)> = vec![
            ("name", comp.name.clone()),
            ("itemID", format!("{now:08x}-{n:08x}")),
            ("linkageExportForAS", "true".into()),
            ("linkageClassName", comp.class.clone()),
            ("sourceLastImported", now.to_string()),
        ];
        if !comp.tooltip.is_empty() {
            attrs.push(("tooltip", comp.tooltip.clone()));
        }
        attrs.push(("customIconID", "0".into()));
        attrs.push(("actionscriptClass", comp.class.clone()));
        if comp.preview.is_some() {
            attrs.push(("livePreviewScmHRef", preview_href.clone()));
        }
        attrs.extend([
            ("editFrameIndex", "1".to_owned()),
            ("requiredMinimumPlayerVersion", "0".into()),
            ("requiredMinimumASVersion", "0".into()),
            ("parametersAreLocked", "true".into()),
            ("swcPath", format!("{}.xml", comp.name)),
            ("rootSymbolLinkageID", comp.class.clone()),
        ]);
        if let Some((w, h)) = rect {
            attrs.push(("movieRectRight", w.to_string()));
            attrs.push(("movieRectBottom", h.to_string()));
        }
        attrs.extend([
            ("playerVersion", "9".to_owned()),
            ("actionscriptVersion", "3".into()),
            ("hashKey", key.clone()),
        ]);
        for (k, v) in attrs {
            x.set_attr(k, &v);
        }
        let mut p = Element::new("parametersAsXML");
        p.children
            .push(Node::CData(parameters_xml(&comp.parameters)));
        x.children.push(Node::Element(p));
        let icon = comp.icon.as_deref().and_then(crate::swc::icon_dat);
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
                if k == "isTransparent" && px.chunks(4).all(|p| p[3] == 255) {
                    continue;
                }
                c.set_attr(k, &v);
            }
            let mut ci = Element::new("customIcon");
            ci.children.push(Node::Element(c));
            x.children.push(Node::Element(ci));
        }
        let mut si = Element::new("SwcItem");
        si.set_attr("name", &comp.class);
        si.set_attr("version", now.to_string());
        si.set_attr("isTopLevel", "true");
        x.children.push(Node::Element(si));
        media.push(<ide_model::LibItem as ide_model::XmlNode>::from_xml(&x));
        let mut files = vec![(format!("bin/{swc_href}"), Some(swc.to_vec().into()))];
        if let Some(pv) = &comp.preview {
            files.push((format!("bin/{preview_href}"), Some(pv.clone().into())));
        }
        if let Some((_, _, px)) = &icon {
            files.push((format!("bin/{icon_href}"), Some(px.clone().into())));
        }
        let c = Command::SetLibrary {
            media: Some(media),
            files,
        };
        crate::apply(&mut new, &c)?;
        cmds.push(c);
        // The SWC in the document's swcCache, with the classes it defines.
        let mut entry = Element::new("Swc");
        entry.set_attr("hashKey", &key);
        entry.set_attr("href", &swc_href);
        let mut defs = Element::new("classDefinitions");
        for cl in &comp.classes {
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
    // The instance's parameters: the item's, the given values in place.
    let item_params = new
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(&comp.name))
        .and_then(|m| {
            m.extra.children.iter().find_map(|(_, n)| match n {
                Node::Element(e) if e.name == "parametersAsXML" => Some(e.text()),
                _ => None,
            })
        });
    let mut params = comp.parameters.clone();
    if have && let Some(t) = &item_params {
        // An item already in the library: its own parameter list.
        let x = ide_xfl::xml::parse(format!("<p>{t}</p>").as_bytes()).ok();
        let mut from_item = Vec::new();
        if let Some(x) = x {
            x.walk(&mut |e| {
                if e.name == "Inspectable" {
                    from_item.push(Inspectable {
                        name: e.attr("name").unwrap_or("").into(),
                        variable: e.attr("variable").unwrap_or("").into(),
                        category: e.attr("category").unwrap_or("").into(),
                        verbose: e.attr("verbose") == Some("1"),
                        default: e.attr("defaultValue").unwrap_or("").into(),
                        enumeration: e.attr("enumeration").map(str::to_owned),
                        kind: e.attr("type").unwrap_or("String").into(),
                    });
                }
            });
        }
        if !from_item.is_empty() {
            params = from_item;
        }
    }
    for p in &mut params {
        if let Some((_, v)) = values.iter().find(|(n, _)| *n == p.name) {
            p.default = v.clone();
        }
    }
    fn ids(e: &ide_xfl::xml::Element, top: &mut u64) {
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
    let (x0, y0, x1, y1) = new
        .compiled_clip_rect(&comp.name)
        .unwrap_or((0.0, 0.0, 320.0, 240.0));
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
    let xml = format!(
        "<DOMCompiledClipInstance libraryItemName=\"{name}\" uniqueID=\"{id}\"><matrix>{m}</matrix>\
         <dataBindingXML><![CDATA[<component metaDataFetched='true' schemaUrl='' \
         schemaOperation='' sceneRootLabel='{scene_name}' oldCopiedComponentPath='{id}'>\n</component>\n]]></dataBindingXML>\
         <parametersAsXML><![CDATA[{params}]]></parametersAsXML></DOMCompiledClipInstance>",
        name = comp.name,
        params = parameters_xml(&params),
    );
    let el = ide_xfl::xml::parse(xml.as_bytes()).map_err(|_| Error::Unsupported)?;
    let mut list = crate::frame_elements(&new, frame).ok_or(Error::NoElement)?;
    let index = list.items.len();
    list.items.push(ide_model::Item::Typed(
        <PageElement as ide_model::XmlNode>::from_xml(&el),
    ));
    cmds.push(Command::SetElements {
        frame: frame.clone(),
        elements: Some(list),
    });
    Ok((Command::Batch(cmds), index))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A skin from the settings folder (legacy 5.5's files, not shipped): MinimaFlat…VolMute's 304
    /// × none, as legacy 5.5's Select Skin reports.
    #[test]
    fn skin_minimum_size() {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let f = std::path::Path::new(&home).join(".config/splashcraft/FLVPlayback Skins/ActionScript 3.0/MinimaFlatCustomColorPlayBackSeekCounterVolMute.swf");
        let Ok(swf) = std::fs::read(f) else {
            eprintln!("skipped: no skin");
            return;
        };
        let size = skin_min_size(&swf);
        assert_eq!(size, (Some(304), Some(0)));
        assert_eq!(
            skin_min_line(size),
            "Minimum width: 304   No minimum height"
        );
    }

    /// SkinOverAll marks its bar (`border_mc`) for the skin colour; the preview gives that
    /// placement a colour transform to the colour at the skin's alpha.
    #[test]
    fn skin_colour_clips() {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let f = std::path::Path::new(&home)
            .join(".config/splashcraft/FLVPlayback Skins/ActionScript 3.0/SkinOverAll.swf");
        let Ok(swf) = std::fs::read(f) else {
            eprintln!("skipped: no skin");
            return;
        };
        assert_eq!(skin_color_clips(&swf), ["border_mc"]);
        let tinted = skin_preview_movie(&swf, Some([0xCC, 0, 0]), 0.85).unwrap();
        let buf = swf::decompress_swf(&tinted[..]).unwrap();
        let parsed = swf::parse_swf(&buf).unwrap();
        fn find<'a>(tags: &'a [swf::Tag<'a>], out: &mut Vec<swf::ColorTransform>) {
            for t in tags {
                match t {
                    swf::Tag::PlaceObject(p)
                        if p.name.is_some_and(|n| n.as_bytes() == b"border_mc") =>
                    {
                        out.extend(p.color_transform);
                    }
                    swf::Tag::DefineSprite(s) => find(&s.tags, out),
                    _ => {}
                }
            }
        }
        let mut found = Vec::new();
        find(&parsed.tags, &mut found);
        assert!(!found.is_empty());
        assert!(found.iter().all(|c| c.r_add == 0xCC
            && c.g_add == 0
            && c.r_multiply == swf::Fixed8::ZERO
            && c.a_multiply == swf::Fixed8::ZERO
            && c.a_add == 217));
    }
}
