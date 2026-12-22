//! Publishing (PLAN M6): a document written as a SWF, its ActionScript 2 compiled by as2c.
//!
//! How the movie is built:
//! - Every timeline (the scenes one after another, and each symbol's) is turned, frame by frame,
//!   into a display list: depth → character with its matrix, colour transform and name. The
//!   tags of a frame are the differences from the frame before (RemoveObject2, PlaceObject2 to
//!   place or to move), its frame scripts' DoAction, its label, then ShowFrame. Tweens come out
//!   as a move on every frame, as legacy 5.5 writes them.
//! - Depths: layers from the bottom up, each layer taking as many depths as its fullest
//!   keyframe has elements; a mask layer goes below the layers it masks, its content clipping
//!   up to their top depth.
//! - Characters are defined when first used: shapes (ide-render's records), movie clips and
//!   graphics as DefineSprite, buttons as DefineButton2, bitmaps (`bitmap_tags`, the ide-jpeg crate) as
//!   legacy 5.5 writes them under a bitmap-filled shape, static text as its glyph outlines.
//! - ActionScript 2: each frame's scripts (its layers', top first) are one compilation unit; as2c
//!   compiles them with the classes they use, laid out as legacy 5.5 lays them out. The class
//!   blocks go in the export frame as `__Packages.*` sprites with DoInitAction.
//!
//! - Button instances' `on (…)` handlers in their own DefineButton2, clip handlers in
//!   PlaceObject2, `#initclip` as DoInitAction; depths, shape sharing and merging as legacy 5.5 does
//!   them.
//!
//! - Sounds (`sound.rs`): DefineSound with
//!   each compression, StartSound with sync, loops and envelopes, linkage, stream sounds, and
//!   the sound heads legacy 5.5 writes. MP3 that legacy 5.5 encodes itself is encoded by `rusty_mp3`.
//!
//! - Shape tweens (`morph.rs`): the keyframe's stored
//!   `<MorphShape>` as DefineMorphShape, a ratio per frame.
//!
//! - Filters, blend modes and Cache as Bitmap (`filters.rs`) as PlaceObject3.
//!
//! - ActionScript 3.0 (`as3.rs`): the timelines and classes compiled by as3c, one DoABC and a
//!   SymbolClass at the end of the export frame. Runtime shared libraries (TLF's textLayout.swc
//!   by default): the movie wrapped in legacy 5.5's preloader when legacy 5.5's own folder is
//!   there (`rsl.rs`), else linked in.
//!
//! - Compiled clips (AS2 v2 components, `compiled_clip.rs`): the symbols and classes their
//!   movies hold,
//!   in legacy 5.5's order and numbering, and each instance's parameters as its Construct
//!   handler.
//!
//! Protect, Permit debugging (EnableDebugger2, DebugID and the SWD), the script time limit and
//! hardware acceleration follow Publish Settings.
//!
//! Multi-frame graphics are written into their parents' frames.
//!
//! Button sounds are written as DefineButtonSound; ActionScript 2.0 runtime sharing as ExportAssets
//! and ImportAssets2 / ImportAssets.
//!
//! The size report is `report`.
//!
//! The RSL preloader methods "wrap" and "event" (custom loop) are legacy 5.5's. Component data
//! binding publishes legacy 5.5's binding classes and frame code (`ide_command::databinding`). XMP
//! metadata comes from the document's own packet (`xmp`; SplashCraft writes one when saving,
//! `ide_model::xmp`); a document without one publishes none.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use ide_model::{Document, Layer, PageElement, Timeline, TimelineRef};
use swf::{Fixed8, Tag};

mod as2;
mod as3;
pub mod assembly;
mod bitmaps;
mod buttons;
mod characters;
mod clip_tags;
mod compiled_clip;
mod convert;
mod display;
mod embed;
pub mod export;
pub mod files;
mod filters;
pub mod flv;
mod fonts;
pub mod html;
mod ik_runtime;
pub mod images;
mod prepare;
mod preview;
mod settings;
mod three_d;
mod timeline;
mod timeline_sound;
use ide_jpeg as jpeg;
mod morph;
mod protect;
pub mod report;
mod rsl;
mod shapes;
mod sound;
pub mod swc_export;
mod swd;
pub mod xmp;

pub(crate) use as2::strings_runtime;
use as2::*;
pub use as2::{as2_place, check_script, check_syntax, still_compiles};
pub use bitmaps::bitmap_size;
use characters::*;
use clip_tags::*;
pub use display::adjust_color_bits;
use display::*;
use fonts::*;
use prepare::*;
pub(crate) use prepare::{component_params_changed, parts};
pub use prepare::{scene_alone, symbol_swf};
use preview::*;
pub use preview::{ComponentPreview, component_preview};
pub use protect::md5_crypt;
use settings::*;
pub use settings::{As3Settings, Library, Linkage, Settings, config_constants};
pub use sound::Audio;
pub use text::script_font;
use timeline::*;
use timeline_sound::*;
mod text;

/// Where the publisher finds what it needs.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// as2c's folder, holding its intrinsics (`std/`, `std8/`, `stdext/`); default
    /// `compilers/as2c` in this workspace. Without the folder, as2c's built-in copies are used.
    pub as2c_home: Option<PathBuf>,
    /// The FLA's folder: class paths and `#include` are relative to it.
    pub fla_dir: Option<PathBuf>,
    /// Fonts for text (without them, text is left out).
    pub fonts: Option<Arc<ide_render::fonts::FontDb>>,
    /// The global ActionScript 2.0 class path (legacy 5.5's preference: its `Classes` folder, with
    /// the `mx` component classes, and folders of shared classes), searched after the document's.
    pub class_paths: Vec<PathBuf>,
    /// Legacy 5.5's "ActionScript 3.0" configuration folder (its `FP10.2/playerglobal.swc` and the
    /// like, `libs/`); `$(AppConfig)` is its parent. Without it SplashCraft's built-in SWCs are
    /// used.
    pub as3_config: Option<PathBuf>,
    /// The global ActionScript 3.0 settings (Preferences ▸ ActionScript ▸ ActionScript 3.0
    /// Settings): source and library paths searched after the document's, external library paths,
    /// and the Flex SDK path (`$(FlexSDK)`, legacy 5.5's `$(AppConfig)/ActionScript
    /// 3.0/flex_sdk/4.0.0` when empty).
    pub as3_global: As3Global,
    /// The SWF's name without `.swf`: the package of the generated timeline classes
    /// (`<name>_fla.MainTimeline`).
    pub swf_name: Option<String>,
    /// The FLA's name without `.fla`: the Strings panel's language files are
    /// `<lang>/<fla>_<lang>.xml` (the SWF's name when not given).
    pub fla_name: Option<String>,
    /// When publishing, as XMP writes it (`2026-11-17T10:30:00-08:00`): the SWF's MetadataDate and
    /// ModifyDate, as legacy 5.5 stamps them. `None` keeps the document's.
    pub publish_time: Option<String>,
    /// Link runtime shared libraries into the movie instead of wrapping it in the preloader
    /// that loads them: for Test Movie, whose player fetches nothing.
    pub link_rsls: bool,
    /// The Font Embedding dialog's character ranges (legacy 5.5's
    /// `FontEmbedding/UnicodeTable.xml`): a dynamic or input text with embedded outlines gets the
    /// ranges of the font item of its face. `None`: the built-in table
    /// (`ide_command::char_ranges`).
    pub embed_ranges: Option<Arc<Vec<ide_command::fonts::Range>>>,
    /// Makes the random parts (password salts, the debug ID) repeatable; `None` draws them.
    pub seed: Option<u64>,
    /// Export GIF's last Colors, Transparent and Interlace: the published GIF follows them, as
    /// legacy 5.5's does.
    pub gif_export: images::GifOptions,
    /// The settings folder's `FLVPlayback Skins`: the skins the document's players name are
    /// published with it ([`Published::skins`]).
    pub skins: Option<PathBuf>,
    /// Compile to Assembly ([`assembly`]): note source lines and hand back each script's code
    /// ([`Published::assembly`]).
    pub assembly: Option<assembly::AsmRequest>,
}

/// [`Options::as3_global`].
#[derive(Debug, Clone, Default)]
pub struct As3Global {
    pub source_paths: Vec<String>,
    pub library_paths: Vec<String>,
    pub external_library_paths: Vec<String>,
    pub flex_sdk: String,
}

/// A note from publishing, for the Output and Compiler Errors panels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub error: bool,
    /// Where: "Scene 1, frame 1" and the like, empty when it isn't about a place.
    pub location: String,
    pub text: String,
    /// The script it is about, when there is one to go to, and the line in it (1-based).
    pub source: Option<Source>,
    pub line: Option<u32>,
}

/// A script a [`Message`] is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A class file or a file a script includes: its path.
    File(String),
    /// A keyframe's: the layer's place in its timeline (top first) and the frame (0-based).
    Frame {
        timeline: TimelineRef,
        layer: usize,
        frame: u32,
    },
    /// A button's or movie clip's (ActionScript 1.0 and 2.0).
    Instance(ide_command::ElementPath),
}

impl Source {
    fn file(path: &str) -> Option<Source> {
        // (Not one built in.)
        (std::path::Path::new(path).is_absolute() && std::path::Path::new(path).is_file())
            .then(|| Source::File(path.to_owned()))
    }

    /// Its timeline and layer's place.
    fn layer_mut(&mut self) -> Option<(&TimelineRef, &mut usize)> {
        match self {
            Source::File(_) => None,
            Source::Frame {
                timeline, layer, ..
            } => Some((timeline, layer)),
            Source::Instance(path) => Some((&path.timeline, &mut path.layer)),
        }
    }

    /// In scene `i` (a document published with that scene alone has it as its first).
    pub fn in_scene(&mut self, i: usize) {
        let t = match self {
            Source::File(_) => return,
            Source::Frame { timeline, .. } => timeline,
            Source::Instance(path) => &mut path.timeline,
        };
        if let TimelineRef::Scene(s) = t {
            *s = i;
        }
    }
}

/// The result: the SWF (also when scripts had errors, as legacy 5.5 still writes one) and notes.
#[derive(Debug, Clone, Default)]
pub struct Published {
    pub swf: Vec<u8>,
    pub messages: Vec<Message>,
    /// Files published next to the SWF: (file name, bytes); the RSLs its relative RSL URLs
    /// name.
    pub files: Vec<(String, Vec<u8>)>,
    /// The video players' skins, put next to the SWF where no file has the name yet (legacy 5.5 on
    /// Publish and Export Movie, not when one is chosen; it leaves a file that is there as it is).
    pub skins: Vec<(String, Vec<u8>)>,
    /// With Permit debugging (ActionScript 1.0 and 2.0): the SWD debug file, written beside
    /// the SWF with its name and `.swd`.
    pub swd: Option<Vec<u8>>,
    /// With Generate size report: the report (`report::text`), written beside the SWF as
    /// `<name> Report.txt`; its counts (`report::data`).
    pub report: Option<(String, report::Data)>,
    /// With Generate size report: what the report took from the document (to apply to another SWF
    /// of the same document, as the tests do with legacy 5.5's).
    pub report_input: Option<report::Input>,
    /// With the SWC format ticked (ActionScript 3.0): each DoABC's catalog dependencies, by
    /// its name (`swc_export::publish_swc` makes the SWC).
    pub catalog_deps: Vec<(String, Vec<(String, String)>)>,
    /// Runtime shared library preloading keeps a movie of more than one frame from streaming:
    /// legacy 5.5's warning text, naming the libraries preloaded. Set when the settings preload
    /// (the "wrap" method), also when Test Movie links the libraries in.
    pub rsl_warning: Option<String>,
    /// With [`Options::assembly`]: each script's code.
    pub assembly: Option<assembly::AsmInfo>,
}

impl Published {
    /// Where the size report goes for a SWF at `swf`.
    pub fn report_path(swf: &std::path::Path) -> PathBuf {
        let stem = swf.file_stem().unwrap_or_default().to_string_lossy();
        swf.with_file_name(format!("{stem} Report.txt"))
    }
}

impl Published {
    /// Writes the SWF to `path` and the other files next to it.
    pub fn write_beside(&self, path: &std::path::Path) -> std::io::Result<()> {
        use ide_xfl::files::write_safely;
        write_safely(path, &self.swf)?;
        if let Some(swd) = &self.swd {
            write_safely(&path.with_extension("swd"), swd)?;
        }
        if let Some((text, _)) = &self.report {
            write_safely(&Self::report_path(path), text.as_bytes())?;
        }
        let dir = path.parent().unwrap_or(std::path::Path::new("."));
        for (name, data) in &self.files {
            write_safely(&dir.join(name), data)?;
        }
        for (path, data) in self.missing_skins(dir) {
            write_safely(&path, data)?;
        }
        Ok(())
    }

    /// The skins `dir` hasn't got, with their paths there.
    pub fn missing_skins(&self, dir: &std::path::Path) -> Vec<(PathBuf, &[u8])> {
        (self.skins.iter())
            .map(|(name, data)| (dir.join(name), &data[..]))
            .filter(|(p, _)| !p.exists())
            .collect()
    }

    pub fn errors(&self) -> impl Iterator<Item = &Message> {
        self.messages.iter().filter(|m| m.error)
    }
}

pub fn publish(doc: Arc<Document>, opts: &Options) -> Published {
    // Component instances as their definitions are now.
    let doc = ide_command::component::all_brought_up(&doc).map_or(doc, Arc::new);
    let skins = skins_of(&doc, opts);
    let mut p = publish_movie(doc, opts);
    p.skins = skins;
    p
}

/// The skin files the video players in `doc` name (`Video Skin` parameters), from the
/// settings folder's `FLVPlayback Skins/ActionScript 3.0` or `2.0`. A custom URL names none
/// of them.
fn skins_of(doc: &Document, opts: &Options) -> Vec<(String, Vec<u8>)> {
    let Some(dir) = &opts.skins else {
        return Vec::new();
    };
    let dir = dir.join(match Settings::of(doc).as_version {
        3 => "ActionScript 3.0",
        _ => "ActionScript 2.0",
    });
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let timelines = doc
        .scenes()
        .chain(doc.symbols.values().filter_map(|f| f.item.timeline()));
    for f in timelines
        .flat_map(|t| t.layers.iter().flat_map(|l| l.iter()))
        .flat_map(|l| l.frames.iter().flat_map(|l| l.iter()))
    {
        for e in parts(f) {
            for p in ide_command::component::params_of(e).unwrap_or_default() {
                // A file's name alone, not a path out of the folder.
                let plain = std::path::Path::new(&p.value).file_name()
                    == Some(std::ffi::OsStr::new(&p.value));
                if p.kind == "Video Skin"
                    && plain
                    && !out.iter().any(|s| s.0 == p.value)
                    && let Ok(data) = std::fs::read(dir.join(&p.value))
                {
                    out.push((p.value, data));
                }
            }
        }
    }
    out
}

fn publish_movie(doc: Arc<Document>, opts: &Options) -> Published {
    publish_with(doc, opts, false)
}

fn publish_with(doc: Arc<Document>, opts: &Options, separate_abc: bool) -> Published {
    // Text in a font symbol's face ("Fnt*") uses the symbol's font.
    let old = ide_render::fonts::set_font_symbols(ide_render::fonts::font_symbols_of(&doc));
    let out = publish_doc(doc, opts, separate_abc);
    ide_render::fonts::set_font_symbols(old);
    out
}

fn publish_doc(doc: Arc<Document>, opts: &Options, separate_abc: bool) -> Published {
    let settings = Settings::of(&doc);
    if !settings.include_hidden {
        let mut out = publish_visible(
            without_hidden_layers(doc.clone()),
            opts,
            settings,
            separate_abc,
        );
        // Messages count the document's layers, the hidden ones too.
        for s in out.messages.iter_mut().filter_map(|m| m.source.as_mut()) {
            if let Some((t, layer)) = s.layer_mut()
                && let Some(t) = doc.timeline(t)
                && let Some((i, _)) = (t.layers.iter().flat_map(|l| l.iter()).enumerate())
                    .filter(|(_, l)| l.visible != Some(false))
                    .nth(*layer)
            {
                *layer = i;
            }
        }
        return out;
    }
    publish_visible(doc, opts, settings, separate_abc)
}

/// `publish_doc` without the hidden layers, when they aren't published.
fn publish_visible(
    doc: Arc<Document>,
    opts: &Options,
    settings: Settings,
    separate_abc: bool,
) -> Published {
    let doc = by_instance_type(doc);
    let strings = strings_runtime(&doc, opts);
    let doc = if settings.as_version >= 3 {
        three_d::scripts(name_components(doc, strings.is_some()))
    } else if let Some(rt) = &strings {
        as2_strings(doc, rt)
    } else {
        doc
    };
    let doc = with_tween_filters(doc);
    let mut p = Publisher::new(doc.clone(), opts, settings.clone());
    p.separate_abc = separate_abc;
    let out = p.run();
    // Equal shapes share one character, written as the last copy published (`copies*`): when that
    // isn't the copy written, again with it.
    let last = std::mem::take(&mut p.last_copy);
    if last.iter().any(|(k, c)| p.written_copy.get(k) != Some(c)) {
        let mut p = Publisher::new(doc, opts, settings);
        p.separate_abc = separate_abc;
        p.prefer = last;
        return p.run();
    }
    out
}

struct Publisher<'o> {
    doc: Arc<Document>,
    /// Password salts and the debug ID.
    random: protect::Random,
    /// The DebugID of a movie published with Permit debugging (also in its SWD).
    debug_id: [u8; 16],
    /// With Permit debugging: the scripts for the SWD.
    debug_scripts: Vec<swd::Script>,
    /// Compile to Assembly: each script's code.
    asm: assembly::AsmInfo,
    /// The ids of compiled clips' sprites, whose tags keep their own headers.
    clip_sprites: HashSet<u16>,
    /// ActionScript 3.0 compiled clips' characters, written as Flex writes them: their headers left
    /// as they are (short when they fit).
    flex_chars: HashSet<u16>,
    /// One DoABC per compiled script, named for it, rather than legacy 5.5's merged block: a SWC's
    /// `library.swf` (Export SWC File, `swc_export`).
    separate_abc: bool,
    /// For the size report: the compiled scripts, and the symbols published.
    report_scripts: Vec<report::Script>,
    shown_symbols: Vec<String>,
    /// Per shared shape (`same_key`): the copy written, and the last copy published.
    written_copy: HashMap<Vec<u8>, (ide_render::rec::DefineShape, (i32, i32))>,
    last_copy: HashMap<Vec<u8>, (ide_render::rec::DefineShape, (i32, i32))>,
    /// The copies to write (from a first pass's `last_copy`).
    prefer: HashMap<Vec<u8>, (ide_render::rec::DefineShape, (i32, i32))>,
    opts: &'o Options,
    settings: Settings,
    renderer: ide_render::Renderer,
    symbols: HashMap<String, String>,
    /// Definition tags, in order (written before the main timeline's frames that use them).
    defs: Vec<u8>,
    ids: HashMap<Key, u16>,
    next_id: u16,
    messages: Vec<Message>,
    /// Compiled frame scripts: (timeline key, frame) → DoAction bodies, top layer first.
    scripts: HashMap<(String, u32), Vec<Vec<u8>>>,
    /// Class blocks: (`__Packages.*` name, DoInitAction body).
    classes: Vec<(String, Vec<u8>)>,
    /// Compiled clips' movies, by library item name (`None`: unreadable).
    clips: HashMap<String, Option<std::rc::Rc<compiled_clip::Clip>>>,
    /// ActionScript 3.0 compiled clips: their SWCs (`bin/` href, bytes) for the compiler, the
    /// classes of the characters written (SymbolClass), and each clip's id map.
    as3_swcs: Vec<(String, Vec<u8>)>,
    as3_clip_classes: Vec<(u16, String)>,
    /// [`Published::catalog_deps`].
    catalog_deps: Vec<(String, Vec<(String, String)>)>,
    as3_clip_ids: HashMap<String, HashMap<u16, u16>>,
    /// Compiled clips' symbols written so far, by export name.
    clip_exports: HashMap<String, u16>,
    /// Compiled clips' characters written so far, by tag code and body (with id 0): a character
    /// another clip brought the same is shared (c5's font).
    clip_bodies: HashMap<(u16, Vec<u8>), u16>,
    /// Compiled clips' class blocks, each once, in the order the clips were defined.
    clip_classes: Vec<(String, Vec<u8>)>,
    /// ActionScript 2.0 classes the scripts name that the compiler has only the names of.
    names_only: Vec<String>,
    /// The catalog time stamps of `clip_classes`' copies.
    clip_class_stamps: HashMap<String, u64>,
    /// The order of compiled clips' classes (from their catalogs), made when the first is
    /// defined, and the ids given to them so far (by `mx.…` name).
    class_order: Option<compiled_clip::ClassOrder>,
    /// Data-binding code is published (its classes are written first).
    bindings_published: bool,
    clip_class_ids: HashMap<String, u16>,
    /// `Object.registerClass` for each AS 2.0 linkage class: (symbol name, DoInitAction body),
    /// in the order they are written (the library's, reversed).
    registrations: Vec<(String, Vec<u8>)>,
    /// Symbols being defined (a symbol inside itself is left out).
    defining: Vec<String>,
    /// The elements behind `Key::Element` and `Key::TextBorder`, by address.
    elements: HashMap<usize, PageElement>,
    /// Shape tweens met so far, by their keyframe's address.
    morphs: HashMap<usize, MorphInfo>,
    /// Movie clip symbols in the order they are met (outer before inner): the `_<n>` of AS3's
    /// generated class names.
    symbol_order: Vec<String>,
    /// The (empty) JPEGTables tag is written.
    jpeg_tables: bool,
    /// The frame whose display list is being read is in a tween.
    tweening: bool,
    /// "Text is left out" said once.
    no_fonts_noted: bool,
    /// Compiled instance scripts, by the instance's address: buttons' `on (…)` handlers and
    /// clips' `onClipEvent (…)` / `on (…)` handlers.
    button_handlers: HashMap<usize, Vec<as2c::HandlerOutput>>,
    /// An RSL wrapper to put around the movie: its classes and loading animation.
    rsl_wrap: Option<(rsl::Preloader, Vec<u8>)>,
    /// The libraries the settings preload with the wrapping preloader: (file name, feature).
    rsl_preloaded: Vec<(String, Option<String>)>,
    /// Files published next to the SWF.
    files: Vec<(String, Vec<u8>)>,
    clip_handlers: HashMap<usize, Vec<as2c::HandlerOutput>>,
    /// Movie clip symbols' `#initclip` blocks (in their first frame's scripts).
    init_clips: HashMap<String, Vec<as2c::InitClipOutput>>,
    /// `#initclip` blocks of the symbols defined so far, written at the end of the main
    /// timeline's frame: (order, sprite, actions).
    pending_init: Vec<(u32, u16, Vec<u8>)>,
    /// ActionScript 3.0 with classes exported in a frame later than 1: what is exported in the
    /// first frame is defined in that frame instead.
    deferred: Vec<Key>,
    /// Shapes defined so far, by their tag with id 0 moved to the origin: identical shapes
    /// (up to a translation) share a character. The value: the character and its origin.
    shapes: HashMap<Vec<u8>, (u16, i32, i32)>,
    /// The key each shape's character was first written for.
    first_keys: HashMap<u16, Key>,
    /// Characters placed moved (a shape sharing another's character): the translation.
    offsets: HashMap<Key, (i32, i32)>,
    /// Shapes of elements (and text borders), made once.
    shape_defs: HashMap<(usize, bool), Option<ShapeDef>>,
    /// Fonts the movie's text uses, with the characters it uses from each.
    fonts: Vec<text::FontUse>,
    font_keys: HashMap<text::FontKey, usize>,
    /// The copy written for each shape (by `same_key`), the first met in the library's symbols,
    /// with its origin.
    reps: HashMap<Vec<u8>, (ide_render::rec::DefineShape, (i32, i32))>,
    /// Shapes in groups (by address): written at the origin and placed moved, as legacy 5.5 does
    /// (drawn shapes are written where they are).
    grouped: std::collections::HashSet<usize>,
    /// The highest depth each symbol's timeline places something at (an instance of it takes
    /// one more depth than that).
    tops: HashMap<String, u16>,
    /// Library sounds by name.
    sounds: HashMap<String, ide_model::library::LibItem>,
    /// The playback format byte of the movie's sound heads (`None`: the movie has no sound).
    playback: Option<u8>,
    /// Static texts defined, by their DefineText (with character 0) and CSM setting.
    static_texts: HashMap<(Vec<u8>, bool, [u32; 2]), u16>,
    /// The movie has event sounds (DefineSound): then every movie clip has a sound head.
    event_sounds: bool,
    /// "Speech isn't encoded" said once.
    speech_noted: bool,
    /// Font symbols exported for ActionScript or sharing, by name (`font_items`).
    font_items: HashMap<String, FontItem>,
    /// The words in an ActionScript 3.0 movie's scripts (`names_in_scripts`).
    script_names: HashSet<String>,
    /// The movies an ActionScript 3.0 movie imports from, each written once.
    import_urls: Vec<String>,
    /// What it imports, by a number standing for its character (it has none): its class, and
    /// whether it is a bitmap.
    import_classes: HashMap<u16, (String, bool)>,
    /// The DefineButton2 of each button symbol's instances that track as a menu item.
    menu_buttons: HashMap<String, u16>,
}

/// The tag bytes of `t`.
/// The as2c unit of the data-binding code.
const BINDINGS_UNIT: &str = "bindings#";

impl<'o> Publisher<'o> {
    fn new(doc: Arc<Document>, opts: &'o Options, settings: Settings) -> Self {
        let mut renderer = ide_render::Renderer::new(doc.clone());
        if let Some(f) = &opts.fonts {
            renderer = renderer.with_fonts(f.clone());
        }
        let symbols = doc
            .symbols
            .iter()
            .filter_map(|(k, s)| Some((s.item.name.clone()?, k.clone())))
            .collect();
        let sounds = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .filter(|i| i.kind == "DOMSoundItem")
            .filter_map(|i| Some((i.name.clone()?, i.clone())))
            .collect();
        let mut random = protect::Random::new(opts.seed);
        let debug_id = random.id();
        Publisher {
            doc,
            random,
            debug_id,
            debug_scripts: Vec::new(),
            asm: Default::default(),
            clip_sprites: HashSet::new(),
            flex_chars: HashSet::new(),
            separate_abc: false,
            report_scripts: Vec::new(),
            shown_symbols: Vec::new(),
            written_copy: HashMap::new(),
            last_copy: HashMap::new(),
            prefer: HashMap::new(),
            opts,
            settings,
            renderer,
            symbols,
            defs: Vec::new(),
            ids: HashMap::new(),
            next_id: 1,
            messages: Vec::new(),
            scripts: HashMap::new(),
            classes: Vec::new(),
            clips: HashMap::new(),
            as3_swcs: Vec::new(),
            as3_clip_classes: Vec::new(),
            catalog_deps: Vec::new(),
            as3_clip_ids: HashMap::new(),
            clip_exports: HashMap::new(),
            clip_bodies: HashMap::new(),
            clip_classes: Vec::new(),
            names_only: Vec::new(),
            clip_class_stamps: HashMap::new(),
            class_order: None,
            bindings_published: false,
            clip_class_ids: HashMap::new(),
            registrations: Vec::new(),
            defining: Vec::new(),
            elements: HashMap::new(),
            morphs: HashMap::new(),
            symbol_order: Vec::new(),
            jpeg_tables: false,
            tweening: false,
            no_fonts_noted: false,
            button_handlers: HashMap::new(),
            rsl_wrap: None,
            rsl_preloaded: Vec::new(),
            files: Vec::new(),
            clip_handlers: HashMap::new(),
            init_clips: HashMap::new(),
            pending_init: Vec::new(),
            deferred: Vec::new(),
            shapes: HashMap::new(),
            first_keys: HashMap::new(),
            offsets: HashMap::new(),
            shape_defs: HashMap::new(),
            tops: HashMap::new(),
            grouped: Default::default(),
            reps: HashMap::new(),
            fonts: Vec::new(),
            font_keys: HashMap::new(),
            sounds,
            playback: None,
            static_texts: HashMap::new(),
            event_sounds: false,
            speech_noted: false,
            font_items: HashMap::new(),
            script_names: HashSet::new(),
            import_urls: Vec::new(),
            import_classes: HashMap::new(),
            menu_buttons: HashMap::new(),
        }
    }

    /// Says, once, that `font` is missing.
    fn note_missing_font(&mut self, font: &str) {
        let m = format!("The font \"{font}\" is missing: another font is used.");
        if !self.messages.iter().any(|x| x.text == m) {
            self.note(false, "", m);
        }
    }

    fn note(&mut self, error: bool, location: impl Into<String>, text: impl Into<String>) {
        self.messages.push(Message {
            error,
            location: location.into(),
            text: text.into(),
            ..Message::default()
        });
    }

    /// Something exported in the first frame: defined now, or (ActionScript 3.0, classes exported
    /// in a later frame) in that frame (an unplaced symbol "export in frame 1" is defined in the
    /// export frame, before its classes).
    fn define_first(&mut self, key: Key) {
        if self.settings.as_version >= 3
            && self.settings.version >= 9
            && self.settings.as3.export_frame > 1
        {
            self.deferred.push(key);
        } else {
            self.define(&key);
        }
    }

    fn run(&mut self) -> Published {
        let v = self.settings.version;
        if self.settings.as_version <= 2 {
            self.compile_as2();
        }
        let doc = self.doc.clone();
        self.register_shapes();
        if self.settings.as_version >= 3 {
            self.script_names = self.names_in_scripts();
        }
        self.collect_fonts();
        self.sound_prepass();
        // Symbols exported for ActionScript (in the first frame) are defined before it: compiled
        // clips first, those the first frame doesn't place in library order, then those it places,
        // the last placed first (DataBindingClasses, then Label above NumericStepper; x4, none
        // placed: library order).
        let placed_order = first_frame_order(&doc);
        let media: Vec<_> = doc.dom.media.iter().flat_map(|l| l.iter()).collect();
        let mut clips: Vec<&String> = media
            .into_iter()
            .filter(|it| {
                it.kind == "DOMCompiledClipItem"
                    && it.linkage_export_for_as == Some(true)
                    && it.linkage_export_in_first_frame != Some(false)
            })
            .filter_map(|it| it.name.as_ref())
            .collect();
        clips.sort_by_key(|n| {
            placed_order
                .iter()
                .position(|p| p == *n)
                .map(std::cmp::Reverse)
        });
        for n in clips {
            self.define_first(Key::Symbol(n.clone()));
        }
        let as2 = self.settings.as_version <= 2;
        // What is exported in the first frame is defined before it: fonts, sounds, bitmaps, then
        // symbols. The library's last font, sound and bitmap first (l1); symbols in the order they
        // were made (lib3), those the first frame places last and the last placed first
        // (as legacy 5.5 orders them).
        // In ActionScript 3.0, what isn't exported in the first frame is too when a script names
        // its class (a13 and d7).
        let used = self.script_names.clone();
        let named = |class: Option<&str>| in_names(&used, class);
        let goes = |it: &ide_model::library::LibItem| {
            if as2 {
                as2_identifier(it).is_some()
                    && (it.linkage_export_for_as == Some(true)
                        || it.linkage_export_for_rs == Some(true))
                    && it.linkage_export_in_first_frame != Some(false)
            } else {
                it.linkage_class_name
                    .as_deref()
                    .is_some_and(|c| !c.is_empty())
                    && it.linkage_export_for_as == Some(true)
                    && (it.linkage_export_in_first_frame != Some(false)
                        || named(it.linkage_class_name.as_deref()))
            }
        };
        let of_kind = |kind: &str| -> Vec<&ide_model::library::LibItem> {
            let media = doc.dom.media.iter().flat_map(|l| l.iter());
            media.filter(|i| i.kind == kind && goes(i)).collect()
        };
        let fonts = doc.dom.fonts.iter().flat_map(|l| l.iter());
        let fonts: Vec<_> = fonts.filter(|i| goes(i)).collect();
        let keys = [
            (fonts, Key::Font as fn(String) -> Key),
            (of_kind("DOMSoundItem"), Key::Sound),
            (of_kind("DOMBitmapItem"), Key::Bitmap),
        ];
        for (items, key) in keys {
            for n in items.into_iter().rev().filter_map(|i| i.name.clone()) {
                self.define_first(key(n));
            }
        }
        let placed = first_frame_symbols(&doc);
        let anywhere = placed_symbols(&doc);
        let mut exported: Vec<&ide_model::library::SymbolItem> = library_order(&doc)
            .into_iter()
            .filter(|it| {
                (it.linkage_export_for_as == Some(true)
                    || (as2 && it.linkage_export_for_rs == Some(true)))
                    && it.linkage_export_in_first_frame != Some(false)
            })
            .collect();
        if exported
            .iter()
            .all(|it| creation(it.item_id.as_deref()).is_some())
        {
            exported.sort_by_key(|it| creation(it.item_id.as_deref()));
        }
        exported.sort_by_key(|it| {
            let n = it.name.as_ref()?;
            placed.contains(n).then(|| {
                placed_order
                    .iter()
                    .position(|p| p == n)
                    .map(std::cmp::Reverse)
            })
        });
        // Symbols only scripts use come first, the last made first (d7).
        if !as2 {
            let mut only: Vec<&ide_model::library::SymbolItem> = library_order(&doc)
                .into_iter()
                .filter(|it| {
                    it.linkage_export_for_as == Some(true)
                        && it.linkage_export_in_first_frame == Some(false)
                        && named(it.linkage_class_name.as_deref())
                        && it.name.as_ref().is_some_and(|n| !anywhere.contains(n))
                })
                .collect();
            only.sort_by_key(|it| std::cmp::Reverse(creation(it.item_id.as_deref())));
            exported.splice(0..0, only);
        }
        for it in exported {
            if let Some(n) = &it.name {
                self.define_first(Key::Symbol(n.clone()));
            }
        }
        // The main timeline: the scenes one after another.
        let mut main = std::mem::take(&mut self.defs);
        let before = main.len();
        let mut frames = 0u32;
        let scenes = self.doc.scenes().count();
        let mut prev = BTreeMap::new();
        for s in 0..scenes {
            let tl = TimelineRef::Scene(s);
            let n = self.timeline_frames(&tl, frames, &mut main, &mut prev);
            frames += n;
        }
        // ActionScript 3.0: the sound head comes before the definitions.
        if self.settings.as_version >= 3
            && let Some(h) = main.get(before..before + 2)
            && matches!(u16::from_le_bytes([h[0], h[1]]) >> 6, 18 | 45)
        {
            let end = before + 2 + usize::from(h[0] & 63);
            main[..end].rotate_left(before);
        }
        // A main timeline shorter than the export frame: defined at its end.
        for k in std::mem::take(&mut self.deferred) {
            self.define(&k);
        }
        let at = as3::nth_show_frame(&main, self.settings.as3.export_frame);
        main.splice(at..at, std::mem::take(&mut self.defs));
        let as3 = self.settings.as_version >= 3 && v >= 9;
        // ActionScript 3.0: DoABC and SymbolClass end the export frame.
        if as3 {
            let defined = as3::defined_frames(&main);
            if let Some(out) = self.compile_as3(&defined) {
                // The latest frame first, so the earlier offsets hold.
                for (f, t) in out.frames {
                    let at = as3::nth_show_frame(&main, f);
                    main.splice(at..at, t);
                }
            }
        }
        // Header tags, the definitions, the classes, then the frames.
        let mut tags = Vec::new();
        // The document's XMP, as the SWF's (Include XMP metadata).
        let xmp = self
            .settings
            .include_xmp
            .then(|| self.doc.other.get("META-INF/metadata.xml"))
            .flatten()
            .and_then(|p| xmp::swf_metadata(p, self.opts.publish_time.as_deref()));
        // Before SWF 8, only with the XMP (SWF 5 has both).
        if v >= 8 || xmp.is_some() {
            let mut f = swf::FileAttributes::empty();
            f.set(swf::FileAttributes::IS_ACTION_SCRIPT_3, as3);
            f.set(swf::FileAttributes::HAS_METADATA, xmp.is_some());
            f.set(
                swf::FileAttributes::USE_NETWORK_SANDBOX,
                self.settings.use_network,
            );
            // Hardware acceleration (legacy 5.5's Level 1 sets bit 5, Level 2 bit 6).
            f.set(swf::FileAttributes::USE_GPU, self.settings.hardware == 1);
            f.set(
                swf::FileAttributes::USE_DIRECT_BLIT,
                self.settings.hardware == 2,
            );
            tags.extend(tag_bytes(&Tag::FileAttributes(f), v));
            if let Some(x) = xmp {
                let mut body = x.into_bytes();
                body.push(0);
                tags.extend(raw_tag(77, &body));
            }
        }
        let bg = convert::color(ide_render::shape::color(
            Some(self.doc.dom.background_color()),
            None,
        ));
        tags.extend(tag_bytes(&Tag::SetBackgroundColor(bg), v));
        tags.extend(self.protection(as3));
        let head_len = tags.len();
        // ActionScript 3.0: the scenes and frame labels (shape publish batch: legacy 5.5 writes it
        // with the long header).
        if as3 {
            tags.extend(raw_tag(86, &self.scene_labels()));
        }
        tags.extend(self.script_limits());
        tags.extend(std::mem::take(&mut self.defs));
        tags.extend(main);
        tags.extend(tag_bytes(&Tag::End, v));
        let tags = long_headers(&tags, &self.clip_sprites, &self.flex_chars);
        let w = (self.doc.dom.width() * 20.0).round() as i32;
        let h = (self.doc.dom.height() * 20.0).round() as i32;
        let header = swf::Header {
            compression: if self.settings.compress && v >= 6 {
                swf::Compression::Zlib
            } else {
                swf::Compression::None
            },
            version: v,
            stage_size: swf::Rectangle {
                x_min: swf::Twips::ZERO,
                x_max: swf::Twips::new(w),
                y_min: swf::Twips::ZERO,
                y_max: swf::Twips::new(h),
            },
            frame_rate: Fixed8::from_f64(self.doc.dom.frame_rate()),
            num_frames: frames.max(1) as u16,
        };
        let mut swf = Vec::new();
        if let Err(e) = swf::write::write_swf_raw_tags(&header, &tags, &mut swf) {
            self.note(true, "", format!("Writing the SWF failed: {e}"));
        }
        // Runtime shared libraries: the movie inside a preloader that loads them first.
        if let Some((pre, animation)) = self.rsl_wrap.take() {
            match rsl::wrap(&pre, &animation, &swf, &tags[..head_len], &header) {
                Ok(w) => swf = w,
                Err(e) => self.note(true, "", format!("Writing the RSL preloader failed: {e}")),
            }
        }
        // Permit debugging, ActionScript 1.0 and 2.0: the SWD.
        let swd = (self.settings.debugging && !as3)
            .then(|| swd::swd(&swf, &self.debug_id, &self.debug_scripts, &mut self.random));
        let report_input = self.settings.report.then(|| self.report_input(as3));
        let report = report_input.as_ref().map(|input| {
            let data = report::data(&swf, input);
            // Its compression: the SWF's size over its uncompressed size, the End tag left out.
            let full = swf.get(4..8).map_or(swf.len(), |b| {
                u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize
            });
            (report::text(&data, swf.len(), full.saturating_sub(2)), data)
        });
        // The components' own classes come with their compiled clips; others nowhere.
        for n in std::mem::take(&mut self.names_only) {
            let asset = format!("__Packages.{n}");
            if !self.clip_classes.iter().any(|(c, _)| *c == asset) {
                self.note(
                    false,
                    "",
                    format!(
                        "The class \"{n}\" is not in the movie: SplashCraft doesn't come with \
                         it. Put its source, {}.as, in a folder of the class path.",
                        n.replace('.', "/")
                    ),
                );
            }
        }
        Published {
            skins: Vec::new(),
            swf,
            messages: std::mem::take(&mut self.messages),
            files: std::mem::take(&mut self.files),
            swd,
            report,
            report_input,
            catalog_deps: std::mem::take(&mut self.catalog_deps),
            rsl_warning: (frames > 1 && !self.rsl_preloaded.is_empty())
                .then(|| rsl::preloading_warning(&self.rsl_preloaded)),
            assembly: self
                .opts
                .assembly
                .is_some()
                .then(|| std::mem::take(&mut self.asm)),
        }
    }

    /// Protect, EnableDebugger2 and DebugID (ActionScript 2.0 and 1.0), after SetBackgroundColor.
    fn protection(&mut self, as3: bool) -> Vec<u8> {
        let s = &self.settings;
        let mut out = Vec::new();
        if s.protect {
            let body = if s.password.is_empty() {
                Vec::new()
            } else {
                protect::password_body(&s.password, &self.random.salt())
            };
            out.extend(short_or_long(24, &body));
        }
        if s.debugging {
            out.extend(short_or_long(
                64,
                &protect::password_body(&s.password, &self.random.salt()),
            ));
            if !as3 {
                out.extend(short_or_long(63, &self.debug_id));
            }
        }
        out
    }

    /// ScriptLimits for a script time limit other than 15 s, after the scenes and labels.
    /// Not written for SWF 5 and 6; 7 to 9 as later ones.
    fn script_limits(&self) -> Vec<u8> {
        let s = &self.settings;
        if s.script_limit == 15 || s.version < 7 {
            return Vec::new();
        }
        let mut b = 256u16.to_le_bytes().to_vec();
        b.extend_from_slice(&s.script_limit.to_le_bytes());
        raw_tag(65, &b)
    }

    /// DefineSceneAndFrameLabelData: each scene's first frame and name, then the main
    /// timeline's frame labels.
    fn scene_labels(&self) -> Vec<u8> {
        fn u32_var(out: &mut Vec<u8>, mut v: u32) {
            loop {
                let b = (v & 0x7f) as u8;
                v >>= 7;
                if v == 0 {
                    out.push(b);
                    return;
                }
                out.push(b | 0x80);
            }
        }
        let mut scenes = Vec::new();
        let mut labels = Vec::new();
        let mut start = 0u32;
        for t in self.doc.scenes() {
            scenes.push((start, t.name.clone().unwrap_or_default()));
            for l in t.layers.iter().flat_map(|l| l.iter()) {
                for f in l.frames.iter().flat_map(|l| l.iter()) {
                    if let Some(n) = f.name.as_deref().filter(|n| !n.is_empty())
                        && f.label_type.as_deref() != Some("comment")
                    {
                        labels.push((start + f.index.unwrap_or(0), n.to_owned()));
                    }
                }
            }
            start += t.frame_count().max(1);
        }
        labels.sort_by_key(|l| l.0);
        let mut out = Vec::new();
        for list in [&scenes, &labels] {
            u32_var(&mut out, list.len() as u32);
            for (frame, name) in list {
                u32_var(&mut out, *frame);
                out.extend_from_slice(name.as_bytes());
                out.push(0);
            }
        }
        out
    }

    /// Before SWF 11 hidden instances show; the Output panel says where they are.
    fn invisible_unsupported(&mut self, t: &TimelineRef, layers: &[&Layer]) {
        let place = match t {
            TimelineRef::Scene(n) => {
                let scene = self.doc.dom.timelines.iter().flat_map(|l| l.iter()).nth(*n);
                format!(
                    "Scene={}",
                    scene.and_then(|s| s.name.as_deref()).unwrap_or_default()
                )
            }
            TimelineRef::Symbol(n) => format!("Symbol={n}"),
        };
        for l in layers {
            for f in l.frames.iter().flat_map(|l| l.iter()) {
                let mut inside = Vec::new();
                for e in f.elements.iter().flat_map(|l| l.iter()) {
                    instances(e, &mut inside);
                }
                let at = format!(
                    "{place}, layer={}, frame={}",
                    l.name.as_deref().unwrap_or_default(),
                    f.index.unwrap_or(0) + 1
                );
                let text = "Making instances invisible is not supported in current player version";
                if inside.into_iter().any(hidden)
                    && !(self.messages.iter()).any(|m| m.location == at && m.text == text)
                {
                    self.note(false, at, text);
                }
            }
        }
    }

    /// What the size report needs beyond the SWF.
    fn report_input(&self, as3: bool) -> report::Input {
        let doc = self.doc.clone();
        // Each element's timeline (a graphic's contents are the graphic's).
        let mut owner_of: HashMap<usize, String> = HashMap::new();
        fn walk(e: &PageElement, name: &str, out: &mut HashMap<usize, String>) {
            out.insert(e as *const _ as usize, name.to_owned());
            match e {
                PageElement::Shape(s) => {
                    out.insert(s as *const _ as usize, name.to_owned());
                }
                PageElement::Text(t) => {
                    out.insert(t as *const _ as usize, name.to_owned());
                }
                PageElement::Group(g) => {
                    for m in g.members.iter().flat_map(|l| l.iter()) {
                        walk(m, name, out);
                    }
                }
                _ => {}
            }
        }
        let mut timelines: Vec<(String, &Timeline)> = doc
            .scenes()
            .map(|t| (t.name.clone().unwrap_or_default(), t))
            .collect();
        for s in doc.symbols.values() {
            if let (Some(n), Some(t)) = (&s.item.name, s.item.timeline()) {
                timelines.push((n.clone(), t));
            }
        }
        for (name, t) in &timelines {
            for l in t.layers.iter().flat_map(|l| l.iter()) {
                for f in l.frames.iter().flat_map(|l| l.iter()) {
                    owner_of.insert(f as *const _ as usize, name.clone());
                    for e in f.elements.iter().flat_map(|l| l.iter()) {
                        walk(e, name, &mut owner_of);
                    }
                }
            }
        }
        let mut owners = HashMap::new();
        for (key, &id) in &self.ids {
            // A shape several share counts for the one it was first written for.
            let key = self.first_keys.get(&id).unwrap_or(key);
            let o = match key {
                Key::Element(a) | Key::Text(a) | Key::TextBorder(a) => {
                    owner_of.get(a).cloned().map(report::Owner::Timeline)
                }
                // As its topmost part does: a bitmap's shape counts for none.
                Key::Merged(p) => p
                    .last()
                    .filter(|p| {
                        !matches!(
                            self.elements.get(&p.0),
                            Some(PageElement::BitmapInstance(_))
                        )
                    })
                    .and_then(|p| owner_of.get(&p.0))
                    .cloned()
                    .map(report::Owner::Timeline),
                Key::Morph(a) => owner_of.get(a).cloned().map(report::Owner::Timeline),
                Key::Bitmap(n) => Some(report::Owner::Bitmap(n.clone())),
                Key::Sound(n) => Some(report::Owner::Sound(n.clone())),
                _ => None,
            };
            if let Some(o) = o {
                owners.entry(id).or_insert(o);
            }
        }
        // Symbols in the file's order (sorted by path when saved), as legacy 5.5 lists a document
        // it has opened; one still open since it was made has the newest first.
        // Those not in the movie are listed too.
        let mut symbols = library_order(&doc);
        symbols.sort_by_cached_key(|it| it.name.as_deref().unwrap_or_default().to_lowercase());
        // Bitmaps and sounds, the newest first.
        let mut media: Vec<&ide_model::library::LibItem> =
            doc.dom.media.iter().flat_map(|l| l.iter()).collect();
        media.reverse();
        media.sort_by_key(|m| std::cmp::Reverse(creation(m.item_id.as_deref())));
        report::Input {
            swf_name: format!("{}.swf", self.opts.swf_name.as_deref().unwrap_or("movie")),
            scenes: doc
                .scenes()
                .map(|t| t.name.clone().unwrap_or_default())
                .collect(),
            scene_frames: doc.scenes().map(|t| t.frame_count().max(1)).collect(),
            symbols: symbols.iter().filter_map(|s| s.name.clone()).collect(),
            owners,
            font_names: self
                .font_keys
                .iter()
                .filter_map(|(k, &i)| Some((self.fonts[i].id?, k.postscript.clone())))
                .collect(),
            scripts: self.report_scripts.clone(),
            as_version: if as3 {
                Some(3)
            } else {
                (self.settings.as_version == 2).then_some(2)
            },
            export_frame: if as3 {
                self.settings.as3.export_frame
            } else {
                self.settings.export_frame
            },
            bitmaps: media
                .iter()
                .filter_map(|m| Some((m.name.clone()?, self.bitmap_facts(m)?)))
                .collect(),
            event_compress: self.settings.audio.event.1,
            native_sounds: media
                .iter()
                .filter(|m| {
                    sound::source(&doc, m).is_some_and(|src| {
                        sound::event_export(m, &src, &self.settings.audio).codec
                            == sound::Codec::Native
                    })
                })
                .filter_map(|m| m.name.clone())
                .collect(),
            symbol_ids: self
                .ids
                .iter()
                .filter_map(|(k, &id)| match k {
                    Key::Symbol(n) => Some((n.clone(), id)),
                    _ => None,
                })
                .collect(),
            newest: media.iter().filter_map(|m| m.name.clone()).collect(),
        }
    }
}

#[cfg(test)]
mod check_syntax_tests {
    use super::*;

    /// Check Syntax with each compiler: a clean script has no messages; a broken one reports
    /// where it is.
    #[test]
    fn both_compilers() {
        assert!(check_syntax(2, 8, "Scene=Scene 1, layer=a, frame=1", "stop();").is_empty());
        assert!(check_syntax(3, 10, "Scene 1, Layer 'a', Frame 1", "stop();").is_empty());
        let as2 = check_syntax(2, 8, "Scene=Scene 1, layer=a, frame=1", "if (x {\n}");
        assert_eq!(as2[0].location, "Scene=Scene 1, layer=a, frame=1, Line 1");
        assert!(as2[0].error && as2[0].line == Some(1), "{as2:?}");
        // `add` is an operator up to SWF 7.
        let add = "s = a add b;";
        assert!(check_syntax(2, 7, "", add).is_empty());
        assert_eq!(check_syntax(2, 8, "", add)[0].text, "Syntax error.");
        let as3 = check_syntax(3, 10, "Scene 1, Layer 'a', Frame 1", "var x:int = ;");
        assert!(
            as3.iter().any(|m| m.error
                && m.location
                    .starts_with("Scene 1, Layer 'a', Frame 1, Line 1")),
            "{as3:?}"
        );
    }
}

#[cfg(test)]
mod scale_grid_tests {
    use super::*;
    use ide_model::XmlNode;

    fn symbol(attrs: &str) -> ide_model::SymbolItem {
        let xml = format!(r#"<DOMSymbolItem name="s"{attrs}/>"#);
        ide_model::SymbolItem::from_xml(&ide_xfl::xml::parse(xml.as_bytes()).unwrap())
    }

    /// As legacy 5.5 published the probe's symbols (`on.fla` → `on.swf`).
    #[test]
    fn guides_in_twips_inside_the_content() {
        let r = |s: &ide_model::SymbolItem, c| {
            scale_grid(s, c).map(|r| [r.x_min, r.x_max, r.y_min, r.y_max].map(|t| t.get()))
        };
        let b = symbol(
            r#" scaleGridLeft="8.3" scaleGridRight="25" scaleGridTop="4.4" scaleGridBottom="13.3""#,
        );
        assert_eq!(
            r(&b, Some([0.0, 0.0, 666.0, 354.0])),
            Some([166, 500, 88, 266])
        );
        // Guides at or past the content's edge move one twip inside it.
        let c = symbol(
            r#" scaleGridLeft="-40.3" scaleGridRight="40" scaleGridTop="-20.05" scaleGridBottom="21.5""#,
        );
        assert_eq!(
            r(&c, Some([0.0, 0.0, 2000.0, 1200.0])),
            Some([1, 800, 1, 430])
        );
        assert_eq!(r(&symbol(""), None), None);
    }
}

#[cfg(test)]
mod flavor_tests {
    use super::*;

    #[test]
    fn fla_v8_and_v9_documents_compile_as_legacy_8() {
        let mut d = Document::new_blank("a.fla");
        assert_eq!(flavor(&d), as2c::Flavor::Legacy55);
        for (creator, want) in [
            (
                "SplashCraft (from a Flash 8 binary FLA)",
                as2c::Flavor::Legacy8,
            ),
            ("SplashCraft (from a CS3 binary FLA)", as2c::Flavor::Legacy8),
            (
                "SplashCraft (from a CS4 binary FLA)",
                as2c::Flavor::Legacy55,
            ),
            (
                "SplashCraft (from a FLA v8 binary FLA)",
                as2c::Flavor::Legacy8,
            ),
            (
                "SplashCraft (from a FLA v9 binary FLA)",
                as2c::Flavor::Legacy8,
            ),
            (
                "SplashCraft (from a FLA v10 binary FLA)",
                as2c::Flavor::Legacy55,
            ),
            ("SplashCraft (from a binary FLA)", as2c::Flavor::Legacy55),
        ] {
            d.dom.creator_info = Some(creator.to_owned());
            assert_eq!(flavor(&d), want, "{creator}");
        }
    }
}
