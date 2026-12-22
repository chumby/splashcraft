//! Fonts for drawing text: a database of font faces, looked up by the names XFL uses.
//!
//! FLAs do not contain glyph outlines. Text names a font (`face`, usually the PostScript name such
//! as `ArialMT` or `MyriadPro-Bold`, sometimes a family name such as `Georgia` or `Segoe UI Bold`),
//! and legacy 5.5 takes the outlines from the machine's fonts. The caller adds font files as bytes
//! (system fonts on the desktop; uploaded or bundled fonts on the web).
//!
//! Accepted files: TrueType/OpenType (`.ttf`, `.otf`), collections (`.ttc`), and Mac
//! `.dfont` files and raw resource forks (`.rsrc`; the same layout), holding `sfnt` resources.
//!
//! A machine can have hundreds of megabytes of fonts, so files can be added lazily
//! ([`FontDb::add_lazy`]): they are read once to index their names, then their bytes are
//! dropped and loaded again the first time text uses them.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock};

/// Reads a font file's bytes again (for lazily added files).
pub type Loader = Arc<dyn Fn() -> Option<Vec<u8>> + Send + Sync>;

/// A font file: its `sfnt` blobs (one, or several for a `.dfont`), loaded on demand.
struct FontFile {
    sfnts: OnceLock<Option<Vec<Vec<u8>>>>,
    loader: Option<Loader>,
}

impl fmt::Debug for FontFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontFile")
            .field("loaded", &self.sfnts.get().is_some())
            .finish()
    }
}

impl FontFile {
    fn sfnts(&self) -> Option<&Vec<Vec<u8>>> {
        self.sfnts
            .get_or_init(|| self.loader.as_ref().and_then(|l| l()).map(split_sfnts))
            .as_ref()
    }
}

/// The `sfnt` blobs in a font file: a `.dfont`'s resources, or the file itself.
fn split_sfnts(bytes: Vec<u8>) -> Vec<Vec<u8>> {
    if bytes.get(..4) == Some(&[0, 0, 1, 0])
        && let Some(v) = dfont_sfnts(&bytes)
    {
        return v;
    }
    vec![bytes]
}

/// One font face inside a file.
#[derive(Debug, Clone)]
pub struct FaceInfo {
    file: Arc<FontFile>,
    /// Which `sfnt` of the file (a `.dfont` holds several).
    sfnt: usize,
    /// Face index within a collection.
    pub index: u32,
    pub postscript: String,
    /// Typographic family (name ID 16, else 1), such as `Myriad Pro`.
    pub family: String,
    /// Legacy family (name ID 1), such as `Myriad Pro Semibold`: what legacy 5.5 reports.
    pub legacy_family: String,
    /// Full name as the Mac name record has it (name ID 4, platform 1), such as
    /// `Myriad Pro Bold`; else the full name.
    pub mac_full: String,
    /// The family's name in the font's own language (Japanese, Chinese or Korean), when it
    /// has one: what a font menu shows with Show font names in English off.
    pub local_family: Option<String>,
    /// The language of its name records other than English, as an index into
    /// [`SAMPLES`] (1 Japanese, 2 Traditional Chinese, 3 Simplified Chinese, 4 Korean).
    pub local_script: Option<usize>,
    /// Typographic subfamily, such as `Bold Italic`.
    pub style: String,
    pub bold: bool,
    pub italic: bool,
}

/// The styles text asks for that its face lacks, drawn from the face as legacy 5.5 does: italic
/// leans by 0.15 of the height, then bold stretches the glyph across by 1.1. Advances stay the
/// face's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Faux {
    pub bold: bool,
    pub italic: bool,
}

impl Faux {
    /// [`ttf_parser::Face::outline_glyph`] with these styles.
    pub fn outline(
        self,
        face: &ttf_parser::Face<'_>,
        glyph: ttf_parser::GlyphId,
        out: &mut dyn ttf_parser::OutlineBuilder,
    ) {
        struct Pen<'a>(&'a mut dyn ttf_parser::OutlineBuilder, f32, f32);
        impl Pen<'_> {
            fn x(&self, x: f32, y: f32) -> f32 {
                (x + y * self.1) * self.2
            }
        }
        impl ttf_parser::OutlineBuilder for Pen<'_> {
            fn move_to(&mut self, x: f32, y: f32) {
                self.0.move_to(self.x(x, y), y);
            }
            fn line_to(&mut self, x: f32, y: f32) {
                self.0.line_to(self.x(x, y), y);
            }
            fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
                self.0.quad_to(self.x(x1, y1), y1, self.x(x, y), y);
            }
            fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
                let (a, b, c) = (self.x(x1, y1), self.x(x2, y2), self.x(x, y));
                self.0.curve_to(a, y1, b, y2, c, y);
            }
            fn close(&mut self) {
                self.0.close();
            }
        }
        // 16.16 fixed point, as legacy 5.5's numbers round.
        let lean = if self.italic { 9830.0 / 65536.0 } else { 0.0 };
        let wide = if self.bold { 72089.0 / 65536.0 } else { 1.0 };
        face.outline_glyph(glyph, &mut Pen(out, lean, wide));
    }
}

impl FaceInfo {
    /// Whether the face is bold and italic: its flags, else its style or PostScript name
    /// (Times in `Times.dfont` doesn't flag Times-BoldItalic as bold).
    pub fn bold_italic(&self) -> (bool, bool) {
        let s = format!("{} {}", self.style, self.postscript).to_lowercase();
        (
            self.bold || s.contains("bold"),
            self.italic || s.contains("italic") || s.contains("oblique"),
        )
    }

    /// What text asking for `bold` and `italic` has to fake with this face.
    pub fn faux(&self, bold: bool, italic: bool) -> Faux {
        let (b, i) = self.bold_italic();
        Faux {
            bold: bold && !b,
            italic: italic && !i,
        }
    }

    /// The `sfnt` holding the face (load it with [`FaceInfo::index`]), loading the file
    /// first if it was added lazily.
    pub fn data(&self) -> Option<&[u8]> {
        self.file.sfnts()?.get(self.sfnt).map(Vec::as_slice)
    }

    /// The parsed face, loading the file first if it was added lazily.
    pub fn face(&self) -> Option<ttf_parser::Face<'_>> {
        let data = self.file.sfnts()?.get(self.sfnt)?;
        ttf_parser::Face::parse(data, self.index).ok()
    }
}

/// Fonts by name.
#[derive(Debug, Default, Clone)]
pub struct FontDb {
    faces: Vec<FaceInfo>,
    /// Normalized names (PostScript, family + style, full name) to face indices.
    names: HashMap<String, usize>,
    /// Families named by Mac suitcases (`FOND` resources in `.dfont`/`.rsrc` files),
    /// normalized: the style-linked families of a classic Mac font menu.
    suitcase_families: std::collections::HashSet<String>,
}

/// Lower case without spaces, hyphens or underscores: `Segoe UI Bold` and `SegoeUI-Bold`
/// meet.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn name_of(face: &ttf_parser::Face<'_>, id: u16) -> Option<String> {
    let names = face.names();
    // English first (Windows US English, Mac English, Unicode), then any record that
    // decodes: some Mac fonts list other languages' style names first.
    let english = |n: &ttf_parser::name::Name<'_>| match n.platform_id {
        ttf_parser::PlatformId::Windows => n.language_id == 0x0409,
        ttf_parser::PlatformId::Macintosh => n.language_id == 0,
        ttf_parser::PlatformId::Unicode => true,
        _ => false,
    };
    names
        .into_iter()
        .filter(|n| n.name_id == id && english(n))
        .find_map(|n| n.to_string())
        .or_else(|| {
            names
                .into_iter()
                .filter(|n| n.name_id == id)
                .find_map(|n| n.to_string())
        })
        .or_else(|| {
            // Mac Roman records: ASCII is enough for font names.
            names
                .into_iter()
                .find(|n| n.name_id == id && english(n))
                .or_else(|| names.into_iter().find(|n| n.name_id == id))
                .map(|n| n.name.iter().map(|&b| b as char).collect())
        })
}

/// The script of a face's Japanese, Chinese or Korean name records (see
/// [`FaceInfo::local_script`]).
fn local_script(face: &ttf_parser::Face<'_>) -> Option<usize> {
    face.names().into_iter().find_map(|n| match n.platform_id {
        ttf_parser::PlatformId::Windows => match n.language_id {
            0x0411 => Some(1),
            0x0404 | 0x0C04 => Some(2),
            0x0804 | 0x1004 => Some(3),
            0x0412 => Some(4),
            _ => None,
        },
        ttf_parser::PlatformId::Macintosh => match n.language_id {
            11 => Some(1),
            19 => Some(2),
            33 => Some(3),
            23 => Some(4),
            _ => None,
        },
        _ => None,
    })
}

/// Name `id` in a Japanese, Chinese or Korean record (Windows or Unicode-encoded Mac
/// records; others don't decode).
fn local_name(face: &ttf_parser::Face<'_>, id: u16) -> Option<String> {
    face.names()
        .into_iter()
        .filter(|n| n.name_id == id)
        .filter(|n| match n.platform_id {
            ttf_parser::PlatformId::Windows => {
                matches!(
                    n.language_id,
                    0x0411 | 0x0412 | 0x0404 | 0x0804 | 0x0C04 | 0x1004
                )
            }
            ttf_parser::PlatformId::Macintosh => matches!(n.language_id, 11 | 19 | 23 | 33),
            _ => false,
        })
        .find_map(|n| n.to_string())
}

impl FontDb {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.faces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Adds every face in a font file, keeping its bytes. Returns how many were added; files
    /// that are not fonts add none.
    pub fn add(&mut self, bytes: Vec<u8>) -> usize {
        self.note_suitcase(&bytes);
        let sfnts = split_sfnts(bytes);
        let file = Arc::new(FontFile {
            sfnts: OnceLock::new(),
            loader: None,
        });
        let n = self.index(&file, &sfnts);
        let _ = file.sfnts.set(Some(sfnts));
        n
    }

    /// Adds every face in a font file, indexing `bytes` now and keeping only `loader`, which
    /// reads the file again when one of its faces is first drawn.
    pub fn add_lazy(&mut self, bytes: Vec<u8>, loader: Loader) -> usize {
        self.note_suitcase(&bytes);
        let sfnts = split_sfnts(bytes);
        let file = Arc::new(FontFile {
            sfnts: OnceLock::new(),
            loader: Some(loader),
        });
        self.index(&file, &sfnts)
    }

    fn note_suitcase(&mut self, bytes: &[u8]) {
        if bytes.get(..4) == Some(&[0, 0, 1, 0]) {
            for name in fond_names(bytes).unwrap_or_default() {
                self.suitcase_families.insert(norm(&name));
            }
        }
    }

    /// Whether any Mac suitcase has been added (the fonts are a Mac's).
    pub fn has_suitcases(&self) -> bool {
        !self.suitcase_families.is_empty()
    }

    /// Whether `face` belongs to a family a Mac suitcase names (style-linked: legacy 5.5 on a Mac
    /// shows it as the family with bold and italic as styles).
    pub fn in_suitcase(&self, face: &FaceInfo) -> bool {
        self.suitcase_families.contains(&norm(&face.legacy_family))
    }

    fn index(&mut self, file: &Arc<FontFile>, sfnts: &[Vec<u8>]) -> usize {
        let mut added = 0;
        for (sfnt, data) in sfnts.iter().enumerate() {
            added += self.index_sfnt(file, sfnt, data);
        }
        added
    }

    fn index_sfnt(&mut self, file: &Arc<FontFile>, sfnt: usize, data: &[u8]) -> usize {
        let count = ttf_parser::fonts_in_collection(data).unwrap_or(1);
        let mut added = 0;
        for index in 0..count {
            let Ok(face) = ttf_parser::Face::parse(data, index) else {
                continue;
            };
            use ttf_parser::name_id;
            let family = name_of(&face, name_id::TYPOGRAPHIC_FAMILY)
                .or_else(|| name_of(&face, name_id::FAMILY))
                .unwrap_or_default();
            let style = name_of(&face, name_id::TYPOGRAPHIC_SUBFAMILY)
                .or_else(|| name_of(&face, name_id::SUBFAMILY))
                .unwrap_or_default();
            let postscript = name_of(&face, name_id::POST_SCRIPT_NAME).unwrap_or_default();
            let full = name_of(&face, name_id::FULL_NAME).unwrap_or_default();
            let legacy_family = name_of(&face, name_id::FAMILY).unwrap_or_default();
            let local_family = local_name(&face, name_id::TYPOGRAPHIC_FAMILY)
                .or_else(|| local_name(&face, name_id::FAMILY))
                .filter(|n| *n != family);
            let local_script = local_script(&face);
            let mac_full = face
                .names()
                .into_iter()
                .find(|n| {
                    n.name_id == name_id::FULL_NAME
                        && n.platform_id == ttf_parser::PlatformId::Macintosh
                })
                .map(|n| n.name.iter().map(|&b| b as char).collect())
                .unwrap_or_else(|| full.clone());
            // The legacy subfamily (Regular, Bold, Italic, Bold Italic) too: old Mac faces such as
            // Times-Bold leave the OS/2 bold bit clear.
            let sub = name_of(&face, name_id::SUBFAMILY).unwrap_or_default();
            let words: Vec<&str> = sub.split_whitespace().collect();
            let info = FaceInfo {
                file: Arc::clone(file),
                sfnt,
                index,
                bold: face.is_bold() || words.contains(&"Bold"),
                italic: face.is_italic() || words.contains(&"Italic") || words.contains(&"Oblique"),
                postscript,
                family,
                legacy_family: legacy_family.clone(),
                mac_full,
                local_family,
                local_script,
                style,
            };
            let i = self.faces.len();
            let regular = matches!(
                norm(&info.style).as_str(),
                "regular" | "roman" | "normal" | ""
            );
            let mut keys = vec![
                norm(&info.postscript),
                norm(&full),
                norm(&format!("{} {}", info.family, info.style)),
            ];
            if regular {
                keys.push(norm(&info.family));
                keys.push(norm(&legacy_family));
                if let Some(l) = &info.local_family {
                    keys.push(norm(l));
                }
            }
            for k in keys.into_iter().filter(|k| !k.is_empty()) {
                // The first face added under a name keeps it.
                self.names.entry(k).or_insert(i);
            }
            self.faces.push(info);
            added += 1;
        }
        added
    }

    /// Whether a text's face is a device font: published by that name, without glyphs.
    pub fn is_device_face(name: &str) -> bool {
        matches!(
            name,
            "_sans" | "_serif" | "_typewriter" | "_ゴシック" | "_等幅" | "_明朝"
        )
    }

    /// The face for an XFL `face` name, with `bold`/`italic` from the text attributes (legacy 5.5's
    /// faux styles pick the family's bold or italic face when there is one).
    /// Device fonts (`_sans`, `_serif`, `_typewriter` and the Japanese `_ゴシック`, `_等幅`,
    /// `_明朝`) map to common system faces.
    pub fn find(&self, name: &str, bold: bool, italic: bool) -> Option<&FaceInfo> {
        // A font symbol's name with a `*` ("Fnt*"): its font (see [`set_font_symbols`]).
        if let Some(f) = font_symbol(name) {
            return self.find(&f, bold, italic);
        }
        let style = match (bold, italic) {
            (false, false) => "",
            (true, false) => "bold",
            (false, true) => "italic",
            (true, true) => "bolditalic",
        };
        let device: &[&str] = match name {
            "_sans" => &["Helvetica", "Arial", "Liberation Sans", "DejaVu Sans"],
            "_serif" => &[
                "Times",
                "Times New Roman",
                "Liberation Serif",
                "DejaVu Serif",
            ],
            "_typewriter" => &[
                "Courier",
                "Courier New",
                "Liberation Mono",
                "DejaVu Sans Mono",
            ],
            // Japanese device fonts: Gothic, monospace, Mincho.
            "_ゴシック" => &[
                "Hiragino Kaku Gothic Pro",
                "MS PGothic",
                "Noto Sans CJK JP",
                "Droid Sans Fallback",
            ],
            "_等幅" => &[
                "Osaka-Mono",
                "MS Gothic",
                "Noto Sans Mono CJK JP",
                "Noto Sans CJK JP",
            ],
            "_明朝" => &[
                "Hiragino Mincho Pro",
                "MS PMincho",
                "Noto Serif CJK JP",
                "Noto Sans CJK JP",
            ],
            _ => &[],
        };
        let candidates: Vec<&str> = if device.is_empty() {
            vec![name]
        } else {
            device.to_vec()
        };
        for c in candidates {
            let base = norm(c);
            if !style.is_empty()
                && let Some(&i) = self.names.get(&format!("{base}{style}"))
            {
                return self.faces.get(i);
            }
            if let Some(&i) = self.names.get(&base) {
                return self.faces.get(i);
            }
        }
        None
    }

    /// Font family names, sorted (for a font menu).
    pub fn families(&self) -> Vec<String> {
        let mut v: Vec<String> = self.faces.iter().map(|f| f.family.clone()).collect();
        v.sort_by_key(|f| f.to_lowercase());
        v.dedup();
        v
    }

    /// The faces' legacy family names (name ID 1), sorted, each once: the installed fonts a
    /// component's Font Name parameter menu lists (`Arial`, `Arial Black`, `Arial Narrow`, … with
    /// no `Arial Bold`).
    pub fn legacy_families(&self) -> Vec<String> {
        let mut v: Vec<String> = self.faces.iter().map(|f| f.legacy_family.clone()).collect();
        v.sort_by_key(|f| f.to_lowercase());
        v.dedup();
        v
    }

    /// A family's name as a font menu shows it: in its own language unless `english`.
    pub fn menu_family(&self, family: &str, english: bool) -> String {
        if english {
            return family.to_owned();
        }
        self.faces
            .iter()
            .filter(|f| f.family == family)
            .find_map(|f| f.local_family.clone())
            .unwrap_or_else(|| family.to_owned())
    }

    /// The faces of a family (its styles).
    pub fn styles(&self, family: &str) -> Vec<&FaceInfo> {
        let mut v: Vec<&FaceInfo> = self.faces.iter().filter(|f| f.family == family).collect();
        v.sort_by_key(|f| (f.bold, f.italic, f.style.clone()));
        v.dedup_by(|a, b| a.postscript == b.postscript);
        v
    }

    /// A last-resort face when the named one is missing.
    pub fn fallback(&self) -> Option<&FaceInfo> {
        self.find("_sans", false, false).or(self.faces.first())
    }

    /// The face for missing font `name`: Edit ▸ Font Mapping's substitute for it (that
    /// family's face of the style it maps to, else of the text's style), else
    /// [`FontDb::fallback`].
    pub fn substitute(&self, name: &str, bold: bool, italic: bool) -> Option<&FaceInfo> {
        self.substitute_or(name, bold, italic, default_substitute())
    }

    /// [`FontDb::substitute`] with `default` the substitute when nothing maps `name`
    /// (Preferences ▸ Text ▸ Font mapping default, the "System Default Font").
    pub fn substitute_or(
        &self,
        name: &str,
        bold: bool,
        italic: bool,
        default: (String, Option<String>),
    ) -> Option<&FaceInfo> {
        let mapped = font_mapping(name).or(Some(default));
        mapped
            .and_then(|(family, style)| {
                let (b, i) = match style.as_deref() {
                    Some(st) => {
                        let l = st.to_lowercase();
                        (
                            l.contains("bold"),
                            l.contains("italic") || l.contains("oblique"),
                        )
                    }
                    None => (bold, italic),
                };
                self.find(&family, b, i)
                    .or_else(|| self.find(&family, false, false))
                    .or_else(|| self.styles(&family).into_iter().next())
            })
            .or_else(|| self.fallback())
    }
}

/// The names of a resource fork's `FOND` resources (font family names).
fn fond_names(b: &[u8]) -> Option<Vec<String>> {
    let be32 = |o: usize| Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize);
    let be16 = |o: usize| Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize);
    let map_off = be32(4)?;
    let type_list = map_off + be16(map_off + 24)?;
    let name_list = map_off + be16(map_off + 26)?;
    let types = be16(type_list)? + 1;
    let mut out = Vec::new();
    for t in 0..types {
        let e = type_list + 2 + t * 8;
        if b.get(e..e + 4)? != b"FOND" {
            continue;
        }
        let count = be16(e + 4)? + 1;
        let refs = type_list + be16(e + 6)?;
        for r in 0..count {
            let name = be16(refs + r * 12 + 2)?;
            if name == 0xFFFF {
                continue;
            }
            let at = name_list + name;
            let len = usize::from(*b.get(at)?);
            // Mac Roman; ASCII is enough for family names.
            out.push(
                b.get(at + 1..at + 1 + len)?
                    .iter()
                    .map(|&c| c as char)
                    .collect(),
            );
        }
    }
    Some(out)
}

/// The `sfnt` resources of a `.dfont` (a resource fork in a data fork).
fn dfont_sfnts(b: &[u8]) -> Option<Vec<Vec<u8>>> {
    let be32 = |o: usize| Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize);
    let be16 = |o: usize| Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize);
    let data_off = be32(0)?;
    let map_off = be32(4)?;
    let type_list = map_off + be16(map_off + 24)?;
    let types = be16(type_list)? + 1;
    let mut out = Vec::new();
    for t in 0..types {
        let e = type_list + 2 + t * 8;
        if b.get(e..e + 4)? != b"sfnt" {
            continue;
        }
        let count = be16(e + 4)? + 1;
        let refs = type_list + be16(e + 6)?;
        for r in 0..count {
            let entry = refs + r * 12;
            // 3-byte offset into the resource data, after a 1-byte attributes field.
            let off = be32(entry + 4)? & 0x00FF_FFFF;
            let start = data_off + off;
            let len = be32(start)?;
            out.push(b.get(start + 4..start + 4 + len)?.to_vec());
        }
    }
    Some(out)
}

/// Edit ▸ Font Mapping's table: a missing font's name → the family (and style) drawn and
/// published in its place.
static FONT_MAPPING: std::sync::RwLock<
    std::collections::BTreeMap<String, (String, Option<String>)>,
> = std::sync::RwLock::new(std::collections::BTreeMap::new());

thread_local! {
    static FONT_SYMBOLS: std::cell::RefCell<std::collections::HashMap<String, String>> =
        Default::default();
}

/// The font symbols of the document being drawn or published on this thread: text whose face is a
/// symbol's name with a `*` ("Fnt*", as legacy 5.5 saves it) uses the symbol's font. Returns the
/// table it replaces.
pub fn set_font_symbols(
    map: std::collections::HashMap<String, String>,
) -> std::collections::HashMap<String, String> {
    FONT_SYMBOLS.with(|m| std::mem::replace(&mut *m.borrow_mut(), map))
}

/// A document's font symbols for [`set_font_symbols`]: `"<name>*"` to the symbol's font.
pub fn font_symbols_of(doc: &ide_model::Document) -> std::collections::HashMap<String, String> {
    doc.dom
        .fonts
        .iter()
        .flat_map(|l| l.iter())
        .filter_map(|f| Some((format!("{}*", f.name.as_deref()?), f.font.clone()?)))
        .collect()
}

/// The font of the font symbol named `name` (with its `*`), if it is one.
pub fn font_symbol(name: &str) -> Option<String> {
    if !name.ends_with('*') {
        return None;
    }
    FONT_SYMBOLS.with(|m| m.borrow().get(name).cloned())
}

/// Sets the Font Mapping table.
pub fn set_font_mapping(m: std::collections::BTreeMap<String, (String, Option<String>)>) {
    if let Ok(mut t) = FONT_MAPPING.write() {
        *t = m;
    }
}

/// Preferences ▸ Text ▸ Font mapping default: the family (and style) missing fonts nothing maps are
/// drawn and published with (`None`: `_sans`, legacy 5.5's default).
static DEFAULT_SUBSTITUTE: std::sync::RwLock<Option<(String, Option<String>)>> =
    std::sync::RwLock::new(None);

/// Sets Font mapping default.
pub fn set_default_substitute(family: &str, style: Option<String>) {
    if let Ok(mut t) = DEFAULT_SUBSTITUTE.write() {
        *t = Some((family.to_owned(), style));
    }
}

/// Font mapping default: (family, style).
pub fn default_substitute() -> (String, Option<String>) {
    DEFAULT_SUBSTITUTE
        .read()
        .ok()
        .and_then(|t| t.clone())
        .unwrap_or_else(|| ("_sans".to_owned(), None))
}

/// A missing font's substitute (family, style), if Font Mapping has one.
pub fn font_mapping(name: &str) -> Option<(String, Option<String>)> {
    FONT_MAPPING.read().ok()?.get(name).cloned()
}

/// The font menus' preview samples (legacy 5.5): "Sample", or for a font without Latin letters a
/// sample in its own script (Japanese, Traditional and Simplified Chinese, Korean, Arabic, Hebrew),
/// in that order.
pub const SAMPLES: [&str; 7] = [
    "Sample",
    "文字もじモジ",
    "字體樣式",
    "字体样式",
    "서체견본",
    "عينة",
    "דוגמה",
];

/// The sample a font menu previews `face` with: its own script's when it has Japanese, Chinese or
/// Korean names (legacy 5.5 shows Hiragino with Japanese, Latin letters and all), else the first of
/// [`SAMPLES`] it has every character of (else "Sample", as a symbol font draws its own shapes for
/// it).
pub fn sample_text(face: &FaceInfo) -> &'static str {
    let Some(f) = face.face() else {
        return SAMPLES[0];
    };
    let has = |s: &&str| s.chars().all(|c| f.glyph_index(c).is_some());
    mac_script(&f)
        .or(face.local_script)
        .map(|i| SAMPLES[i])
        .filter(|s| has(s))
        .or_else(|| {
            // A Latin font that covers Arabic or Hebrew besides Greek and Cyrillic (Tahoma,
            // Lucida Grande, Microsoft Sans Serif) stays with the Latin fonts.
            let wide = f.glyph_index('λ').is_some() || f.glyph_index('Д').is_some();
            SCRIPT_ORDER
                .iter()
                .filter(|&&i| !(wide && (i == 5 || i == 6)))
                .map(|&i| SAMPLES[i])
                .find(|s| has(s))
        })
        .unwrap_or(SAMPLES[0])
}

/// The scripts a font covering several is listed under first: Korean, Arabic, Hebrew, then Japanese
/// and Chinese (Arial Unicode MS is listed with the Korean fonts, Adobe Arabic and Adobe Hebrew,
/// Latin letters and all, with the Arabic and Hebrew ones), Latin last.
const SCRIPT_ORDER: [usize; 7] = [4, 5, 6, 1, 2, 3, 0];

/// The script the face's Macintosh `cmap` subtable is encoded for, as an index into
/// [`SAMPLES`] (Adobe Ming Std's is Traditional Chinese though it has no Chinese names).
fn mac_script(face: &ttf_parser::Face<'_>) -> Option<usize> {
    face.tables().cmap?.subtables.into_iter().find_map(|t| {
        if t.platform_id != ttf_parser::PlatformId::Macintosh {
            return None;
        }
        match t.encoding_id {
            1 => Some(1),
            2 => Some(2),
            25 => Some(3),
            3 => Some(4),
            4 => Some(5),
            5 => Some(6),
            _ => None,
        }
    })
}

/// The kind of font a font menu's icon shows (legacy 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    /// The "Tt" icon.
    TrueType,
    /// The "O" icon: CFF outlines, or TrueType outlines with a digital signature (`DSIG`), as
    /// the Mac decides (Arial, Bauhaus 93 and Bell MT with `DSIG` show it, Andale Mono and
    /// Arial Black without show "Tt", whatever their OpenType layout tables).
    OpenType,
}

/// The icon a font menu shows by `face`.
pub fn font_kind(face: &FaceInfo) -> FontKind {
    let Some(f) = face.face() else {
        return FontKind::TrueType;
    };
    let raw = f.raw_face();
    let has = |t: &[u8; 4]| raw.table(ttf_parser::Tag::from_bytes(t)).is_some();
    if has(b"CFF ") || has(b"CFF2") || has(b"DSIG") {
        FontKind::OpenType
    } else {
        FontKind::TrueType
    }
}

/// The font menu section `face` is listed in: the index in [`SAMPLES`] of its sample (Latin,
/// Japanese, Traditional and Simplified Chinese, Korean, Arabic, Hebrew), the order of legacy 5.5's
/// sections.
pub fn script_group(face: &FaceInfo) -> usize {
    let s = sample_text(face);
    SAMPLES.iter().position(|x| *x == s).unwrap_or(0)
}

/// `text` drawn with `face`, `px` pixels to the em, as an alpha mask: (width, height,
/// one byte a pixel). Right-to-left samples are drawn right to left. `None` when the face
/// can't be read or draws nothing.
pub fn sample_image(face: &FaceInfo, text: &str, px: f32) -> Option<(u32, u32, Vec<u8>)> {
    use tiny_skia as sk;
    struct Pen<'a> {
        b: &'a mut sk::PathBuilder,
        x: f32,
        y: f32,
        k: f32,
    }
    impl ttf_parser::OutlineBuilder for Pen<'_> {
        fn move_to(&mut self, x: f32, y: f32) {
            self.b.move_to(self.x + x * self.k, self.y - y * self.k);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.b.line_to(self.x + x * self.k, self.y - y * self.k);
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            let k = self.k;
            self.b.quad_to(
                self.x + x1 * k,
                self.y - y1 * k,
                self.x + x * k,
                self.y - y * k,
            );
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            let k = self.k;
            self.b.cubic_to(
                self.x + x1 * k,
                self.y - y1 * k,
                self.x + x2 * k,
                self.y - y2 * k,
                self.x + x * k,
                self.y - y * k,
            );
        }
        fn close(&mut self) {
            self.b.close();
        }
    }
    let f = face.face()?;
    let k = px / f32::from(f.units_per_em());
    let ascent = f32::from(f.ascender()) * k;
    let descent = -f32::from(f.descender()) * k;
    let rtl = text.chars().any(|c| matches!(c, '\u{0590}'..='\u{08FF}'));
    let chars: Vec<char> = if rtl {
        text.chars().rev().collect()
    } else {
        text.chars().collect()
    };
    let mut b = sk::PathBuilder::new();
    let mut x = 1.0f32;
    let y = ascent.ceil() + 1.0;
    for c in chars {
        let Some(g) = f.glyph_index(c) else { continue };
        let mut pen = Pen { b: &mut b, x, y, k };
        f.outline_glyph(g, &mut pen);
        x += f32::from(f.glyph_hor_advance(g).unwrap_or(0)) * k;
    }
    let path = b.finish()?;
    let w = (x.ceil() as u32 + 2).max(1);
    let h = ((ascent + descent).ceil() as u32 + 3).max(1);
    let mut mask = sk::Mask::new(w, h)?;
    mask.fill_path(
        &path,
        sk::FillRule::Winding,
        true,
        sk::Transform::identity(),
    );
    Some((w, h, mask.data().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_normalize() {
        assert_eq!(norm("Segoe UI Bold"), norm("SegoeUI-Bold"));
        assert_eq!(norm("Myriad_Pro"), "myriadpro");
    }

    #[test]
    fn not_a_font() {
        let mut db = FontDb::new();
        assert_eq!(db.add(b"hello".to_vec()), 0);
        assert!(db.find("_sans", false, false).is_none());
    }
}
