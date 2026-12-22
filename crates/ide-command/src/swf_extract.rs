//! A SWF's parts as files (Window ▸ SWF Contents, `splashcraft-cli extract`): bitmaps (the JPEG as
//! stored, else PNG), sounds (MP3 as stored, else decoded to WAV) and each timeline's stream
//! sound, shapes, morph shapes (start and end), sprites (frame 1), buttons (each state) and
//! static text as SVG, embedded fonts as TrueType (OpenType for DefineFont4), text fields'
//! text, embedded video as FLV, and binary data. The main timeline's frames and the scripts
//! are written by the callers (offscreen player, `ide-asm`).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use crate::swf_import::{self as si, Placed, Rec, Seg, ShapeSrc};
use crate::ttf_write;

/// What a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Bitmap,
    Sound,
    /// A timeline's stream sound: the main timeline's (id 0) or a sprite's.
    StreamSound,
    Shape,
    Morph,
    Sprite,
    Button,
    Font,
    Text,
    EditText,
    Video,
    BinaryData,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Bitmap,
        Kind::Sound,
        Kind::StreamSound,
        Kind::Shape,
        Kind::Morph,
        Kind::Sprite,
        Kind::Button,
        Kind::Font,
        Kind::Text,
        Kind::EditText,
        Kind::Video,
        Kind::BinaryData,
    ];

    /// The folder its files go in.
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Bitmap => "images",
            Kind::Sound | Kind::StreamSound => "sounds",
            Kind::Shape => "shapes",
            Kind::Morph => "morphs",
            Kind::Sprite => "sprites",
            Kind::Button => "buttons",
            Kind::Font => "fonts",
            Kind::Text | Kind::EditText => "texts",
            Kind::Video => "videos",
            Kind::BinaryData => "binary",
        }
    }

    /// Its heading in a list.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Bitmap => "Bitmaps",
            Kind::Sound => "Sounds",
            Kind::StreamSound => "Stream sounds",
            Kind::Shape => "Shapes",
            Kind::Morph => "Morph shapes",
            Kind::Sprite => "Sprites",
            Kind::Button => "Buttons",
            Kind::Font => "Fonts",
            Kind::Text => "Static text",
            Kind::EditText => "Text fields",
            Kind::Video => "Videos",
            Kind::BinaryData => "Binary data",
        }
    }

    /// Its word in file names and in JSFL (`image`, `sound`, `stream`, `shape` …).
    pub fn word(self) -> &'static str {
        match self {
            Kind::Bitmap => "image",
            Kind::Sound => "sound",
            Kind::StreamSound => "stream",
            Kind::Shape => "shape",
            Kind::Morph => "morph",
            Kind::Sprite => "sprite",
            Kind::Button => "button",
            Kind::Font => "font",
            Kind::Text => "text",
            Kind::EditText => "field",
            Kind::Video => "video",
            Kind::BinaryData => "data",
        }
    }
}

/// One part.
#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    /// Its character id (a stream sound: its sprite's, 0 for the main timeline).
    pub id: u16,
    /// Its linkage or class name.
    pub name: Option<String>,
    /// A line about it (size, format, length).
    pub info: String,
}

impl Item {
    /// Its name in a list: `Shape 12 (Logo)`.
    pub fn title(&self) -> String {
        let base = match self.kind {
            Kind::StreamSound if self.id == 0 => "Main timeline".to_string(),
            Kind::StreamSound => format!("Sprite {}", self.id),
            k => {
                let w = k.word();
                format!("{}{} {}", w[..1].to_uppercase(), &w[1..], self.id)
            }
        };
        match &self.name {
            Some(n) => format!("{base} ({n})"),
            None => base,
        }
    }

    /// Its file name without the extension.
    fn stem(&self) -> String {
        let mut s = match self.kind {
            Kind::StreamSound if self.id == 0 => "stream_main".to_string(),
            Kind::StreamSound => format!("stream_sprite_{}", self.id),
            k => format!("{}_{}", k.word(), self.id),
        };
        if let Some(n) = &self.name {
            let clean: String = n
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || "-_.".contains(c) {
                        c
                    } else {
                        '_'
                    }
                })
                .take(80)
                .collect();
            s.push('_');
            s.push_str(&clean);
        }
        s
    }
}

/// Frame numbers from `all` or a list like `1,5-9` (those past the last frame left out).
pub fn frame_list(s: &str, total: u16) -> Result<Vec<u16>, String> {
    if s.trim().eq_ignore_ascii_case("all") {
        return Ok((1..=total.max(1)).collect());
    }
    let mut out = Vec::new();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let n = |t: &str| {
            t.trim()
                .parse::<u16>()
                .ok()
                .filter(|&v| v >= 1)
                .ok_or(format!("'{t}' isn't a frame number"))
        };
        match part.split_once('-') {
            Some((a, b)) => out.extend(n(a)?..=n(b)?),
            None => out.push(n(part)?),
        }
    }
    out.retain(|&f| f <= total.max(1));
    out.dedup();
    Ok(out)
}

/// A part to look at.
#[derive(Clone, Debug)]
pub enum Preview {
    /// Straight RGBA.
    Image(u32, u32, Vec<u8>),
    Svg(String),
    /// Rate, channels, interleaved samples.
    Sound(u32, u16, Vec<i16>),
    Text(String),
}

/// Where exported files go: each one's path under the folder, and its bytes.
pub type Sink<'a> = &'a mut dyn FnMut(&str, Vec<u8>) -> Result<(), String>;

/// A SWF read for its parts.
#[allow(missing_debug_implementations)]
pub struct Contents {
    buf: swf::SwfBuf,
    pub version: u8,
    /// The stage (pixels).
    pub width: f64,
    pub height: f64,
    pub frame_rate: f64,
    pub frames: u16,
    pub as3: bool,
    pub background: Option<[u8; 3]>,
    pub items: Vec<Item>,
}

// ---------------------------------------------------------------------------------------
// Reading.

/// A font's glyphs as a text and the SVGs draw them.
struct FontDef<'a> {
    name: String,
    bold: bool,
    italic: bool,
    /// Glyph units to the em (1024, or 20480 for DefineFont3).
    em: f64,
    glyphs: Vec<&'a [swf::ShapeRecord]>,
    codes: Vec<u16>,
    advances: Vec<i16>,
    layout: Option<&'a swf::FontLayout>,
    /// Codes in Shift-JIS rather than Unicode.
    shift_jis: bool,
}

enum Def<'a> {
    Shape(&'a swf::Shape),
    Morph(&'a swf::DefineMorphShape),
    Sprite(&'a swf::Sprite<'a>),
    Button(&'a swf::Button<'a>),
    Text(&'a swf::Text),
    EditText(&'a swf::EditText<'a>),
    /// DefineBits (with the JPEGTables), DefineBitsJPEG2/3/4: data, alpha.
    Jpeg(Vec<u8>, &'a [u8]),
    Lossless(&'a swf::DefineBitsLossless<'a>),
    Sound(&'a swf::Sound<'a>),
    Video(&'a swf::DefineVideoStream),
    Binary(&'a [u8]),
    Font4(&'a swf::Font4<'a>),
}

/// The movie's characters, fonts, stream sounds and video frames.
struct Lib<'a> {
    defs: BTreeMap<u16, Def<'a>>,
    fonts: HashMap<u16, FontDef<'a>>,
    /// Each timeline's stream sound (0: the main one): its format and blocks.
    streams: BTreeMap<u16, (swf::SoundFormat, Vec<&'a [u8]>)>,
    /// Each video's frames: number, data.
    video: HashMap<u16, Vec<(u16, &'a [u8])>>,
    names: HashMap<u16, String>,
}

/// A SWF's JPEG as a JPEG file: without the end and start markers (FF D9 FF D8) SWFs put
/// before it or among its tables (where tables and image were joined), before its frame
/// header. The player skips them; other decoders stop at the end marker.
fn clean_jpeg(data: &[u8]) -> Vec<u8> {
    let mut d = data.to_vec();
    let mut pos = 0;
    while pos + 4 <= d.len() {
        match d[pos..pos + 4] {
            [0xFF, 0xD9, 0xFF, 0xD8] => {
                d.drain(pos..pos + 4);
                continue;
            }
            [0xFF, 0xD0..=0xD9, ..] => pos += 2,
            [0xFF, 0xC0..=0xC2, ..] => break,
            [0xFF, _, a, b] => pos += 2 + usize::from(u16::from_be_bytes([a, b])),
            _ => break,
        }
    }
    d
}

/// A DefineBits: its JPEGTables put in front.
fn with_tables(tables: Option<&[u8]>, data: &[u8]) -> Vec<u8> {
    match tables.filter(|t| t.len() > 4) {
        Some(t) => clean_jpeg(&[t, data].concat()),
        None => clean_jpeg(data),
    }
}

fn string(s: &swf::SwfStr, version: u8) -> String {
    s.to_string_lossy(if version >= 6 {
        swf::UTF_8
    } else {
        swf::WINDOWS_1252
    })
    .to_string()
}

impl<'a> Lib<'a> {
    fn new(tags: &'a [swf::Tag<'a>], version: u8) -> Lib<'a> {
        let mut lib = Lib {
            defs: BTreeMap::new(),
            fonts: HashMap::new(),
            streams: BTreeMap::new(),
            video: HashMap::new(),
            names: HashMap::new(),
        };
        let mut tables: Option<&[u8]> = None;
        lib.timeline(0, tags);
        for t in tags {
            use swf::Tag as T;
            match t {
                T::DefineShape(s) => {
                    lib.defs.insert(s.id, Def::Shape(s));
                }
                T::DefineMorphShape(m) => {
                    lib.defs.insert(m.id, Def::Morph(m));
                }
                T::DefineSprite(s) => {
                    lib.defs.insert(s.id, Def::Sprite(s));
                    lib.timeline(s.id, &s.tags);
                }
                T::DefineButton(b) | T::DefineButton2(b) => {
                    lib.defs.insert(b.id, Def::Button(b));
                }
                T::DefineText(x) | T::DefineText2(x) => {
                    lib.defs.insert(x.id, Def::Text(x));
                }
                T::DefineEditText(e) => {
                    lib.defs.insert(e.id(), Def::EditText(e));
                }
                T::JpegTables(j) => tables = Some(j),
                T::DefineBits { id, jpeg_data } => {
                    lib.defs
                        .insert(*id, Def::Jpeg(with_tables(tables, jpeg_data), &[]));
                }
                T::DefineBitsJpeg2 { id, jpeg_data } => {
                    lib.defs.insert(*id, Def::Jpeg(clean_jpeg(jpeg_data), &[]));
                }
                T::DefineBitsJpeg3(b) => {
                    lib.defs
                        .insert(b.id, Def::Jpeg(clean_jpeg(b.data), b.alpha_data));
                }
                T::DefineBitsLossless(b) => {
                    lib.defs.insert(b.id, Def::Lossless(b));
                }
                T::DefineSound(s) => {
                    lib.defs.insert(s.id, Def::Sound(s));
                }
                T::DefineVideoStream(v) => {
                    lib.defs.insert(v.id, Def::Video(v));
                }
                T::DefineBinaryData(b) => {
                    lib.defs.insert(b.id, Def::Binary(b.data));
                }
                T::DefineFont4(f) => {
                    lib.defs.insert(f.id, Def::Font4(f));
                }
                T::DefineFont(f) => {
                    lib.fonts.insert(
                        f.id,
                        FontDef {
                            name: String::new(),
                            bold: false,
                            italic: false,
                            em: 1024.0,
                            glyphs: f.glyphs.iter().map(Vec::as_slice).collect(),
                            codes: Vec::new(),
                            advances: Vec::new(),
                            layout: None,
                            shift_jis: false,
                        },
                    );
                }
                T::DefineFontInfo(i) => {
                    if let Some(f) = lib.fonts.get_mut(&i.id) {
                        f.name = string(i.name, if i.version >= 2 { 6 } else { version });
                        f.codes = i.code_table.clone();
                        f.bold = i.flags.contains(swf::FontInfoFlag::IS_BOLD);
                        f.italic = i.flags.contains(swf::FontInfoFlag::IS_ITALIC);
                        f.shift_jis = i.flags.contains(swf::FontInfoFlag::IS_SHIFT_JIS);
                    }
                }
                T::DefineFont2(f) => {
                    lib.fonts.insert(
                        f.id,
                        FontDef {
                            name: string(f.name, version),
                            bold: f.flags.contains(swf::FontFlag::IS_BOLD),
                            italic: f.flags.contains(swf::FontFlag::IS_ITALIC),
                            em: if f.version >= 3 { 20480.0 } else { 1024.0 },
                            glyphs: f
                                .glyphs
                                .iter()
                                .map(|g| g.shape_records.as_slice())
                                .collect(),
                            codes: f.glyphs.iter().map(|g| g.code).collect(),
                            advances: f.glyphs.iter().map(|g| g.advance as i16).collect(),
                            layout: f.layout.as_ref(),
                            shift_jis: f.flags.contains(swf::FontFlag::IS_SHIFT_JIS)
                                && !f.flags.contains(swf::FontFlag::HAS_WIDE_CODES),
                        },
                    );
                }
                T::ExportAssets(e) => {
                    for a in e.iter() {
                        lib.names.insert(a.id, string(a.name, version));
                    }
                }
                T::SymbolClass(links) => {
                    for l in links {
                        lib.names
                            .entry(l.id)
                            .or_insert_with(|| string(l.class_name, version));
                    }
                }
                _ => {}
            }
        }
        lib
    }

    /// A timeline's stream sound and video frames.
    fn timeline(&mut self, id: u16, tags: &'a [swf::Tag<'a>]) {
        for t in tags {
            match t {
                swf::Tag::SoundStreamHead(h) | swf::Tag::SoundStreamHead2(h) => {
                    self.streams
                        .entry(id)
                        .or_insert_with(|| (h.stream_format.clone(), Vec::new()));
                }
                swf::Tag::SoundStreamBlock(b) => {
                    if let Some(s) = self.streams.get_mut(&id) {
                        s.1.push(b);
                    }
                }
                swf::Tag::VideoFrame(v) => {
                    (self.video.entry(v.stream_id).or_default()).push((v.frame_num, v.data));
                }
                _ => {}
            }
        }
    }

    /// A glyph's character.
    fn char_of(f: &FontDef<'_>, i: usize) -> Option<char> {
        let c = *f.codes.get(i)?;
        if f.shift_jis {
            let bytes = if c > 0xFF {
                c.to_be_bytes().to_vec()
            } else {
                vec![c as u8]
            };
            let (s, _, bad) = encoding_rs::SHIFT_JIS.decode(&bytes);
            return (!bad).then(|| s.chars().next()).flatten();
        }
        char::from_u32(u32::from(c))
    }

    /// A static text's characters.
    fn text_of(&self, t: &swf::Text) -> String {
        let mut out = String::new();
        let mut font = None;
        let mut y = None;
        for r in &t.records {
            if let Some(f) = r.font_id {
                font = self.fonts.get(&f);
            }
            if let Some(ny) = r.y_offset {
                if y.is_some_and(|y| y != ny) {
                    out.push('\n');
                }
                y = Some(ny);
            }
            for g in &r.glyphs {
                let c = font.and_then(|f| Self::char_of(f, g.index as usize));
                out.push(c.unwrap_or('\u{FFFD}'));
            }
        }
        out
    }
}

fn sound_line(f: &swf::SoundFormat) -> String {
    use swf::AudioCompression as A;
    let codec = match f.compression {
        A::Mp3 => "MP3",
        A::Adpcm => "ADPCM",
        A::Uncompressed | A::UncompressedUnknownEndian => "Raw",
        A::Nellymoser | A::Nellymoser16Khz | A::Nellymoser8Khz => "Nellymoser",
        A::Speex => "Speex",
        A::Aac => "AAC",
        A::G711ALawPCM | A::G711MuLawPCM => "G.711",
    };
    let rate = match f.compression {
        A::Nellymoser16Khz => 16000,
        A::Nellymoser8Khz => 8000,
        _ => u32::from(f.sample_rate),
    };
    format!(
        "{codec}, {} Hz, {}",
        rate,
        if f.is_stereo { "stereo" } else { "mono" }
    )
}

fn px(t: swf::Twips) -> f64 {
    f64::from(t.get()) / 20.0
}

fn size_line(r: &swf::Rectangle<swf::Twips>) -> String {
    format!(
        "{} × {} px",
        num(px(r.x_max) - px(r.x_min)),
        num(px(r.y_max) - px(r.y_min))
    )
}

impl Contents {
    pub fn read(bytes: &[u8]) -> Result<Contents, String> {
        let mut buf = swf::decompress_swf(bytes).map_err(|e| format!("Not a SWF file: {e}"))?;
        // Device sounds (which the parser refuses) are left out.
        buf.data = si::without_device_sounds(&buf.data);
        let movie = swf::parse_swf(&buf).map_err(|e| format!("Not a SWF file: {e}"))?;
        let h = movie.header.swf_header();
        let version = h.version;
        let lib = Lib::new(&movie.tags, version);
        let mut items = Vec::new();
        let mut add = |kind, id: u16, info: String| {
            items.push(Item {
                kind,
                id,
                name: lib.names.get(&id).cloned().filter(|_| id != 0),
                info,
            })
        };
        for (&id, d) in &lib.defs {
            match d {
                Def::Shape(s) => add(Kind::Shape, id, size_line(&s.shape_bounds)),
                Def::Morph(m) => add(Kind::Morph, id, size_line(&m.start.shape_bounds)),
                Def::Sprite(s) => add(
                    Kind::Sprite,
                    id,
                    format!(
                        "{} frame{}",
                        s.num_frames,
                        if s.num_frames == 1 { "" } else { "s" }
                    ),
                ),
                Def::Button(b) => add(Kind::Button, id, format!("{} parts", b.records.len())),
                Def::Text(t) => {
                    let mut s: String = lib.text_of(t).replace('\n', " ");
                    if s.chars().count() > 60 {
                        s = s.chars().take(60).collect::<String>() + "…";
                    }
                    add(Kind::Text, id, s)
                }
                Def::EditText(e) => {
                    let var = string(e.variable_name(), version);
                    let text = e.initial_text().map(|t| string(t, version));
                    let mut s = match (var.is_empty(), text) {
                        (false, Some(t)) => format!("{var}: {t}"),
                        (false, None) => var,
                        (true, Some(t)) => t,
                        (true, None) => String::new(),
                    }
                    .replace(['\n', '\r'], " ");
                    if s.chars().count() > 60 {
                        s = s.chars().take(60).collect::<String>() + "…";
                    }
                    add(Kind::EditText, id, s)
                }
                Def::Jpeg(data, alpha) => {
                    let what = if data.starts_with(b"\x89PNG") {
                        "PNG"
                    } else if data.starts_with(b"GIF8") {
                        "GIF"
                    } else if alpha.is_empty() {
                        "JPEG"
                    } else {
                        "JPEG with alpha"
                    };
                    let size = ide_xfl::bitmap::size(data)
                        .map(|(w, h)| format!("{w} × {h}, "))
                        .unwrap_or_default();
                    add(Kind::Bitmap, id, format!("{size}{what}"))
                }
                Def::Lossless(b) => add(
                    Kind::Bitmap,
                    id,
                    format!(
                        "{} × {}, lossless{}",
                        b.width,
                        b.height,
                        if b.version == 2 { " with alpha" } else { "" }
                    ),
                ),
                Def::Sound(s) => {
                    let secs = f64::from(s.num_samples) / f64::from(s.format.sample_rate.max(1));
                    add(
                        Kind::Sound,
                        id,
                        format!("{}, {:.1} s", sound_line(&s.format), secs),
                    )
                }
                Def::Video(v) => add(
                    Kind::Video,
                    id,
                    format!(
                        "{:?}, {} × {}, {} frames",
                        v.codec, v.width, v.height, v.num_frames
                    ),
                ),
                Def::Binary(b) => add(Kind::BinaryData, id, format!("{} bytes", b.len())),
                Def::Font4(f) => add(
                    Kind::Font,
                    id,
                    format!(
                        "{}, {}",
                        string(f.name, version),
                        if f.data.is_some() {
                            "OpenType CFF"
                        } else {
                            "no outlines"
                        }
                    ),
                ),
            }
        }
        let mut fonts: Vec<_> = lib.fonts.iter().collect();
        fonts.sort_by_key(|f| *f.0);
        for (&id, f) in fonts {
            let style = match (f.bold, f.italic) {
                (true, true) => " bold italic",
                (true, false) => " bold",
                (false, true) => " italic",
                _ => "",
            };
            add(
                Kind::Font,
                id,
                format!("{}{style}, {} glyphs", f.name, f.glyphs.len()),
            );
        }
        for (&id, (f, blocks)) in &lib.streams {
            if !blocks.is_empty() {
                add(
                    Kind::StreamSound,
                    id,
                    format!("{}, {} blocks", sound_line(f), blocks.len()),
                );
            }
        }
        items.sort_by_key(|i| (i.kind, i.id));
        let header = &movie.header;
        Ok(Contents {
            version,
            width: px(h.stage_size.x_max) - px(h.stage_size.x_min),
            height: px(h.stage_size.y_max) - px(h.stage_size.y_min),
            frame_rate: h.frame_rate.to_f64(),
            frames: h.num_frames,
            as3: header.is_action_script_3(),
            background: header.background_color().map(|c| [c.r, c.g, c.b]),
            items,
            buf,
        })
    }

    fn with_lib<R>(&self, f: impl FnOnce(&Lib<'_>) -> R) -> Result<R, String> {
        let movie = swf::parse_swf(&self.buf).map_err(|e| e.to_string())?;
        let lib = Lib::new(&movie.tags, self.version);
        Ok(f(&lib))
    }

    /// Writes the files of the parts `which` (indices in `items`), each as a path under the
    /// output folder (`images/image_3.png`) and its bytes. A part that can't be written is
    /// named in the errors returned; the others are still written.
    pub fn export(&self, which: &[usize], out: Sink<'_>) -> Result<Vec<String>, String> {
        self.with_lib(|lib| {
            let mut errors = Vec::new();
            for &i in which {
                let Some(item) = self.items.get(i) else {
                    continue;
                };
                match self.files(lib, item) {
                    Ok(files) => {
                        for (ext, bytes) in files {
                            let path = format!("{}/{}{ext}", item.kind.folder(), item.stem());
                            out(&path, bytes)?;
                        }
                    }
                    Err(e) => errors.push(format!("{}: {e}", item.title())),
                }
            }
            Ok(errors)
        })?
    }

    /// A part to look at.
    pub fn preview(&self, i: usize) -> Result<Preview, String> {
        let item = self.items.get(i).ok_or("no such part")?;
        self.with_lib(|lib| self.preview_of(lib, item))?
    }

    /// Each file of a part: its suffix and extension (`.png`, `_up.svg`) and bytes.
    fn files(&self, lib: &Lib<'_>, item: &Item) -> Result<Vec<(String, Vec<u8>)>, String> {
        match (item.kind, lib.defs.get(&item.id)) {
            (Kind::Bitmap, Some(d)) => {
                let (ext, bytes) = bitmap_file(d).ok_or("the bitmap doesn't decode")?;
                Ok(vec![(ext.to_string(), bytes)])
            }
            (Kind::Sound, Some(Def::Sound(s))) => {
                let (ext, bytes) = sound_file(&s.format, &[s.data], false)?;
                Ok(vec![(ext.to_string(), bytes)])
            }
            (Kind::StreamSound, _) => {
                let (f, blocks) = lib.streams.get(&item.id).ok_or("no stream sound")?;
                let (ext, bytes) = sound_file(f, blocks, true)?;
                Ok(vec![(ext.to_string(), bytes)])
            }
            (Kind::Shape | Kind::Text | Kind::Sprite, Some(_)) => {
                let mut out = vec![(
                    ".svg".to_string(),
                    Svg::new(lib).character(item.id).into_bytes(),
                )];
                if let Some(Def::Text(t)) = lib.defs.get(&item.id) {
                    out.push((".txt".to_string(), lib.text_of(t).into_bytes()));
                }
                Ok(out)
            }
            (Kind::Morph, Some(Def::Morph(m))) => Ok(vec![
                (
                    "_start.svg".to_string(),
                    Svg::new(lib).morph(m, 0).into_bytes(),
                ),
                (
                    "_end.svg".to_string(),
                    Svg::new(lib).morph(m, 65535).into_bytes(),
                ),
            ]),
            (Kind::Button, Some(Def::Button(b))) => Ok([
                ("_up", swf::ButtonState::UP),
                ("_over", swf::ButtonState::OVER),
                ("_down", swf::ButtonState::DOWN),
                ("_hit", swf::ButtonState::HIT_TEST),
            ]
            .into_iter()
            .map(|(s, st)| (format!("{s}.svg"), Svg::new(lib).button(b, st).into_bytes()))
            .collect()),
            (Kind::Font, Some(Def::Font4(f))) => match f.data {
                Some(d) => Ok(vec![(".otf".to_string(), d.to_vec())]),
                None => Err("the font has no outlines (a device font)".into()),
            },
            (Kind::Font, _) => {
                let f = lib.fonts.get(&item.id).ok_or("no such font")?;
                if f.glyphs.is_empty() {
                    return Err("the font has no outlines (a device font)".into());
                }
                Ok(vec![(".ttf".to_string(), ttf_write::write(&ttf_font(f)))])
            }
            (Kind::EditText, Some(Def::EditText(e))) => {
                let text = e
                    .initial_text()
                    .map(|t| string(t, self.version))
                    .unwrap_or_default();
                let ext = if e.is_html() { ".html" } else { ".txt" };
                Ok(vec![(ext.to_string(), text.into_bytes())])
            }
            (Kind::Video, Some(Def::Video(v))) => {
                let frames = lib.video.get(&item.id).map_or(&[][..], Vec::as_slice);
                let (ext, bytes) = flv(v, frames, self.frame_rate)?;
                Ok(vec![(ext.to_string(), bytes)])
            }
            (Kind::BinaryData, Some(Def::Binary(b))) => {
                Ok(vec![(binary_ext(b).to_string(), b.to_vec())])
            }
            _ => Err("not found".into()),
        }
    }

    fn preview_of(&self, lib: &Lib<'_>, item: &Item) -> Result<Preview, String> {
        match (item.kind, lib.defs.get(&item.id)) {
            (Kind::Bitmap, Some(d)) => {
                let (w, h, rgba) = bitmap_rgba(d).ok_or("the bitmap doesn't decode")?;
                Ok(Preview::Image(w, h, rgba))
            }
            (Kind::Sound, Some(Def::Sound(s))) => {
                let (r, c, pcm) = decode_sound(&s.format, &[s.data], false)?;
                Ok(Preview::Sound(r, c, pcm))
            }
            (Kind::StreamSound, _) => {
                let (f, blocks) = lib.streams.get(&item.id).ok_or("no stream sound")?;
                let (r, c, pcm) = decode_sound(f, blocks, true)?;
                Ok(Preview::Sound(r, c, pcm))
            }
            (Kind::Morph, Some(Def::Morph(m))) => Ok(Preview::Svg(Svg::new(lib).morph(m, 0))),
            (Kind::Button, Some(Def::Button(b))) => {
                Ok(Preview::Svg(Svg::new(lib).button(b, swf::ButtonState::UP)))
            }
            (Kind::Shape | Kind::Text | Kind::Sprite, Some(_)) => {
                Ok(Preview::Svg(Svg::new(lib).character(item.id)))
            }
            (Kind::Font, Some(Def::Font4(f))) => Ok(Preview::Text(format!(
                "{}: an OpenType CFF font ({} bytes)",
                string(f.name, self.version),
                f.data.map_or(0, <[u8]>::len)
            ))),
            (Kind::Font, _) => {
                let f = lib.fonts.get(&item.id).ok_or("no such font")?;
                Ok(Preview::Svg(Svg::new(lib).font_sheet(f)))
            }
            (Kind::EditText, Some(Def::EditText(e))) => Ok(Preview::Text(
                e.initial_text()
                    .map(|t| string(t, self.version))
                    .unwrap_or_default(),
            )),
            (Kind::Video, Some(Def::Video(v))) => Ok(Preview::Text(format!(
                "{:?} video, {} × {}, {} frames ({} in the movie)",
                v.codec,
                v.width,
                v.height,
                v.num_frames,
                lib.video.get(&item.id).map_or(0, Vec::len)
            ))),
            (Kind::BinaryData, Some(Def::Binary(b))) => Ok(Preview::Text(hex_dump(b, 512))),
            _ => Err("not found".into()),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Bitmaps.

fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    if let Ok(mut wr) = e.write_header() {
        let _ = wr.write_image_data(rgba);
    }
    out
}

/// A bitmap as straight RGBA.
fn bitmap_rgba(d: &Def<'_>) -> Option<(u32, u32, Vec<u8>)> {
    match d {
        Def::Lossless(b) => {
            let rgba = si::lossless(b)?;
            Some((u32::from(b.width), u32::from(b.height), rgba))
        }
        Def::Jpeg(data, alpha) if data.starts_with(&[0xFF, 0xD8]) => {
            let (w, h, rgb) = ide_render::bitmaps::jpeg_rgb(data)?;
            let a = if alpha.is_empty() {
                None
            } else {
                miniz_oxide::inflate::decompress_to_vec_zlib(alpha).ok()
            };
            let mut out = Vec::with_capacity(w * h * 4);
            for (i, p) in rgb.as_chunks::<3>().0.iter().take(w * h).enumerate() {
                let a = a.as_ref().map_or(255, |a| a.get(i).copied().unwrap_or(255));
                // DefineBitsJPEG3's colour is premultiplied by its alpha.
                let u = |c: u8| {
                    if a == 255 || a == 0 {
                        if a == 0 { 0 } else { c }
                    } else {
                        ((u32::from(c.min(a)) * 255 + u32::from(a) / 2) / u32::from(a)) as u8
                    }
                };
                out.extend([u(p[0]), u(p[1]), u(p[2]), a]);
            }
            Some((w as u32, h as u32, out))
        }
        Def::Jpeg(data, _) if data.starts_with(b"\x89PNG") => {
            let mut dec = png::Decoder::new(std::io::Cursor::new(&data[..]));
            dec.set_transformations(png::Transformations::normalize_to_color8());
            let mut r = dec.read_info().ok()?;
            let mut buf = vec![0; r.output_buffer_size()];
            let info = r.next_frame(&mut buf).ok()?;
            let px = (info.width * info.height) as usize;
            let rgba: Vec<u8> = match info.color_type {
                png::ColorType::Rgba => buf[..px * 4].to_vec(),
                png::ColorType::Rgb => buf[..px * 3]
                    .chunks(3)
                    .flat_map(|c| [c[0], c[1], c[2], 255])
                    .collect(),
                png::ColorType::GrayscaleAlpha => buf[..px * 2]
                    .chunks(2)
                    .flat_map(|c| [c[0], c[0], c[0], c[1]])
                    .collect(),
                _ => buf[..px].iter().flat_map(|&g| [g, g, g, 255]).collect(),
            };
            Some((info.width, info.height, rgba))
        }
        Def::Jpeg(data, _) if data.starts_with(b"GIF8") => {
            let mut opts = gif::DecodeOptions::new();
            opts.set_color_output(gif::ColorOutput::RGBA);
            let mut d = opts.read_info(std::io::Cursor::new(&data[..])).ok()?;
            let (w, h) = (u32::from(d.width()), u32::from(d.height()));
            let f = d.read_next_frame().ok()??;
            let mut out = vec![0u8; (w * h * 4) as usize];
            for y in 0..u32::from(f.height) {
                for x in 0..u32::from(f.width) {
                    let (dx, dy) = (x + u32::from(f.left), y + u32::from(f.top));
                    if dx < w && dy < h {
                        let s = ((y * u32::from(f.width) + x) * 4) as usize;
                        let o = ((dy * w + dx) * 4) as usize;
                        out[o..o + 4].copy_from_slice(&f.buffer[s..s + 4]);
                    }
                }
            }
            Some((w, h, out))
        }
        _ => None,
    }
}

/// A bitmap's file: a JPEG, PNG or GIF as stored, else (lossless, JPEG with alpha) a PNG.
fn bitmap_file(d: &Def<'_>) -> Option<(&'static str, Vec<u8>)> {
    if let Def::Jpeg(data, alpha) = d {
        if data.starts_with(b"\x89PNG") {
            return Some((".png", data.clone()));
        }
        if data.starts_with(b"GIF8") {
            return Some((".gif", data.clone()));
        }
        if alpha.is_empty() {
            return Some((".jpg", data.clone()));
        }
    }
    let (w, h, rgba) = bitmap_rgba(d)?;
    Some((".png", png(w, h, &rgba)))
}

/// A bitmap as an SVG `href`.
fn bitmap_uri(d: &Def<'_>) -> Option<(u32, u32, String)> {
    let (ext, bytes) = bitmap_file(d)?;
    let (w, h) = match d {
        Def::Lossless(b) => (u32::from(b.width), u32::from(b.height)),
        Def::Jpeg(data, _) => ide_xfl::bitmap::size(data)?,
        _ => return None,
    };
    let mime = match ext {
        ".jpg" => "image/jpeg",
        ".gif" => "image/gif",
        _ => "image/png",
    };
    Some((w, h, format!("data:{mime};base64,{}", base64(&bytes))))
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(c.get(1).copied().unwrap_or(0)) << 8
            | u32::from(c.get(2).copied().unwrap_or(0));
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

// ---------------------------------------------------------------------------------------
// Sounds.

fn wav(rate: u32, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(44 + data.len());
    let block = channels * bits / 8;
    o.extend(b"RIFF");
    o.extend((36 + data.len() as u32).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(channels.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * u32::from(block)).to_le_bytes());
    o.extend(block.to_le_bytes());
    o.extend(bits.to_le_bytes());
    o.extend(b"data");
    o.extend((data.len() as u32).to_le_bytes());
    o.extend(data);
    o
}

/// A sound's MP3 frames: an event sound's after its seek samples, a stream block's after
/// its sample count and seek samples.
fn mp3_bytes(blocks: &[&[u8]], stream: bool) -> Vec<u8> {
    let skip = if stream { 4 } else { 2 };
    blocks
        .iter()
        .flat_map(|b| b.get(skip..).unwrap_or(&[]).iter().copied())
        .collect()
}

/// A sound decoded: rate, channels, samples.
fn decode_sound(
    f: &swf::SoundFormat,
    blocks: &[&[u8]],
    stream: bool,
) -> Result<(u32, u16, Vec<i16>), String> {
    use swf::AudioCompression as A;
    let ch = 1 + u16::from(f.is_stereo);
    let rate = u32::from(f.sample_rate);
    let all = || blocks.concat();
    Ok(match f.compression {
        A::Mp3 => crate::sound::decode_mp3(&mp3_bytes(blocks, stream))
            .ok_or("the MP3 data doesn't decode")?,
        A::Adpcm => (
            rate,
            ch,
            blocks
                .iter()
                .flat_map(|b| crate::flv_sound::adpcm(b, ch.into()))
                .collect(),
        ),
        A::Uncompressed | A::UncompressedUnknownEndian if f.is_16_bit => (
            rate,
            ch,
            all()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect(),
        ),
        A::Uncompressed | A::UncompressedUnknownEndian => (
            rate,
            ch,
            all().iter().map(|&b| (i16::from(b) - 128) << 8).collect(),
        ),
        A::Nellymoser | A::Nellymoser16Khz | A::Nellymoser8Khz => {
            let rate = match f.compression {
                A::Nellymoser16Khz => 16000,
                A::Nellymoser8Khz => 8000,
                _ => rate,
            };
            let pcm = nellymoser_rs::Decoder::new(std::io::Cursor::new(all()), rate)
                .skip(256)
                .map(|s| s.round().clamp(-32768.0, 32767.0) as i16);
            (rate, 1, pcm.collect())
        }
        A::G711ALawPCM => (
            8000,
            ch,
            all().into_iter().map(crate::sound::alaw).collect(),
        ),
        A::G711MuLawPCM => (
            8000,
            ch,
            all().into_iter().map(crate::sound::ulaw).collect(),
        ),
        A::Speex | A::Aac => return Err(format!("{:?} isn't decoded", f.compression)),
    })
}

/// A sound's file: MP3 (and Speex) as stored, the others as WAV.
fn sound_file(
    f: &swf::SoundFormat,
    blocks: &[&[u8]],
    stream: bool,
) -> Result<(&'static str, Vec<u8>), String> {
    use swf::AudioCompression as A;
    match f.compression {
        A::Mp3 => Ok((".mp3", mp3_bytes(blocks, stream))),
        A::Speex => Ok((".spx", blocks.concat())),
        A::Uncompressed | A::UncompressedUnknownEndian => {
            let ch = 1 + u16::from(f.is_stereo);
            let bits = if f.is_16_bit { 16 } else { 8 };
            Ok((
                ".wav",
                wav(u32::from(f.sample_rate), ch, bits, &blocks.concat()),
            ))
        }
        _ => {
            let (r, c, pcm) = decode_sound(f, blocks, stream)?;
            let data: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
            Ok((".wav", wav(r, c, 16, &data)))
        }
    }
}

// ---------------------------------------------------------------------------------------
// Video and data.

/// Whether a video frame is a key frame.
fn key_frame(codec: swf::VideoCodec, d: &[u8]) -> bool {
    use swf::VideoCodec as V;
    match codec {
        V::H263 => {
            let bit = |n: usize| d.get(n / 8).map_or(0, |b| b >> (7 - n % 8) & 1);
            let bits =
                |at: usize, n: usize| (0..n).fold(0u32, |v, k| v << 1 | u32::from(bit(at + k)));
            let size = bits(30, 3);
            let at = 33
                + match size {
                    0 => 16,
                    1 => 32,
                    _ => 0,
                };
            bits(at, 2) == 0
        }
        V::Vp6 => d.first().is_some_and(|b| b & 0x80 == 0),
        V::Vp6WithAlpha => d.get(3).is_some_and(|b| b & 0x80 == 0),
        V::ScreenVideo | V::ScreenVideoV2 => d.first().is_some_and(|b| b >> 4 == 1),
        _ => true,
    }
}

/// An embedded video as an FLV file (H.264 as its raw stream).
fn flv(
    v: &swf::DefineVideoStream,
    frames: &[(u16, &[u8])],
    rate: f64,
) -> Result<(&'static str, Vec<u8>), String> {
    if frames.is_empty() {
        return Err("the video has no frames in the movie".into());
    }
    if v.codec == swf::VideoCodec::H264 {
        return Ok((
            ".h264",
            frames.iter().flat_map(|f| f.1.iter().copied()).collect(),
        ));
    }
    let codec = v.codec as u8;
    let mut o = Vec::new();
    o.extend(b"FLV\x01\x01");
    o.extend(9u32.to_be_bytes());
    o.extend(0u32.to_be_bytes());
    for &(n, data) in frames {
        let key = key_frame(v.codec, data);
        let mut body = vec![(if key { 1 } else { 2 }) << 4 | codec];
        if matches!(
            v.codec,
            swf::VideoCodec::Vp6 | swf::VideoCodec::Vp6WithAlpha
        ) {
            body.push(0);
        }
        body.extend(data);
        let ms = (f64::from(n) * 1000.0 / rate.max(0.01)).round() as u32;
        o.push(9);
        o.extend(&(body.len() as u32).to_be_bytes()[1..]);
        o.extend(&ms.to_be_bytes()[1..]);
        o.push((ms >> 24) as u8);
        o.extend([0, 0, 0]);
        o.extend(&body);
        o.extend((11 + body.len() as u32).to_be_bytes());
    }
    Ok((".flv", o))
}

fn binary_ext(b: &[u8]) -> &'static str {
    if b.starts_with(b"FWS") || b.starts_with(b"CWS") || b.starts_with(b"ZWS") {
        ".swf"
    } else if b.starts_with(b"\x89PNG") {
        ".png"
    } else if b.starts_with(&[0xFF, 0xD8]) {
        ".jpg"
    } else if b.starts_with(b"GIF8") {
        ".gif"
    } else if b.starts_with(b"ID3") || b.starts_with(&[0xFF, 0xFB]) {
        ".mp3"
    } else if b.starts_with(b"<?xml") || b.starts_with(b"<") {
        ".xml"
    } else if b.starts_with(b"PK\x03\x04") {
        ".zip"
    } else {
        ".bin"
    }
}

fn hex_dump(b: &[u8], max: usize) -> String {
    let mut s = String::new();
    for (i, row) in b[..b.len().min(max)].chunks(16).enumerate() {
        let _ = write!(s, "{:06x}  ", i * 16);
        for k in 0..16 {
            match row.get(k) {
                Some(v) => {
                    let _ = write!(s, "{v:02x} ");
                }
                None => s.push_str("   "),
            }
        }
        s.push(' ');
        s.extend(row.iter().map(|&c| {
            if (0x20..0x7f).contains(&c) {
                c as char
            } else {
                '.'
            }
        }));
        s.push('\n');
    }
    if b.len() > max {
        let _ = write!(s, "… {} bytes in all", b.len());
    }
    s
}

// ---------------------------------------------------------------------------------------
// Fonts.

fn ttf_font(f: &FontDef<'_>) -> ttf_write::Font {
    // 2048 units to the em: DefineFont/2's 1024 doubled, DefineFont3's 20480 a tenth.
    let k = 2048.0 / f.em;
    let s = |v: f64| (v * k).round() as i32;
    let glyphs = f
        .glyphs
        .iter()
        .enumerate()
        .map(|(i, recs)| {
            let mut contours: Vec<Vec<(i32, i32, bool)>> = Vec::new();
            for r in si::recs(recs) {
                match r {
                    Rec::Seg(Seg::Move(x, y)) => {
                        contours.push(vec![(s(x), -s(y), true)]);
                    }
                    Rec::Seg(Seg::Line(x, y)) => {
                        if contours.is_empty() {
                            contours.push(vec![(0, 0, true)]);
                        }
                        contours.last_mut().unwrap().push((s(x), -s(y), true));
                    }
                    Rec::Seg(Seg::Curve(cx, cy, x, y)) => {
                        if contours.is_empty() {
                            contours.push(vec![(0, 0, true)]);
                        }
                        let c = contours.last_mut().unwrap();
                        c.push((s(cx), -s(cy), false));
                        c.push((s(x), -s(y), true));
                    }
                    Rec::Styles(..) => {}
                }
            }
            for c in &mut contours {
                // The closing point repeats the first.
                if c.len() > 1 && c.last().map(|p| (p.0, p.1)) == c.first().map(|p| (p.0, p.1)) {
                    c.pop();
                }
            }
            let advance = match f.advances.get(i) {
                Some(&a) => (f64::from(a) * k).round().max(0.0) as u16,
                None => {
                    let max = contours.iter().flatten().map(|p| p.0).max().unwrap_or(0);
                    (max + 2048 / 10).max(0) as u16
                }
            };
            ttf_write::Glyph {
                unicode: Lib::char_of(f, i)
                    .map(u32::from)
                    .or(Some(0xE000 + i as u32)),
                advance,
                contours,
            }
        })
        .collect();
    let (ascent, descent, gap) = match f.layout {
        Some(l) => (
            s(f64::from(l.ascent)) as i16,
            s(f64::from(l.descent)) as i16,
            s(f64::from(l.leading)) as i16,
        ),
        None => (1802, 410, 0),
    };
    let index: HashMap<u16, usize> = f.codes.iter().enumerate().map(|(i, &c)| (c, i)).collect();
    let kerning = f
        .layout
        .map(|l| {
            l.kerning
                .iter()
                .filter_map(|k| {
                    Some((
                        *index.get(&k.left_code)?,
                        *index.get(&k.right_code)?,
                        s(f64::from(k.adjustment.get())) as i16,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    ttf_write::Font {
        family: f.name.trim_end_matches('\0').to_string(),
        bold: f.bold,
        italic: f.italic,
        units_per_em: 2048,
        ascent,
        descent,
        line_gap: gap,
        glyphs,
        kerning,
    }
}

// ---------------------------------------------------------------------------------------
// SVG.

fn num(v: f64) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A colour transform: multipliers and additions (0–255) for red, green, blue, alpha.
#[derive(Clone, Copy)]
struct Cx([f64; 4], [f64; 4]);

impl Cx {
    const NONE: Cx = Cx([1.0; 4], [0.0; 4]);

    fn from(c: &swf::ColorTransform) -> Cx {
        Cx(
            [
                c.r_multiply.to_f64(),
                c.g_multiply.to_f64(),
                c.b_multiply.to_f64(),
                c.a_multiply.to_f64(),
            ],
            [
                f64::from(c.r_add),
                f64::from(c.g_add),
                f64::from(c.b_add),
                f64::from(c.a_add),
            ],
        )
    }

    /// `inner`, then this.
    fn then(self, inner: Cx) -> Cx {
        let mut out = Cx::NONE;
        for k in 0..4 {
            out.0[k] = inner.0[k] * self.0[k];
            out.1[k] = inner.1[k] * self.0[k] + self.1[k];
        }
        out
    }

    fn apply(self, c: &swf::Color) -> (String, f64) {
        let v = |k: usize, x: u8| (f64::from(x) * self.0[k] + self.1[k]).clamp(0.0, 255.0);
        let (r, g, b, a) = (v(0, c.r), v(1, c.g), v(2, c.b), v(3, c.a));
        (
            format!(
                "#{:02x}{:02x}{:02x}",
                r.round() as u8,
                g.round() as u8,
                b.round() as u8
            ),
            a / 255.0,
        )
    }
}

fn apply_m(m: [f64; 6], x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn matrix_attr(m: [f64; 6]) -> String {
    format!(
        "matrix({} {} {} {} {} {})",
        num4(m[0]),
        num4(m[1]),
        num4(m[2]),
        num4(m[3]),
        num(m[4]),
        num(m[5])
    )
}

fn num4(v: f64) -> String {
    let s = format!("{:.5}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// An edge of a fill (twips).
#[derive(Clone, Copy)]
struct Edge {
    a: (f64, f64),
    c: Option<(f64, f64)>,
    b: (f64, f64),
}

fn key(p: (f64, f64)) -> (i64, i64) {
    (p.0.round() as i64, p.1.round() as i64)
}

/// Joins a fill's edges into closed paths (`d` in pixels). Even-odd filling doesn't care
/// which way an edge runs, so edges join at either end; non-zero filling keeps them as
/// given (fill 1 on the left as written, fill 0 reversed).
fn fill_path(edges: &[Edge], directed: bool) -> String {
    let mut at: HashMap<(i64, i64), Vec<(usize, bool)>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        at.entry(key(e.a)).or_default().push((i, false));
        if !directed {
            at.entry(key(e.b)).or_default().push((i, true));
        }
    }
    let mut used = vec![false; edges.len()];
    let mut d = String::new();
    let p = |q: (f64, f64)| format!("{} {}", num(q.0 / 20.0), num(q.1 / 20.0));
    for i in 0..edges.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let e = edges[i];
        let start = key(e.a);
        let _ = write!(d, "M{}", p(e.a));
        let seg = |d: &mut String, e: Edge, rev: bool| {
            let (c, b) = if rev { (e.c, e.a) } else { (e.c, e.b) };
            match c {
                Some(c) => {
                    let _ = write!(d, "Q{} {}", p(c), p(b));
                }
                None => {
                    let _ = write!(d, "L{}", p(b));
                }
            }
        };
        seg(&mut d, e, false);
        let mut cur = key(e.b);
        while cur != start {
            let next = at
                .get(&cur)
                .and_then(|v| v.iter().find(|(j, _)| !used[*j]).copied());
            let Some((j, rev)) = next else { break };
            used[j] = true;
            seg(&mut d, edges[j], rev);
            let ej = edges[j];
            cur = key(if rev { ej.a } else { ej.b });
        }
        d.push('Z');
    }
    d
}

/// An SVG drawn from the movie's characters.
struct Svg<'l, 'a> {
    lib: &'l Lib<'a>,
    defs: String,
    body: String,
    next: usize,
    bounds: Option<(f64, f64, f64, f64)>,
    images: HashMap<u16, Option<(u32, u32)>>,
    /// Drawing a mask: fills white, no strokes.
    mask: bool,
}

impl<'l, 'a> Svg<'l, 'a> {
    fn new(lib: &'l Lib<'a>) -> Self {
        Svg {
            lib,
            defs: String::new(),
            body: String::new(),
            next: 0,
            bounds: None,
            images: HashMap::new(),
            mask: false,
        }
    }

    fn id(&mut self, what: &str) -> String {
        self.next += 1;
        format!("{what}{}", self.next)
    }

    fn grow(&mut self, m: [f64; 6], r: (f64, f64, f64, f64)) {
        for (x, y) in [(r.0, r.1), (r.2, r.1), (r.0, r.3), (r.2, r.3)] {
            let (x, y) = apply_m(m, x, y);
            let b = self.bounds.get_or_insert((x, y, x, y));
            *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    }

    fn finish(self) -> String {
        let (x0, y0, x1, y1) = self.bounds.unwrap_or((0.0, 0.0, 1.0, 1.0));
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let defs = if self.defs.is_empty() {
            String::new()
        } else {
            format!("<defs>\n{}</defs>\n", self.defs)
        };
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" \
             xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\">\n{defs}{}</svg>\n",
            num(w),
            num(h),
            num(x0),
            num(y0),
            num(w),
            num(h),
            self.body
        )
    }

    /// A character on its own.
    fn character(mut self, id: u16) -> String {
        self.place(id, si::IDENT, Cx::NONE, 0, 0);
        self.finish()
    }

    fn morph(mut self, m: &swf::DefineMorphShape, ratio: u16) -> String {
        let src = si::morph_src(m, ratio);
        let b = if ratio == 0 {
            &m.start.shape_bounds
        } else {
            &m.end.shape_bounds
        };
        self.grow(si::IDENT, rect(b));
        self.shape(&src, si::IDENT, Cx::NONE, false);
        self.finish()
    }

    fn button(mut self, b: &swf::Button<'_>, state: swf::ButtonState) -> String {
        let mut recs: Vec<&swf::ButtonRecord> = b
            .records
            .iter()
            .filter(|r| r.states.contains(state))
            .collect();
        recs.sort_by_key(|r| r.depth);
        for r in recs {
            self.place(r.id, si::mat(&r.matrix), Cx::from(&r.color_transform), 0, 1);
        }
        self.finish()
    }

    /// Every glyph of a font in rows, with its character under it.
    fn font_sheet(mut self, f: &FontDef<'_>) -> String {
        let cell = 48.0;
        let per_row = 12;
        // 32-pixel glyphs.
        let scale = 32.0 / f.em;
        for (i, recs) in f.glyphs.iter().enumerate() {
            let (cx, cy) = ((i % per_row) as f64 * cell, (i / per_row) as f64 * cell);
            let m = [scale, 0.0, 0.0, scale, cx + 8.0, cy + 34.0];
            let src = ShapeSrc {
                fills: vec![swf::FillStyle::Color(swf::Color::BLACK)],
                lines: vec![],
                recs: si::recs(recs),
                fix_sides: false,
            };
            self.shape(&src, m, Cx::NONE, false);
            if let Some(c) = Lib::char_of(f, i).filter(|c| !c.is_control()) {
                let _ = writeln!(
                    self.body,
                    "<text x=\"{}\" y=\"{}\" font-size=\"8\" fill=\"#888\">{}</text>",
                    num(cx + 2.0),
                    num(cy + 45.0),
                    esc(&c.to_string())
                );
            }
        }
        let rows = f.glyphs.len().div_ceil(per_row).max(1);
        self.bounds = Some((0.0, 0.0, per_row as f64 * cell, rows as f64 * cell));
        self.finish()
    }

    /// Draws character `id` through `m` and `cx`.
    fn place(&mut self, id: u16, m: [f64; 6], cx: Cx, ratio: u16, depth: usize) {
        if depth > 32 {
            return;
        }
        match self.lib.defs.get(&id) {
            Some(Def::Shape(s)) => {
                self.grow(m, rect(&s.shape_bounds));
                let nz = s.flags.contains(swf::ShapeFlag::NON_ZERO_WINDING_RULE);
                self.shape(&si::shape_src(s), m, cx, nz);
            }
            Some(Def::Morph(mm)) => {
                self.grow(m, rect(&mm.start.shape_bounds));
                self.grow(m, rect(&mm.end.shape_bounds));
                self.shape(&si::morph_src(mm, ratio), m, cx, false);
            }
            Some(Def::Sprite(s)) => {
                let frames = si::frames(&s.tags);
                if let Some(first) = frames.first() {
                    self.timeline(first, m, cx, depth);
                }
            }
            Some(Def::Button(b)) => {
                let mut recs: Vec<&swf::ButtonRecord> = (b.records.iter())
                    .filter(|r| r.states.contains(swf::ButtonState::UP))
                    .collect();
                recs.sort_by_key(|r| r.depth);
                for r in recs {
                    let mm = si::compose(m, si::mat(&r.matrix));
                    self.place(
                        r.id,
                        mm,
                        cx.then(Cx::from(&r.color_transform)),
                        0,
                        depth + 1,
                    );
                }
            }
            Some(Def::Text(t)) => self.text(t, m, cx),
            Some(Def::EditText(e)) => self.edit_text(e, m, cx),
            _ => {}
        }
    }

    /// A frame's display list, masks clipping the depths above them.
    fn timeline(&mut self, list: &[Placed], m: [f64; 6], cx: Cx, depth: usize) {
        let mut i = 0;
        while i < list.len() {
            let p = &list[i];
            let mm = si::compose(m, p.matrix);
            let cc = p.cxform.map_or(cx, |c| cx.then(Cx::from(&c)));
            if let Some(clip) = p.clip {
                // The mask's shape, then what it clips.
                let id = self.id("mask");
                let (body, mask, bounds) = (std::mem::take(&mut self.body), self.mask, self.bounds);
                self.mask = true;
                self.place(p.id, mm, Cx::NONE, p.ratio, depth + 1);
                let shape = std::mem::replace(&mut self.body, body);
                self.mask = mask;
                self.bounds = bounds;
                let _ = writeln!(
                    self.defs,
                    "<mask id=\"{id}\" maskUnits=\"userSpaceOnUse\" x=\"-100000\" y=\"-100000\" width=\"200000\" height=\"200000\">\n{shape}</mask>"
                );
                let _ = writeln!(self.body, "<g mask=\"url(#{id})\">");
                i += 1;
                while i < list.len() && list[i].depth <= clip {
                    let q = &list[i];
                    let qm = si::compose(m, q.matrix);
                    let qc = q.cxform.map_or(cx, |c| cx.then(Cx::from(&c)));
                    if q.clip.is_none() {
                        self.place(q.id, qm, qc, q.ratio, depth + 1);
                    }
                    i += 1;
                }
                self.body.push_str("</g>\n");
                continue;
            }
            self.place(p.id, mm, cc, p.ratio, depth + 1);
            i += 1;
        }
    }

    fn text(&mut self, t: &swf::Text, m: [f64; 6], cx: Cx) {
        let m = si::compose(m, si::mat(&t.matrix));
        self.grow(m, rect(&t.bounds));
        let (mut font, mut color, mut x, mut y, mut height) =
            (None, swf::Color::BLACK, 0.0, 0.0, 240.0);
        for r in &t.records {
            if let Some(f) = r.font_id {
                font = self.lib.fonts.get(&f);
            }
            if let Some(c) = r.color {
                color = c;
            }
            if let Some(v) = r.x_offset {
                x = f64::from(v.get());
            }
            if let Some(v) = r.y_offset {
                y = f64::from(v.get());
            }
            if let Some(h) = r.height {
                height = f64::from(h.get());
            }
            for g in &r.glyphs {
                if let Some(f) = font
                    && let Some(recs) = f.glyphs.get(g.index as usize)
                {
                    let k = height / f.em;
                    let gm = si::compose(m, [k, 0.0, 0.0, k, x / 20.0, y / 20.0]);
                    let src = ShapeSrc {
                        fills: vec![swf::FillStyle::Color(color)],
                        lines: vec![],
                        recs: si::recs(recs),
                        fix_sides: false,
                    };
                    self.shape(&src, gm, cx, false);
                }
                x += f64::from(g.advance);
            }
        }
    }

    fn edit_text(&mut self, e: &swf::EditText<'_>, m: [f64; 6], cx: Cx) {
        let b = rect(e.bounds());
        self.grow(m, b);
        let Some(text) = e.initial_text() else {
            return;
        };
        let text = text.to_string_lossy(swf::UTF_8);
        let text = if e.is_html() {
            strip_tags(&text)
        } else {
            text.to_string()
        };
        let (fill, alpha) = cx.apply(&e.color().unwrap_or(swf::Color::BLACK));
        let size = e.height().map_or(12.0, px);
        let name = e
            .font_id()
            .and_then(|f| self.lib.fonts.get(&f))
            .map_or("sans-serif".to_string(), |f| f.name.clone());
        let mut lines = String::new();
        for (i, l) in text.split(['\r', '\n']).enumerate() {
            let _ = write!(
                lines,
                "<tspan x=\"{}\" dy=\"{}\">{}</tspan>",
                num(b.0 + 2.0),
                if i == 0 { num(size) } else { num(size * 1.15) },
                esc(l)
            );
        }
        let _ = writeln!(
            self.body,
            "<text transform=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" fill=\"{}\"{}>{lines}</text>",
            matrix_attr(m),
            num(b.1 + 2.0),
            esc(&name),
            num(size),
            if self.mask { "#fff".to_string() } else { fill },
            opacity("fill-opacity", alpha)
        );
    }

    /// A paint for a fill style: the attribute's value and its opacity.
    fn paint(&mut self, f: &swf::FillStyle, cx: Cx) -> Option<(String, f64)> {
        if self.mask {
            return Some(("#fff".into(), 1.0));
        }
        use swf::FillStyle as F;
        let grad = |s: &mut Self, g: &swf::Gradient, radial: bool, focal: f64| {
            let id = s.id("g");
            let m = si::mat(&g.matrix);
            let mut a = String::new();
            match g.spread {
                swf::GradientSpread::Reflect => a.push_str(" spreadMethod=\"reflect\""),
                swf::GradientSpread::Repeat => a.push_str(" spreadMethod=\"repeat\""),
                swf::GradientSpread::Pad => {}
            }
            if g.interpolation == swf::GradientInterpolation::LinearRgb {
                a.push_str(" color-interpolation=\"linearRGB\"");
            }
            let stops: String = g
                .records
                .iter()
                .map(|r| {
                    let (c, o) = cx.apply(&r.color);
                    format!(
                        "<stop offset=\"{}\" stop-color=\"{c}\"{}/>",
                        num4(f64::from(r.ratio) / 255.0),
                        opacity("stop-opacity", o)
                    )
                })
                .collect();
            let shape = if radial {
                format!(
                    "radialGradient id=\"{id}\" cx=\"0\" cy=\"0\" r=\"819.2\" fx=\"{}\" fy=\"0\"",
                    num(focal * 819.2)
                )
            } else {
                format!("linearGradient id=\"{id}\" x1=\"-819.2\" y1=\"0\" x2=\"819.2\" y2=\"0\"")
            };
            let tag = if radial {
                "radialGradient"
            } else {
                "linearGradient"
            };
            let _ = writeln!(
                s.defs,
                "<{shape} gradientUnits=\"userSpaceOnUse\" gradientTransform=\"{}\"{a}>{stops}</{tag}>",
                matrix_attr(m)
            );
            (format!("url(#{id})"), 1.0)
        };
        Some(match f {
            F::Color(c) => cx.apply(c),
            F::LinearGradient(g) => grad(self, g, false, 0.0),
            F::RadialGradient(g) => grad(self, g, true, 0.0),
            F::FocalGradient {
                gradient,
                focal_point,
            } => grad(self, gradient, true, focal_point.to_f64()),
            F::Bitmap {
                id,
                matrix,
                is_smoothed,
                ..
            } => {
                let (w, h) = self.image(*id)?;
                let pid = self.id("p");
                let m = si::mat(matrix);
                let m = [
                    m[0] / 20.0,
                    m[1] / 20.0,
                    m[2] / 20.0,
                    m[3] / 20.0,
                    m[4],
                    m[5],
                ];
                let _ = writeln!(
                    self.defs,
                    "<pattern id=\"{pid}\" patternUnits=\"userSpaceOnUse\" width=\"{w}\" height=\"{h}\" patternTransform=\"{}\"><use xlink:href=\"#bm{id}\"{}/></pattern>",
                    matrix_attr(m),
                    if *is_smoothed {
                        ""
                    } else {
                        " style=\"image-rendering:pixelated\""
                    }
                );
                (format!("url(#{pid})"), cx.0[3].clamp(0.0, 1.0))
            }
        })
    }

    /// A bitmap's `<image>` in the defs, once.
    fn image(&mut self, id: u16) -> Option<(u32, u32)> {
        if let Some(s) = self.images.get(&id) {
            return *s;
        }
        let made = self
            .lib
            .defs
            .get(&id)
            .and_then(bitmap_uri)
            .map(|(w, h, uri)| {
                let _ = writeln!(
                    self.defs,
                    "<image id=\"bm{id}\" width=\"{w}\" height=\"{h}\" xlink:href=\"{uri}\"/>"
                );
                (w, h)
            });
        self.images.insert(id, made);
        made
    }

    /// A shape through `m` (pixels): each layer's fills, then its strokes.
    fn shape(&mut self, src: &ShapeSrc, m: [f64; 6], cx: Cx, nonzero: bool) {
        let mut fills = src.fills.clone();
        let mut lines = src.lines.clone();
        let (mut f0, mut f1, mut ln) = (0u32, 0u32, 0u32);
        let mut fill_edges: BTreeMap<u32, Vec<Edge>> = BTreeMap::new();
        let mut strokes: BTreeMap<u32, String> = BTreeMap::new();
        let mut pos = (0.0, 0.0);
        let mut pen: Option<(u32, (f64, f64))> = None;
        let mut out = String::new();
        let flush = |s: &mut Self,
                     out: &mut String,
                     fe: &mut BTreeMap<u32, Vec<Edge>>,
                     st: &mut BTreeMap<u32, String>,
                     fills: &[swf::FillStyle],
                     lines: &[swf::LineStyle]| {
            for (f, edges) in std::mem::take(fe) {
                let Some(style) = fills.get(f as usize - 1) else {
                    continue;
                };
                let Some((paint, o)) = s.paint(style, cx) else {
                    continue;
                };
                let d = fill_path(&edges, nonzero);
                let _ = writeln!(
                    out,
                    "<path fill=\"{paint}\"{}{} d=\"{d}\"/>",
                    opacity("fill-opacity", o),
                    if nonzero {
                        ""
                    } else {
                        " fill-rule=\"evenodd\""
                    }
                );
            }
            for (l, d) in std::mem::take(st) {
                if s.mask {
                    continue;
                }
                let Some(style) = lines.get(l as usize - 1) else {
                    continue;
                };
                let Some((paint, o)) = s.paint(style.fill_style(), cx) else {
                    continue;
                };
                let w = px(style.width());
                let mut a = String::new();
                if w == 0.0 || !(style.allow_scale_x() || style.allow_scale_y()) {
                    a.push_str(" vector-effect=\"non-scaling-stroke\"");
                }
                let _ = write!(
                    a,
                    " stroke-width=\"{}\"",
                    num(w.max(if w == 0.0 { 1.0 } else { 0.0 }))
                );
                match style.start_cap() {
                    swf::LineCapStyle::None => a.push_str(" stroke-linecap=\"butt\""),
                    swf::LineCapStyle::Square => a.push_str(" stroke-linecap=\"square\""),
                    swf::LineCapStyle::Round => a.push_str(" stroke-linecap=\"round\""),
                }
                match style.join_style() {
                    swf::LineJoinStyle::Bevel => a.push_str(" stroke-linejoin=\"bevel\""),
                    swf::LineJoinStyle::Miter(k) => {
                        let _ = write!(
                            a,
                            " stroke-linejoin=\"miter\" stroke-miterlimit=\"{}\"",
                            num(k.to_f64().max(1.0))
                        );
                    }
                    swf::LineJoinStyle::Round => a.push_str(" stroke-linejoin=\"round\""),
                }
                let _ = writeln!(
                    out,
                    "<path fill=\"none\" stroke=\"{paint}\"{}{a} d=\"{d}\"/>",
                    opacity("stroke-opacity", o)
                );
            }
        };
        for r in &src.recs {
            match r {
                Rec::Styles(a, b, l, new) => {
                    if let Some((nf, nl)) = new {
                        flush(
                            self,
                            &mut out,
                            &mut fill_edges,
                            &mut strokes,
                            &fills,
                            &lines,
                        );
                        fills = nf.clone();
                        lines = nl.clone();
                        f0 = 0;
                        f1 = 0;
                        ln = 0;
                    }
                    if let Some(a) = a {
                        f0 = *a;
                    }
                    if let Some(b) = b {
                        f1 = *b;
                    }
                    if let Some(l) = l {
                        ln = *l;
                        pen = None;
                    }
                }
                Rec::Seg(Seg::Move(x, y)) => {
                    pos = (*x, *y);
                    pen = None;
                }
                Rec::Seg(s) => {
                    let (c, b) = match *s {
                        Seg::Line(x, y) => (None, (x, y)),
                        Seg::Curve(cx_, cy_, x, y) => (Some((cx_, cy_)), (x, y)),
                        Seg::Move(..) => unreachable!(),
                    };
                    let e = Edge { a: pos, c, b };
                    if f1 != 0 {
                        fill_edges.entry(f1).or_default().push(e);
                    }
                    if f0 != 0 && f0 != f1 {
                        fill_edges
                            .entry(f0)
                            .or_default()
                            .push(Edge { a: b, c, b: pos });
                    }
                    if ln != 0 {
                        let d = strokes.entry(ln).or_default();
                        if pen.is_none_or(|p| p.0 != ln || key(p.1) != key(pos)) {
                            let _ = write!(d, "M{} {}", num(pos.0 / 20.0), num(pos.1 / 20.0));
                        }
                        match c {
                            Some(c) => {
                                let _ = write!(
                                    d,
                                    "Q{} {} {} {}",
                                    num(c.0 / 20.0),
                                    num(c.1 / 20.0),
                                    num(b.0 / 20.0),
                                    num(b.1 / 20.0)
                                );
                            }
                            None => {
                                let _ = write!(d, "L{} {}", num(b.0 / 20.0), num(b.1 / 20.0));
                            }
                        }
                        pen = Some((ln, b));
                    }
                    pos = b;
                }
            }
        }
        flush(
            self,
            &mut out,
            &mut fill_edges,
            &mut strokes,
            &fills,
            &lines,
        );
        if out.is_empty() {
            return;
        }
        if m == si::IDENT {
            self.body.push_str(&out);
        } else {
            let _ = writeln!(self.body, "<g transform=\"{}\">\n{out}</g>", matrix_attr(m));
        }
    }
}

fn opacity(attr: &str, o: f64) -> String {
    if o >= 0.999 {
        String::new()
    } else {
        format!(" {attr}=\"{}\"", num4(o.max(0.0)))
    }
}

fn rect(r: &swf::Rectangle<swf::Twips>) -> (f64, f64, f64, f64) {
    (px(r.x_min), px(r.y_min), px(r.x_max), px(r.y_max))
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let t = tag.trim_start_matches('/').to_ascii_lowercase();
                if ((t.starts_with('p') && !t.starts_with("pa")) || t.starts_with("br"))
                    && !out.is_empty()
                    && !out.ends_with('\n')
                {
                    out.push('\n');
                }
            }
            _ if in_tag => tag.push(c),
            _ => out.push(c),
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
        .trim_end()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        // A square's edges in any order and direction join into one closed path.
        let e = |a: (f64, f64), b: (f64, f64)| Edge { a, c: None, b };
        let sq = [
            e((0.0, 0.0), (200.0, 0.0)),
            e((200.0, 200.0), (200.0, 0.0)),
            e((200.0, 200.0), (0.0, 200.0)),
            e((0.0, 0.0), (0.0, 200.0)),
        ];
        assert_eq!(fill_path(&sq, false), "M0 0L10 0L10 10L0 10L0 0Z");
        // Marker pairs are taken out before the frame header, not after it.
        let j = [
            0xFF, 0xD8, 0xFF, 0xDB, 0, 3, 9, 0xFF, 0xD9, 0xFF, 0xD8, 0xFF, 0xC0, 0, 2, 0xFF, 0xD9,
            0xFF, 0xD8,
        ];
        assert_eq!(
            clean_jpeg(&j),
            [
                0xFF, 0xD8, 0xFF, 0xDB, 0, 3, 9, 0xFF, 0xC0, 0, 2, 0xFF, 0xD9, 0xFF, 0xD8
            ]
        );
        assert!(key_frame(swf::VideoCodec::Vp6, &[0x00]));
        assert!(!key_frame(swf::VideoCodec::Vp6, &[0x80]));
        assert!(key_frame(swf::VideoCodec::ScreenVideo, &[0x13]));
        let w = wav(8000, 1, 16, &[1, 0, 2, 0]);
        assert_eq!((&w[..4], w.len()), (&b"RIFF"[..], 48));
        assert_eq!(strip_tags("<p>a &amp; b</p><p>c</p>"), "a & b\nc");
    }
}
