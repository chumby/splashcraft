//! Legacy 5.5's `[Embed]` support: Flex's `EmbedExtension` (`flex2.compiler.as3`), which legacy 5.5
//! batch compiler runs at parse time (`parse2`). An `[Embed]` on a variable gets a generated asset
//! class (`Owner_var extends mx.core.BitmapAsset` …) and an initializer that names it; the
//! generated sources become plugs of their own (`addGeneratedSources`).
//!
//! as3c does not transcode assets: the define tags are left to the IDE, which the reply tells
//! about each asset. What the transcoders decide for the code is ported: the transcoder for the
//! MIME type, the attributes it accepts, the base class of the generated class (which needs a
//! look inside an embedded SWF for symbols), and the code they generate (Flex's
//! `EmbedClass.vm` template, or the Movie/XML transcoders' own text).

use super::java_map::{JMap, JStringMap, JavaMaps, string_hash};
use super::*;
use as3c_syntax::Kind;
use as3c_syntax::ast::{SelKind, Selector};
use std::collections::HashSet;

// Flex's transcoder argument names (`flex2.compiler.Transcoder`).
const SOURCE: &str = "source";
const SYMBOL: &str = "symbol";
const MIMETYPE: &str = "mimeType";
const NEWNAME: &str = "exportSymbol";
const ORIGINAL: &str = "original";
const RESOLVED_SOURCE: &str = "_resolvedSource";
const FILE: &str = "_file";
const PATHSEP: &str = "_pathsep";
const LINE: &str = "_line";
const COLUMN: &str = "_column";
const SKINCLASS: &str = "skinClass";

/// A class Flex generated for an `[Embed]`, waiting to become a plug.
#[derive(Clone, Debug)]
pub struct GenSource {
    /// Dotted: `pkg.Owner_var`.
    pub qname: String,
    /// `pkg/Owner_var.as`, the plug's file name.
    pub file: String,
    pub text: String,
}

/// An asset the IDE has to build define tags for (`unit.getAssets()`): the class it is linked
/// to and the `[Embed]` attributes, with `_resolvedSource` once known.
#[derive(Clone, Debug)]
pub struct EmbedAsset {
    /// Dotted class name.
    pub class_name: String,
    /// The transcoder's MIME type (`image/png`, `application/x-shockwave-flash`, …).
    pub mime_type: String,
    /// The resolved source file, if any.
    pub source: Option<String>,
    /// The kind of define tag Flex would make: `bitmap`, `sprite`, `movieclip`, `sound`,
    /// `font`, `button`, `text`, `binary`, `swf` (a whole SWF, as binary data for a loader).
    pub tag: &'static str,
    /// Every attribute, in the order they were given (plus `_file`, `_line`, `_column`).
    pub attributes: Vec<(String, String)>,
}

/// `EmbedEvaluator.EmbedData`.
struct EmbedData {
    reference_class_name: String,
    /// class name → embed parameters (a `HashMap`, iterated in Java order).
    class2params: Vec<(String, JStringMap)>,
    order: JMap<String>,
    in_use: bool,
}

impl EmbedData {
    fn new(jv: JavaMaps) -> EmbedData {
        EmbedData { reference_class_name: String::new(), class2params: Vec::new(), order: JMap::new(jv), in_use: false }
    }
}

/// The outcome of the transcoder front end for one embed.
#[derive(Clone)]
pub(super) enum Transcoded {
    /// Code was generated (or none was asked for): the asset (none for a PBJ shader class,
    /// which only wraps its data asset), the code, and the additional assets
    /// (`TranscodingResults.additionalAssets`) with their code.
    Ok { asset: Option<EmbedAsset>, code: Option<String>, extra: Vec<(EmbedAsset, Option<String>)> },
    /// A transcoder exception was logged; `EmbedEvaluator` adds "Unable to transcode".
    Failed,
}

/// Which transcoder handles a MIME type (`WebTierAPI.getTranscoders` order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tc {
    Jpeg,
    Lossless,
    Svg,
    Sound,
    Movie,
    Font,
    Data,
    Xml,
    Skin,
    Pbj,
}

impl Tc {
    fn for_mime(mime: &str) -> Option<Tc> {
        let m = mime.to_ascii_lowercase();
        Some(match m.as_str() {
            "image/jpg" | "image/jpeg" => Tc::Jpeg,
            "image/gif" | "image/png" => Tc::Lossless,
            "image/svg" | "image/svg-xml" => Tc::Svg,
            "audio/mpeg" => Tc::Sound,
            "application/x-shockwave-flash" => Tc::Movie,
            "application/x-font-truetype"
            | "application/x-font-opentype"
            | "application/x-font"
            | "application/x-font-truetype-collection"
            | "application/x-dfont" => Tc::Font,
            "application/octet-stream" => Tc::Data,
            "text/xml" => Tc::Xml,
            "skin" => Tc::Skin,
            "application/x-pbj" => Tc::Pbj,
            _ => return None,
        })
    }

    fn java_class(self) -> &'static str {
        match self {
            Tc::Jpeg => "flex2.compiler.media.JPEGTranscoder",
            Tc::Lossless => "flex2.compiler.media.LosslessImageTranscoder",
            Tc::Svg => "flex2.compiler.media.SVGTranscoder",
            Tc::Sound => "flex2.compiler.media.SoundTranscoder",
            Tc::Movie => "flex2.compiler.media.MovieTranscoder",
            Tc::Font => "flex2.compiler.media.FontTranscoder",
            Tc::Data => "flex2.compiler.media.DataTranscoder",
            Tc::Xml => "flex2.compiler.media.XMLTranscoder",
            Tc::Skin => "flex2.compiler.media.SkinTranscoder",
            Tc::Pbj => "flex2.compiler.media.PBJTranscoder",
        }
    }

    /// `AbstractTranscoder.cacheTags`: results are cached by their arguments.
    fn caches(self) -> bool {
        matches!(self, Tc::Font | Tc::Jpeg | Tc::Lossless | Tc::Pbj | Tc::Sound | Tc::Svg)
    }

    fn supports(self, attr: &str) -> bool {
        const SCALE9: [&str; 4] = ["scaleGridTop", "scaleGridLeft", "scaleGridBottom", "scaleGridRight"];
        match self {
            Tc::Jpeg => SCALE9.contains(&attr) || attr == "smoothing",
            Tc::Lossless => SCALE9.contains(&attr) || attr == "smoothing" || attr == "compression" || attr == "quality",
            Tc::Svg => SCALE9.contains(&attr),
            Tc::Sound | Tc::Data => false,
            Tc::Movie => SCALE9.contains(&attr) || [SYMBOL, "fontName", "fontFamily", "fontWeight", "fontStyle"].contains(&attr),
            Tc::Font => [
                "fontName",
                "fontStyle",
                "fontWeight",
                "fontFamily",
                "unicodeRange",
                "flashType",
                "advancedAntiAliasing",
                "systemFont",
                "sourceList",
                "embedAsCFF",
            ]
            .contains(&attr),
            Tc::Xml => attr == "encoding",
            Tc::Skin => attr == SKINCLASS,
            Tc::Pbj => false,
        }
    }
}

/// `MimeMappings.getMimeType(name)`: by extension, ignoring case.
fn mime_for(name: &str) -> Option<&'static str> {
    const MAP: &[(&str, &str)] = &[
        (".jpg", "image/jpeg"),
        (".jpeg", "image/jpeg"),
        (".png", "image/png"),
        (".gif", "image/gif"),
        (".svg", "image/svg"),
        (".svgz", "image/svg"),
        (".mp3", "audio/mpeg"),
        (".swf", "application/x-shockwave-flash"),
        (".xml", "text/xml"),
        (".ttf", "application/x-font-truetype"),
        (".ttc", "application/x-font-truetype-collection"),
        (".otf", "application/x-font-opentype"),
        (".dfont", "application/x-dfont"),
        (".pbj", "application/x-pbj"),
        (".tiff", "image/tiff"),
        (".tif", "image/tiff"),
        (".mxml", "text/mxml"),
        (".as", "text/as"),
        (".fxg", "text/fxg"),
        (".abc", "application/x-actionscript-bytecode"),
        (".css", "text/css"),
        (".properties", "text/properties"),
    ];
    let lower = name.to_ascii_lowercase();
    MAP.iter().find(|(ext, _)| lower.len() > ext.len() && lower.ends_with(ext)).map(|(_, m)| *m)
}

/// Flex's `EmbedClass.vm`, as legacy 5.5 template renders it (CRLF line ends: the template was
/// compiled on Windows).
fn embed_class_source(full_class: &str, base: &str, embed_map: &[(String, String)], props: &[String]) -> String {
    let (pkg, class) = match full_class.rfind('.') {
        Some(i) => (&full_class[..i], &full_class[i + 1..]),
        None => ("", full_class),
    };
    let attrs: Vec<String> = embed_map.iter().map(|(k, v)| format!("{k}=\"{v}\"")).collect();
    let asset_import = if props.is_empty() { "" } else { "import flash.display.DisplayObject;\r\n" };
    let vars: String = props.iter().map(|p| format!("    public var {p}:flash.display.DisplayObject;\r\n")).collect();
    format!(
        "\r\npackage {pkg}\r\n{{\r\n\r\nimport {base};\r\n{asset_import}\r\n[ExcludeClass]\r\n[Embed({})]\r\n\r\npublic class {class} extends {base} \r\n{{\r\n    public function {class}() \r\n    {{ \r\n\t    super(); \r\n    }}\r\n\r\n{vars}}}\r\n\r\n}}\r\n",
        attrs.join(", ")
    )
}

/// `MovieTranscoder.generateTopLevelLoaderSource`.
fn loader_source(full_class: &str, resolved: &str, width: i32, height: i32) -> String {
    let (pkg, class) = match full_class.rfind('.') {
        Some(i) => (&full_class[..i], &full_class[i + 1..]),
        None => ("", full_class),
    };
    format!(
        "package {pkg}\n{{\nimport mx.core.MovieClipLoaderAsset;\nimport flash.utils.ByteArray;\n\npublic class {class} extends MovieClipLoaderAsset\n{{\n\tpublic function {class}()\n\t{{\n\t\tsuper();\n\t\tinitialWidth={width}/20;\n\t\tinitialHeight={height}/20;\n\t}}\n\tprivate static var bytes:ByteArray = null;\n\n\toverride public function get movieClipData():ByteArray\n\t{{\n\t\tif (bytes == null)\n\t\t{{\n\t\t\tbytes = ByteArray( new dataClass() );\n\t\t}}\n\t\treturn bytes;\n\t}}\n\n\t[Embed({RESOLVED_SOURCE}='{resolved}', mimeType='application/octet-stream')]\n\tpublic var dataClass:Class;\n}}\n}}\n"
    )
}

/// `PBJTranscoder.generateSource`: a `Shader` whose byte code is the data asset class.
fn pbj_source(full_class: &str, data_class: &str) -> String {
    let (pkg, class) = match full_class.rfind('.') {
        Some(i) => (&full_class[..i], &full_class[i + 1..]),
        None => ("", full_class),
    };
    let import = if pkg.is_empty() { String::new() } else { format!("import {data_class};\n") };
    format!(
        "package {pkg}\n{{\nimport flash.display.Shader;\nimport flash.utils.ByteArray;\nimport mx.core.IFlexAsset;\n{import}\npublic class {class} extends Shader implements IFlexAsset\n{{\n\tpublic function {class}()\n    {{\n        super();\n        byteCode = new {data_class}();\n    }}\n}}\n}}\n"
    )
}

/// The MIME type `EmbedUtil` picks a transcoder by: `mimeType`, else the source's extension,
/// else `skin` with a `skinClass`; None for an unrecognized extension.
fn transcoder_mime(args: &JStringMap) -> Option<String> {
    match args.get(MIMETYPE) {
        Some(m) => Some(m.to_string()),
        None if args.contains_key(SOURCE) => mime_for(args.get(SOURCE).unwrap()).map(str::to_string),
        None if args.contains_key(SKINCLASS) => Some("skin".to_string()),
        None => Some(String::new()),
    }
}

/// `new TreeMap(args).hashCode()`: the sum of `key.hashCode() ^ value.hashCode()`.
fn tree_map_hash(args: &JStringMap) -> i32 {
    args.entries().iter().fold(0i32, |h, (k, v)| h.wrapping_add(string_hash(k) ^ string_hash(v)))
}

/// `NameFormatter.toColon`: `a.b.C` → `a.b:C`.
fn to_colon(name: &str) -> String {
    match name.rfind('.') {
        Some(i) => format!("{}:{}", &name[..i], &name[i + 1..]),
        None => name.to_string(),
    }
}

/// `XMLTranscoder.generateSource`: the XML text becomes a static initializer.
fn xml_source(full_class: &str, xml: &str) -> String {
    let (pkg, class) = match full_class.rfind('.') {
        Some(i) => (&full_class[..i], &full_class[i + 1..]),
        None => ("", full_class),
    };
    format!("package {pkg} {{ public class {class} {{ public static var data:XML = {xml}; }} }}")
}

/// Decode a text file as Flex's `FileUtils.consumeBOM` + `InputStreamReader` would (UTF-8 by
/// default; a UTF-16 BOM switches).
fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xfe, 0xff]) || bytes.starts_with(&[0xff, 0xfe]) {
        let be = bytes[0] == 0xfe;
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// A SWF's dictionary as Flex's `TagLocator` builds it, reduced to what the Movie transcoder
/// looks at: symbol kinds, sprite timelines (for `purge`), button actions, font faces.
#[derive(Clone, Debug, Default)]
pub struct SwfDict {
    /// The stage size in twips.
    size: (i32, i32),
    /// Exported names (ExportAssets, SymbolClass) → character id.
    names: HashMap<String, u16>,
    defs: HashMap<u16, SwfDef>,
    /// Sprites with a top-level DoInitAction.
    init_actions: HashSet<u16>,
    /// (font name, bold, italic, id).
    fonts: Vec<(String, bool, bool, u16)>,
}

#[derive(Clone, Debug)]
enum SwfDef {
    Sprite { frames: u16, actions: bool, places: Vec<Place> },
    Button { actions: bool },
    Font,
    Text,
    Sound,
    Bits,
    Other,
}

#[derive(Clone, Debug)]
struct Place {
    character: Option<u16>,
    name: Option<String>,
    clip_actions: bool,
}

/// A big-endian bit reader over a tag body (SWF bit fields).
struct Bits<'a> {
    b: &'a [u8],
    bit: usize,
}

impl Bits<'_> {
    fn ub(&mut self, n: usize) -> u32 {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = self.b.get(self.bit / 8).copied().unwrap_or(0);
            v = (v << 1) | ((byte >> (7 - self.bit % 8)) & 1) as u32;
            self.bit += 1;
        }
        v
    }

    fn align(&mut self) {
        self.bit = self.bit.div_ceil(8) * 8;
    }

    fn byte_pos(&self) -> usize {
        self.bit.div_ceil(8)
    }

    fn matrix(&mut self) {
        if self.ub(1) == 1 {
            let n = self.ub(5) as usize;
            self.ub(2 * n);
        }
        if self.ub(1) == 1 {
            let n = self.ub(5) as usize;
            self.ub(2 * n);
        }
        let n = self.ub(5) as usize;
        self.ub(2 * n);
        self.align();
    }

    fn cxform_alpha(&mut self) {
        let add = self.ub(1);
        let mult = self.ub(1);
        let n = self.ub(4) as usize;
        if mult == 1 {
            self.ub(4 * n);
        }
        if add == 1 {
            self.ub(4 * n);
        }
        self.align();
    }
}

fn cstring(b: &[u8], p: usize) -> (String, usize) {
    let p = p.min(b.len());
    let e = b[p..].iter().position(|&c| c == 0).map(|x| p + x).unwrap_or(b.len());
    (String::from_utf8_lossy(&b[p..e]).into_owned(), e + 1)
}

/// PlaceObject / PlaceObject2 / PlaceObject3: the character, the name, clip actions.
fn parse_place(code: u16, b: &[u8]) -> Option<Place> {
    match code {
        4 => Some(Place { character: b.get(0..2).map(|x| u16::from_le_bytes([x[0], x[1]])), name: None, clip_actions: false }),
        26 | 70 => {
            let flags = *b.first()?;
            let (flags2, mut p) = if code == 70 { (*b.get(1)?, 2) } else { (0, 1) };
            p += 2; // depth
            if code == 70 && (flags2 & 0x08 != 0 || (flags2 & 0x10 != 0 && flags & 0x02 != 0)) {
                p = cstring(b, p).1; // class name
            }
            let character = if flags & 0x02 != 0 {
                let c = u16::from_le_bytes([*b.get(p)?, *b.get(p + 1)?]);
                p += 2;
                Some(c)
            } else {
                None
            };
            let mut r = Bits { b, bit: p * 8 };
            if flags & 0x04 != 0 {
                r.matrix();
            }
            if flags & 0x08 != 0 {
                r.cxform_alpha();
            }
            p = r.byte_pos();
            if flags & 0x10 != 0 {
                p += 2; // ratio
            }
            let name = if flags & 0x20 != 0 { Some(cstring(b, p).0) } else { None };
            Some(Place { character, name, clip_actions: flags & 0x80 != 0 })
        }
        _ => None,
    }
}

fn tag_stream(b: &[u8]) -> Vec<(u16, &[u8])> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 2 <= b.len() {
        let h = u16::from_le_bytes([b[p], b[p + 1]]);
        p += 2;
        let code = h >> 6;
        let mut len = (h & 63) as usize;
        if len == 63 {
            if p + 4 > b.len() {
                break;
            }
            len = u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]) as usize;
            p += 4;
        }
        if code == 0 || len > b.len() - p {
            break;
        }
        out.push((code, &b[p..p + len]));
        p += len;
    }
    out
}

fn swf_dict(bytes: &[u8]) -> Option<SwfDict> {
    let swf = crate::swf::parse(bytes).ok()?;
    let mut d = SwfDict { size: swf.frame_size, ..Default::default() };
    for t in &swf.tags {
        let b = &t.data[..];
        let id = if b.len() >= 2 { Some(u16::from_le_bytes([b[0], b[1]])) } else { None };
        let def = match t.code {
            39 => {
                let frames = b.get(2..4).map(|x| u16::from_le_bytes([x[0], x[1]])).unwrap_or(0);
                let mut actions = false;
                let mut places = Vec::new();
                for (c, body) in tag_stream(b.get(4..).unwrap_or(&[])) {
                    if c == 12 || c == 59 {
                        actions = true;
                    }
                    if let Some(pl) = parse_place(c, body) {
                        places.push(pl);
                    }
                }
                Some(SwfDef::Sprite { frames, actions, places })
            }
            // DefineButton always decodes one action record; DefineButton2 has actions when its
            // action offset is not 0.
            7 => Some(SwfDef::Button { actions: true }),
            34 => Some(SwfDef::Button { actions: b.get(3..5).map(|x| u16::from_le_bytes([x[0], x[1]]) != 0).unwrap_or(false) }),
            10 | 48 | 75 | 91 => {
                if let Some(i) = id {
                    let (name, bold, italic) = match t.code {
                        48 | 75 if b.len() >= 5 => {
                            let flags = b[2];
                            let n = b[4] as usize;
                            let raw = b.get(5..5 + n).unwrap_or(&[]);
                            let raw = raw.strip_suffix(&[0]).unwrap_or(raw);
                            (String::from_utf8_lossy(raw).into_owned(), flags & 1 != 0, flags & 2 != 0)
                        }
                        91 if b.len() >= 3 => (cstring(b, 3).0, b[2] & 1 != 0, b[2] & 2 != 0),
                        _ => (String::new(), false, false),
                    };
                    if !name.is_empty() {
                        d.fonts.push((name, bold, italic, i));
                    }
                }
                Some(SwfDef::Font)
            }
            11 | 33 => Some(SwfDef::Text),
            14 => Some(SwfDef::Sound),
            6 | 20 | 21 | 35 | 36 | 90 => Some(SwfDef::Bits),
            2 | 22 | 32 | 83 | 37 | 46 | 84 | 60 | 87 => Some(SwfDef::Other),
            _ => None,
        };
        if let (Some(def), Some(i)) = (def, id) {
            d.defs.insert(i, def);
        }
        if t.code == 59
            && let Some(i) = id
        {
            d.init_actions.insert(i);
        }
        if (t.code == 56 || t.code == 76) && b.len() >= 2 {
            let n = u16::from_le_bytes([b[0], b[1]]) as usize;
            let mut p = 2;
            for _ in 0..n {
                if p + 2 > b.len() {
                    break;
                }
                let i = u16::from_le_bytes([b[p], b[p + 1]]);
                let (name, np) = cstring(b, p + 2);
                p = np;
                d.names.insert(name, i);
            }
        }
    }
    Some(d)
}

impl Batch<'_> {
    /// `SyntaxTreeEvaluator`'s metadata step: every metadata node is parsed (`node.data`) and
    /// recorded (`unit.metadata`). Returns whether the unit has any.
    pub(super) fn syntax_tree_metadata(&mut self, p: usize) -> bool {
        let (first, last) = self.plugs[p].nodes;
        let mut any = false;
        self.with_ctx(p, |b| {
            let mut mde = crate::sema::metadata::MetaDataEvaluator::new(false, false);
            for i in first..last {
                let n = NodeId(i as u32);
                if matches!(b.s.ast.kind(n), Kind::MetaData { .. }) {
                    any = true;
                    mde.metadata_node(&mut b.s, n);
                }
            }
        });
        any
    }

    /// `EmbedExtension.parse1`: `EmbedSkinClassEvaluator` adds every `[Embed]`'s `skinClass` to
    /// the unit's inheritance names, which the batch compiler resolves as "i" dependencies.
    pub(super) fn embed_skin_classes(&mut self, p: usize) {
        let (first, last) = self.plugs[p].nodes;
        let mut out: Vec<String> = Vec::new();
        for i in first..last {
            let n = NodeId(i as u32);
            if !matches!(self.s.ast.kind(n), Kind::MetaData { .. }) {
                continue;
            }
            let Some(md) = self.s.nodes.get(n).and_then(|d| d.metadata.as_ref()) else { continue };
            if self.s.cx.str(md.id) != "Embed" {
                continue;
            }
            for (k, v) in &md.values {
                if k.is_some_and(|k| self.s.cx.str(k) == SKINCLASS) {
                    let name = to_colon(&self.s.cx.str(*v));
                    if !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
        }
        self.plugs[p].skin_classes = out;
    }

    /// `EmbedExtension.parse2`: `EmbedEvaluator` over the unit.
    pub(super) fn embed_evaluate(&mut self, p: usize) {
        let Some(program) = self.plugs[p].program else { return };
        self.with_ctx(p, |b| {
            let mut stack: Vec<EmbedData> = Vec::new();
            b.embed_includes.clear();
            b.embed_walk(p, program, &mut stack);
        });
    }

    fn embed_walk(&mut self, p: usize, n: NodeId, stack: &mut Vec<EmbedData>) {
        if self.s.cx.abort {
            return;
        }
        match self.s.ast.kind(n).clone() {
            Kind::Program { statements, .. } => self.embed_walk(p, statements, stack),
            Kind::StatementList { items, .. } => {
                for i in items {
                    self.embed_walk(p, i, stack);
                }
            }
            Kind::ClassDefinition { binary: false, name, statements, pkg, .. } => {
                let jv = self.opts.java_maps;
                let class_name = self.s.ast.ident_name(name).unwrap_or("").to_string();
                let package = pkg.map(|pk| self.package_name(pk)).unwrap_or_default();
                let reuse = matches!(stack.last(), Some(d) if !d.in_use);
                if !reuse {
                    stack.push(EmbedData::new(jv));
                }
                let d = stack.last_mut().unwrap();
                d.in_use = true;
                d.reference_class_name = class_name;
                if let Some(st) = statements {
                    self.embed_walk(p, st, stack);
                }
                let mut d = stack.pop().unwrap();
                if !d.class2params.is_empty() {
                    let sources = self.generate_sources(p, &package, &d, n);
                    // unit.addGeneratedSources(map): putAll into the unit's HashMap.
                    self.plugs[p].generated.put_all(&sources, |k| k.1);
                    d.class2params.clear();
                    d.order = JMap::new(jv);
                }
                d.in_use = false;
            }
            Kind::FunctionDefinition { binary: false, fexpr, .. } => {
                if let Kind::FunctionCommon(fc) = self.s.ast.kind(fexpr).clone()
                    && let Some(body) = fc.body
                {
                    self.embed_walk(p, body, stack);
                }
            }
            Kind::MetaData { def, .. } => self.embed_metadata(p, n, def, stack),
            Kind::IncludeDirective { .. } => {
                // EvaluatorAdapter: the first visit (start marker) switches to the included
                // file's context, the second (end marker, the same node) switches back.
                match self.embed_includes.remove(&n) {
                    None => {
                        let saved = self.s.cx.save_context();
                        self.embed_includes.insert(n, saved);
                        if let Some(c) = self.s.nodes.get(n).and_then(|d| d.cx) {
                            self.s.cx.switch_to_context(c);
                        }
                    }
                    Some(saved) => self.s.cx.switch_to_saved(saved),
                }
            }
            _ => {}
        }
    }

    fn package_name(&self, pkg: NodeId) -> String {
        let Kind::PackageDefinition { name, .. } = *self.s.ast.kind(pkg) else { return String::new() };
        let Kind::PackageName { id: Some(id), .. } = *self.s.ast.kind(name) else { return String::new() };
        let Kind::PackageIdentifiers { list, is_definition } = self.s.ast.kind(id).clone() else { return String::new() };
        let n = if is_definition { list.len().saturating_sub(1) } else { list.len() };
        list[..n].iter().map(|&i| self.s.ast.ident_name(i).unwrap_or("").to_string()).collect::<Vec<_>>().join(".")
    }

    /// Flex `context.localizedError2(pos, message)`: an error without a code.
    pub(super) fn flex_error(&mut self, pos: i32, msg: String) {
        self.s.cx.localized(pos, msg, 0, false);
    }

    /// An error or warning at an explicit place (`localizedError2(path, line, col, ...)`, a
    /// logged transcoder exception).
    fn flex_error_at(&mut self, origin: &str, line: i32, col: i32, msg: String, warning: bool) {
        self.s.cx.diags.push(crate::sema::cx::Diag {
            origin: origin.to_string(),
            line,
            col,
            code: 0,
            message: msg,
            warning,
            owner: self.s.cx.ctxs.get(self.s.cx.cur).and_then(|c| c.owner),
        });
        if !warning {
            self.s.cx.err_count += 1;
        }
    }

    /// `getMetaDataValues`: the attributes (`source` split at `#` into a symbol).
    fn embed_values(&mut self, p: usize, n: NodeId) -> JStringMap {
        let mut values = JStringMap::new(self.opts.java_maps);
        let md = self.s.nodes.get(n).and_then(|d| d.metadata.clone());
        let mut deprecated = None;
        if let Some(md) = md {
            for (k, v) in &md.values {
                let key = k.map(|k| self.s.cx.str(k).to_string());
                let value = self.s.cx.str(*v).to_string();
                if key.is_none() || key.as_deref() == Some(SOURCE) {
                    match value.find('#') {
                        Some(i) if self.resolve_asset(p, &value).is_none() => {
                            values.put(SOURCE, &value[..i]);
                            values.put(SYMBOL, &value[i + 1..]);
                        }
                        _ => values.put(SOURCE, &value),
                    }
                } else {
                    values.put(key.as_deref().unwrap(), &value);
                }
            }
            if values.contains_key("flashType") || values.contains_key("flash-type") {
                let (dep, rep) =
                    if values.contains_key("flashType") { ("flashType", "advancedAntiAliasing") } else { ("flash-type", "advanced-anti-aliasing") };
                deprecated = Some(format!("{dep} has been deprecated since 3.0. Please use {rep}."));
            }
        }
        if let Some(m) = deprecated {
            // DeprecatedAttribute is a CompilerWarning, but localizedError2 reports an error.
            let pos = self.s.ast.pos(n) as i32;
            self.flex_error(pos, m);
        }
        values
    }

    /// The `_file`, `_line`, `_column` attributes for a metadata node.
    fn add_location(&mut self, values: &mut JStringMap, n: NodeId) {
        if values.contains_key(FILE) {
            return;
        }
        let pos = self.s.ast.pos(n) as i32;
        let cur = self.s.cx.cur;
        let (file, line, col) = {
            let c = &mut self.s.cx.ctxs[cur];
            let origin = c.origin.clone();
            match &mut c.input {
                Some(inp) => (origin, Some(inp.line(pos)), Some(inp.col(pos))),
                None => (origin, None, None),
            }
        };
        if file.contains('\\') {
            values.put(FILE, &file.replace('\\', "/"));
            values.put(PATHSEP, "true");
        } else {
            values.put(FILE, &file);
        }
        if let (Some(l), Some(c)) = (line, col) {
            values.put(LINE, &l.to_string());
            values.put(COLUMN, &c.to_string());
        }
    }

    /// `EmbedEvaluator.evaluate(MetaDataNode)`.
    fn embed_metadata(&mut self, p: usize, n: NodeId, def: Option<NodeId>, stack: &mut [EmbedData]) {
        let is_embed = self.s.nodes.get(n).and_then(|d| d.metadata.as_ref()).map(|m| self.s.cx.str(m.id) == "Embed").unwrap_or(false);
        if !is_embed {
            return;
        }
        self.used_embed = true;
        let pos = self.s.ast.pos(n) as i32;
        match def.map(|d| self.s.ast.kind(d).clone()) {
            Some(Kind::VariableDefinition { list, .. }) => {
                let items = match self.s.ast.kind(list) {
                    Kind::List { items } => items.clone(),
                    _ => vec![list],
                };
                let Some(&first) = items.first() else { return };
                let Kind::VariableBinding { variable, initializer, .. } = self.s.ast.kind(first).clone() else { return };
                if initializer.is_some() {
                    self.flex_error(pos, "An Embed variable must not have an existing value.".into());
                    return;
                }
                let Some(data) = stack.last_mut() else {
                    self.flex_error(pos, "Embed is only supported on classes and member variables.".into());
                    return;
                };
                let Kind::TypedIdentifier { identifier, ty, .. } = self.s.ast.kind(variable).clone() else { return };
                let name = self.s.ast.ident_name(identifier).unwrap_or("").to_string();
                let class_name =
                    if name.starts_with("_embed_css_") { format!("_class{name}") } else { format!("{}_{}", data.reference_class_name, name) };
                let mut values = self.embed_values(p, n);
                self.add_location(&mut values, n);
                let data = stack.last_mut().unwrap();
                match data.class2params.iter_mut().find(|(c, _)| *c == class_name) {
                    Some(e) => e.1 = values,
                    None => data.class2params.push((class_name.clone(), values)),
                }
                data.order.put(string_hash(&class_name), class_name.clone());
                let ty = ty.and_then(|t| self.lookup_type(t));
                let init = match ty.as_deref() {
                    Some("Class") => Some(self.class_initializer(&class_name)),
                    Some("String") => Some(
                        self.s.ast.add(Kind::LiteralString { value: as3c_syntax::ast::JStr::from(class_name.as_str()), single_quoted: false }, 0),
                    ),
                    _ => None,
                };
                match init {
                    Some(i) => {
                        if let Kind::VariableBinding { initializer, .. } = self.s.ast.kind_mut(first) {
                            *initializer = Some(i);
                        }
                    }
                    None => self.flex_error(pos, "Embed only supported with variables of type Class or String.".into()),
                }
            }
            Some(Kind::ClassDefinition { name, pkg, .. }) => {
                let cname = self.s.ast.ident_name(name).unwrap_or("").to_string();
                let package = pkg.map(|pk| self.package_name(pk)).unwrap_or_default();
                let cls = if package.is_empty() { cname } else { format!("{package}.{cname}") };
                let mut values = self.embed_values(p, n);
                self.add_location(&mut values, n);
                let line = values.get(LINE).and_then(|v| v.parse().ok()).unwrap_or(-1);
                let col = values.get(COLUMN).and_then(|v| v.parse().ok()).unwrap_or(-1);
                match self.transcode(p, &cls, &mut values, line, col, false) {
                    Transcoded::Ok { asset, extra, .. } => {
                        self.plugs[p].assets.extend(asset);
                        self.plugs[p].assets.extend(extra.into_iter().map(|(a, _)| a));
                    }
                    Transcoded::Failed => {
                        if let Some(src) = values.get(SOURCE) {
                            let src = src.to_string();
                            self.flex_error(pos, format!("Unable to transcode {src}."));
                        }
                    }
                }
            }
            None => self.flex_error(pos, "Metadata requires an associated definition.".into()),
            _ => self.flex_error(pos, "Embed is only supported on classes and member variables.".into()),
        }
    }

    /// `NodeMagic.lookupType(variableBinding)`: the simple name of the type annotation.
    fn lookup_type(&self, ty: NodeId) -> Option<String> {
        let memb = match self.s.ast.kind(ty) {
            Kind::TypeExpression { expr, .. } => *expr,
            Kind::MemberExpression { .. } => ty,
            _ => return None,
        };
        let Kind::MemberExpression { selector, .. } = *self.s.ast.kind(memb) else { return None };
        let Kind::Selector(Selector { kind: SelKind::Get, expr: Some(e), .. }) = self.s.ast.kind(selector) else { return None };
        self.s.ast.ident_name(*e).map(|s| s.to_string())
    }

    /// `generateClassInitializer`: a reference to the generated class, at position 0.
    fn class_initializer(&mut self, name: &str) -> NodeId {
        let ident = self.s.ast.add(Kind::Identifier { name: name.to_string(), attr: false, any: false, orig_type_token: None }, 0);
        let sel = self.s.ast.add(
            Kind::Selector(Selector {
                kind: SelKind::Get,
                expr: Some(ident),
                mode: as3c_syntax::token::T::Dot,
                rvalue: false,
                attr: false,
                is_package: false,
            }),
            0,
        );
        self.s.ast.add(Kind::MemberExpression { base: None, selector: sel }, 0)
    }

    /// Flex path resolution for an asset of plug `p`: relative to the unit's file, or (with a
    /// leading slash) to its source-path root, then as an absolute path.
    fn resolve_asset(&self, p: usize, source: &str) -> Option<(String, Vec<u8>)> {
        let spec = source.strip_prefix("file:").unwrap_or(source).replace('\\', "/");
        let (from, root) = match &self.plugs[p].source {
            PlugSource::File(f) => (f.path.clone(), f.root.clone()),
            PlugSource::Timeline(t) => (t.filename.clone(), String::new()),
            PlugSource::Generated { .. } | PlugSource::Swc(_) => (String::new(), String::new()),
        };
        let mut candidates = Vec::new();
        if spec.starts_with('/') {
            if !root.is_empty() {
                candidates.push(fold(&format!("{}/{}", root.trim_end_matches('/'), spec.trim_start_matches('/'))));
            }
            candidates.push(fold(&spec));
        } else {
            let from = from.replace('\\', "/");
            let dir = from.rfind('/').map(|i| &from[..i]).unwrap_or("");
            candidates.push(fold(&if dir.is_empty() { spec.clone() } else { format!("{dir}/{spec}") }));
        }
        candidates.into_iter().find_map(|c| self.class_path.asset(&c).map(|b| (c, b)))
    }

    /// `AbstractTranscoder.transcode`'s cache around [`Self::transcode_uncached`]: a caching
    /// transcoder returns its earlier result for the same arguments (`getCacheKey`: the hash of a
    /// `TreeMap` of them, looked up before transcoding and stored under the arguments as the
    /// transcoder left them). A generated asset class carries those arguments in its `[Embed]`, so
    /// compiling it finds the result again (legacy 5.5: one DefineBinaryData for a PBJ embed).
    fn transcode(&mut self, p: usize, class_name: &str, args: &mut JStringMap, line: i32, col: i32, generate: bool) -> Transcoded {
        let caches = transcoder_mime(args).and_then(|m| Tc::for_mime(&m)).is_some_and(Tc::caches);
        if caches {
            let mut a = args.clone();
            if !a.contains_key(SYMBOL) && !a.contains_key(NEWNAME) {
                a.put(NEWNAME, class_name);
            }
            if let Some(r) = self.transcode_cache.get(&tree_map_hash(&a)) {
                return r.clone();
            }
        }
        let r = self.transcode_uncached(p, class_name, args, line, col, generate);
        if caches && matches!(r, Transcoded::Ok { .. }) {
            self.transcode_cache.insert(tree_map_hash(args), r.clone());
        }
        r
    }

    /// `EmbedUtil.transcode` + the transcoder front end: checks, the base class, the code.
    fn transcode_uncached(&mut self, p: usize, class_name: &str, args: &mut JStringMap, line: i32, col: i32, generate: bool) -> Transcoded {
        let origin = {
            let f = args.get(FILE).unwrap_or("").to_string();
            if args.get(PATHSEP) == Some("true") { f.replace('/', "\\") } else { f }
        };
        let request = args.get(SOURCE).map(|s| s.to_string()).unwrap_or_else(|| {
            let parts: Vec<String> = args.entries().into_iter().map(|(k, v)| format!("{k}='{v}'")).collect();
            format!("[{}]", parts.join(", "))
        });
        // A transcoder's logged exception is shown as an error but is not one of the context's
        // errors: the passes go on (legacy 5.5: a skin embed that fails still gives 1120 for its
        // class, and a class-level one still loads its skinClass).
        let log = |b: &mut Self, msg: String| {
            b.flex_error_at(&origin, line, col, msg, false);
            b.s.cx.err_count -= 1;
        };
        let mime = match args.get(MIMETYPE) {
            Some(m) => m.to_string(),
            None if args.contains_key(SOURCE) => match mime_for(args.get(SOURCE).unwrap()) {
                Some(m) => m.to_string(),
                None => {
                    log(self, format!("'{request}' does not have a recognized extension, and a mimeType was not provided"));
                    return Transcoded::Failed;
                }
            },
            None if args.contains_key(SKINCLASS) => "skin".to_string(),
            None => String::new(),
        };
        let Some(tc) = Tc::for_mime(&mime) else {
            log(self, format!("no transcoder registered for mimeType '{mime}'"));
            return Transcoded::Failed;
        };
        if !args.contains_key(SYMBOL) && !args.contains_key(NEWNAME) {
            args.put(NEWNAME, class_name);
        }
        // AbstractTranscoder.transcode: every attribute must be known.
        for (k, _) in args.entries() {
            if k.starts_with('_') || k.eq_ignore_ascii_case(SOURCE) || k.eq_ignore_ascii_case(MIMETYPE) || k.eq_ignore_ascii_case(NEWNAME) {
                continue;
            }
            if k != ORIGINAL && !tc.supports(&k) {
                log(self, format!("transcoding parameter '{k}' is not supported by '{}'", tc.java_class()));
                return Transcoded::Failed;
            }
        }
        // resolveSource
        let resolved = match args.get(RESOLVED_SOURCE) {
            Some(r) => Some((r.to_string(), self.class_path.asset(r))),
            None => match args.get(SOURCE) {
                None if tc != Tc::Skin => {
                    log(self, "no source provided to transcode".into());
                    return Transcoded::Failed;
                }
                None => None,
                Some(s) => {
                    let s = s.to_string();
                    match self.resolve_asset(p, &s) {
                        Some((path, b)) => Some((path, Some(b))),
                        None => {
                            log(self, format!("unable to resolve '{s}' for transcoding"));
                            return Transcoded::Failed;
                        }
                    }
                }
            },
        };
        let (source_path, bytes) = match resolved {
            Some((p, b)) => (Some(p), b),
            None => (None, None),
        };
        const GRID: [&str; 4] = ["scaleGridLeft", "scaleGridRight", "scaleGridTop", "scaleGridBottom"];
        let has_scale9 = GRID.iter().any(|k| args.contains_key(k));
        let smoothing = args.get("smoothing").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false);
        let mut custom_code = None;
        let tag: &'static str = match tc {
            Tc::Jpeg | Tc::Lossless => {
                if has_scale9 && GRID.iter().any(|k| !args.contains_key(k)) {
                    log(self, "the scaling grid must have all four corners defined".into());
                    return Transcoded::Failed;
                }
                if has_scale9 || smoothing { "sprite" } else { "bitmap" }
            }
            Tc::Svg => "sprite",
            Tc::Sound => "sound",
            Tc::Font => "font",
            Tc::Data => "binary",
            Tc::Xml => {
                if !generate {
                    log(
                        self,
                        format!("'{}' results in generated code, cannot use existing class '{class_name}'", source_path.clone().unwrap_or_default()),
                    );
                    return Transcoded::Failed;
                }
                let text = decode_text(bytes.as_deref().unwrap_or(&[]));
                custom_code = Some(xml_source(class_name, &text));
                "xml"
            }
            Tc::Movie => {
                let key = source_path.clone().unwrap_or_default();
                if !self.swf_dicts.contains_key(&key) {
                    let dict = bytes.as_deref().and_then(swf_dict).unwrap_or_default();
                    self.swf_dicts.insert(key.clone(), dict);
                }
                let symbol = args.get(SYMBOL).map(|s| s.to_string());
                let font = args.get("fontName").or(args.get("fontFamily")).map(|s| s.to_string());
                let weight = args.get("fontWeight").map(|s| s.to_string());
                let style = args.get("fontStyle").map(|s| s.to_string());
                if let Some(f) = font {
                    if symbol.is_some() {
                        log(self, format!("transcoding parameters '{SYMBOL}' and 'fontName' are incompatible"));
                        return Transcoded::Failed;
                    }
                    let bold = weight.as_deref().map(|w| w.eq_ignore_ascii_case("bold")).unwrap_or(false);
                    let italic = style.as_deref().map(|w| w.eq_ignore_ascii_case("italic") || w.eq_ignore_ascii_case("oblique")).unwrap_or(false);
                    if !self.swf_dicts[&key].fonts.iter().any(|(n, b, i, _)| *n == f && *b == bold && *i == italic) {
                        let (w, st) = (if bold { "bold" } else { "normal" }, if italic { "italic" } else { "normal" });
                        log(self, format!("font '{f}' with {w} weight and {st} style not found"));
                        return Transcoded::Failed;
                    }
                    "font"
                } else if let Some(sym) = symbol {
                    if weight.is_some() {
                        log(self, format!("transcoding parameters '{SYMBOL}' and 'fontWeight' are incompatible"));
                        return Transcoded::Failed;
                    }
                    if style.is_some() {
                        log(self, format!("transcoding parameters '{SYMBOL}' and 'fontStyle' are incompatible"));
                        return Transcoded::Failed;
                    }
                    let Some(&id) = self.swf_dicts[&key].names.get(&sym) else {
                        log(self, format!("definition for symbol '{sym}' not found"));
                        return Transcoded::Failed;
                    };
                    if self.movie_purge(&key, id, 0) {
                        // IgnoringAS2 is logged with the embed's line and no column.
                        self.flex_error_at(
                            &origin,
                            line,
                            -1,
                            format!("ignoring AS2 code within '{sym}'; Flex 2 applications only support AS3"),
                            true,
                        );
                    }
                    match self.swf_dicts[&key].defs.get(&id) {
                        Some(SwfDef::Sprite { frames, .. }) => {
                            if *frames > 1 {
                                "movieclip"
                            } else {
                                "sprite"
                            }
                        }
                        Some(SwfDef::Button { .. }) => "button",
                        Some(SwfDef::Font) => "font",
                        Some(SwfDef::Text) => "text",
                        Some(SwfDef::Sound) => "sound",
                        Some(SwfDef::Bits) => "bitmap",
                        _ => "other",
                    }
                } else {
                    if !generate {
                        log(
                            self,
                            format!(
                                "'{}' results in generated code, cannot use existing class '{class_name}'",
                                source_path.clone().unwrap_or_default()
                            ),
                        );
                        return Transcoded::Failed;
                    }
                    let (w, h) = self.swf_dicts[&key].size;
                    let resolved = source_path.clone().unwrap_or_default().replace('\\', "/");
                    custom_code = Some(loader_source(class_name, &resolved, w, h));
                    "swf"
                }
            }
            // SkinTranscoder: legacy 5.5's batch compiler gives it an empty SymbolTable, so the
            // skin class is never found (`SkinClassNotFound`); without codegen it throws
            // `EmbedRequiresCodegen` first.
            Tc::Skin => {
                if !generate {
                    let original = args.get(ORIGINAL).unwrap_or("").to_string();
                    log(self, format!("'{original}' results in generated code, cannot use existing class '{class_name}'"));
                } else {
                    match args.get(SKINCLASS) {
                        Some(c) => {
                            let c = c.to_string();
                            log(self, format!("class for skin '{c}' not found"));
                        }
                        // `NameFormatter.toColon(null)`: a runtime exception, which (unlike a
                        // transcoder's) counts as an error and stops the passes.
                        None => {
                            let npe = match self.opts.java_maps {
                                crate::batch::java_map::JavaMaps::Java5 => "java.lang.NullPointerException".to_string(),
                                crate::batch::java_map::JavaMaps::Java8 => {
                                    "java.lang.NullPointerException: Cannot invoke \"String.startsWith(String)\" because \"n\" is null".to_string()
                                }
                            };
                            self.flex_error_at(&origin, line, col, npe, false);
                        }
                    }
                }
                return Transcoded::Failed;
            }
            // PBJTranscoder: the data goes to `<class>ByteArray` (DataTranscoder, called
            // directly), and the class is a Shader made from it.
            Tc::Pbj => {
                let data_class = format!("{class_name}ByteArray");
                args.put(NEWNAME, &data_class);
                let mut data = EmbedAsset {
                    class_name: data_class.clone(),
                    mime_type: mime.clone(),
                    source: source_path.clone(),
                    tag: "binary",
                    attributes: args.insertion_order().to_vec(),
                };
                if !generate {
                    return Transcoded::Ok { asset: None, code: None, extra: vec![(data, None)] };
                }
                if let Some(sp) = &source_path {
                    args.put(RESOLVED_SOURCE, &sp.replace('\\', "/"));
                }
                let data_code = embed_class_source(&data_class, "mx.core.ByteArrayAsset", &args.entries(), &[]);
                data.attributes = args.insertion_order().to_vec();
                return Transcoded::Ok { asset: None, code: Some(pbj_source(class_name, &data_class)), extra: vec![(data, Some(data_code))] };
            }
        };
        let asset = EmbedAsset {
            class_name: class_name.to_string(),
            mime_type: mime.clone(),
            source: source_path.clone(),
            tag,
            attributes: args.insertion_order().to_vec(),
        };
        if !generate {
            return Transcoded::Ok { asset: Some(asset), code: None, extra: Vec::new() };
        }
        let code = match custom_code {
            Some(c) => c,
            None => {
                if let Some(sp) = &source_path {
                    args.put(RESOLVED_SOURCE, &sp.replace('\\', "/"));
                }
                let base = match tag {
                    "bitmap" => "mx.core.BitmapAsset",
                    "movieclip" => "mx.core.MovieClipAsset",
                    "sound" => "mx.core.SoundAsset",
                    "font" => "mx.core.FontAsset",
                    "button" => "mx.core.ButtonAsset",
                    "binary" => "mx.core.ByteArrayAsset",
                    // sprite, text (wrapped in a sprite) and anything else (SKIN_SPRITE)
                    _ => "mx.core.SpriteAsset",
                };
                // Only the Movie transcoder passes its (never cleared) embedProps.
                let props = if tc == Tc::Movie { self.embed_props.keys() } else { Vec::new() };
                embed_class_source(class_name, base, &args.entries(), &props)
            }
        };
        let mut asset = asset;
        asset.attributes = args.insertion_order().to_vec();
        Transcoded::Ok { asset: Some(asset), code: Some(code), extra: Vec::new() }
    }

    /// `EmbedEvaluator.generateSources`: one class per embed of the class just evaluated, in
    /// `class2params` order; returns the `Map<QName, Source>` (keys: (dotted name, hash)).
    fn generate_sources(&mut self, p: usize, package: &str, d: &EmbedData, _node: NodeId) -> JMap<(String, i32)> {
        let mut sources: JMap<(String, i32)> = JMap::new(self.opts.java_maps);
        for class_name in d.order.keys() {
            let Some((_, params)) = d.class2params.iter().find(|(c, _)| *c == class_name) else { continue };
            let mut params = params.clone();
            let line = params.get(LINE).and_then(|v| v.parse().ok()).unwrap_or(-1);
            let col = params.get(COLUMN).and_then(|v| v.parse().ok()).unwrap_or(-1);
            let path = {
                let f = params.get(FILE).unwrap_or("").to_string();
                if params.get(PATHSEP) == Some("true") { f.replace('/', "\\") } else { f }
            };
            let prefix = if package.is_empty() { String::new() } else { format!("{package}.") };
            let full = format!("{prefix}{class_name}");
            match self.transcode(p, &full, &mut params, line, col, true) {
                Transcoded::Ok { asset, code, extra } => {
                    // EmbedEvaluator.generateSource: the class, then each additional asset's.
                    let mut items = vec![(full.clone(), code)];
                    items.extend(extra.iter().map(|(a, c)| (a.class_name.clone(), c.clone())));
                    for (q, code) in items {
                        let (pkg, cls) = match q.rfind('.') {
                            Some(i) => (&q[..i], &q[i + 1..]),
                            None => ("", q.as_str()),
                        };
                        let file = format!("{}.as", q.replace('.', "/"));
                        let text = code.unwrap_or_default();
                        // QName(packageName, className).hashCode()
                        let h = if pkg.is_empty() { string_hash(cls) } else { string_hash(pkg) ^ string_hash(cls) };
                        sources.put(h, (q.clone(), h));
                        self.plugs[p].generated_src.push(GenSource { qname: q.clone(), file, text });
                    }
                    self.plugs[p].assets.extend(asset);
                    self.plugs[p].assets.extend(extra.into_iter().map(|(a, _)| a));
                }
                Transcoded::Failed => {
                    if let Some(src) = params.get(SOURCE) {
                        let src = src.to_string();
                        self.flex_error_at(&path, line, col, format!("Unable to transcode {src}."), false);
                    }
                }
            }
        }
        sources
    }

    /// `MovieTranscoder.purge`: strips AS2 actions from a symbol (once: the dictionary is
    /// cached and edited) and collects the names of placed instances into `embedProps`.
    fn movie_purge(&mut self, key: &str, id: u16, depth: u32) -> bool {
        if depth > 64 {
            return false;
        }
        let def = self.swf_dicts.get(key).and_then(|d| d.defs.get(&id)).cloned();
        let mut ret = false;
        match def {
            Some(SwfDef::Sprite { places, actions, .. }) => {
                let d = self.swf_dicts.get_mut(key).unwrap();
                if d.init_actions.remove(&id) {
                    ret = true;
                }
                if actions {
                    ret = true;
                }
                if let Some(SwfDef::Sprite { actions, places: ps, .. }) = d.defs.get_mut(&id) {
                    *actions = false;
                    for pl in ps.iter_mut() {
                        pl.clip_actions = false;
                    }
                }
                for pl in places {
                    if pl.clip_actions {
                        ret = true;
                    }
                    if let Some(c) = pl.character {
                        ret |= self.movie_purge(key, c, depth + 1);
                    }
                    if let Some(n) = pl.name {
                        self.embed_props.put(string_hash(&n), n);
                    }
                }
            }
            Some(SwfDef::Button { actions: true }) => {
                ret = true;
                if let Some(SwfDef::Button { actions }) = self.swf_dicts.get_mut(key).unwrap().defs.get_mut(&id) {
                    *actions = false;
                }
            }
            _ => {}
        }
        ret
    }

    /// `EmbedExtension.generate`: the class an asset is linked to must be public and extend the
    /// type its define tag needs. Warnings, reported against the unit's file.
    pub(super) fn embed_generate(&mut self, p: usize) {
        if self.plugs[p].assets.is_empty() {
            return;
        }
        // unit.getAssets() is a HashMap<String, AssetInfo>(4) keyed by class name.
        let mut order: JMap<String> = JMap::with_capacity(self.opts.java_maps, 4);
        for a in &self.plugs[p].assets {
            order.put(string_hash(&a.class_name), a.class_name.clone());
        }
        let report = match &self.plugs[p].source {
            PlugSource::File(f) => f.path.clone(),
            PlugSource::Generated { name, .. } => name.clone(),
            PlugSource::Timeline(t) => t.filename.clone(),
            PlugSource::Swc(_) => self.plugs[p].key.clone(),
        };
        for class_name in order.keys() {
            let Some(asset) = self.plugs[p].assets.iter().rev().find(|a| a.class_name == class_name).cloned() else { continue };
            let colon = match class_name.rfind('.') {
                Some(i) => format!("{}:{}", &class_name[..i], &class_name[i + 1..]),
                None => class_name.clone(),
            };
            let key = self.s.cx.intern(&colon);
            let Some(t) = self.s.cx.user_defined(key) else { continue };
            if !self.s.cx.td(t).resolved {
                continue;
            }
            let short = class_name.rsplit('.').next().unwrap_or(&class_name).to_string();
            let is_public = self
                .s
                .cx
                .td(t)
                .qname
                .as_ref()
                .and_then(|q| q.ns)
                .map(|ns| self.s.cx.o(ns).ns_kind() == crate::sema::world::NS_PUBLIC)
                .unwrap_or(true);
            if !is_public {
                self.flex_error_at(&report, -1, -1, format!("Class '{short}' must be public in order to use its associated asset."), true);
            }
            let (tag_name, required): (&str, &[&str]) = match asset.tag {
                "sprite" | "movieclip" | "text" | "swf" | "other" => ("DefineSprite", &["flash.display:Sprite"]),
                "bitmap" => ("DefineBits", &["flash.display:Bitmap", "flash.display:BitmapData"]),
                "sound" => ("DefineSound", &["flash.media:Sound"]),
                "font" => ("DefineFont", &["flash.text:Font"]),
                "button" => ("DefineButton", &["flash.display:SimpleButton"]),
                "binary" => ("DefineBinaryData", &["flash.utils:ByteArray"]),
                _ => continue,
            };
            let mut bases = Vec::new();
            let mut cur = self.s.cx.td(t).baseclass;
            while let Some(b) = cur {
                if let Some(q) = self.s.cx.td(b).qname.clone() {
                    bases.push(self.s.cx.qname_string(&q));
                }
                cur = self.s.cx.td(b).baseclass;
                if bases.len() > 256 {
                    break;
                }
            }
            if !required.iter().any(|r| bases.iter().any(|b| b == r)) {
                let readable = required.iter().map(|r| r.replace(':', ".")).collect::<Vec<_>>().join(" or ");
                self.flex_error_at(&report, -1, -1, format!("Class '{short}' does not extend the '{tag_name}' asset base class '{readable}'."), true);
            }
        }
    }

    /// `addGeneratedSources(start, end)`: generated classes become plugs, each an expression
    /// dependency of the plug that generated it.
    pub(super) fn add_generated_sources(&mut self, start: usize, end: usize) {
        for i in start..end {
            let p = self.order[i];
            if self.plugs[p].generated.is_empty() {
                continue;
            }
            let keys = self.plugs[p].generated.keys();
            self.plugs[p].generated = JMap::new(self.opts.java_maps);
            let srcs = std::mem::take(&mut self.plugs[p].generated_src);
            for (qname, _) in keys {
                let Some(g) = srcs.iter().find(|g| g.qname == qname) else { continue };
                let np = self.new_plug(&qname, g.file.clone(), PlugSource::Generated { name: g.file.clone(), text: g.text.clone().into_bytes() });
                self.order.push(np);
                self.inheritance.add_vertex(np);
                let w = self.fresh_weight();
                self.add_dependency(p, np, Dep::E, w);
            }
        }
    }
}

fn fold(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut out: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    let j = out.join("/");
    if abs { format!("/{j}") } else { j }
}
